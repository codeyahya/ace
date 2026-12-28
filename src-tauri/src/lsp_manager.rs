use crate::tool_resolver;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{oneshot, Mutex};

const MAX_MESSAGE_SIZE: usize = 32 * 1024 * 1024;
const MAX_STDERR_BYTES: usize = 8 * 1024;

pub struct LspSession {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
}

pub struct LspManager {
    sessions: HashMap<String, Arc<LspSession>>,
}

async fn kill_lsp_process_tree(child: &mut Child) {
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        let result = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(0x08000000)
            .status()
            .await;
        if result.is_ok_and(|status| status.success()) {
            return;
        }
    }

    let _ = child.start_kill();
}

impl LspManager {
    pub fn new() -> Self {
        Self {
            sessions: HashMap::new(),
        }
    }
}

fn resolve_bundled_clangd(app: &AppHandle) -> Result<PathBuf, String> {
    let raw_resource_dir = app
        .path()
        .resource_dir()
        .map_err(|error| format!("Could not locate ACE resources: {error}"))?;

    let resource_dir = PathBuf::from(
        raw_resource_dir
            .to_string_lossy()
            .strip_prefix(r"\\?\")
            .unwrap_or(&raw_resource_dir.to_string_lossy()),
    );

    let clangd = resource_dir
        .join("toolchains")
        .join("windows-x64")
        .join("clangd")
        .join("bin")
        .join("clangd.exe");

    if !clangd.is_file() {
        return Err(format!(
            "ACE bundled clangd not found: {}",
            clangd.display()
        ));
    }

    Ok(clangd)
}

fn resolve_bundled_algo_lsp(app: &AppHandle) -> Result<PathBuf, String> {
    let raw = app
        .path()
        .resource_dir()
        .map_err(|error| format!("Could not locate ACE resources: {error}"))?;
    let raw_text = raw.to_string_lossy();
    let resource_dir = PathBuf::from(raw_text.strip_prefix(r"\\?\").unwrap_or(&raw_text));
    let executable = resource_dir
        .join("toolchains")
        .join("windows-x64")
        .join("algo")
        .join("algo-lsp.exe");
    if !executable.is_file() {
        return Err(format!(
            "ACE bundled Algo language server not found: {}",
            executable.display()
        ));
    }
    Ok(executable)
}

pub async fn start_lsp(
    app: AppHandle,
    state: &Arc<Mutex<LspManager>>,
    language_id: &str,
    workspace_path: &str,
    session_id: &str,
) -> Result<String, String> {
    let mut manager = state.lock().await;
    if manager.sessions.contains_key(session_id) {
        return Ok(session_id.to_string());
    }

    let (mut command, server_name) = server_command(&app, language_id, workspace_path)?;

    if command.as_std().get_current_dir().is_none() {
        command.current_dir(workspace_path);
    }
    let executable = command.as_std().get_program().to_string_lossy().to_string();
    let arguments = command
        .as_std()
        .get_args()
        .map(|argument| argument.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    let working_directory = command
        .as_std()
        .get_current_dir()
        .map(|path| path.to_string_lossy().to_string())
        .unwrap_or_else(|| workspace_path.to_string());
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    // LSP servers are background processes. Without this flag, Windows can
    // show a console window every time a server starts.
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW

    let mut child = command.spawn().map_err(|error| {
        format!(
            "Could not start {server_name}. Executable: {executable}; arguments: {}; working directory: {working_directory}; process creation failed: {error}",
            arguments.join(" ")
        )
    })?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "Language server stdin was not available.".to_string())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Language server stdout was not available.".to_string())?;
    let stderr = child.stderr.take();
    let session = Arc::new(LspSession {
        stdin: Mutex::new(stdin),
        child: Mutex::new(child),
    });
    let stderr_tail = Arc::new(Mutex::new(String::new()));
    let (stderr_done_sender, stderr_done_receiver) = oneshot::channel();

    let _ = app.emit(
        "ace:lsp-log",
        serde_json::json!({
            "sessionId": session_id,
            "message": format!(
                "{server_name}: process started. Executable: {executable}; arguments: {}; working directory: {working_directory}",
                arguments.join(" ")
            )
        }),
    );

    manager
        .sessions
        .insert(session_id.to_string(), Arc::clone(&session));
    drop(manager);

    tokio::spawn(read_server_messages(
        app.clone(),
        Arc::clone(state),
        session_id.to_string(),
        server_name.clone(),
        Arc::clone(&session),
        stdout,
        Arc::clone(&stderr_tail),
        stderr_done_receiver,
    ));

    if let Some(stderr) = stderr {
        tokio::spawn(read_server_errors(
            app,
            session_id.to_string(),
            server_name,
            stderr,
            stderr_tail,
            stderr_done_sender,
        ));
    } else {
        let _ = stderr_done_sender.send(());
    }

    Ok(session_id.to_string())
}

fn server_command(
    app: &AppHandle,
    language_id: &str,
    workspace_path: &str,
) -> Result<(Command, String), String> {
    if !matches!(language_id, "c" | "cpp" | "algo") {
        if let Some((extension_root, provider)) =
            tool_resolver::extension_provider(app, language_id, "language-server")?
        {
            let mut command = if language_id == "python" {
                tool_resolver::lsp_command(app, &provider, &extension_root, workspace_path)?
            } else {
                let executable_name = Path::new(&provider.executable)
                    .file_stem()
                    .and_then(|name| name.to_str())
                    .unwrap_or(&provider.id);
                if let Some(system) = tool_resolver::system_executable(app, executable_name)? {
                    let mut command =
                        tool_resolver::command_for_executable(&system, &provider.arguments)?;
                    tool_resolver::configure_command(&mut command, app)?;
                    command
                } else {
                    tool_resolver::lsp_command(app, &provider, &extension_root, workspace_path)?
                }
            };
            command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            return Ok((command, format!("{} language server", language_id)));
        }
    }
    if language_id == "python" {
        return Err(
            "Python language server provider was not found in the installed Python extension. Reinstall or update the Python extension from the marketplace.".into(),
        );
    }
    let command = match language_id {
        "c" | "cpp" => {
            let mut command = if cfg!(target_os = "windows") {
                let clangd = resolve_bundled_clangd(app)?;
                let gcc_bin_dir = clangd
                    .parent() // .../clangd/bin
                    .and_then(|p| p.parent()) // .../clangd
                    .and_then(|p| p.parent()) // .../windows-x64
                    .map(|p| p.join("gcc").join("bin"));

                let mut cmd = Command::new(clangd);
                if let Some(bin_dir) = gcc_bin_dir {
                    let gcc_glob = bin_dir.join("g*.exe");
                    cmd.arg(format!("--query-driver={}", gcc_glob.display()));
                }
                cmd
            } else {
                Command::new("clangd")
            };
            command.arg("--background-index");
            command
        }
        "algo" => Command::new(resolve_bundled_algo_lsp(app)?),
        "rust" => Command::new("rust-analyzer"),
        "go" => {
            let mut command = Command::new("gopls");
            command.arg("serve");
            command
        }
        "java" => jdtls_command(workspace_path)?,
        "csharp" => {
            let command = Command::new("csharp-ls");
            // command.args(["--stdio", "--language-server"]);
            command
        }
        "kotlin" => {
            if cfg!(windows) {
                let mut command = Command::new("cmd.exe");
                command.args(["/D", "/S", "/C", "intellij-server --stdio"]);
                command
            } else {
                let mut command = Command::new("intellij-server");
                command.arg("--stdio");
                command
            }
        }
        "ruby" => {
            if cfg!(windows) {
                let mut command = Command::new("cmd.exe");
                command.args(["/D", "/S", "/C", "ruby-lsp"]);
                command
            } else {
                Command::new("ruby-lsp")
            }
        }
        "swift" => Command::new("sourcekit-lsp"),
        _ => return Err(format!("No LSP server is configured for {language_id}.")),
    };

    let server_name = match language_id {
        "python" => "Python Language Server (pylsp)",
        "c" | "cpp" => "clangd",
        "algo" => "Algo language server",
        "rust" => "rust-analyzer",
        "go" => "gopls",
        "java" => "Eclipse JDT Language Server",
        "csharp" => "OmniSharp",
        "kotlin" => "Kotlin Language Server",
        "swift" => "SourceKit-LSP",
        "ruby" => "Ruby LSP",
        _ => unreachable!("unsupported language returned above"),
    };
    let mut command = command;
    tool_resolver::configure_command(&mut command, app)?;
    Ok((command, server_name.to_string()))
}

pub fn resolve_rust_project_root(workspace_path: &str, file_path: &str) -> Result<String, String> {
    let file_directory = Path::new(file_path)
        .parent()
        .unwrap_or_else(|| Path::new(workspace_path));
    let mut current = Some(file_directory);
    let mut nearest_manifest = None;
    let mut workspace_manifest = None;

    while let Some(directory) = current {
        let manifest = directory.join("Cargo.toml");
        if manifest.is_file() {
            let contents = std::fs::read_to_string(&manifest).map_err(|error| {
                format!(
                    "Could not read Rust project manifest {}: {error}",
                    manifest.display()
                )
            })?;
            nearest_manifest.get_or_insert_with(|| directory.to_path_buf());
            if contents.lines().any(|line| line.trim() == "[workspace]") {
                workspace_manifest = Some(directory.to_path_buf());
            }
        }
        current = directory.parent();
    }

    Ok(workspace_manifest
        .or(nearest_manifest)
        .unwrap_or_else(|| PathBuf::from(workspace_path))
        .to_string_lossy()
        .to_string())
}

pub fn resolve_go_project_root(workspace_path: &str, file_path: &str) -> String {
    let file_directory = Path::new(file_path)
        .parent()
        .unwrap_or_else(|| Path::new(workspace_path));
    let mut current = Some(file_directory);
    let mut nearest_module = None;
    let mut go_workspace = None;

    while let Some(directory) = current {
        if directory.join("go.work").is_file() {
            go_workspace.get_or_insert_with(|| directory.to_path_buf());
        }
        if directory.join("go.mod").is_file() {
            nearest_module.get_or_insert_with(|| directory.to_path_buf());
        }
        current = directory.parent();
    }

    go_workspace
        .or(nearest_module)
        .unwrap_or_else(|| PathBuf::from(workspace_path))
        .to_string_lossy()
        .to_string()
}

fn jdtls_command(workspace_path: &str) -> Result<Command, String> {
    let local_data_dir = dirs::data_local_dir().ok_or_else(|| {
        "Could not locate the local application data directory for JDT LS.".to_string()
    })?;
    let server_dir = local_data_dir.join("ACE++").join("servers").join("jdtls");
    let plugins_dir = server_dir.join("plugins");
    let launcher = std::fs::read_dir(&plugins_dir)
        .map_err(|error| {
            format!(
                "Eclipse JDT Language Server is not installed at {}: {error}",
                server_dir.display()
            )
        })?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    name.starts_with("org.eclipse.equinox.launcher_") && name.ends_with(".jar")
                })
        })
        .ok_or_else(|| {
            format!(
                "Could not find the Eclipse JDT LS launcher jar in {}.",
                plugins_dir.display()
            )
        })?;

    let config_dir = server_dir.join(if cfg!(target_os = "windows") {
        "config_win"
    } else if cfg!(target_os = "macos") {
        "config_mac"
    } else {
        "config_linux"
    });
    if !config_dir.is_dir() {
        return Err(format!(
            "Eclipse JDT LS configuration directory is missing: {}",
            config_dir.display()
        ));
    }

    let mut workspace_hasher = DefaultHasher::new();
    if cfg!(target_os = "windows") {
        workspace_path.to_lowercase().hash(&mut workspace_hasher);
    } else {
        workspace_path.hash(&mut workspace_hasher);
    }
    let data_dir = server_dir
        .join("workspaces")
        .join(format!("{:016x}", workspace_hasher.finish()));
    std::fs::create_dir_all(&data_dir).map_err(|error| {
        format!(
            "Could not create JDT LS workspace data directory {}: {error}",
            data_dir.display()
        )
    })?;

    let mut command = Command::new("java");
    command
        .args([
            "-Declipse.application=org.eclipse.jdt.ls.core.id1",
            "-Dosgi.bundles.defaultStartLevel=4",
            "-Declipse.product=org.eclipse.jdt.ls.core.product",
            "-Xmx1G",
            "--add-modules=ALL-SYSTEM",
            "--add-opens",
            "java.base/java.util=ALL-UNNAMED",
            "--add-opens",
            "java.base/java.lang=ALL-UNNAMED",
            "-jar",
        ])
        .arg(launcher)
        .arg("-configuration")
        .arg(config_dir)
        .arg("-data")
        .arg(data_dir);
    Ok(command)
}

async fn read_server_messages(
    app: AppHandle,
    state: Arc<Mutex<LspManager>>,
    session_id: String,
    server_name: String,
    session: Arc<LspSession>,
    stdout: ChildStdout,
    stderr_tail: Arc<Mutex<String>>,
    stderr_done: oneshot::Receiver<()>,
) {
    let mut reader = BufReader::new(stdout);
    loop {
        match read_lsp_message(&mut reader).await {
            Ok(Some(message)) => {
                if let Err(error) = app.emit(
                    "ace:lsp-response",
                    serde_json::json!({ "sessionId": &session_id, "message": message }),
                ) {
                    eprintln!("Could not emit {server_name} message: {error}");
                }
            }
            Ok(None) => break,
            Err(error) => {
                let _ = app.emit(
                    "ace:lsp-error",
                    serde_json::json!({
                        "sessionId": session_id,
                        "message": format!("Failed to read {server_name} protocol message (stdout/JSON-RPC): {error}")
                    }),
                );
                break;
            }
        }
    }

    let exit_status = {
        let mut child = session.child.lock().await;
        match tokio::time::timeout(std::time::Duration::from_secs(2), child.wait()).await {
            Ok(Ok(status)) => status.to_string(),
            Ok(Err(error)) => format!("exit status unavailable: {error}"),
            Err(_) => {
                kill_lsp_process_tree(&mut child).await;
                child
                    .wait()
                    .await
                    .map(|status| format!("{status} (terminated after stdout closed)"))
                    .unwrap_or_else(|error| format!("could not stop after stdout closed: {error}"))
            }
        }
    };
    let _ = stderr_done.await;
    let stderr = stderr_tail.lock().await.trim().to_string();
    let mut manager = state.lock().await;
    if manager
        .sessions
        .get(&session_id)
        .is_some_and(|active| Arc::ptr_eq(active, &session))
    {
        manager.sessions.remove(&session_id);
        let details = if stderr.is_empty() {
            "No stderr output was captured.".to_string()
        } else {
            format!("Standard error:\n{stderr}")
        };
        let _ = app.emit(
            "ace:lsp-error",
            serde_json::json!({
                "sessionId": session_id,
                "message": format!("{server_name} process exited ({exit_status}).\n{details}")
            }),
        );
    }
}

async fn read_server_errors(
    app: AppHandle,
    session_id: String,
    server_name: String,
    stderr: tokio::process::ChildStderr,
    stderr_tail: Arc<Mutex<String>>,
    done: oneshot::Sender<()>,
) {
    let mut reader = BufReader::new(stderr);
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => break,
            Ok(_) => {
                let message = line.trim();
                if !message.is_empty() {
                    let mut tail = stderr_tail.lock().await;
                    tail.push_str(message);
                    tail.push('\n');
                    if tail.len() > MAX_STDERR_BYTES {
                        let excess = tail.len() - MAX_STDERR_BYTES;
                        if let Some((index, _)) =
                            tail.char_indices().find(|(index, _)| *index >= excess)
                        {
                            tail.drain(..index);
                        }
                    }
                    drop(tail);
                    if let Err(error) = app.emit(
                        "ace:lsp-log",
                        serde_json::json!({ "sessionId": &session_id, "message": message }),
                    ) {
                        eprintln!("Could not emit {server_name} log: {error}");
                    }
                }
            }
            Err(error) => {
                eprintln!("Could not read {server_name} stderr: {error}");
                break;
            }
        }
    }
    let _ = done.send(());
}

async fn read_lsp_message<R>(reader: &mut R) -> io::Result<Option<serde_json::Value>>
where
    R: AsyncBufRead + Unpin,
{
    let mut content_length = None;
    loop {
        let mut line = String::new();
        let bytes_read = reader.read_line(&mut line).await?;
        if bytes_read == 0 {
            return if content_length.is_none() {
                Ok(None)
            } else {
                Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "EOF inside LSP headers",
                ))
            };
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.trim_end().split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                content_length = Some(value.trim().parse::<usize>().map_err(|error| {
                    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
                })?);
            }
        }
    }

    let length = content_length.ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "Missing Content-Length header")
    })?;
    if length > MAX_MESSAGE_SIZE {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "LSP message exceeded the 32 MiB limit",
        ));
    }

    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    serde_json::from_slice(&body)
        .map(Some)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

fn encode_lsp_message(message: &serde_json::Value) -> Result<Vec<u8>, String> {
    let body = serde_json::to_vec(message).map_err(|error| error.to_string())?;
    if body.len() > MAX_MESSAGE_SIZE {
        return Err("LSP message exceeded the 32 MiB limit.".to_string());
    }

    let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    frame.extend_from_slice(&body);
    Ok(frame)
}

pub async fn send_lsp_message(
    state: &Arc<Mutex<LspManager>>,
    session_id: &str,
    message: serde_json::Value,
) -> Result<(), String> {
    let session = state
        .lock()
        .await
        .sessions
        .get(session_id)
        .cloned()
        .ok_or_else(|| format!("LSP session {session_id} is not running."))?;
    let frame = encode_lsp_message(&message)?;
    let mut stdin = session.stdin.lock().await;
    stdin
        .write_all(&frame)
        .await
        .map_err(|error| format!("Could not write to language server: {error}"))?;
    stdin
        .flush()
        .await
        .map_err(|error| format!("Could not flush language server input: {error}"))
}

pub async fn stop_lsp(state: &Arc<Mutex<LspManager>>, session_id: &str) -> Result<(), String> {
    let session = state.lock().await.sessions.remove(session_id);
    if let Some(session) = session {
        let mut child = session.child.lock().await;
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("Could not check language server process: {error}"))?
        {
            return Err(format!(
                "Language server already exited with status {status}."
            ));
        }
        kill_lsp_process_tree(&mut child).await;
        child
            .wait()
            .await
            .map_err(|error| format!("Could not wait for language server to stop: {error}"))?;
    }
    Ok(())
}

pub async fn stop_language_sessions(
    state: &Arc<Mutex<LspManager>>,
    language_id: &str,
) -> Result<(), String> {
    let prefix = format!("{language_id}:");
    let sessions = state
        .lock()
        .await
        .sessions
        .keys()
        .filter(|session_id| session_id.starts_with(&prefix))
        .cloned()
        .collect::<Vec<_>>();
    let mut errors = Vec::new();
    for session_id in sessions {
        if let Err(error) = stop_lsp(state, &session_id).await {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::{encode_lsp_message, read_lsp_message, resolve_rust_project_root};
    use std::fs;
    use tokio::io::BufReader;

    #[test]
    fn resolves_rust_package_and_workspace_roots() {
        let temp_root =
            std::env::temp_dir().join(format!("acepp-rust-lsp-root-{}", std::process::id()));
        let workspace = temp_root.join("workspace");
        let member = workspace.join("crates").join("member");
        let member_source = member.join("src").join("lib.rs");
        fs::create_dir_all(member_source.parent().unwrap()).expect("create member source path");
        fs::write(workspace.join("Cargo.toml"), "[workspace]\nmembers = []\n")
            .expect("create workspace manifest");
        fs::write(member.join("Cargo.toml"), "[package]\nname = \"member\"\n")
            .expect("create member manifest");
        fs::write(&member_source, "").expect("create member source");

        assert_eq!(
            resolve_rust_project_root(workspace.to_str().unwrap(), member_source.to_str().unwrap())
                .unwrap(),
            workspace.to_string_lossy()
        );

        let standalone = temp_root.join("standalone");
        let standalone_source = standalone.join("src").join("lib.rs");
        fs::create_dir_all(standalone_source.parent().unwrap())
            .expect("create standalone source path");
        fs::write(
            standalone.join("Cargo.toml"),
            "[package]\nname = \"standalone\"\n",
        )
        .expect("create standalone manifest");
        fs::write(&standalone_source, "").expect("create standalone source");

        assert_eq!(
            resolve_rust_project_root(
                temp_root.to_str().unwrap(),
                standalone_source.to_str().unwrap()
            )
            .unwrap(),
            standalone.to_string_lossy()
        );

        fs::remove_dir_all(temp_root).expect("remove Rust LSP test projects");
    }

    #[test]
    fn encodes_json_rpc_with_content_length_frame() {
        let message = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "initialize"
        });
        let frame = encode_lsp_message(&message).expect("message should encode");
        let separator = frame
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("frame should contain header separator");
        let header = String::from_utf8_lossy(&frame[..separator]);
        let body = &frame[separator + 4..];
        assert!(header.contains(&format!("Content-Length: {}", body.len())));
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(body).unwrap(),
            message
        );
    }

    #[tokio::test]
    async fn parses_content_length_framed_messages() {
        let expected = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 7,
            "result": { "capabilities": {} }
        });
        let body = serde_json::to_vec(&expected).unwrap();
        let mut frame = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
        frame.extend_from_slice(&body);
        let mut reader = BufReader::new(std::io::Cursor::new(frame));

        assert_eq!(read_lsp_message(&mut reader).await.unwrap(), Some(expected));
        assert_eq!(read_lsp_message(&mut reader).await.unwrap(), None);
    }
}
