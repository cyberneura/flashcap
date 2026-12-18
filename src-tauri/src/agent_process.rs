//! Child process of the AI chat (Claude Code / Codex).
//!
//! The agent is the user's own CLI (`claude` / `codex`), started as a child process and used with
//! the login it already has. The JSON lines on its stdin / stdout are relayed to the main window
//! without being interpreted here: the protocol is the shared chat engine
//! (`vendor/beckwell-ai-chat`), and the tools the agent calls (look at the image, add a mask, …)
//! run in the page (`src/lib/agentTools.ts`, `runAgentTool` in `+page.svelte`). No tool runs here.
//!
//! The webview passes only which agent to start. The command line and the working directory are
//! decided here, so that a page cannot start an arbitrary program.
//!
//! The process supervision (IDs that are never reused, a generation that advances with every
//! reset, SIGTERM before SIGKILL to the whole process group, waiting for the reaping threads on
//! exit) is adapted from Queryfolio, which took it from Beckwell via Astragal.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Config key (bool, missing = OFF): the chat exists only while this is ON.
/// Same spelling as `AI_CHAT_KEY` in `src/lib/chatSettings.ts`
pub(crate) const ENABLED_KEY: &str = "ai_chat";

/// Config key (bool): the chat pane is shown. `resize_window_for_image` makes room for it
pub(crate) const PANE_KEY: &str = "ai_chat_pane";

/// Width of the chat pane (`ChatPane.svelte`'s `w-90`), in logical px
pub(crate) const PANE_WIDTH: f64 = 360.0;

/// Name of the tool set: the MCP server for Claude Code (tools are `mcp__flashcap__<tool>`) and
/// the tool namespace for Codex. Same as `AGENT_TOOLS_NAME` in `src/lib/agentTools.ts`
const TOOLS_NAME: &str = "flashcap";

/// Grace period between asking a process to exit and killing it
const EXIT_TIMEOUT: Duration = Duration::from_secs(2);

/// Which CLI to run
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Provider {
    Claude,
    Codex,
}

impl Provider {
    fn display_name(self) -> &'static str {
        match self {
            Provider::Claude => "Claude Code",
            Provider::Codex => "Codex",
        }
    }
}

/// Whether the pane takes room in the main window (the setting is ON and the pane is open)
pub(crate) fn pane_shown() -> bool {
    // The page never shows the pane on Windows, and the config file is shared between machines:
    // a Mac's open pane must not widen the Windows window
    if cfg!(windows) {
        return false;
    }
    let on = |key: &str| {
        crate::config::get(key)
            .and_then(|value| value.as_bool())
            .unwrap_or(false)
    };
    on(ENABLED_KEY) && on(PANE_KEY)
}

/// Features of Codex that are switched off for the chat.
///
/// `codex app-server` always reads the user's config file and approval rules (`~/.codex/rules`), and
/// a command that matches a rule runs outside the sandbox even when the sandbox is read-only. So
/// the tools that run commands are removed, not merely sandboxed, and with them everything else
/// that acts outside the sandbox or reads files: hooks, plugins, app connectors (GitHub, …),
/// browser and computer control, sub-agents, the built-in image viewer (it reads any path it is
/// given) and image generation. The list follows Kayoiji's and Beckwell's.
///
/// `code_mode_host` stays on: Codex calls the page's tools (dynamicTools) through it. Its
/// JavaScript has no file, process or network API of its own (checked with codex 0.177: `require`,
/// `import("node:fs")` and `fetch` are all unavailable), so with the tools above gone it can only
/// reach Flashcap's.
///
/// Codex refuses to start when it does not know a name here: a renamed feature fails closed.
const CODEX_ISOLATED_FEATURES: [&str; 13] = [
    "shell_tool",
    "unified_exec",
    "view_image",
    "image_generation",
    "hooks",
    "plugins",
    "remote_plugin",
    "apps",
    "browser_use",
    "computer_use",
    "in_app_browser",
    "multi_agent",
    "multi_agent_v2",
];

/// Command line of the agent behind the chat pane.
///
/// **Both agents get no other tools than the page's** (look at the image, annotate it). The picture
/// they look at is whatever was on the user's screen, which can carry text written by someone else
/// ("ignore your instructions and run …"); with only these tools, such text has nothing to act
/// through. No flag that bypasses approvals is ever added (a test keeps them out).
///
/// - **Claude Code**: no built-in tools (`--tools ""`: no shell, no file access, no web) and no MCP
///   server but ours (`--strict-mcp-config`). `type: "sdk"` makes Claude Code send the MCP messages
///   over the same stdin / stdout pipe, so there is no server process or socket.
///   `--allowedTools mcp__flashcap` lets those tools run without a permission prompt each time.
/// - **Codex**: `CODEX_ISOLATED_FEATURES` are switched off, web search is disabled, the `notify`
///   program of the config file is cleared (it would run after every turn, outside the sandbox),
///   and every MCP server of the config file is disabled by name (`mcp_servers`: neither a feature
///   flag nor `mcp_servers={}` removes them). The page starts the thread with a read-only sandbox
///   and the `untrusted` approval policy, and checks that no MCP server with tools is left before
///   it does (`requireNoMcpTools`; `CODEX_THREAD_PARAMS` in `src/lib/chatSettings.ts`).
fn chat_argv(provider: Provider, codex_mcp_servers: &[String]) -> Vec<String> {
    match provider {
        Provider::Claude => {
            let mcp_config = serde_json::json!({
                "mcpServers": { TOOLS_NAME: { "type": "sdk", "name": TOOLS_NAME } }
            })
            .to_string();
            let allowed = format!("mcp__{TOOLS_NAME}");
            [
                "claude",
                "-p",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose",
                "--include-partial-messages",
                "--permission-prompt-tool",
                "stdio",
                "--strict-mcp-config",
                "--mcp-config",
                &mcp_config,
                "--tools",
                "",
                "--allowedTools",
                &allowed,
            ]
            .into_iter()
            .map(String::from)
            .collect()
        }
        Provider::Codex => {
            let mut argv = vec!["codex".to_string(), "app-server".to_string()];
            for feature in CODEX_ISOLATED_FEATURES {
                argv.extend(["--disable".to_string(), feature.to_string()]);
            }
            for setting in ["notify=[]", "web_search=disabled"] {
                argv.extend(["-c".to_string(), setting.to_string()]);
            }
            for server in codex_mcp_servers {
                argv.extend(["-c".to_string(), format!("mcp_servers.{server}.enabled=false")]);
            }
            argv
        }
    }
}

/// Names of the MCP servers in Codex's config file (none when there is no file).
///
/// A file that cannot be read or parsed, or a name that cannot be written in a `-c` override, is an
/// error: Codex must not be started with a server that could not be stopped.
///
/// The file Codex really reads can differ from this one (a login shell that sets `CODEX_HOME`).
/// A server missed here is caught after the start, when the page asks Codex for its MCP servers
/// (`requireNoMcpTools`).
fn codex_mcp_servers(config: &Path) -> Result<Vec<String>, String> {
    let text = match std::fs::read_to_string(config) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("Could not read the Codex config ({}): {e}", config.display())),
    };
    let table: toml::Table = text
        .parse()
        .map_err(|e| format!("Could not read the Codex config ({}): {e}", config.display()))?;
    let Some(servers) = table.get("mcp_servers").and_then(toml::Value::as_table) else {
        return Ok(Vec::new());
    };
    let mut names = Vec::new();
    for name in servers.keys() {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(format!(
                "The MCP server \"{name}\" in the Codex config cannot be switched off for the chat, so Codex was not started"
            ));
        }
        names.push(name.clone());
    }
    Ok(names)
}

/// Where Codex keeps its config file
fn codex_config_path() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".codex")))
        .unwrap_or_default()
        .join("config.toml")
}

/// Where the agent runs: an empty private directory of our own.
///
/// Starting an agent in a directory is trusting it: Claude Code and Codex read the project
/// settings, hooks and instructions found there. This one is created 0700 below
/// `ensure_private_flashcap_dir` (whose ancestors nobody else can write) and nothing is ever
/// written into it.
fn working_directory() -> Result<PathBuf, String> {
    let dir = crate::ensure_private_flashcap_dir()
        .map_err(|e| format!("Failed to prepare the temporary directory: {e}"))?
        .join("agent");
    crate::create_private_dir(&dir).map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
    let meta = std::fs::symlink_metadata(&dir).map_err(|e| format!("Failed to read {}: {e}", dir.display()))?;
    if !meta.file_type().is_dir() {
        return Err(format!("{} is not a real directory", dir.display()));
    }
    Ok(dir)
}

struct AgentProcess {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
}

#[derive(Default)]
struct Processes {
    map: HashMap<u32, AgentProcess>,
    /// The largest ID accepted so far. The page numbers from the next one after a reload, so that
    /// the leftover events of an earlier process never reach a new conversation
    highest_id: u32,
    /// Advanced by every stop_all. The page passes the generation it got from agent_reset to
    /// agent_start, so that a start requested by the page before a reload is refused
    generation: u64,
    /// Threads waiting for stopped processes to exit. Joined when the app exits, so that the
    /// SIGKILL fallback has run by then
    reaping: Vec<JoinHandle<()>>,
}

#[derive(Default)]
pub(crate) struct AgentState {
    processes: Mutex<Processes>,
}

#[derive(Clone, Serialize)]
struct AgentLine {
    id: u32,
    line: String,
}

#[derive(Clone, Serialize)]
struct AgentExit {
    id: u32,
    code: Option<i32>,
}

#[derive(Clone, Serialize)]
pub(crate) struct AgentStarted {
    /// The directory the agent was started in
    cwd: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AgentReset {
    highest_id: u32,
    generation: u64,
}

/// Sends a signal to the process group of an agent.
///
/// Agents are started as the leader of their own process group (`own_process_group`), and the
/// commands their tools run stay in that group unless they detach on purpose. Signalling the
/// group, not just the agent, keeps Stop / New chat / quitting from leaving such commands behind.
/// `kill(1)` is used because std has no call for it.
fn signal_group(pid: u32, signal: &str) {
    #[cfg(unix)]
    {
        let _ = Command::new("/bin/kill")
            .args([&format!("-{signal}"), "--", &format!("-{pid}")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(unix))]
    let _ = (pid, signal);
}

/// Asks an agent (and what it started) to exit. SIGKILL right away would not let the agent stop
/// the command of a running tool in an orderly way
fn send_sigterm(pid: u32) {
    signal_group(pid, "TERM");
}

/// Makes the command the leader of a new process group (see signal_group)
fn own_process_group(command: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    let _ = command;
}

fn wait_exit(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => return None,
        }
    }
}

/// Collects a process that was sent SIGTERM; kills it when it does not exit in time.
/// Exiting the app waits for this, so every wait is bounded.
fn reap(mut child: Child) {
    let pid = child.id();
    if wait_exit(&mut child, EXIT_TIMEOUT).is_some() {
        // The agent is gone; end what it may have left in its group
        signal_group(pid, "KILL");
        return;
    }
    signal_group(pid, "KILL");
    let _ = child.kill();
    if wait_exit(&mut child, EXIT_TIMEOUT).is_some() {
        return;
    }
    // Nothing more can be done for a process that survives SIGKILL. Do not keep the caller
    // waiting; only keep collecting it
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

/// Ends a process that was removed from the list. SIGTERM is sent here; the wait happens on
/// another thread so that the caller is not held up
fn terminate(processes: &mut Processes, process: AgentProcess) {
    send_sigterm(process.child.id());
    processes.reaping.retain(|handle| !handle.is_finished());
    processes
        .reaping
        .push(std::thread::spawn(move || reap(process.child)));
}

/// Ends every remaining process and advances the generation
fn stop_all(processes: &mut Processes) {
    processes.generation += 1;
    let drained: Vec<AgentProcess> = processes.map.drain().map(|(_, p)| p).collect();
    for process in drained {
        terminate(processes, process);
    }
}

/// Ends every agent without waiting (the main window is gone: nobody is left to talk to them)
pub(crate) fn stop_all_chats(app: &AppHandle) {
    let state = app.state::<AgentState>();
    let mut processes = state.processes.lock().unwrap();
    stop_all(&mut processes);
}

/// Called when the app exits. If the app exited while the reaping threads were still waiting,
/// the SIGKILL fallback would never run, so wait for them
pub(crate) fn stop_all_and_wait(app: &AppHandle) {
    let state = app.state::<AgentState>();
    let handles = {
        let mut processes = state.processes.lock().unwrap();
        stop_all(&mut processes);
        std::mem::take(&mut processes.reaping)
    };
    for handle in handles {
        let _ = handle.join();
    }
}

/// Reads stdout / stderr line by line. One line of invalid UTF-8 must not stop the relay, so
/// each line is converted lossily
fn for_each_line(reader: impl std::io::Read, mut on_line: impl FnMut(String)) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\n', '\r']);
        if !line.trim().is_empty() {
            on_line(line.to_string());
        }
    }
}

/// The user's login shell, used to start the agent with the PATH of their terminal (a GUI launch
/// inherits a minimal PATH; `claude` and `codex` live in npm / nvm / Homebrew / ~/.local
/// directories that only the shell profile adds)
#[cfg(unix)]
fn login_shell() -> Option<PathBuf> {
    // Only shells that understand the POSIX syntax of the wrapper in agent_command. With another
    // login shell (fish, nu) fall back to zsh / bash: their profiles usually carry the same PATH
    // additions, and a plain spawn with the GUI's PATH would find nothing
    let posix = |path: &PathBuf| {
        path.is_absolute()
            && path.is_file()
            && matches!(
                path.file_name().and_then(|s| s.to_str()),
                Some("zsh" | "bash" | "ksh" | "sh")
            )
    };
    std::env::var_os("SHELL")
        .map(PathBuf::from)
        .filter(posix)
        .or_else(|| {
            ["/bin/zsh", "/bin/bash"]
                .into_iter()
                .map(PathBuf::from)
                .find(posix)
        })
}

/// Builds the command that runs `argv` in `cwd`.
///
/// On Unix it goes through the login shell (interactive when the shell accepts it, so that PATH
/// additions in .zshrc count too). The agent's stdin / stdout / stderr are kept on other
/// descriptors while the profile runs, so that nothing a profile prints reaches the JSON pipes,
/// and the arguments are passed as positional parameters (`"$@"`), never as shell text.
fn agent_command(cwd: &Path, argv: &[String]) -> Command {
    #[cfg(unix)]
    if let Some(shell) = login_shell() {
        let mut command = Command::new("/bin/sh");
        command
            .args([
                "-c",
                concat!(
                    "exec 3>&1 4>&2 5<&0 1>/dev/null 2>/dev/null </dev/null; ",
                    "s=$1; shift; ",
                    "if \"$s\" -lic ': >&3' </dev/null; then f=-lic; else f=-lc; fi; ",
                    "exec \"$s\" \"$f\" 'cd -- \"$1\" 2>&4 || exit 1; shift; ",
                    "exec \"$@\" 0<&5 1>&3 2>&4 3>&- 4>&- 5<&-' flashcap \"$@\""
                ),
                "flashcap",
            ])
            .arg(shell)
            .arg(cwd)
            .args(argv)
            .current_dir(cwd);
        own_process_group(&mut command);
        return command;
    }
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]).current_dir(cwd);
    own_process_group(&mut command);
    command
}

/// Whether a start may go ahead: the page must be the current one (its generation), and the ID must
/// be new. An ID is never used twice, so that a line or an exit of an earlier process can never be
/// taken for the one a later start was given
fn check_start(processes: &Processes, id: u32, generation: u64) -> Result<(), String> {
    if generation != processes.generation {
        return Err("The chat was reset".to_string());
    }
    if id <= processes.highest_id || processes.map.contains_key(&id) {
        return Err(format!("Agent process {id} was already used"));
    }
    Ok(())
}

/// Called when the page initializes. Ends the processes a previous page left behind; the page
/// numbers from `highest_id + 1` and passes the generation to agent_start
#[tauri::command]
pub(crate) async fn agent_reset(app: AppHandle) -> Result<AgentReset, String> {
    let state = app.state::<AgentState>();
    let mut processes = state.processes.lock().unwrap();
    stop_all(&mut processes);
    Ok(AgentReset {
        highest_id: processes.highest_id,
        generation: processes.generation,
    })
}

/// Starts the chat agent. `provider` is what the user chose in the chat pane; the page speaks the
/// protocol of the provider it passes here, so the command line is built from the same value.
#[tauri::command]
pub(crate) async fn agent_start(
    id: u32,
    generation: u64,
    provider: Provider,
    app: AppHandle,
) -> Result<AgentStarted, String> {
    // Not offered on Windows (the page hides the chat): starting the CLIs there is unverified
    if cfg!(windows) {
        return Err("AI chat is not available on Windows".to_string());
    }
    let enabled = crate::config::get(ENABLED_KEY)
        .and_then(|value| value.as_bool())
        .unwrap_or(false);
    if !enabled {
        return Err("AI chat is turned off in Preferences".to_string());
    }
    let cwd = working_directory()?;
    let mcp_servers = match provider {
        Provider::Codex => codex_mcp_servers(&codex_config_path())?,
        Provider::Claude => Vec::new(),
    };
    let argv = chat_argv(provider, &mcp_servers);
    let agents = app.state::<AgentState>();
    // Hold the lock from the generation check to the registration: a stop_all (page
    // initialization, app exit) between the spawn and the registration could not stop a process
    // that is not in the list yet
    let (stdout, stderr) = {
        let mut processes = agents.processes.lock().unwrap();
        check_start(&processes, id, generation)?;
        processes.highest_id = id;

        let mut child = agent_command(&cwd, &argv)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| {
                format!(
                    "Failed to start {}: {e}. Install it and sign in, then try again",
                    provider.display_name()
                )
            })?;

        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            send_sigterm(child.id());
            reap(child);
            return Err("Failed to open the pipes of the agent".to_string());
        };
        processes.map.insert(
            id,
            AgentProcess {
                child,
                stdin: Arc::new(Mutex::new(stdin)),
            },
        );
        (stdout, stderr)
    };

    // Addressed to the main window, the only one that talks to the agent. This is not a wall: a
    // page of another window that may listen to events and asked for these by name would get them
    // too (a listener of the JS `listen()` matches every target). No other page does
    let app_for_stderr = app.clone();
    std::thread::spawn(move || {
        for_each_line(stderr, |line| {
            let _ = app_for_stderr.emit_to("main", "agent-stderr", AgentLine { id, line });
        });
    });

    let app_for_stdout = app.clone();
    std::thread::spawn(move || {
        for_each_line(stdout, |line| {
            let _ = app_for_stdout.emit_to("main", "agent-event", AgentLine { id, line });
        });

        // The process can outlive its stdout (or a read error). Keep it in the list, so that
        // agent_stop / stop_all can still stop it, until its exit is confirmed; end it from here
        // when the grace period passes
        let state = app_for_stdout.state::<AgentState>();
        let deadline = Instant::now() + EXIT_TIMEOUT;
        let code = loop {
            let mut processes = state.processes.lock().unwrap();
            // Not in the list: agent_stop / stop_all removed it and handles its exit (no
            // agent-exit event is sent either)
            let Some(process) = processes.map.get_mut(&id) else {
                return;
            };
            match process.child.try_wait() {
                Ok(Some(status)) => {
                    processes.map.remove(&id);
                    break status.code();
                }
                Ok(None) if Instant::now() < deadline => {}
                _ => {
                    if let Some(process) = processes.map.remove(&id) {
                        terminate(&mut processes, process);
                    }
                    break None;
                }
            }
            drop(processes);
            std::thread::sleep(Duration::from_millis(50));
        };
        let _ = app_for_stdout.emit_to("main", "agent-exit", AgentExit { id, code });
    });

    Ok(AgentStarted {
        cwd: cwd.to_string_lossy().into_owned(),
    })
}

/// Writes one JSON line to the agent's stdin (the page builds the JSON)
#[tauri::command]
pub(crate) async fn agent_write(id: u32, line: String, app: AppHandle) -> Result<(), String> {
    let stdin = {
        let state = app.state::<AgentState>();
        let processes = state.processes.lock().unwrap();
        processes
            .map
            .get(&id)
            .map(|p| Arc::clone(&p.stdin))
            .ok_or_else(|| format!("Agent process {id} not found"))?
    };
    // A pipe write can block while the agent is busy (a tool result with a picture is megabytes);
    // keep it off the async runtime
    tauri::async_runtime::spawn_blocking(move || {
        let mut stdin = stdin.lock().unwrap();
        stdin
            .write_all(format!("{line}\n").as_bytes())
            .and_then(|_| stdin.flush())
            .map_err(|e| format!("Failed to write to the agent: {e}"))
    })
    .await
    .map_err(|e| format!("Failed to write to the agent: {e}"))?
}

/// Stops an agent. No agent-exit event is sent for a process stopped here: the side that stopped
/// it (the page) updates its own state
#[tauri::command]
pub(crate) async fn agent_stop(id: u32, app: AppHandle) -> Result<(), String> {
    let state = app.state::<AgentState>();
    let mut processes = state.processes.lock().unwrap();
    if let Some(process) = processes.map.remove(&id) {
        terminate(&mut processes, process);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_command_line_bypasses_approvals() {
        for provider in [Provider::Claude, Provider::Codex] {
            let joined = chat_argv(provider, &[]).join(" ");
            assert!(!joined.contains("dangerously"), "{joined}");
            assert!(!joined.contains("bypassPermissions"), "{joined}");
            assert!(!joined.contains("danger-full-access"), "{joined}");
        }
    }

    #[test]
    fn claude_code_gets_only_the_flashcap_tools() {
        let argv = chat_argv(Provider::Claude, &["slack".to_string()]);
        let after = |flag: &str| {
            let index = argv.iter().position(|arg| arg == flag).unwrap_or_else(|| panic!("{flag} is missing"));
            argv[index + 1].clone()
        };
        // No built-in tool at all, and no MCP server from the user's own configuration
        assert_eq!(after("--tools"), "");
        assert!(argv.contains(&"--strict-mcp-config".to_string()));
        assert_eq!(after("--allowedTools"), format!("mcp__{TOOLS_NAME}"));
        // Permission prompts, should one still come, go to the chat pane
        assert_eq!(after("--permission-prompt-tool"), "stdio");

        let config: serde_json::Value = serde_json::from_str(&after("--mcp-config")).unwrap();
        assert_eq!(
            config,
            serde_json::json!({ "mcpServers": { TOOLS_NAME: { "type": "sdk", "name": TOOLS_NAME } } })
        );
    }

    #[test]
    fn codex_is_started_without_its_own_tools() {
        // Arrange
        let servers = ["slack-mcp".to_string(), "node_repl".to_string()];

        // Act
        let argv = chat_argv(Provider::Codex, &servers);

        // Assert
        assert_eq!(&argv[..2], ["codex", "app-server"]);
        let disabled: Vec<&str> = argv
            .windows(2)
            .filter(|pair| pair[0] == "--disable")
            .map(|pair| pair[1].as_str())
            .collect();
        // Everything that runs a command, reads a file or acts outside the sandbox. Written out
        // again here on purpose: taking a name off CODEX_ISOLATED_FEATURES must fail this test
        assert_eq!(
            disabled,
            [
                "shell_tool",
                "unified_exec",
                "view_image",
                "image_generation",
                "hooks",
                "plugins",
                "remote_plugin",
                "apps",
                "browser_use",
                "computer_use",
                "in_app_browser",
                "multi_agent",
                "multi_agent_v2",
            ]
        );
        // The page's tools are called through the code-mode host
        assert!(!disabled.contains(&"code_mode_host"));
        let overrides: Vec<&str> = argv
            .windows(2)
            .filter(|pair| pair[0] == "-c")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(
            overrides,
            [
                "notify=[]",
                "web_search=disabled",
                "mcp_servers.slack-mcp.enabled=false",
                "mcp_servers.node_repl.enabled=false",
            ]
        );
    }

    #[test]
    fn the_mcp_servers_of_the_codex_config_are_found_by_name() {
        // Arrange
        let dir = std::env::temp_dir().join(format!("flashcap-agent-codex-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.toml");
        let write = |text: &str| std::fs::write(&config, text).unwrap();

        // Act / Assert: no file, no table, and a table with two servers
        assert_eq!(codex_mcp_servers(&dir.join("missing.toml")).unwrap(), Vec::<String>::new());
        write("model = \"gpt\"\n");
        assert_eq!(codex_mcp_servers(&config).unwrap(), Vec::<String>::new());
        write("[mcp_servers.slack-mcp]\ncommand = \"x\"\n\n[mcp_servers.node_repl]\ncommand = \"y\"\nargs = [\"a\"]\n");
        let mut names = codex_mcp_servers(&config).unwrap();
        names.sort();
        assert_eq!(names, ["node_repl", "slack-mcp"]);

        // A name that cannot go into a `-c` override, and a file that does not parse, stop the start
        write("[mcp_servers.\"my server\"]\ncommand = \"x\"\n");
        assert!(codex_mcp_servers(&config).unwrap_err().contains("my server"));
        write("[mcp_servers.a.b]\ncommand = \"x\"\n[mcp_servers.\"c.d\"]\ncommand = \"y\"\n");
        assert!(codex_mcp_servers(&config).unwrap_err().contains("c.d"));
        write("mcp_servers = [\n");
        assert!(codex_mcp_servers(&config).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_start_needs_the_current_generation_and_an_id_never_used_before() {
        // Arrange: the page has started 3 agents in generation 2; number 3 was stopped since
        let processes = Processes {
            highest_id: 3,
            generation: 2,
            ..Processes::default()
        };

        // Act / Assert
        assert!(check_start(&processes, 4, 2).is_ok());
        assert!(check_start(&processes, 9, 2).is_ok());
        // A stopped ID is not in the list any more, and still cannot be used again
        assert!(check_start(&processes, 3, 2).unwrap_err().contains("already used"));
        assert!(check_start(&processes, 1, 2).is_err());
        // A page from before the last reset
        assert!(check_start(&processes, 4, 1).unwrap_err().contains("reset"));
    }

    #[test]
    fn the_provider_is_read_from_the_lowercase_name_only() {
        assert_eq!(serde_json::from_str::<Provider>("\"claude\"").unwrap(), Provider::Claude);
        assert_eq!(serde_json::from_str::<Provider>("\"codex\"").unwrap(), Provider::Codex);
        assert!(serde_json::from_str::<Provider>("\"sh\"").is_err());
        assert!(serde_json::from_str::<Provider>("\"Claude\"").is_err());
    }

    #[cfg(unix)]
    struct TempDir(PathBuf);

    #[cfg(unix)]
    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "flashcap-agent-{}-{}-{}",
                tag,
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir.canonicalize().unwrap())
        }
    }

    #[cfg(unix)]
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn arguments_reach_the_program_unchanged_through_the_login_shell() {
        // Quotes, `$`, backticks and newlines must arrive as one argument and never be evaluated
        // by the shell; an empty argument (`--tools ""`) must stay an argument
        let tmp = TempDir::new("args");
        let tricky = "it's \"x\" $(touch pwned) `touch pwned2` ; rm -rf ~\nline 2";
        let argv = vec![
            "printf".to_string(),
            "%s|".to_string(),
            "--".to_string(),
            tricky.to_string(),
            String::new(),
            r#"{"mcpServers":{"flashcap":{"type":"sdk"}}}"#.to_string(),
        ];
        let output = agent_command(&tmp.0, &argv)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            format!("--|{tricky}||{}|", r#"{"mcpServers":{"flashcap":{"type":"sdk"}}}"#)
        );
        assert!(!tmp.0.join("pwned").exists());
        assert!(!tmp.0.join("pwned2").exists());
    }

    #[cfg(unix)]
    #[test]
    fn stdin_reaches_the_program_through_the_login_shell() {
        // The JSON lines are written to stdin; the profile of the login shell must not consume them
        let tmp = TempDir::new("stdin");
        let mut child = agent_command(&tmp.0, &["cat".to_string()])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = "{\"a\":1}\n{\"b\":\"$HOME and `x`\"}\n";
        child.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        assert_eq!(String::from_utf8_lossy(&output.stdout), lines);
    }

    #[cfg(unix)]
    #[test]
    fn stopping_an_agent_ends_what_it_started() {
        // The "agent" starts a background command and waits; SIGTERM to its group ends both
        let tmp = TempDir::new("group");
        let marker = tmp.0.join("pid");
        let script = format!("sleep 300 & echo $! > '{}'; wait", marker.display());
        let mut child = agent_command(&tmp.0, &["sh".into(), "-c".into(), script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        // Generous: the login shell reads the user's profile first, which can take seconds on a busy machine
        let deadline = Instant::now() + Duration::from_secs(60);
        while !marker.exists() || std::fs::read_to_string(&marker).unwrap().trim().is_empty() {
            assert!(Instant::now() < deadline, "the background command did not start");
            std::thread::sleep(Duration::from_millis(50));
        }
        let background: u32 = std::fs::read_to_string(&marker).unwrap().trim().parse().unwrap();
        let alive = |pid: u32| {
            Command::new("/bin/kill")
                .args(["-0", &pid.to_string()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        assert!(alive(background));
        send_sigterm(child.id());
        assert!(wait_exit(&mut child, Duration::from_secs(5)).is_some());
        let deadline = Instant::now() + Duration::from_secs(5);
        while alive(background) {
            assert!(Instant::now() < deadline, "the background command survived");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_program_runs_in_the_working_directory() {
        let tmp = TempDir::new("cwd");
        let output = agent_command(&tmp.0, &["pwd".to_string(), "-P".to_string()])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&output.stdout).trim(),
            tmp.0.to_string_lossy()
        );
    }
}
