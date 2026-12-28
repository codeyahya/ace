//! Shared environment and extension tool resolution for ACE child processes.

use crate::extensions::{self, ExtensionToolProvider};
use std::ffi::OsString;
#[cfg(windows)]
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use tokio::process::Command;

pub fn managed_path(app: &AppHandle) -> Result<OsString, String> {
    let mut paths = std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default();
    for directory in extensions::extension_tool_directories(app)? {
        if !paths.iter().any(|existing| same_path(existing, &directory)) {
            paths.push(directory);
        }
    }
    std::env::join_paths(paths)
        .map_err(|error| format!("Could not build ACE process PATH: {error}"))
}

pub fn configure_command(command: &mut Command, app: &AppHandle) -> Result<(), String> {
    command.env("PATH", managed_path(app)?);
    for (key, value) in extensions::extension_environment(app)? {
        command.env(key, value);
    }
    Ok(())
}

pub fn extension_environment(app: &AppHandle) -> Result<Vec<(String, String)>, String> {
    Ok(extensions::extension_environment(app)?
        .into_iter()
        .collect())
}

pub fn system_executable(app: &AppHandle, name: &str) -> Result<Option<PathBuf>, String> {
    let extension_dirs = extensions::extension_tool_directories(app)?;
    let path = std::env::var_os("PATH").unwrap_or_default();
    for directory in std::env::split_paths(&path) {
        if extension_dirs
            .iter()
            .any(|extension| same_path(extension, &directory))
        {
            continue;
        }
        for candidate in executable_candidates(&directory, name) {
            if candidate.is_file() {
                return Ok(Some(candidate));
            }
        }
    }
    Ok(None)
}

pub fn extension_provider(
    app: &AppHandle,
    language: &str,
    kind: &str,
) -> Result<Option<(PathBuf, ExtensionToolProvider)>, String> {
    Ok(
        extensions::tool_providers_for_language(app, language, kind)?
            .into_iter()
            .next(),
    )
}

pub fn node_for_typescript(
    app: &AppHandle,
    runtime_override: Option<&str>,
) -> Result<(PathBuf, Vec<String>), String> {
    if let Some(path) = runtime_override.filter(|path| !path.trim().is_empty()) {
        let path = PathBuf::from(path);
        return path
            .is_file()
            .then_some((path.clone(), vec!["--experimental-strip-types".into()]))
            .ok_or_else(|| {
                format!(
                    "Configured Node.js executable was not found: {}",
                    path.display()
                )
            });
    }
    if let Some(node) = system_executable(app, "node")? {
        if supports_native_typescript(&node) {
            return Ok((node, vec!["--experimental-strip-types".into()]));
        }
    }
    extensions::tool_providers_for_language(app, "typescript", "typescript-runner")?
        .into_iter()
        .find(|(_, provider)| provider.id == "node-typescript-runner")
        .map(|(root, provider)| (root.join(provider.executable), provider.arguments))
        .filter(|(path, _)| path.is_file())
        .ok_or_else(|| "TypeScript execution requires Node.js 22.6 or newer. Install the ACE Node.js extension or set runtimePaths.node to a compatible Node.js executable.".into())
}

pub fn lsp_command(
    app: &AppHandle,
    provider: &ExtensionToolProvider,
    extension_root: &Path,
    workspace: &str,
) -> Result<Command, String> {
    let executable = safe_child_path(extension_root, &provider.executable)?;
    let mut command = command_for_executable(&executable, &provider.arguments)?;
    configure_command(&mut command, app)?;
    for (key, value) in &provider.environment {
        command.env(key, value);
    }
    let working_directory = provider
        .working_directory
        .as_deref()
        .map(|path| safe_child_path(extension_root, path))
        .transpose()?;
    command.current_dir(
        working_directory
            .as_deref()
            .unwrap_or_else(|| Path::new(workspace)),
    );
    Ok(command)
}

pub fn command_for_executable(executable: &Path, arguments: &[String]) -> Result<Command, String> {
    let extension = executable
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if cfg!(windows) && matches!(extension.as_str(), "cmd" | "bat") {
        let executable_text = executable.to_string_lossy();
        if executable_text
            .chars()
            .any(|character| matches!(character, '%' | '!'))
        {
            return Err(
                "Batch-file tool path contains unsupported command-shell characters.".into(),
            );
        }
        // Rust's normal Windows argument quoting escapes embedded quotes with
        // backslashes, which cmd.exe does not interpret. Use raw_arg for cmd's
        // documented /S /C quote envelope and keep every structured argument quoted.
        let mut line = format!("\"\"{}\"", executable.display());
        for argument in arguments {
            line.push(' ');
            line.push_str(&cmd_quote(argument)?);
        }
        line.push('"');
        let mut command = Command::new("cmd.exe");
        command.args(["/D", "/S", "/C"]);
        #[cfg(windows)]
        command.as_std_mut().raw_arg(line);
        Ok(command)
    } else {
        let mut command = Command::new(executable);
        command.args(arguments);
        Ok(command)
    }
}

fn safe_child_path(root: &Path, relative: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative);
    if relative.is_absolute()
        || relative.components().any(|part| {
            !matches!(
                part,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
    {
        return Err("Extension tool metadata contains an unsafe relative path.".into());
    }
    let candidate = root
        .join(relative)
        .canonicalize()
        .map_err(|error| format!("Extension tool path is unavailable: {error}"))?;
    let root = root
        .canonicalize()
        .map_err(|error| format!("Extension install path is unavailable: {error}"))?;
    if !candidate.starts_with(root) {
        return Err("Extension tool path escapes its installation directory.".into());
    }
    Ok(candidate)
}

fn supports_native_typescript(node: &Path) -> bool {
    std::process::Command::new(node)
        .arg("--help")
        .output()
        .ok()
        .is_some_and(|output| {
            let help = String::from_utf8_lossy(&output.stdout);
            help.contains("--experimental-strip-types")
        })
}

fn executable_candidates(directory: &Path, name: &str) -> Vec<PathBuf> {
    let path = Path::new(name);
    if path.components().count() > 1 {
        return vec![path.to_path_buf()];
    }
    let mut names = vec![name.to_string()];
    #[cfg(windows)]
    if path.extension().is_none() {
        let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        names.extend(
            extensions
                .split(';')
                .filter(|value| !value.is_empty())
                .map(|ext| format!("{name}{ext}")),
        );
    }
    names
        .into_iter()
        .map(|value| directory.join(value))
        .collect()
}

fn same_path(left: &Path, right: &Path) -> bool {
    let left = left.canonicalize().unwrap_or_else(|_| left.to_path_buf());
    let right = right.canonicalize().unwrap_or_else(|_| right.to_path_buf());
    left.to_string_lossy()
        .eq_ignore_ascii_case(&right.to_string_lossy())
}

fn cmd_quote(value: &str) -> Result<String, String> {
    if value.chars().any(|character| {
        character == '"' || character == '%' || character == '!' || character.is_control()
    }) {
        return Err(
            "Batch-file tool arguments contain unsupported command-shell characters.".into(),
        );
    }
    Ok(format!("\"{value}\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_argument_quoting_preserves_spaces_and_cmd_metacharacters_inside_quotes() {
        assert_eq!(
            cmd_quote("C:\\folder with spaces\\file.ts").unwrap(),
            "\"C:\\folder with spaces\\file.ts\""
        );
        assert_eq!(cmd_quote("a&b").unwrap(), "\"a&b\"");
        assert!(cmd_quote("%PATH%&whoami").is_err());
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn launches_batch_shim_with_spaced_path_and_argument() {
        let root = std::env::temp_dir().join(format!("ace cmd shim spaces {}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let shim = root.join("probe.cmd");
        std::fs::write(&shim, "@echo off\r\necho %~1\r\n").unwrap();
        let mut command = command_for_executable(&shim, &["argument with spaces".into()]).unwrap();
        let output = command.output().await.unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            "argument with spaces"
        );
        std::fs::remove_file(shim).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[cfg(windows)]
    #[tokio::test]
    async fn launches_batch_shim_without_arguments() {
        let root = std::env::temp_dir().join(format!("ace cmd shim empty {}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let shim = root.join("probe.cmd");
        std::fs::write(&shim, "@echo off\r\necho launched\r\n").unwrap();
        let mut command = command_for_executable(&shim, &[]).unwrap();
        let output = command.output().await.unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "launched");
        std::fs::remove_file(shim).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
