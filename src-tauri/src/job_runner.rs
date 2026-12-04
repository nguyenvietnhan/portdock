use crate::{win_net, win_proc};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::c_void;
use std::io::{BufRead, BufReader};
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Foundation::{
    CloseHandle, SetHandleInformation, FALSE, HANDLE, HANDLE_FLAG_INHERIT, TRUE,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetExitCodeProcess, ResumeThread, WaitForSingleObject, CREATE_NO_WINDOW,
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, INFINITE, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOW,
};

const MAX_LOG_LINES: usize = 500;
const MAX_LINE_BYTES: usize = 8192;

static SPAWN_LOCK: Mutex<()> = Mutex::new(());
static NEXT_LOG_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn lock_or_recover<'a, T>(m: &'a Mutex<T>) -> MutexGuard<'a, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[repr(C)]
struct WinSystemTime {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetLocalTime(lp_system_time: *mut WinSystemTime);
}

fn local_hms_now() -> String {
    unsafe {
        let mut st = std::mem::zeroed::<WinSystemTime>();
        GetLocalTime(&mut st);
        format!("{:02}:{:02}:{:02}", st.w_hour, st.w_minute, st.w_second)
    }
}

fn epoch_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub seq: u64,
    pub ts: String,
    pub stream: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEventPayload {
    pub project_id: String,
    pub entry: LogEntry,
}

#[derive(Debug, Clone, Serialize)]
pub struct StatusEventPayload {
    pub project_id: String,
    pub pid: u32,
    pub running: bool,
    pub exit_code: Option<u32>,
    pub user_stopped: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct UrlEventPayload {
    pub project_id: String,
    pub port: u16,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StopResult {
    pub stopped: bool,
    pub port_freed: bool,
    pub message: String,
}

pub struct LogEmitGate {
    active_target: Mutex<Option<String>>,
    window_visible: AtomicBool,
}

impl LogEmitGate {
    pub fn new() -> Self {
        Self {
            active_target: Mutex::new(None),
            window_visible: AtomicBool::new(true),
        }
    }

    pub fn should_emit(&self, project_id: &str) -> bool {
        if !self.window_visible.load(Ordering::Relaxed) {
            return false;
        }
        lock_or_recover(&self.active_target).as_deref() == Some(project_id)
    }
}

pub struct ManagedRun {
    #[allow(dead_code)]
    pub project_id: String,
    pub pid: u32,
    pub job_handle: Option<isize>,
    pub stdin_write: Option<isize>,
    pub expected_port: Option<u16>,
    pub detected_port: Option<u16>,
    pub detected_url: Option<String>,
    pub log_url_hints: HashMap<u16, String>,
    pub port_confirmed_by_tcp: bool,
    pub started_at_ms: u64,
    pub logs: Arc<Mutex<VecDeque<LogEntry>>>,
}

impl Drop for ManagedRun {
    fn drop(&mut self) {
        if let Some(h) = self.stdin_write.take() {
            unsafe {
                CloseHandle(h as HANDLE);
            }
        }
    }
}

pub struct ProcessManager {
    active: HashMap<String, ManagedRun>,
    starting: HashSet<String>,
    log_history: HashMap<String, Arc<Mutex<VecDeque<LogEntry>>>>,
    pub emit_gate: Arc<LogEmitGate>,
    pub lang_is_en: Arc<AtomicBool>,
}

impl Default for ProcessManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessManager {
    pub fn new() -> Self {
        Self {
            active: HashMap::new(),
            starting: HashSet::new(),
            log_history: HashMap::new(),
            emit_gate: Arc::new(LogEmitGate::new()),
            lang_is_en: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_language_en(&self, is_en: bool) {
        self.lang_is_en.store(is_en, Ordering::Relaxed);
    }

    pub fn is_language_en(&self) -> bool {
        self.lang_is_en.load(Ordering::Relaxed)
    }

    pub fn set_window_visible(&self, visible: bool) {
        self.emit_gate
            .window_visible
            .store(visible, Ordering::Relaxed);
    }

    pub fn set_active_log_target(&self, project_id: Option<String>) {
        *lock_or_recover(&self.emit_gate.active_target) = project_id;
    }

    fn get_or_create_log_buffer(&mut self, project_id: &str) -> Arc<Mutex<VecDeque<LogEntry>>> {
        self.log_history
            .entry(project_id.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(VecDeque::with_capacity(MAX_LOG_LINES))))
            .clone()
    }

    pub fn remove_project_logs(&mut self, project_id: &str) {
        self.log_history.remove(project_id);
    }

    pub fn active_snapshot(
        &self,
    ) -> HashMap<String, (u32, Option<u16>, Option<u16>, Option<String>, u64)> {
        self.active
            .iter()
            .map(|(k, v)| {
                (
                    k.clone(),
                    (
                        v.pid,
                        v.expected_port,
                        v.detected_port,
                        v.detected_url.clone(),
                        v.started_at_ms,
                    ),
                )
            })
            .collect()
    }

    pub fn is_running(&self, project_id: &str) -> bool {
        self.active.contains_key(project_id)
    }

    pub fn is_running_or_starting(&self, project_id: &str) -> bool {
        self.active.contains_key(project_id) || self.starting.contains(project_id)
    }

    pub fn is_pid_running(&self, project_id: &str, pid: u32) -> bool {
        self.active
            .get(project_id)
            .map(|r| r.pid == pid)
            .unwrap_or(false)
    }

    pub fn get_detected_url(&self, project_id: &str) -> Option<String> {
        self.active
            .get(project_id)
            .and_then(|r| r.detected_url.clone())
    }

    fn set_detected_url(
        &mut self,
        project_id: &str,
        expected_pid: u32,
        port: u16,
        url: String,
    ) -> bool {
        let Some(run) = self.active.get_mut(project_id) else {
            return false;
        };
        if run.pid != expected_pid {
            return false;
        }
        if run.port_confirmed_by_tcp && run.detected_port != Some(port) {
            return false;
        }
        if run.detected_port == Some(port)
            && run
                .detected_url
                .as_deref()
                .map(|u| u.starts_with("https://"))
                .unwrap_or(false)
            && !url.starts_with("https://")
        {
            return false;
        }
        let changed = run.detected_port != Some(port) || run.detected_url.as_deref() != Some(&url);
        run.detected_port = Some(port);
        run.detected_url = Some(url);
        changed
    }

    pub fn sync_tcp_detected_port(
        &mut self,
        project_id: &str,
        port: u16,
        url: String,
    ) -> (bool, String) {
        let Some(run) = self.active.get_mut(project_id) else {
            return (false, url);
        };
        let next_url = if run.detected_port == Some(port)
            && run
                .detected_url
                .as_deref()
                .map(|u| u.starts_with("https://"))
                .unwrap_or(false)
        {
            run.detected_url.clone().unwrap_or(url)
        } else if let Some(hint) = run.log_url_hints.get(&port) {
            if hint.starts_with("https://") {
                hint.clone()
            } else {
                url
            }
        } else {
            url
        };
        let changed = run.detected_port != Some(port)
            || run.detected_url.as_deref() != Some(next_url.as_str())
            || !run.port_confirmed_by_tcp;
        run.port_confirmed_by_tcp = true;
        run.detected_port = Some(port);
        run.detected_url = Some(next_url.clone());
        (changed, next_url)
    }

    pub fn get_logs(&self, project_id: &str) -> Vec<LogEntry> {
        let Some(buf) = self.log_history.get(project_id) else {
            return Vec::new();
        };
        let guard = lock_or_recover(buf);
        guard.iter().cloned().collect()
    }

    pub fn get_logs_and_subscribe(&self, project_id: &str, subscribe: bool) -> Vec<LogEntry> {
        if subscribe {
            *lock_or_recover(&self.emit_gate.active_target) = Some(project_id.to_string());
        }
        self.get_logs(project_id)
    }

    pub fn clear_logs(&self, project_id: &str) {
        if let Some(buf) = self.log_history.get(project_id) {
            let mut guard = lock_or_recover(buf);
            guard.clear();
        }
    }
}

pub fn strip_ansi_sequences(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some(&'[') => {
                    chars.next();
                    while let Some(&nc) = chars.peek() {
                        chars.next();
                        if ('@'..='~').contains(&nc) {
                            break;
                        }
                    }
                }
                Some(&']') => {
                    chars.next();
                    while let Some(nc) = chars.next() {
                        if nc == '\x07' {
                            break;
                        }
                        if nc == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\r' {
            // Skip carriage returns
        } else {
            out.push(c);
        }
    }
    out
}

pub fn sanitize_terminal_line(input: &str) -> String {
    let chosen = if input.contains('\r') {
        input
            .rsplit('\r')
            .find(|seg| !strip_ansi_sequences(seg).trim().is_empty())
            .unwrap_or(input)
    } else {
        input
    };

    let mut out = String::with_capacity(chosen.len());
    let mut chars = chosen.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            match chars.peek() {
                Some(&'[') => {
                    chars.next();
                    let mut seq = String::new();
                    let mut final_char = '\0';
                    while let Some(nc) = chars.next() {
                        if ('@'..='~').contains(&nc) {
                            final_char = nc;
                            break;
                        }
                        seq.push(nc);
                    }
                    // Preserve valid ANSI SGR styling codes only
                    if final_char == 'm' && seq.chars().all(|ch| ch.is_ascii_digit() || ch == ';') {
                        out.push('\x1b');
                        out.push('[');
                        out.push_str(&seq);
                        out.push('m');
                    }
                }
                Some(&']') => {
                    chars.next();
                    while let Some(nc) = chars.next() {
                        if nc == '\x07' {
                            break;
                        }
                        if nc == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            }
        } else if c == '\t' || (!c.is_control() && c != '\r') {
            out.push(c);
        }
    }
    out
}

pub fn extract_local_url(raw_line: &str) -> Option<(String, u16)> {
    let plain = strip_ansi_sequences(raw_line);
    let lower = plain.to_lowercase();
    const SCHEMES: [&str; 2] = ["https://", "http://"];
    const HOST_PREFIXES: [(&str, usize); 5] = [
        ("localhost:", 10),
        ("127.0.0.1:", 10),
        ("[::1]:", 6),
        ("0.0.0.0:", 8),
        ("[::]:", 5),
    ];

    let mut best: Option<(usize, String, u16)> = None;
    for scheme in SCHEMES {
        let mut search_from = 0usize;
        while let Some(rel_idx) = lower[search_from..].find(scheme) {
            let abs_idx = search_from + rel_idx;
            if best.as_ref().is_some_and(|(b_idx, _, _)| abs_idx >= *b_idx) {
                break;
            }
            let start = abs_idx + scheme.len();
            let rest = &lower[start..];
            if let Some(after_host) = HOST_PREFIXES
                .iter()
                .find_map(|&(prefix, len)| rest.starts_with(prefix).then_some(len))
            {
                let port_slice = &rest[after_host..];
                let digits: String = port_slice
                    .chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect();
                if let Ok(port) = digits.parse::<u16>() {
                    if port > 0 {
                        best = Some((abs_idx, format!("{}localhost:{}", scheme, port), port));
                        break;
                    }
                }
            }
            search_from = start;
        }
    }
    best.map(|(_, url, port)| (url, port))
}

fn push_log(
    app: Option<&AppHandle>,
    emit_gate: &LogEmitGate,
    project_id: &str,
    logs: &Arc<Mutex<VecDeque<LogEntry>>>,
    stream: &str,
    text: String,
) {
    let entry = LogEntry {
        seq: NEXT_LOG_SEQ.fetch_add(1, Ordering::Relaxed),
        ts: local_hms_now(),
        stream: stream.to_string(),
        text,
    };
    {
        let mut guard = lock_or_recover(logs);
        if guard.len() >= MAX_LOG_LINES {
            guard.pop_front();
        }
        guard.push_back(entry.clone());
    }
    if let Some(app_handle) = app {
        if emit_gate.should_emit(project_id) {
            let _ = app_handle.emit(
                "project-log",
                LogEventPayload {
                    project_id: project_id.to_string(),
                    entry,
                },
            );
        }
    }
}

fn read_bounded_line<R: BufRead>(reader: &mut R, out: &mut Vec<u8>) -> std::io::Result<usize> {
    out.clear();
    let mut total = 0usize;
    loop {
        let buf = reader.fill_buf()?;
        if buf.is_empty() {
            return Ok(total);
        }
        if let Some(nl_pos) = buf.iter().position(|&b| b == b'\n') {
            let take_end = nl_pos + 1;
            let room = MAX_LINE_BYTES.saturating_sub(out.len());
            let copy_len = take_end.min(room);
            if copy_len > 0 {
                out.extend_from_slice(&buf[..copy_len]);
            }
            reader.consume(take_end);
            total += take_end;
            return Ok(total);
        }
        let avail = buf.len();
        let room = MAX_LINE_BYTES.saturating_sub(out.len());
        let copy_len = avail.min(room);
        if copy_len > 0 {
            out.extend_from_slice(&buf[..copy_len]);
        }
        reader.consume(avail);
        total += avail;
    }
}

fn try_apply_log_detected_url(
    manager: &Arc<Mutex<ProcessManager>>,
    project_id: &str,
    expected_pid: u32,
    port: u16,
    url: String,
) -> bool {
    {
        let guard = lock_or_recover(manager);
        let Some(run) = guard.active.get(project_id) else {
            return false;
        };
        if run.pid != expected_pid {
            return false;
        }
        if run.port_confirmed_by_tcp && run.detected_port != Some(port) {
            return false;
        }
    }

    let snap = win_proc::snapshot_processes();
    let own_pids = win_proc::collect_subtree_pids(expected_pid, &snap);
    let own_ports = win_net::find_ports_for_pids(&own_pids);
    let tcp_confirmed = own_ports.iter().any(|p| p.port == port);

    let mut guard = lock_or_recover(manager);
    let Some(run) = guard.active.get_mut(project_id) else {
        return false;
    };
    if run.pid != expected_pid {
        return false;
    }

    if run.log_url_hints.len() < 8 || run.log_url_hints.contains_key(&port) {
        let keep_existing_https = run
            .log_url_hints
            .get(&port)
            .map(|existing| existing.starts_with("https://") && !url.starts_with("https://"))
            .unwrap_or(false);
        if !keep_existing_https {
            run.log_url_hints.insert(port, url.clone());
        }
    }

    if !tcp_confirmed {
        return false;
    }

    let changed = guard.set_detected_url(project_id, expected_pid, port, url);
    if let Some(run) = guard.active.get_mut(project_id) {
        if run.pid == expected_pid {
            run.port_confirmed_by_tcp = true;
        }
    }
    changed
}

fn spawn_pipe_reader(
    read_handle: HANDLE,
    stream_name: &'static str,
    project_id: String,
    expected_pid: u32,
    manager: Arc<Mutex<ProcessManager>>,
    logs: Arc<Mutex<VecDeque<LogEntry>>>,
    emit_gate: Arc<LogEmitGate>,
    app: Option<AppHandle>,
) {
    let file = unsafe { std::fs::File::from_raw_handle(read_handle as RawHandle) };
    std::thread::spawn(move || {
        let mut reader = BufReader::new(file);
        let mut raw_line = Vec::with_capacity(256);

        loop {
            match read_bounded_line(&mut reader, &mut raw_line) {
                Ok(0) => break,
                Ok(_) => {
                    while matches!(raw_line.last(), Some(b'\n' | b'\r')) {
                        raw_line.pop();
                    }
                    let decoded = String::from_utf8_lossy(&raw_line);
                    let sanitized = sanitize_terminal_line(&decoded);
                    if !sanitized.trim().is_empty() {
                        if let Some((url, port)) = extract_local_url(&sanitized) {
                            let changed = try_apply_log_detected_url(
                                &manager,
                                &project_id,
                                expected_pid,
                                port,
                                url.clone(),
                            );
                            if changed {
                                if let Some(ref app_handle) = app {
                                    let _ = app_handle.emit(
                                        "project-url",
                                        UrlEventPayload {
                                            project_id: project_id.clone(),
                                            port,
                                            url,
                                        },
                                    );
                                    crate::sync_tray_state(app_handle);
                                }
                            }
                        }
                        push_log(
                            app.as_ref(),
                            &emit_gate,
                            &project_id,
                            &logs,
                            stream_name,
                            sanitized,
                        );
                    }
                }
                Err(_) => break,
            }
        }
    });
}

struct StartingGuard {
    manager: Arc<Mutex<ProcessManager>>,
    project_id: String,
    armed: bool,
}

impl StartingGuard {
    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StartingGuard {
    fn drop(&mut self) {
        if self.armed {
            let mut guard = lock_or_recover(&self.manager);
            guard.starting.remove(&self.project_id);
        }
    }
}

pub fn spawn_project(
    manager: &Arc<Mutex<ProcessManager>>,
    app: Option<AppHandle>,
    project_id: String,
    command: String,
    cwd: String,
    expected_port: Option<u16>,
    env_overrides: &[(String, String)],
) -> Result<u32, String> {
    let is_en = lock_or_recover(manager).is_language_en();
    let trimmed_cmd = command.trim();
    if trimmed_cmd.is_empty() {
        return Err(if is_en {
            "Project command cannot be empty.".to_string()
        } else {
            "Lệnh chạy dự án không được để trống.".to_string()
        });
    }
    let cwd_path = Path::new(&cwd);
    if !cwd_path.is_dir() {
        return Err(if is_en {
            format!("Project directory does not exist: {}", cwd)
        } else {
            format!("Thư mục dự án không tồn tại: {}", cwd)
        });
    }

    let (logs, emit_gate, lang_flag) = {
        let mut guard = lock_or_recover(manager);
        if guard.is_running_or_starting(&project_id) {
            return Err(if is_en {
                "This project is already running or starting.".to_string()
            } else {
                "Dự án này đang chạy hoặc đang khởi động rồi.".to_string()
            });
        }
        guard.starting.insert(project_id.clone());
        let logs = guard.get_or_create_log_buffer(&project_id);
        let emit_gate = Arc::clone(&guard.emit_gate);
        let lang_flag = Arc::clone(&guard.lang_is_en);
        (logs, emit_gate, lang_flag)
    };
    let mut starting_guard = StartingGuard {
        manager: Arc::clone(manager),
        project_id: project_id.clone(),
        armed: true,
    };

    push_log(
        app.as_ref(),
        &emit_gate,
        &project_id,
        &logs,
        "system",
        if is_en {
            format!("[PortDock] Starting: {} (in {})", trimmed_cmd, cwd)
        } else {
            format!("[PortDock] Bắt đầu: {} (trong {})", trimmed_cmd, cwd)
        },
    );
    if !env_overrides.is_empty() {
        let keys = env_overrides
            .iter()
            .map(|(k, _)| k.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        push_log(
            app.as_ref(),
            &emit_gate,
            &project_id,
            &logs,
            "system",
            if is_en {
                format!(
                    "[PortDock] Custom environment variables ({}): {}",
                    env_overrides.len(),
                    keys
                )
            } else {
                format!(
                    "[PortDock] Biến môi trường tùy chỉnh ({}): {}",
                    env_overrides.len(),
                    keys
                )
            },
        );
    }

    let full_cmd = format!("cmd.exe /D /S /C \"{}\"", trimmed_cmd);
    let mut cmd_wide = win_proc::to_wide_null(&full_cmd);
    let cwd_wide = win_proc::to_wide_null(&cwd);
    let mut env_block = win_proc::build_fresh_env_block_with_overrides(env_overrides);

    unsafe {
        // 1. Create Windows Job Object with KILL_ON_JOB_CLOSE
        let mut job_handle = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if !job_handle.is_null() {
            let mut limit_info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limit_info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job_handle,
                JobObjectExtendedLimitInformation,
                &limit_info as *const _ as *const c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == FALSE {
                CloseHandle(job_handle);
                job_handle = std::ptr::null_mut();
            }
        }

        // 2. Serialize pipe creation + CreateProcessW(bInheritHandles=TRUE) + parent pipe-end close
        // so concurrent spawn_project calls never leak pipe write handles into sibling children.
        let mut out_read: HANDLE = std::ptr::null_mut();
        let mut err_read: HANDLE = std::ptr::null_mut();
        let stdin_write: HANDLE;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();

        {
            let _spawn_lock = lock_or_recover(&SPAWN_LOCK);

            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: std::ptr::null_mut(),
                bInheritHandle: TRUE,
            };

            let mut in_read: HANDLE = std::ptr::null_mut();
            let mut in_write: HANDLE = std::ptr::null_mut();
            let mut out_write: HANDLE = std::ptr::null_mut();
            let mut err_write: HANDLE = std::ptr::null_mut();

            if CreatePipe(&mut in_read, &mut in_write, &sa, 0) == FALSE
                || CreatePipe(&mut out_read, &mut out_write, &sa, 0) == FALSE
                || CreatePipe(&mut err_read, &mut err_write, &sa, 0) == FALSE
            {
                for h in [
                    in_read, in_write, out_read, out_write, err_read, err_write, job_handle,
                ] {
                    if !h.is_null() {
                        CloseHandle(h);
                    }
                }
                return Err(if is_en {
                    "Cannot create I/O pipes for process.".to_string()
                } else {
                    "Không thể tạo pipe I/O cho tiến trình.".to_string()
                });
            }

            SetHandleInformation(in_write, HANDLE_FLAG_INHERIT, 0);
            SetHandleInformation(out_read, HANDLE_FLAG_INHERIT, 0);
            SetHandleInformation(err_read, HANDLE_FLAG_INHERIT, 0);

            let mut si: STARTUPINFOW = std::mem::zeroed();
            si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            si.dwFlags = STARTF_USESTDHANDLES;
            si.hStdInput = in_read;
            si.hStdOutput = out_write;
            si.hStdError = err_write;

            let created = CreateProcessW(
                std::ptr::null(),
                cmd_wide.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                TRUE,
                CREATE_NO_WINDOW | CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                env_block.as_mut_ptr() as *const c_void,
                cwd_wide.as_ptr(),
                &si,
                &mut pi,
            );

            // Close child-side pipe ends in parent immediately; keep in_write open in ManagedRun
            // so stdin-sensitive runners (e.g. react-scripts) do not immediately exit on EOF.
            CloseHandle(in_read);
            CloseHandle(out_write);
            CloseHandle(err_write);

            if created == FALSE {
                CloseHandle(in_write);
                CloseHandle(out_read);
                CloseHandle(err_read);
                if !job_handle.is_null() {
                    CloseHandle(job_handle);
                }
                return Err(if is_en {
                    "Cannot launch command via cmd.exe.".to_string()
                } else {
                    "Không thể khởi chạy lệnh bằng cmd.exe.".to_string()
                });
            }
            stdin_write = in_write;
        }

        // 4. Race-free Job assignment before ResumeThread
        let mut final_job: Option<isize> = None;
        if !job_handle.is_null() {
            if AssignProcessToJobObject(job_handle, pi.hProcess) != FALSE {
                final_job = Some(job_handle as isize);
            } else {
                CloseHandle(job_handle);
                push_log(
                    app.as_ref(),
                    &emit_gate,
                    &project_id,
                    &logs,
                    "system",
                    if is_en {
                        "[PortDock] Note: using fallback process-tree termination.".to_string()
                    } else {
                        "[PortDock] Lưu ý: dùng chế độ dừng cây tiến trình dự phòng.".to_string()
                    },
                );
            }
        }

        let pid = pi.dwProcessId;
        let replaced_run = {
            let mut guard = lock_or_recover(manager);
            guard.starting.remove(&project_id);
            starting_guard.disarm();
            guard.active.insert(
                project_id.clone(),
                ManagedRun {
                    project_id: project_id.clone(),
                    pid,
                    job_handle: final_job,
                    stdin_write: Some(stdin_write as isize),
                    expected_port,
                    detected_port: None,
                    detected_url: None,
                    log_url_hints: HashMap::new(),
                    port_confirmed_by_tcp: false,
                    started_at_ms: epoch_ms_now(),
                    logs: Arc::clone(&logs),
                },
            )
        };
        if let Some(old) = replaced_run {
            if let Some(old_jh) = old.job_handle {
                let _ = TerminateJobObject(old_jh as HANDLE, 1);
                CloseHandle(old_jh as HANDLE);
            }
        }

        if let Some(ref app_handle) = app {
            let _ = app_handle.emit(
                "project-status",
                StatusEventPayload {
                    project_id: project_id.clone(),
                    pid,
                    running: true,
                    exit_code: None,
                    user_stopped: false,
                },
            );
            crate::sync_tray_state(app_handle);
        }

        // 5. Spawn pipe readers and process waiter, then resume child
        spawn_pipe_reader(
            out_read,
            "stdout",
            project_id.clone(),
            pid,
            Arc::clone(manager),
            Arc::clone(&logs),
            Arc::clone(&emit_gate),
            app.clone(),
        );
        spawn_pipe_reader(
            err_read,
            "stderr",
            project_id.clone(),
            pid,
            Arc::clone(manager),
            Arc::clone(&logs),
            Arc::clone(&emit_gate),
            app.clone(),
        );

        ResumeThread(pi.hThread);
        CloseHandle(pi.hThread);

        let proc_handle_raw = pi.hProcess as isize;
        let mgr_clone = Arc::clone(manager);
        let pid_copy = pid;
        let proj_copy = project_id.clone();
        let logs_copy = Arc::clone(&logs);
        let emit_gate_copy = Arc::clone(&emit_gate);
        let app_copy = app.clone();
        let lang_flag_copy = Arc::clone(&lang_flag);

        std::thread::spawn(move || {
            let h_proc = proc_handle_raw as HANDLE;
            WaitForSingleObject(h_proc, INFINITE);
            let mut exit_code: u32 = 0;
            GetExitCodeProcess(h_proc, &mut exit_code);
            CloseHandle(h_proc);

            let mut removed_run: Option<ManagedRun> = None;
            {
                let mut guard = lock_or_recover(&mgr_clone);
                if let Some(entry) = guard.active.get(&proj_copy) {
                    if entry.pid == pid_copy {
                        removed_run = guard.active.remove(&proj_copy);
                    }
                }
            }

            if let Some(mut run) = removed_run {
                if let Some(jh) = run.job_handle.take() {
                    CloseHandle(jh as HANDLE);
                }
                drop(run);

                let exit_is_en = lang_flag_copy.load(Ordering::Relaxed);
                push_log(
                    app_copy.as_ref(),
                    &emit_gate_copy,
                    &proj_copy,
                    &logs_copy,
                    "system",
                    if exit_is_en {
                        format!("[PortDock] Process exited (exit code: {}).", exit_code)
                    } else {
                        format!("[PortDock] Tiến trình đã dừng (exit code: {}).", exit_code)
                    },
                );

                if let Some(ref app_handle) = app_copy {
                    let _ = app_handle.emit(
                        "project-status",
                        StatusEventPayload {
                            project_id: proj_copy,
                            pid: pid_copy,
                            running: false,
                            exit_code: Some(exit_code),
                            user_stopped: false,
                        },
                    );
                    crate::sync_tray_state(app_handle);
                }
            }
        });

        Ok(pid)
    }
}

pub fn stop_project(
    manager: &Arc<Mutex<ProcessManager>>,
    app: Option<&AppHandle>,
    project_id: &str,
) -> Result<StopResult, String> {
    let (removed, emit_gate, is_en) = {
        let mut guard = lock_or_recover(manager);
        (
            guard.active.remove(project_id),
            Arc::clone(&guard.emit_gate),
            guard.is_language_en(),
        )
    };

    let Some(mut run) = removed else {
        return Ok(StopResult {
            stopped: false,
            port_freed: true,
            message: if is_en {
                "Project is not currently running in PortDock.".to_string()
            } else {
                "Dự án hiện không chạy trong PortDock.".to_string()
            },
        });
    };

    if let Some(h) = run.stdin_write.take() {
        unsafe {
            CloseHandle(h as HANDLE);
        }
    }

    unsafe {
        if let Some(jh) = run.job_handle.take() {
            let job = jh as HANDLE;
            let _ = TerminateJobObject(job, 0);
            CloseHandle(job);
        } else {
            let snap = win_proc::snapshot_processes();
            let _ = win_proc::kill_process_subtree_by_root(run.pid, &snap);
        }
    }

    // Also verify no leftover subtree if a child broke away before job assignment
    let snap_after = win_proc::snapshot_processes();
    if snap_after.contains_key(&run.pid) {
        let _ = win_proc::kill_process_subtree_by_root(run.pid, &snap_after);
    }

    let check_port = if run.port_confirmed_by_tcp || run.detected_port.is_some() {
        run.detected_port
    } else {
        None
    };
    let mut port_freed = true;
    if let Some(port) = check_port {
        port_freed = !win_net::is_port_listening(port);
        if !port_freed {
            for _ in 0..16 {
                std::thread::sleep(Duration::from_millis(50));
                if !win_net::is_port_listening(port) {
                    port_freed = true;
                    break;
                }
            }
        }
    }

    push_log(
        app,
        &emit_gate,
        project_id,
        &run.logs,
        "system",
        if is_en {
            "[PortDock] Process tree stopped cleanly.".to_string()
        } else {
            "[PortDock] Đã tắt sạch tiến trình.".to_string()
        },
    );

    if let Some(app_handle) = app {
        let _ = app_handle.emit(
            "project-status",
            StatusEventPayload {
                project_id: project_id.to_string(),
                pid: run.pid,
                running: false,
                exit_code: Some(0),
                user_stopped: true,
            },
        );
        crate::sync_tray_state(app_handle);
    }

    let msg = match (check_port, port_freed) {
        (Some(p), true) => {
            if is_en {
                format!("Stopped project cleanly and freed port :{}.", p)
            } else {
                format!("Đã tắt sạch dự án và giải phóng cổng :{}.", p)
            }
        }
        (Some(p), false) => {
            if is_en {
                format!("Stopped process, but port :{} has not been released.", p)
            } else {
                format!("Đã tắt tiến trình nhưng cổng :{} chưa được nhả.", p)
            }
        }
        (None, _) => {
            if is_en {
                "Stopped the entire process tree cleanly.".to_string()
            } else {
                "Đã tắt sạch toàn bộ cây tiến trình.".to_string()
            }
        }
    };

    Ok(StopResult {
        stopped: true,
        port_freed,
        message: msg,
    })
}

pub fn stop_all(
    manager: &Arc<Mutex<ProcessManager>>,
    app: Option<&AppHandle>,
    wait_for_ports: bool,
) -> usize {
    let (mut drained, emit_gate, is_en): (Vec<(String, ManagedRun)>, Arc<LogEmitGate>, bool) = {
        let mut guard = lock_or_recover(manager);
        (
            guard.active.drain().collect(),
            Arc::clone(&guard.emit_gate),
            guard.is_language_en(),
        )
    };
    if drained.is_empty() {
        return 0;
    }

    let count = drained.len();
    let snap = if drained.iter().any(|(_, r)| r.job_handle.is_none()) {
        Some(win_proc::snapshot_processes())
    } else {
        None
    };

    let mut tracked_ports: Vec<u16> = Vec::new();
    for (_, run) in &mut drained {
        if let Some(h) = run.stdin_write.take() {
            unsafe {
                CloseHandle(h as HANDLE);
            }
        }
        unsafe {
            if let Some(jh) = run.job_handle.take() {
                let job = jh as HANDLE;
                let _ = TerminateJobObject(job, 0);
                CloseHandle(job);
            } else if let Some(ref s) = snap {
                let _ = win_proc::kill_process_subtree_by_root(run.pid, s);
            }
        }
        if let Some(port) = if run.port_confirmed_by_tcp || run.detected_port.is_some() {
            run.detected_port
        } else {
            None
        } {
            if !tracked_ports.contains(&port) {
                tracked_ports.push(port);
            }
        }
    }

    let snap_after = win_proc::snapshot_processes();
    for (_, run) in &drained {
        if snap_after.contains_key(&run.pid) {
            let _ = win_proc::kill_process_subtree_by_root(run.pid, &snap_after);
        }
    }

    if wait_for_ports && !tracked_ports.is_empty() {
        for _ in 0..16 {
            let listeners = win_net::list_listening_tcp_ports();
            let any_busy = tracked_ports
                .iter()
                .any(|p| listeners.iter().any(|l| l.port == *p));
            if !any_busy {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    for (project_id, run) in &drained {
        push_log(
            app,
            &emit_gate,
            project_id,
            &run.logs,
            "system",
            if is_en {
                "[PortDock] Process tree stopped cleanly.".to_string()
            } else {
                "[PortDock] Đã tắt sạch tiến trình.".to_string()
            },
        );
        if let Some(app_handle) = app {
            let _ = app_handle.emit(
                "project-status",
                StatusEventPayload {
                    project_id: project_id.clone(),
                    pid: run.pid,
                    running: false,
                    exit_code: Some(0),
                    user_stopped: true,
                },
            );
        }
    }

    if let Some(app_handle) = app {
        crate::sync_tray_state(app_handle);
    }

    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn test_strip_ansi() {
        let raw = "\x1b[32mVITE v5.0\x1b[0m  ready in \x1b[1m120ms\x1b[22m\r";
        assert_eq!(strip_ansi_sequences(raw), "VITE v5.0  ready in 120ms");
    }

    #[test]
    fn test_extract_local_url_and_sanitize_sgr() {
        let raw = "\x1b[32m  ➜  Local:   \x1b[36mhttp://localhost:5174/\x1b[0m\x1b[2K";
        let sanitized = sanitize_terminal_line(raw);
        assert!(sanitized.contains("\x1b[32m"));
        assert!(!sanitized.contains("\x1b[2K"));

        assert_eq!(
            extract_local_url(&sanitized),
            Some(("http://localhost:5174".to_string(), 5174))
        );
        assert_eq!(
            extract_local_url("INFO: Uvicorn running on https://0.0.0.0:8443"),
            Some(("https://localhost:8443".to_string(), 8443))
        );
        assert_eq!(
            extract_local_url("\rBuilding...\r  Listening on http://127.0.0.1:3001"),
            Some(("http://localhost:3001".to_string(), 3001))
        );
    }

    #[test]
    fn test_spawn_and_kill_entire_tree_frees_port() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let manager = Arc::new(Mutex::new(ProcessManager::new()));
        let cwd = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned();

        let cmd = format!(
            "node -e \"const cp=require('child_process');const c=cp.spawn('node',['-e','const http=require(\\'http\\');http.createServer((q,r)=>r.end(\\'ok\\')).listen({},\\'127.0.0.1\\',()=>console.log(\\'http://127.0.0.1:{}\\'));setInterval(()=>{{}},60000);'],{{stdio:'inherit'}});console.log('CHILD_PID='+c.pid);setInterval(()=>{{}},60000);\"",
            port, port
        );

        let parent_pid = spawn_project(
            &manager,
            None,
            "test-tree".to_string(),
            cmd,
            cwd,
            Some(port),
            &[],
        )
        .expect("spawn_project should succeed");

        let mut child_pid: Option<u32> = None;
        let mut listening = false;
        for _ in 0..80 {
            let logs = lock_or_recover(&manager).get_logs("test-tree");
            for entry in &logs {
                if let Some(rest) = entry.text.strip_prefix("CHILD_PID=") {
                    if let Ok(p) = rest.trim().parse::<u32>() {
                        child_pid = Some(p);
                    }
                }
            }
            let has_url = lock_or_recover(&manager)
                .get_detected_url("test-tree")
                .is_some();
            if win_net::is_port_listening(port) && child_pid.is_some() && has_url {
                listening = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        assert!(listening, "Child server never bound port {}", port);
        let c_pid = child_pid.expect("Expected CHILD_PID log output");
        assert_eq!(
            lock_or_recover(&manager).get_detected_url("test-tree"),
            Some(format!("http://localhost:{}", port))
        );

        let stop_res = stop_project(&manager, None, "test-tree").expect("stop_project succeeds");
        assert!(stop_res.stopped);
        assert!(stop_res.port_freed, "Port {} still busy after stop!", port);

        std::thread::sleep(Duration::from_millis(100));
        let snap = win_proc::snapshot_processes();
        assert!(!snap.contains_key(&parent_pid), "Parent PID {} leaked", parent_pid);
        assert!(!snap.contains_key(&c_pid), "Child PID {} leaked", c_pid);
        assert!(!win_net::is_port_listening(port));
    }

    #[test]
    fn test_concurrent_spawn_same_project_only_starts_once() {
        use std::sync::Barrier;

        let manager = Arc::new(Mutex::new(ProcessManager::new()));
        let cwd = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let barrier = Arc::new(Barrier::new(2));

        let mut handles = Vec::new();
        for _ in 0..2 {
            let m = Arc::clone(&manager);
            let b = Arc::clone(&barrier);
            let c = cwd.clone();
            handles.push(std::thread::spawn(move || {
                b.wait();
                spawn_project(
                    &m,
                    None,
                    "concurrent-proj".to_string(),
                    "node -e \"setInterval(()=>{},60000)\"".to_string(),
                    c,
                    None,
                    &[],
                )
            }));
        }

        let results: Vec<Result<u32, String>> =
            handles.into_iter().map(|h| h.join().unwrap()).collect();
        let ok_count = results.iter().filter(|r| r.is_ok()).count();
        let err_count = results.iter().filter(|r| r.is_err()).count();
        assert_eq!(ok_count, 1, "Exactly one concurrent spawn must succeed: {:?}", results);
        assert_eq!(err_count, 1, "Second concurrent spawn must fail: {:?}", results);

        let stop_res = stop_project(&manager, None, "concurrent-proj").unwrap();
        assert!(stop_res.stopped);
    }

    #[test]
    fn test_proxy_log_url_does_not_overwrite_confirmed_port() {
        let mut manager = ProcessManager::new();
        let logs = manager.get_or_create_log_buffer("web");
        manager.active.insert(
            "web".to_string(),
            ManagedRun {
                project_id: "web".to_string(),
                pid: 1234,
                job_handle: None,
                stdin_write: None,
                expected_port: Some(5173),
                detected_port: None,
                detected_url: None,
                log_url_hints: HashMap::new(),
                port_confirmed_by_tcp: false,
                started_at_ms: 0,
                logs,
            },
        );

        assert!(manager
            .sync_tcp_detected_port("web", 5173, "http://localhost:5173".to_string())
            .0);
        assert_eq!(
            manager.get_detected_url("web"),
            Some("http://localhost:5173".to_string())
        );

        // Proxy target URL printed in stdout must NOT overwrite TCP-confirmed port 5173
        assert!(!manager.set_detected_url("web", 1234, 8000, "http://localhost:8000".to_string()));
        assert_eq!(
            manager.get_detected_url("web"),
            Some("http://localhost:5173".to_string())
        );

        // Upgrading scheme to https on the same confirmed port IS allowed and preserved
        assert!(manager.set_detected_url("web", 1234, 5173, "https://localhost:5173".to_string()));
        assert!(!manager
            .sync_tcp_detected_port("web", 5173, "http://localhost:5173".to_string())
            .0);
        assert_eq!(
            manager.get_detected_url("web"),
            Some("https://localhost:5173".to_string())
        );
    }

    #[test]
    fn test_extract_local_url_leftmost_and_ipv6_any_and_https_hint() {
        assert_eq!(
            extract_local_url("Proxy http://localhost:8000 -> https://localhost:5173"),
            Some(("http://localhost:8000".to_string(), 8000))
        );
        assert_eq!(
            extract_local_url("Local https://localhost:5173 proxy http://localhost:8000"),
            Some(("https://localhost:5173".to_string(), 5173))
        );
        assert_eq!(
            extract_local_url("Listening on http://[::]:8080"),
            Some(("http://localhost:8080".to_string(), 8080))
        );

        let mut manager = ProcessManager::new();
        let logs = manager.get_or_create_log_buffer("web-https");
        let mut hints = HashMap::new();
        hints.insert(5173, "https://localhost:5173".to_string());
        manager.active.insert(
            "web-https".to_string(),
            ManagedRun {
                project_id: "web-https".to_string(),
                pid: 42,
                job_handle: None,
                stdin_write: None,
                expected_port: Some(5173),
                detected_port: None,
                detected_url: None,
                log_url_hints: hints,
                port_confirmed_by_tcp: false,
                started_at_ms: 0,
                logs: Arc::clone(&logs),
            },
        );
        let (changed, resolved) =
            manager.sync_tcp_detected_port("web-https", 5173, "http://localhost:5173".to_string());
        assert!(changed);
        assert_eq!(resolved, "https://localhost:5173");

        let gate = LogEmitGate::new();
        push_log(None, &gate, "web-https", &logs, "stdout", "line 1".to_string());
        push_log(None, &gate, "web-https", &logs, "stdout", "line 2".to_string());
        let saved = manager.get_logs("web-https");
        assert_eq!(saved.len(), 2);
        assert!(saved[1].seq > saved[0].seq);
    }

    #[test]
    fn test_spawn_project_injects_custom_env_overrides() {
        let manager = Arc::new(Mutex::new(ProcessManager::new()));
        let cwd = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        let env_overrides = vec![
            ("PORTDOCK_TEST_ENV".to_string(), "hello_custom_val".to_string()),
            ("NO_COLOR".to_string(), "1".to_string()),
        ];
        let cmd = r#"node -e "console.log('PD_ENV='+(process.env.PORTDOCK_TEST_ENV||'')+':'+(process.env.NO_COLOR||'')+':'+(process.env.FORCE_COLOR||''));setInterval(()=>{},60000);""#.to_string();

        spawn_project(
            &manager,
            None,
            "test-env".to_string(),
            cmd,
            cwd,
            None,
            &env_overrides,
        )
        .expect("spawn_project with env overrides should succeed");

        let mut observed = None;
        for _ in 0..80 {
            let logs = lock_or_recover(&manager).get_logs("test-env");
            if let Some(hit) = logs
                .iter()
                .find(|e| e.stream == "stdout" && e.text.contains("PD_ENV="))
            {
                observed = Some(hit.text.clone());
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }

        let all_logs = lock_or_recover(&manager).get_logs("test-env");
        let _ = stop_project(&manager, None, "test-env");

        assert_eq!(observed.as_deref(), Some("PD_ENV=hello_custom_val:1:"));
        let sys_env_log = all_logs
            .iter()
            .find(|e| e.stream == "system" && e.text.contains("PORTDOCK_TEST_ENV"))
            .expect("System log should list overridden env key names");
        assert!(!sys_env_log.text.contains("hello_custom_val"));
    }
}
