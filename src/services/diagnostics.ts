/** Shared normalized file paths and folder aggregation for Monaco diagnostics. */

export type DiagnosticErrorPaths = ReadonlySet<string>;

export function normalizeDiagnosticPath(path: string): string {
  let normalized = path.replace(/\\/g, "/").replace(/\/$/, "");
  if (normalized.toLowerCase().startsWith("//?/unc/")) normalized = `//${normalized.slice(8)}`;
  else if (normalized.startsWith("//?/")) normalized = normalized.slice(4);
  return typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent)
    ? normalized.toLowerCase()
    : normalized;
}

export function diagnosticFileHasErrors(errors: DiagnosticErrorPaths, path: string): boolean {
  return errors.has(normalizeDiagnosticPath(path));
}

export function buildDiagnosticErrorFolders(errors: DiagnosticErrorPaths): Set<string> {
  const folders = new Set<string>();
  for (const filePath of errors) {
    let separator = filePath.lastIndexOf("/");
    while (separator > 0) {
      const folderPath = filePath.slice(0, separator);
      folders.add(folderPath);
      separator = folderPath.lastIndexOf("/");
    }
  }
  return folders;
}

export function diagnosticFolderHasErrors(folders: ReadonlySet<string>, path: string): boolean {
  return folders.has(normalizeDiagnosticPath(path));
}

export function diagnosticErrorSetsEqual(left: ReadonlySet<string>, right: ReadonlySet<string>): boolean {
  if (left.size !== right.size) return false;
  for (const path of left) if (!right.has(path)) return false;
  return true;
}
