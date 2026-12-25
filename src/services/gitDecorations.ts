/** Shared path lookup and deterministic folder aggregation for Git decorations. */
import type { GitFileStatus, GitSnapshot } from "../types";

export type GitStatusMap = Map<string, GitFileStatus>;
export type GitDecorationKind = GitFileStatus["kind"] | "untracked";

export type GitDecorationState =
  | { kind: "disabled" }
  | { kind: "detecting"; workspacePath: string }
  | { kind: "no-repository"; workspacePath: string }
  | { kind: "active"; workspacePath: string; repositoryRoot: string; files: GitStatusMap; signature: string }
  | { kind: "error"; workspacePath: string; message: string };

export const EMPTY_GIT_STATUSES: GitStatusMap = new Map();

export function normalizeGitPath(path: string): string {
  let normalized = path.replace(/\\/g, "/").replace(/\/$/, "");
  if (normalized.toLowerCase().startsWith("//?/unc/")) normalized = `//${normalized.slice(8)}`;
  else if (normalized.startsWith("//?/")) normalized = normalized.slice(4);
  return typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent)
    ? normalized.toLowerCase()
    : normalized;
}

export function createGitStatusMap(snapshot: GitSnapshot | null): GitStatusMap {
  const result: GitStatusMap = new Map();
  if (!snapshot) return result;
  const root = snapshot.repositoryRoot.replace(/[\\/]+$/, "");
  for (const status of snapshot.files) {
    const absolutePath = `${root}/${status.path}`;
    result.set(normalizeGitPath(absolutePath), status);
  }
  return result;
}

export function gitStatusForPath(map: GitStatusMap, path: string): GitFileStatus | undefined {
  return map.get(normalizeGitPath(path));
}

export function gitFolderStatus(map: GitStatusMap, path: string): GitFileStatus["kind"] | undefined {
  const prefix = `${normalizeGitPath(path)}/`;
  const kinds = new Set<GitFileStatus["kind"]>();
  for (const [candidate, status] of map) if (candidate.startsWith(prefix)) kinds.add(status.kind);
  if (kinds.has("deleted")) return "deleted";
  if (kinds.has("modified")) return "modified";
  if (kinds.has("renamed")) return "renamed";
  if (kinds.has("added")) return "added";
  return undefined;
}

export function gitStatusLetter(status?: GitFileStatus): string | undefined {
  if (!status) return undefined;
  if (status.untracked) return "U";
  if (status.kind === "deleted") return "D";
  if (status.kind === "modified") return "M";
  if (status.kind === "renamed") return "R";
  if (status.kind === "added") return "A";
  return undefined;
}

export function gitStatusDescription(status?: GitFileStatus, folderKind?: GitDecorationKind): string | undefined {
  if (status?.untracked || folderKind === "untracked") return "untracked";
  const kind = status?.kind ?? folderKind;
  return kind === "added" ? "added" : kind;
}

export function gitDecorationKind(status?: GitFileStatus): GitDecorationKind | undefined {
  if (!status) return undefined;
  return status.untracked ? "untracked" : status.kind;
}

export function gitFolderDecoration(map: GitStatusMap, path: string): { kind: GitDecorationKind; letter: string } | undefined {
  const prefix = `${normalizeGitPath(path)}/`;
  const descendants = [...map.entries()]
    .filter(([candidate]) => candidate.startsWith(prefix))
    .map(([, status]) => status);
  const precedence: GitFileStatus["kind"][] = ["deleted", "modified", "added", "renamed"];
  for (const kind of precedence) {
    if (kind === "added") {
      const stagedAddition = descendants.find((status) => status.kind === kind && !status.untracked);
      if (stagedAddition) return { kind, letter: "A" };
    }
    const selected = descendants.find((status) => status.kind === kind);
    if (selected) return { kind: gitDecorationKind(selected)!, letter: gitStatusLetter(selected)! };
  }
  return undefined;
}

export function gitSnapshotSignature(snapshot: GitSnapshot): string {
  return JSON.stringify(snapshot);
}

export function gitStatusClass(kind?: GitDecorationKind): string {
  return kind ? `git-status-${kind}` : "";
}
