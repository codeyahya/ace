//! Read-only Git repository status and HEAD-to-working-tree line differences.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitFileStatus {
    pub path: String,
    pub staged: Option<String>,
    pub unstaged: Option<String>,
    pub untracked: bool,
    pub renamed_from: Option<String>,
    pub kind: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSnapshot {
    pub repository_root: String,
    pub files: Vec<GitFileStatus>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GitDiff {
    pub path: String,
    pub added: Vec<u32>,
    pub modified: Vec<u32>,
    pub deleted: Vec<u32>,
}

fn git(cwd: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(cwd)
        // `git status` can otherwise refresh and rewrite the index, which the
        // workspace watcher observes and feeds back into another status call.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| format!("Git is unavailable: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
    }
    Ok(output.stdout)
}

fn status_kind(staged: Option<&str>, unstaged: Option<&str>, untracked: bool) -> String {
    if untracked {
        "added".into()
    } else if staged == Some("D") || unstaged == Some("D") {
        "deleted".into()
    } else if (staged == Some("R") || unstaged == Some("R")) && unstaged != Some("M") {
        "renamed".into()
    } else if staged == Some("A") && unstaged != Some("M") {
        "added".into()
    } else if staged.is_some() || unstaged.is_some() {
        "modified".into()
    } else {
        "clean".into()
    }
}

pub fn snapshot(workspace: &str) -> Result<Option<GitSnapshot>, String> {
    let cwd = Path::new(workspace)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let mut ancestor = Some(cwd.as_path());
    let mut metadata_root = None;
    while let Some(directory) = ancestor {
        let git_entry = directory.join(".git");
        match std::fs::symlink_metadata(&git_entry) {
            Ok(_) => {
                metadata_root = Some(directory.to_path_buf());
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect {}: {error}",
                    git_entry.display()
                ))
            }
        }
        ancestor = directory.parent();
    }
    let Some(metadata_root) = metadata_root else {
        return Ok(None);
    };
    let root_bytes = git(&cwd, &["rev-parse", "--show-toplevel"]).map_err(|error| {
        format!(
            "Git metadata exists at {} but is unavailable: {error}",
            metadata_root.display()
        )
    })?;
    let root = PathBuf::from(String::from_utf8_lossy(&root_bytes).trim());
    let root = root.canonicalize().unwrap_or(root);
    let expected_root = metadata_root.canonicalize().unwrap_or(metadata_root);
    if root != expected_root {
        return Err(format!(
            "Git repository root {} did not match detected metadata root {}",
            root.display(),
            expected_root.display()
        ));
    }
    let bytes = git(
        &cwd,
        &["status", "--porcelain=v1", "-z", "--untracked-files=all"],
    )?;
    let records: Vec<&[u8]> = bytes
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .collect();
    let mut files = Vec::new();
    let mut index = 0;
    while index < records.len() {
        let record = records[index];
        if record.len() < 4 {
            index += 1;
            continue;
        }
        let x = record[0] as char;
        let y = record[1] as char;
        let path = String::from_utf8_lossy(&record[3..]).replace('\\', "/");
        let untracked = x == '?' && y == '?';
        let staged = if x != ' ' && x != '?' {
            Some(x.to_string())
        } else {
            None
        };
        let unstaged = if y != ' ' && y != '?' {
            Some(y.to_string())
        } else {
            None
        };
        let renamed_from = if x == 'R' || y == 'R' {
            index += 1;
            records
                .get(index)
                .map(|old| String::from_utf8_lossy(old).replace('\\', "/"))
        } else {
            None
        };
        files.push(GitFileStatus {
            path: path.clone(),
            staged: staged.clone(),
            unstaged: unstaged.clone(),
            untracked,
            renamed_from,
            kind: status_kind(staged.as_deref(), unstaged.as_deref(), untracked),
        });
        index += 1;
    }
    Ok(Some(GitSnapshot {
        repository_root: root.to_string_lossy().to_string(),
        files,
    }))
}

pub fn diff(workspace: &str, file: &str) -> Result<GitDiff, String> {
    let cwd = Path::new(workspace)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    let snapshot = snapshot(workspace)?.ok_or("Not inside a Git repository")?;
    let absolute = Path::new(file).canonicalize().unwrap_or_else(|_| {
        let path = PathBuf::from(file);
        match (path.parent(), path.file_name()) {
            (Some(parent), Some(name)) => parent
                .canonicalize()
                .unwrap_or_else(|_| parent.to_path_buf())
                .join(name),
            _ => path,
        }
    });
    let relative = absolute
        .strip_prefix(&snapshot.repository_root)
        .map_err(|_| "File is outside the Git repository")?;
    let relative = relative.to_string_lossy().replace('\\', "/");
    let status = snapshot.files.iter().find(|entry| entry.path == relative);
    let mut added = Vec::new();
    let mut modified = Vec::new();
    let mut deleted = Vec::new();
    if status.is_some_and(|entry| entry.untracked || entry.staged.as_deref() == Some("A")) {
        let content = std::fs::read_to_string(&absolute).unwrap_or_default();
        added.extend(1..=content.lines().count() as u32);
    } else {
        let output = Command::new("git")
            .args([
                "diff",
                "--no-ext-diff",
                "--unified=0",
                "HEAD",
                "--",
                &relative,
            ])
            .current_dir(&cwd)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .output()
            .map_err(|e| format!("Git is unavailable: {e}"))?;
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            let lines: Vec<&str> = text.lines().collect();
            let mut index = 0;
            while index < lines.len() {
                let line = lines[index];
                if !line.starts_with("@@ ") {
                    index += 1;
                    continue;
                }
                let Some((_, range)) = line.split_once(" +") else {
                    index += 1;
                    continue;
                };
                let Some((start, _)) = range.split_once(" @@") else {
                    index += 1;
                    continue;
                };
                let mut values = start.split(',');
                let new_start = values
                    .next()
                    .and_then(|n| n.parse::<u32>().ok())
                    .unwrap_or(0);
                let mut removed = 0u32;
                let mut inserted = 0u32;
                index += 1;
                while index < lines.len() && !lines[index].starts_with("@@ ") {
                    if lines[index].starts_with("+") {
                        inserted += 1;
                    }
                    if lines[index].starts_with("-") {
                        removed += 1;
                    }
                    index += 1;
                }
                let paired = removed.min(inserted);
                modified.extend(new_start..new_start.saturating_add(paired));
                added.extend(new_start.saturating_add(paired)..new_start.saturating_add(inserted));
                if removed > inserted {
                    deleted.push(new_start.saturating_add(paired).max(1));
                }
            }
        }
    }
    Ok(GitDiff {
        path: file.into(),
        added,
        modified,
        deleted,
    })
}

#[cfg(test)]
mod tests {
    use super::{diff, snapshot};
    use std::path::Path;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn run_git(root: &Path, args: &[&str]) {
        let output = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git {:?}: {}",
            args,
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn detects_repository_status_and_head_line_diff() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("ace-git-decoration-{}-{nonce}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        assert!(snapshot(root.to_str().unwrap()).unwrap().is_none());
        std::fs::create_dir(root.join(".git")).unwrap();
        assert!(snapshot(root.to_str().unwrap()).is_err());
        std::fs::remove_dir(root.join(".git")).unwrap();
        run_git(&root, &["init", "-q"]);
        run_git(&root, &["config", "user.name", "ACE test"]);
        run_git(&root, &["config", "user.email", "ace-test@example.invalid"]);

        let untracked = root.join("space [and] unicode-ç.txt");
        std::fs::write(&untracked, "new\nfile\n").unwrap();
        let state = snapshot(root.to_str().unwrap()).unwrap().unwrap();
        assert!(state
            .files
            .iter()
            .any(|entry| entry.untracked && entry.path.contains("space [and] unicode-ç.txt")));
        let untracked_diff = diff(root.to_str().unwrap(), untracked.to_str().unwrap()).unwrap();
        assert_eq!(untracked_diff.added, vec![1, 2]);
        run_git(&root, &["add", "--", "space [and] unicode-ç.txt"]);
        let staged_addition = snapshot(root.to_str().unwrap()).unwrap().unwrap();
        let staged_addition = staged_addition
            .files
            .iter()
            .find(|entry| entry.path == "space [and] unicode-ç.txt")
            .unwrap();
        assert_eq!(staged_addition.staged.as_deref(), Some("A"));
        assert_eq!(staged_addition.kind, "added");

        let tracked = root.join("tracked.txt");
        std::fs::write(&tracked, "one\ntwo\nthree\n").unwrap();
        let deleted = root.join("deleted.txt");
        std::fs::write(&deleted, "keep\nremove\n").unwrap();
        let renamed = root.join("rename-old.txt");
        std::fs::write(&renamed, "rename me\n").unwrap();
        run_git(&root, &["add", "."]);
        run_git(&root, &["commit", "-qm", "baseline"]);
        assert!(snapshot(root.to_str().unwrap())
            .unwrap()
            .unwrap()
            .files
            .is_empty());
        std::fs::write(&tracked, "one\nTWO\nthree\nfour").unwrap();
        let tracked_diff = diff(root.to_str().unwrap(), tracked.to_str().unwrap()).unwrap();
        assert_eq!(tracked_diff.modified, vec![2]);
        assert_eq!(tracked_diff.added, vec![4]);

        run_git(&root, &["add", "tracked.txt"]);
        std::fs::write(&tracked, "one\nTWO again\nthree\nfour").unwrap();
        let state = snapshot(root.to_str().unwrap()).unwrap().unwrap();
        let staged_twice = state
            .files
            .iter()
            .find(|entry| entry.path == "tracked.txt")
            .unwrap();
        assert_eq!(staged_twice.staged.as_deref(), Some("M"));
        assert_eq!(staged_twice.unstaged.as_deref(), Some("M"));
        assert_eq!(staged_twice.kind, "modified");

        std::fs::remove_file(&deleted).unwrap();
        let deleted_diff = diff(root.to_str().unwrap(), deleted.to_str().unwrap()).unwrap();
        assert_eq!(deleted_diff.deleted, vec![1]);
        let state = snapshot(root.to_str().unwrap()).unwrap().unwrap();
        assert_eq!(
            state
                .files
                .iter()
                .find(|entry| entry.path == "deleted.txt")
                .unwrap()
                .kind,
            "deleted"
        );
        run_git(&root, &["mv", "rename-old.txt", "rename-new.txt"]);
        let state = snapshot(root.to_str().unwrap()).unwrap().unwrap();
        let renamed_status = state
            .files
            .iter()
            .find(|entry| entry.path == "rename-new.txt")
            .unwrap();
        assert_eq!(renamed_status.kind, "renamed");
        assert_eq!(
            renamed_status.renamed_from.as_deref(),
            Some("rename-old.txt")
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
