//! Pure native Rust LLM provider transport (replaces legacy `bridge.py`).
//! Spawns isolated `codex app-server` or `claude -p` sessions directly without
//! a Python runtime, and handles `--mcp-bridge` when self-invoked by Claude CLI.
use super::backend::{self, Model};
use crate::game::{Channel, Game};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::Duration,
};
#[cfg(any(target_os = "windows", test))]
use std::{ffi::OsStr, path::PathBuf};

const GROUNDING: &str = "Stay in role. Use only your own actions. A walk or invitation just accepted by \
the game is still in progress. Never claim you arrived, gave an item, met \
someone, or finished a task until you observe that result. Speak in one \
short sentence, without stage directions. If you act, let the game show it.";

const ARCHITECT_DEV: &str = "For a dream request, immediately call rewrite_world without preamble. \
On success end silently. The game reports the actual effect. On rejection use \
the diagnostic to correct the entire proposal. Up to 2 repairs. Stop after the \
first acceptance. Answer questions about the simulation concisely.";

const LINE_LIMIT: u64 = 1024 * 1024;

/// If invoked as `<exe> --mcp-bridge <role> <addr> [ability]`, serve the
/// minimal stdio MCP bridge for Claude CLI and exit before booting GPUI.
pub fn maybe_run_mcp_bridge() -> Option<Result<()>> {
    let mut args = env::args();
    let _exe = args.next();
    if args.next().as_deref() != Some("--mcp-bridge") {
        return None;
    }
    let role = args.next().unwrap_or_default();
    let addr = args.next().unwrap_or_default();
    let ability = args.next().unwrap_or_default();
    Some(run_mcp_stdio(&role, &addr, &ability))
}

#[derive(Clone, Debug)]
struct ToolSpec {
    name: &'static str,
    actions: Vec<&'static str>,
    required: Vec<&'static str>,
    schema: Value,
}

fn role_tools(role: &str, ability: &str) -> ToolSpec {
    let mut can_confide = false;
    let mut can_photograph = false;
    let mut can_inspect = false;
    let mut defend = false;
    for flag in ability.split(',') {
        match flag {
            "confide" => can_confide = true,
            "photograph" => can_photograph = true,
            "inspect" => can_inspect = true,
            "defend" => defend = true,
            _ => {}
        }
    }
    tool_spec(role, can_confide, can_photograph, can_inspect, defend)
}

fn tool_spec(
    role: &str,
    allow_confession: bool,
    allow_picture: bool,
    allow_inspection: bool,
    defend: bool,
) -> ToolSpec {
    if role == "guest" {
        let mut actions = vec!["visit", "follow", "stay", "dance", "avoid", "invite"];
        let mut description = String::from(
            "Set your own immediate intention. Moving takes time. No narration. \
             To accompany the speaker, use follow with target player, even if \
             they gave a name or destination. Visit goes ahead alone.",
        );
        if defend {
            actions.extend(["check_secret", "slip", "concede"]);
            description.push_str(" Use check_secret (here) to check what you hid, slip (player) for one fragment or concede (player) after your defenses break. Only your current stance authorizes these actions.");
        }
        if allow_inspection {
            actions.push("inspect");
            description.push_str(
                " Use inspect with an area name when asked to check evidence and return to the visitor.",
            );
        }
        if allow_picture {
            actions.push("photograph");
            description
                .push_str(" Use photograph with target camera to take the picture when asked.");
        }
        if allow_confession {
            actions.push("confide");
            description.push_str(
                " Use confide with target player if you choose to share the memory you protect.",
            );
        }
        let schema = json!({
            "name": "act",
            "description": "Choose your own goal and move or act. No narration.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": actions,
                        "description": description,
                    },
                    "target": {
                        "type": "string",
                        "description": "player for the speaker, exact guest name, named area for visit, or here for stay",
                    },
                    "activity": {
                        "type": "string",
                        "description": "Short visible action, no private thoughts or spoilers",
                    },
                    "suspicion": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 4,
                    },
                },
                "required": ["action", "target", "activity", "suspicion"],
                "additionalProperties": false,
            }
        });
        return ToolSpec {
            name: "act",
            actions,
            required: vec!["action", "target", "activity", "suspicion"],
            schema,
        };
    }
    if role == "architect" {
        let schema = json!({
            "name": "rewrite_world",
            "description": "Install a live JavaScript rule in the simulation. Provide the function body only.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "code": { "type": "string" },
                    "weight": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 4,
                        "description": "How anomalous the change looks to witnesses, from routine 0 to impossible 4",
                    },
                },
                "required": ["code", "weight"],
                "additionalProperties": false,
            }
        });
        return ToolSpec {
            name: "rewrite_world",
            actions: Vec::new(),
            required: vec!["code", "weight"],
            schema,
        };
    }
    let actions = vec![
        "check",
        "hide",
        "board",
        "wait",
        "watch",
        "giveKey",
        "observe",
        "sit",
        "taxi",
        "reconsider",
    ];
    let schema = json!({
        "name": "act",
        "description": "Take a physical action. check opens your locker, giveKey hands your key to the stranger, board leaves on the train.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": actions },
                "suspicion": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": 4,
                    "description": "How much this experience raises your personal suspicion. 0 ordinary, 4 impossible.",
                },
            },
            "required": ["action", "suspicion"],
            "additionalProperties": false,
        }
    });
    ToolSpec {
        name: "act",
        actions,
        required: vec!["action", "suspicion"],
        schema,
    }
}

fn validate_and_build(
    role: &str,
    spec: &ToolSpec,
    name: &str,
    args: &Value,
) -> Result<Value, Value> {
    let fail = |msg: &str| Err(json!({ "ok": false, "result": msg }));
    if name != spec.name {
        return fail("Invalid action");
    }
    let Some(map) = args.as_object() else {
        return fail("Invalid action");
    };
    if map.len() != spec.required.len() || !spec.required.iter().all(|k| map.contains_key(*k)) {
        return fail("Use exactly the documented action fields");
    }
    let weight_key = if role == "architect" {
        "weight"
    } else {
        "suspicion"
    };
    let Some(weight) = map.get(weight_key).and_then(|v| {
        if v.is_i64() {
            v.as_i64()
        } else if v.is_u64() {
            v.as_u64().and_then(|u| i64::try_from(u).ok())
        } else {
            None
        }
    }) else {
        return fail("Expected an integer severity from 0 to 4");
    };
    if !(0..=4).contains(&weight) {
        return fail("Expected an integer severity from 0 to 4");
    }
    if role == "architect" {
        let Some(code) = map.get("code").and_then(Value::as_str) else {
            return fail("Missing rule");
        };
        if code.trim().is_empty() || code.contains('\0') {
            return fail("Missing rule");
        }
        if code.len() > 12 * 1024 {
            return fail("Rule exceeds 12 KiB. Use functions and loops.");
        }
        return Ok(json!({
            "action": "rewrite",
            "code": code,
            "weight": weight,
        }));
    }
    let Some(action) = map.get("action").and_then(Value::as_str) else {
        return fail("Invalid action");
    };
    if !spec.actions.contains(&action) {
        return fail("Invalid action");
    }
    if role == "guest" {
        let Some(target) = map.get("target").and_then(Value::as_str) else {
            return fail("Use a place or person, and one short activity");
        };
        let Some(activity) = map.get("activity").and_then(Value::as_str) else {
            return fail("Use a place or person, and one short activity");
        };
        let valid_text = |s: &str, limit: usize| {
            let trimmed = s.trim();
            !trimmed.is_empty() && s.chars().count() <= limit && !s.chars().any(|c| (c as u32) < 32)
        };
        if !valid_text(target, 64) || !valid_text(activity, 144) {
            return fail("Use a place or person, and one short activity");
        }
        let recipient = match action {
            "confide" | "slip" | "concede" => Some("player"),
            "check_secret" => Some("here"),
            "photograph" => Some("camera"),
            _ => None,
        };
        if let Some(expected) = recipient
            && !target.eq_ignore_ascii_case(expected)
        {
            return Err(json!({ "ok": false, "result": format!("Target must be {expected}") }));
        }
        return Ok(json!({
            "action": action,
            "target": target,
            "activity": activity,
            "suspicion": weight,
        }));
    }
    Ok(json!({
        "action": action,
        "suspicion": weight,
    }))
}

fn perform(
    role: &str,
    spec: &ToolSpec,
    name: &str,
    args: &Value,
    emit: &mut dyn FnMut(Value) -> bool,
    receive: &mut dyn FnMut() -> Option<Value>,
) -> Option<Value> {
    match validate_and_build(role, spec, name, args) {
        Ok(payload) => {
            if !emit(payload) {
                return None;
            }
            receive()
        }
        Err(err) => Some(err),
    }
}

fn write_json_line(out: &mut dyn Write, value: &Value) -> Result<()> {
    serde_json::to_writer(&mut *out, value)?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}

fn read_json_line(reader: &mut impl BufRead) -> Option<Value> {
    let mut bytes = Vec::new();
    let n = reader
        .by_ref()
        .take(LINE_LIMIT)
        .read_until(b'\n', &mut bytes)
        .ok()?;
    if n == 0 || bytes.last() != Some(&b'\n') {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn run_mcp_stdio(role: &str, addr: &str, ability: &str) -> Result<()> {
    let spec = role_tools(role, ability);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = stdout.lock();
    while let Some(msg) = read_json_line(&mut reader) {
        let Some(id) = msg.get("id") else {
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let response = match method {
            "initialize" => {
                let version = msg["params"]["protocolVersion"]
                    .as_str()
                    .unwrap_or("2024-11-05");
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "protocolVersion": version,
                        "capabilities": { "tools": {} },
                        "serverInfo": { "name": "station", "version": "1" },
                    }
                })
            }
            "tools/list" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": { "tools": [spec.schema] },
            }),
            "tools/call" => {
                let ack = forward_mcp_call(addr, &msg["params"])
                    .unwrap_or_else(|_| json!({ "ok": false, "result": "Bridge disconnected" }));
                let ok = ack["ok"].as_bool().unwrap_or(false);
                let text = ack["result"].as_str().unwrap_or("");
                json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {
                        "isError": !ok,
                        "content": [{ "type": "text", "text": text }],
                    }
                })
            }
            "ping" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {},
            }),
            _ => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": "Unknown method" },
            }),
        };
        write_json_line(&mut writer, &response)?;
    }
    Ok(())
}

fn forward_mcp_call(addr: &str, params: &Value) -> Result<Value> {
    let mut stream = TcpStream::connect(addr)?;
    write_json_line(&mut stream, params)?;
    let mut reader = BufReader::new(stream);
    read_json_line(&mut reader).context("No bridge acknowledgement")
}

#[cfg(any(target_os = "windows", test))]
#[allow(dead_code)]
mod win_job_layout {
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;
    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[repr(C)]
    #[derive(Default)]
    pub struct JobObjectBasicLimitInformation {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct IoCounters {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default)]
    pub struct JobObjectExtendedLimitInformation {
        pub basic_limit_information: JobObjectBasicLimitInformation,
        pub io_info: IoCounters,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }
}

#[cfg(target_os = "windows")]
mod win_job {
    use super::win_job_layout::{
        JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JobObjectExtendedLimitInformation,
    };
    use std::{ffi::c_void, mem::size_of, os::windows::io::AsRawHandle, process::Child, ptr};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(job_attributes: *mut c_void, name: *const u16) -> *mut c_void;
        fn SetInformationJobObject(
            job: *mut c_void,
            info_class: u32,
            info: *const c_void,
            info_length: u32,
        ) -> i32;
        fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }

    /// Win32 Job Object configured with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.
    /// Dropping the handle terminates the provider process and every child
    /// (including `--mcp-bridge`) atomically.
    pub(super) struct JobObject(*mut c_void);

    // SAFETY: Win32 kernel HANDLEs are process-wide opaque tokens safe to move
    // across threads and close on Drop.
    unsafe impl Send for JobObject {}

    impl JobObject {
        pub(super) fn attach(child: &Child) -> Option<Self> {
            let handle = unsafe { CreateJobObjectW(ptr::null_mut(), ptr::null()) };
            if handle.is_null() {
                return None;
            }
            let job = Self(handle);
            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let configured = unsafe {
                SetInformationJobObject(
                    job.0,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                    (&raw const info).cast::<c_void>(),
                    size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if configured == 0 {
                return None;
            }
            let assigned = unsafe { AssignProcessToJobObject(job.0, child.as_raw_handle()) };
            if assigned == 0 {
                return None;
            }
            Some(job)
        }
    }

    impl Drop for JobObject {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }
}

#[derive(Default)]
struct ChildSlot {
    child: Option<Child>,
    #[cfg(target_os = "windows")]
    job: Option<win_job::JobObject>,
    dropped: bool,
}

struct TakenChild {
    child: Option<Child>,
    #[cfg(target_os = "windows")]
    job: Option<win_job::JobObject>,
}

/// Owns the spawned provider process and cleans up its process group on Drop.
pub(super) struct Guard {
    slot: Arc<Mutex<ChildSlot>>,
}
impl Guard {
    fn new() -> Self {
        Self {
            slot: Arc::new(Mutex::new(ChildSlot::default())),
        }
    }

    fn register(slot: &Mutex<ChildSlot>, mut proc: Child) -> bool {
        #[cfg(target_os = "windows")]
        let job = win_job::JobObject::attach(&proc);
        if let Ok(mut state) = slot.lock()
            && !state.dropped
        {
            state.child = Some(proc);
            #[cfg(target_os = "windows")]
            {
                state.job = job;
            }
            return true;
        }
        #[cfg(target_os = "windows")]
        drop(job);
        terminate_process(proc.id());
        let _ = proc.kill();
        let _ = proc.wait();
        false
    }
}
impl Drop for Guard {
    fn drop(&mut self) {
        let taken = self.slot.lock().ok().map(|mut state| {
            state.dropped = true;
            TakenChild {
                child: state.child.take(),
                #[cfg(target_os = "windows")]
                job: state.job.take(),
            }
        });
        if let Some(taken) = taken {
            // On Windows, closing the kill-on-close Job Object terminates the
            // entire provider + `--mcp-bridge` process tree immediately.
            #[cfg(target_os = "windows")]
            drop(taken.job);
            if let Some(mut proc) = taken.child {
                terminate_process(proc.id());
                thread::spawn(move || {
                    for _ in 0..40 {
                        if matches!(proc.try_wait(), Ok(Some(_))) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(50));
                    }
                    let _ = proc.kill();
                    let _ = proc.wait();
                });
            }
        }
    }
}

fn terminate_process(pid: u32) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        let p = pid as i32;
        if p > 0 {
            unsafe {
                // Signal the provider's own session/process group first.
                kill(-p, 15);
                kill(p, 15);
            }
        }
    }
    #[cfg(not(unix))]
    let _ = pid;
}

/// Resolve `program` on Windows against `search_path`, checking `.exe`, `.cmd`,
/// and `.bat` so npm-installed CLIs (`codex.cmd`, `claude.cmd`) launch cleanly
/// via `CreateProcessW` / Rust's batch launcher.
#[cfg(any(target_os = "windows", test))]
fn resolve_windows_program(program: &str, search_path: &OsStr) -> PathBuf {
    let direct = Path::new(program);
    if direct.components().count() > 1 {
        return direct.to_path_buf();
    }
    let has_ext = direct.extension().is_some();
    for dir in env::split_paths(search_path) {
        if has_ext {
            let candidate = dir.join(program);
            if candidate.is_file() {
                return candidate;
            }
        } else {
            for ext in ["exe", "cmd", "bat"] {
                let candidate = dir.join(format!("{program}.{ext}"));
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    PathBuf::from(program)
}

fn provider_command(program: &str, cwd: &Path) -> Command {
    let search = backend::search_path(
        env::var_os("PATH").as_deref(),
        env::var_os("HOME").as_deref(),
    );
    #[cfg(target_os = "windows")]
    let mut cmd = Command::new(resolve_windows_program(program, &search));
    #[cfg(not(target_os = "windows"))]
    let mut cmd = Command::new(program);
    cmd.current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd.env("PATH", &search);
    // A launched game must not inherit a parent agent session or transport.
    for (key, _) in env::vars_os() {
        let name = key.to_string_lossy();
        if name.starts_with("CODEX_")
            || name.starts_with("T3_")
            || name.starts_with("CLAUDECODE")
            || name.starts_with("CLAUDE_CODE_")
        {
            cmd.env_remove(key);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: `setsid()` is async-signal-safe and isolates the provider
        // into its own process group so Drop can terminate it cleanly.
        unsafe {
            cmd.pre_exec(|| {
                unsafe extern "C" {
                    fn setsid() -> i32;
                }
                setsid();
                Ok(())
            });
        }
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Prevent provider CLI / `--mcp-bridge` subprocesses from flashing
        // black console windows over the game.
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

struct SessionInit {
    role: String,
    model: String,
    persona: String,
    ability: String,
}

pub(super) fn spawn(
    who: Channel,
    game: &Game,
    model: Model,
) -> Result<(SyncSender<Value>, Receiver<Value>, Guard)> {
    let role = if who == Channel::Architect {
        "architect"
    } else {
        "guest"
    };
    let mut flags = Vec::new();
    if let Channel::Guest(i) = who {
        if game.defends(i) {
            flags.push("defend");
        } else if game.can_confide(i) {
            flags.push("confide");
        }
        if game.can_photograph(i) {
            flags.push("photograph");
        }
        if !game.defends(i) && game.sites().next().is_some() {
            flags.push("inspect");
        }
    }
    let init = SessionInit {
        role: role.into(),
        model: model.id().into(),
        persona: game.persona(who),
        ability: flags.join(","),
    };
    let (input, requests) = mpsc::sync_channel::<Value>(8);
    let (responses, output) = mpsc::sync_channel::<Value>(80);
    let guard = Guard::new();
    let child_slot = Arc::clone(&guard.slot);
    thread::spawn(move || {
        let _ = run_session(init, requests, responses, child_slot);
    });
    Ok((input, output, guard))
}

fn run_session(
    init: SessionInit,
    requests: Receiver<Value>,
    responses: SyncSender<Value>,
    child_slot: Arc<Mutex<ChildSlot>>,
) -> Result<()> {
    if child_slot.lock().is_ok_and(|state| state.dropped) {
        return Ok(());
    }
    let spec = role_tools(&init.role, &init.ability);
    let temp = tempfile::Builder::new().prefix("station-").tempdir()?;
    let is_codex = init.model.starts_with("gpt-");

    if is_codex {
        let mut cmd = provider_command("codex", temp.path());
        cmd.args([
            "app-server",
            "--stdio",
            "--disable",
            "apps",
            "--disable",
            "memories",
            "--disable",
            "shell_tool",
        ]);
        let mut proc = cmd.spawn()?;
        let stdin = proc.stdin.take().context("Codex stdin")?;
        let stdout = proc.stdout.take().context("Codex stdout")?;
        if !Guard::register(&child_slot, proc) {
            return Ok(());
        }
        run_codex_loop(
            &init,
            &spec,
            stdin,
            BufReader::new(stdout),
            &requests,
            &responses,
        )?;
    } else {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?.to_string();
        let exe = env::current_exe()?;
        let mcp_config = json!({
            "mcpServers": {
                "station": {
                    "command": exe.to_string_lossy(),
                    "args": ["--mcp-bridge", &init.role, &addr, &init.ability],
                }
            }
        });
        let system_prompt = if init.role == "architect" {
            init.persona.clone()
        } else {
            format!("{}\n{GROUNDING}", init.persona)
        };
        let mut cmd = provider_command("claude", temp.path());
        cmd.args([
            "-p",
            "--model",
            &init.model,
            "--restricted",
            "--tools",
            "",
            "--strict-mcp-config",
            "--setting-sources",
            "",
            "--mcp-config",
            &mcp_config.to_string(),
            "--allowedTools",
            &format!("mcp__station__{}", spec.name),
            "--no-session-persistence",
            "--system-prompt",
            &system_prompt,
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--include-partial-messages",
            "--verbose",
        ]);
        let mut proc = cmd.spawn()?;
        let stdin = proc.stdin.take().context("Claude stdin")?;
        let stdout = proc.stdout.take().context("Claude stdout")?;
        if !Guard::register(&child_slot, proc) {
            return Ok(());
        }
        run_claude_loop(
            &init.role,
            spec,
            listener,
            stdin,
            BufReader::new(stdout),
            requests,
            responses,
        )?;
    }
    Ok(())
}

fn run_codex_loop(
    init: &SessionInit,
    spec: &ToolSpec,
    mut stdin: impl Write,
    mut stdout: impl BufRead,
    requests: &Receiver<Value>,
    responses: &SyncSender<Value>,
) -> Result<()> {
    write_json_line(
        &mut stdin,
        &json!({
            "id": 1,
            "method": "initialize",
            "params": {
                "clientInfo": { "name": "night_service", "version": "1" },
                "capabilities": { "experimentalApi": true },
            }
        }),
    )?;

    let mut thread_id: Option<String> = None;
    let mut turn_id: u64 = 3;

    while let Some(event) = read_json_line(&mut stdout) {
        if event.get("error").is_some() {
            anyhow::bail!("provider request failed");
        }
        let method = event.get("method").and_then(Value::as_str);
        let params = event.get("params");

        if method == Some("item/tool/call") {
            let tool = params
                .and_then(|p| p.get("tool"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let args = params
                .and_then(|p| p.get("arguments"))
                .unwrap_or(&Value::Null);
            let mut emit = |v| responses.send(v).is_ok();
            let mut recv = || requests.recv().ok();
            let Some(ack) = perform(&init.role, spec, tool, args, &mut emit, &mut recv) else {
                break;
            };
            let ok = ack["ok"].as_bool().unwrap_or(false);
            let text = ack["result"].as_str().unwrap_or("");
            write_json_line(
                &mut stdin,
                &json!({
                    "id": event["id"],
                    "result": {
                        "success": ok,
                        "contentItems": [{ "type": "inputText", "text": text }],
                    }
                }),
            )?;
        } else if method.is_some() && event.get("id").is_some() {
            write_json_line(
                &mut stdin,
                &json!({
                    "id": event["id"],
                    "error": { "code": -32601, "message": "No such capability" },
                }),
            )?;
        } else if event.get("id").and_then(Value::as_u64) == Some(1) {
            write_json_line(&mut stdin, &json!({ "method": "initialized" }))?;
            let mut dynamic_tool = spec.schema.clone();
            if let Some(obj) = dynamic_tool.as_object_mut() {
                obj.insert("type".into(), json!("function"));
            }
            write_json_line(
                &mut stdin,
                &json!({
                    "id": 2,
                    "method": "thread/start",
                    "params": {
                        "model": init.model,
                        "serviceTier": "priority",
                        "ephemeral": true,
                        "isolatedDynamicTools": true,
                        "environments": [],
                        "selectedCapabilityRoots": [],
                        "baseInstructions": init.persona,
                        "developerInstructions": if init.role == "architect" {
                            ARCHITECT_DEV
                        } else {
                            GROUNDING
                        },
                        "dynamicTools": [dynamic_tool],
                    }
                }),
            )?;
        } else if event.get("id").and_then(Value::as_u64) == Some(2) {
            let tid = event["result"]["thread"]["id"]
                .as_str()
                .context("Missing thread id")?
                .to_owned();
            thread_id = Some(tid.clone());
            if responses.send(json!({ "ready": true })).is_err() {
                break;
            }
            let Ok(item) = requests.recv() else {
                break;
            };
            let text = item["text"].as_str().unwrap_or("");
            write_json_line(
                &mut stdin,
                &json!({
                    "id": turn_id,
                    "method": "turn/start",
                    "params": {
                        "threadId": tid,
                        "input": [{ "type": "text", "text": text }],
                        "effort": "low",
                    }
                }),
            )?;
        } else if method == Some("item/agentMessage/delta")
            && params.and_then(|p| p["threadId"].as_str()) == thread_id.as_deref()
        {
            if let Some(delta) = params.and_then(|p| p["delta"].as_str())
                && responses.send(json!({ "delta": delta })).is_err()
            {
                break;
            }
        } else if method == Some("turn/completed")
            && params.and_then(|p| p["threadId"].as_str()) == thread_id.as_deref()
        {
            let status = params
                .and_then(|p| p["turn"]["status"].as_str())
                .unwrap_or("");
            ensure!(status == "completed", "turn failed");
            if responses.send(json!({ "done": true })).is_err() {
                break;
            }
            let Ok(item) = requests.recv() else {
                break;
            };
            turn_id += 1;
            let text = item["text"].as_str().unwrap_or("");
            write_json_line(
                &mut stdin,
                &json!({
                    "id": turn_id,
                    "method": "turn/start",
                    "params": {
                        "threadId": thread_id.as_deref().unwrap_or(""),
                        "input": [{ "type": "text", "text": text }],
                        "effort": "low",
                    }
                }),
            )?;
        }
    }
    Ok(())
}

fn run_claude_loop(
    role: &str,
    spec: ToolSpec,
    listener: TcpListener,
    mut stdin: impl Write,
    mut stdout: impl BufRead,
    requests: Receiver<Value>,
    responses: SyncSender<Value>,
) -> Result<()> {
    // Only one reader pulls from `requests` at a time: main loop waits for
    // turn prompts, while the MCP tool thread reads tool acknowledgements
    // mid-turn. Both share the Receiver behind a Mutex.
    let shared_req = Arc::new(Mutex::new(requests));
    let tool_req = Arc::clone(&shared_req);
    let tool_res = responses.clone();
    let tool_role = role.to_owned();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(stream);
            let Some(msg) = read_json_line(&mut reader) else {
                continue;
            };
            let name = msg.get("name").and_then(Value::as_str).unwrap_or("");
            let args = msg.get("arguments").unwrap_or(&Value::Null);
            let mut emit = |v| tool_res.send(v).is_ok();
            let mut recv = || tool_req.lock().ok()?.recv().ok();
            let ack = perform(&tool_role, &spec, name, args, &mut emit, &mut recv)
                .unwrap_or_else(|| json!({ "ok": false, "result": "Bridge disconnected" }));
            let mut stream = reader.into_inner();
            let _ = write_json_line(&mut stream, &ack);
        }
    });

    if responses.send(json!({ "ready": true })).is_err() {
        return Ok(());
    }
    loop {
        let item = {
            let Ok(guard) = shared_req.lock() else {
                break;
            };
            let Ok(item) = guard.recv() else {
                break;
            };
            item
        };
        let text = item["text"].as_str().unwrap_or("");
        write_json_line(
            &mut stdin,
            &json!({
                "type": "user",
                "message": { "role": "user", "content": text },
            }),
        )?;
        let mut finished = false;
        while let Some(obj) = read_json_line(&mut stdout) {
            match obj.get("type").and_then(Value::as_str) {
                Some("stream_event") => {
                    let delta = &obj["event"]["delta"];
                    if delta["type"].as_str() == Some("text_delta")
                        && let Some(text) = delta["text"].as_str()
                        && responses.send(json!({ "delta": text })).is_err()
                    {
                        return Ok(());
                    }
                }
                Some("result") => {
                    ensure!(!obj["is_error"].as_bool().unwrap_or(false), "turn failed");
                    if responses.send(json!({ "done": true })).is_err() {
                        return Ok(());
                    }
                    finished = true;
                    break;
                }
                _ => {}
            }
        }
        if !finished {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(
        role: &str,
        name: &str,
        args: Value,
        can_confide: bool,
        can_photograph: bool,
        accepted: bool,
    ) -> Option<Value> {
        let spec = tool_spec(role, can_confide, can_photograph, false, false);
        let response = json!({ "ok": true, "result": "walk started" });
        let mut emitted = None;
        let mut recv_calls = 0usize;
        let mut emit = |v| {
            assert!(emitted.is_none(), "emitted twice");
            emitted = Some(v);
            true
        };
        let mut recv = || {
            recv_calls += 1;
            Some(response.clone())
        };
        let result = perform(role, &spec, name, &args, &mut emit, &mut recv).unwrap();
        if accepted {
            assert_eq!(recv_calls, 1);
            assert!(emitted.is_some());
            assert_eq!(result, response);
            emitted
        } else {
            assert_eq!(recv_calls, 0);
            assert!(emitted.is_none());
            assert_eq!(result["ok"], json!(false));
            None
        }
    }

    #[test]
    fn role_scoping_and_disclosure() {
        let call = json!({
            "action": "confide",
            "target": "player",
            "activity": "Opens her album",
            "suspicion": 0,
        });
        ask("guest", "act", call.clone(), false, false, false);
        ask("guest", "act", call.clone(), true, false, true);
        let mut bad_target = call.clone();
        bad_target["target"] = json!("Nico");
        ask("guest", "act", bad_target, true, false, false);

        let picture = json!({
            "action": "photograph",
            "target": "camera",
            "activity": "Opens her album",
            "suspicion": 0,
        });
        ask("guest", "act", picture.clone(), true, false, false);
        ask("guest", "act", picture.clone(), false, false, false);
        ask("guest", "act", picture.clone(), false, true, true);
        let mut bad_pic = picture.clone();
        bad_pic["target"] = json!("Ada");
        ask("guest", "act", bad_pic, false, true, false);

        ask(
            "passenger",
            "act",
            json!({ "action": "confide", "suspicion": 0 }),
            false,
            false,
            false,
        );
        ask("architect", "act", call, false, false, false);
        ask(
            "guest",
            "rewrite_world",
            json!({ "code": "w.gravity=0.2", "weight": 0 }),
            false,
            false,
            false,
        );
    }

    #[test]
    fn only_defenders_can_request_a_reveal() {
        for (action, target) in [
            ("check_secret", "here"),
            ("slip", "player"),
            ("concede", "player"),
        ] {
            let args =
                json!({"action":action,"target":target,"activity":"Looks away","suspicion":0});
            for ability in ["defend", "inspect", "confide", ""] {
                let spec = role_tools("guest", ability);
                assert_eq!(
                    validate_and_build("guest", &spec, "act", &args).is_ok(),
                    ability == "defend"
                );
            }
        }
    }

    #[test]
    fn invalid_actions_are_never_forwarded() {
        let ok = json!({
            "action": "visit",
            "target": "camera",
            "activity": "Heads to the tripod",
            "suspicion": 0,
        });
        for (k, v) in [
            ("suspicion", json!(false)),
            ("suspicion", json!(-1)),
            ("suspicion", json!(5)),
            ("suspicion", json!(0.5)),
            ("target", json!(2)),
            ("target", json!("")),
            ("target", json!("x".repeat(65))),
            ("activity", json!("\n")),
            ("action", json!("invent")),
            ("untrusted", Value::Null),
        ] {
            let mut mutated = ok.clone();
            mutated[k] = v;
            ask("guest", "act", mutated, false, false, false);
        }
        assert_eq!(
            ask("guest", "act", ok.clone(), false, false, true),
            Some(ok)
        );
        for src in [
            Value::Null,
            json!([]),
            json!({}),
            json!(0),
            json!(" "),
            json!("x\0y"),
        ] {
            ask(
                "architect",
                "rewrite_world",
                json!({ "code": src, "weight": 0 }),
                false,
                false,
                false,
            );
        }
    }

    #[test]
    fn confirmation_uses_simulation_ack() {
        let ok = json!({ "code": "w.gravity=0.2;", "weight": 3 });
        assert_eq!(
            ask("architect", "rewrite_world", ok, false, false, true),
            Some(json!({ "action": "rewrite", "code": "w.gravity=0.2;", "weight": 3 }))
        );
        ask(
            "passenger",
            "act",
            json!({ "action": "sit", "suspicion": 1 }),
            false,
            false,
            true,
        );
    }

    #[test]
    fn native_codex_transport_roundtrip_handles_tools_deltas_and_stale_decisions() {
        // Build an in-memory bidirectional pipe between run_codex_loop and a
        // simulated app-server thread.
        struct ChannelIo {
            tx: mpsc::Sender<Vec<u8>>,
            rx: mpsc::Receiver<Vec<u8>>,
            buf: Vec<u8>,
            pos: usize,
        }
        impl Write for ChannelIo {
            fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
                self.tx
                    .send(data.to_vec())
                    .map_err(|_| std::io::Error::new(std::io::ErrorKind::BrokenPipe, "closed"))?;
                Ok(data.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        impl Read for ChannelIo {
            fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
                while self.pos >= self.buf.len() {
                    let Ok(chunk) = self.rx.recv() else {
                        return Ok(0);
                    };
                    self.buf = chunk;
                    self.pos = 0;
                }
                let n = (self.buf.len() - self.pos).min(out.len());
                out[..n].copy_from_slice(&self.buf[self.pos..self.pos + n]);
                self.pos += n;
                Ok(n)
            }
        }
        let make_pair = || {
            let (a_tx, b_rx) = mpsc::channel();
            let (b_tx, a_rx) = mpsc::channel();
            (
                ChannelIo {
                    tx: a_tx,
                    rx: a_rx,
                    buf: Vec::new(),
                    pos: 0,
                },
                ChannelIo {
                    tx: b_tx,
                    rx: b_rx,
                    buf: Vec::new(),
                    pos: 0,
                },
            )
        };

        let open_mock = |role: &'static str| {
            let (to_srv_w, from_cli_r) = make_pair();
            let (to_cli_w, from_srv_r) = make_pair();
            let (req_tx, req_rx) = mpsc::sync_channel::<Value>(8);
            let (res_tx, res_rx) = mpsc::sync_channel::<Value>(80);

            // Mock app-server thread
            thread::spawn(move || {
                let mut reader = BufReader::new(from_cli_r);
                let mut writer = to_cli_w;
                let init = read_json_line(&mut reader).unwrap();
                assert_eq!(init["method"], "initialize");
                write_json_line(&mut writer, &json!({ "id": init["id"], "result": {} })).unwrap();
                assert_eq!(
                    read_json_line(&mut reader).unwrap()["method"],
                    "initialized"
                );
                let start = read_json_line(&mut reader).unwrap();
                assert_eq!(start["method"], "thread/start");
                assert!(start["params"]["ephemeral"].as_bool().unwrap());
                assert!(start["params"]["isolatedDynamicTools"].as_bool().unwrap());
                let tool = start["params"]["dynamicTools"][0]["name"]
                    .as_str()
                    .unwrap()
                    .to_owned();
                write_json_line(
                    &mut writer,
                    &json!({ "id": start["id"], "result": { "thread": { "id": "fixture" } } }),
                )
                .unwrap();
                while let Some(turn) = read_json_line(&mut reader) {
                    assert_eq!(turn["method"], "turn/start");
                    let text = turn["params"]["input"][0]["text"].as_str().unwrap();
                    let (args, mut answer) = if tool == "rewrite_world" {
                        (
                            json!({ "code": "w.snow=0.67;stage('toast')", "weight": 0 }),
                            "A toast and a little snow.",
                        )
                    } else {
                        assert!(
                            text.contains("visitor (player) says")
                                || text.contains("Private decision")
                        );
                        (
                            json!({
                                "action": "follow",
                                "target": "player",
                                "activity": "Following",
                                "suspicion": 2,
                            }),
                            "I'll follow you.",
                        )
                    };
                    write_json_line(
                        &mut writer,
                        &json!({
                            "id": 75,
                            "method": "item/tool/call",
                            "params": { "tool": tool, "arguments": args },
                        }),
                    )
                    .unwrap();
                    let receipt = read_json_line(&mut reader).unwrap();
                    assert_eq!(receipt["id"], 75);
                    let ok = receipt["result"]["success"].as_bool().unwrap();
                    if text.contains("Private decision") {
                        assert!(!ok);
                        answer = "";
                    } else {
                        assert!(ok);
                    }
                    for word in answer.split(' ') {
                        write_json_line(
                            &mut writer,
                            &json!({
                                "method": "item/agentMessage/delta",
                                "params": { "threadId": "fixture", "delta": format!("{word} ") },
                            }),
                        )
                        .unwrap();
                    }
                    write_json_line(
                        &mut writer,
                        &json!({
                            "method": "turn/completed",
                            "params": { "threadId": "fixture", "turn": { "status": "completed" } },
                        }),
                    )
                    .unwrap();
                }
            });

            // Real native Codex transport loop
            thread::spawn(move || {
                let init = SessionInit {
                    role: role.into(),
                    model: Model::Terra.id().into(),
                    persona: "Test persona".into(),
                    ability: String::new(),
                };
                let spec = role_tools(&init.role, &init.ability);
                let _ = run_codex_loop(
                    &init,
                    &spec,
                    to_srv_w,
                    BufReader::new(from_srv_r),
                    &req_rx,
                    &res_tx,
                );
            });

            super::super::Session::from_channels(Model::Terra, req_tx, res_rx)
        };

        let mut game = Game::new(1737324).unwrap();
        let guest = Channel::Guest(4);
        let mut friend = open_mock("guest");
        let mut architect = open_mock("architect");

        let drive = |session: &mut super::super::Session, game: &mut Game, who: Channel| {
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while session.turn.is_some() {
                session.receive(game, who).unwrap();
                assert!(std::time::Instant::now() < deadline, "mock did not finish");
                thread::sleep(Duration::from_millis(2));
            }
        };

        friend
            .begin(&mut game, guest, "Come with me.", false)
            .unwrap();
        drive(&mut friend, &mut game, guest);
        assert_eq!(game.people[4].follow, Some(crate::game::Follow::Player));
        assert_eq!(game.people[4].anxiety, 10);
        assert!(game.speech.contains("I'll follow you"));

        friend.begin(&mut game, guest, "", true).unwrap();
        game.people[4].epoch += 1;
        drive(&mut friend, &mut game, guest);
        assert_eq!(game.people[4].anxiety, 10);

        architect
            .begin(
                &mut game,
                Channel::Architect,
                "Make it snow and call the toast.",
                false,
            )
            .unwrap();
        drive(&mut architect, &mut game, Channel::Architect);
        assert_eq!(game.mood.snow, 0.67);
        assert_eq!(game.director.current.as_ref().unwrap().cue.id, "toast");
        assert!(
            game.dialogue
                .context(Channel::Architect)
                .to_lowercase()
                .contains("snow")
        );
    }

    #[test]
    fn mcp_loopback_forwards_tool_call_and_returns_ack() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let handle = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let call = read_json_line(&mut reader).unwrap();
            assert_eq!(call["name"], "act");
            let mut stream = reader.into_inner();
            write_json_line(
                &mut stream,
                &json!({ "ok": true, "result": "Walking over." }),
            )
            .unwrap();
        });
        let ack = forward_mcp_call(
            &addr,
            &json!({
                "name": "act",
                "arguments": {
                    "action": "visit",
                    "target": "bar",
                    "activity": "Going to the bar",
                    "suspicion": 0,
                }
            }),
        )
        .unwrap();
        handle.join().unwrap();
        assert_eq!(ack["ok"], json!(true));
        assert_eq!(ack["result"], json!("Walking over."));
    }

    #[test]
    fn win32_job_object_abi_matches_windows_sdk_sizes() {
        use super::win_job_layout::*;
        use std::mem::size_of;

        assert_eq!(JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS, 9);
        assert_eq!(JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, 0x2000);
        assert_eq!(size_of::<IoCounters>(), 48);
        if size_of::<usize>() == 8 {
            assert_eq!(size_of::<JobObjectBasicLimitInformation>(), 64);
            assert_eq!(size_of::<JobObjectExtendedLimitInformation>(), 144);
        } else {
            assert_eq!(size_of::<JobObjectBasicLimitInformation>(), 48);
            assert_eq!(size_of::<JobObjectExtendedLimitInformation>(), 112);
        }
    }

    #[test]
    fn windows_program_resolution_finds_exe_cmd_and_bat_in_path_order() {
        let dir_a = tempfile::tempdir().unwrap();
        let dir_b = tempfile::tempdir().unwrap();
        std::fs::write(dir_a.path().join("codex.cmd"), b"@echo off\r\n").unwrap();
        std::fs::write(dir_b.path().join("codex.exe"), b"").unwrap();
        std::fs::write(dir_a.path().join("claude.bat"), b"@echo off\r\n").unwrap();
        std::fs::write(dir_b.path().join("dual.cmd"), b"").unwrap();
        std::fs::write(dir_b.path().join("dual.exe"), b"").unwrap();

        let search = env::join_paths([dir_a.path(), dir_b.path()]).unwrap();
        // Earlier directory wins even if it holds a `.cmd` wrapper (npm global bin).
        assert_eq!(
            resolve_windows_program("codex", &search),
            dir_a.path().join("codex.cmd")
        );
        // `.bat` wrappers are also resolved.
        assert_eq!(
            resolve_windows_program("claude", &search),
            dir_a.path().join("claude.bat")
        );
        // Within the same directory, `.exe` takes precedence over `.cmd`.
        assert_eq!(
            resolve_windows_program("dual", &search),
            dir_b.path().join("dual.exe")
        );
        // Unknown program falls back cleanly to the bare name.
        assert_eq!(
            resolve_windows_program("missing-cli", &search),
            PathBuf::from("missing-cli")
        );
    }
}
