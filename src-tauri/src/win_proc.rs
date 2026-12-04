use crate::win_net;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
#[cfg(target_pointer_width = "64")]
use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use windows_sys::Win32::Foundation::{
    CloseHandle, BOOL, ERROR_FILE_NOT_FOUND, FALSE, FILETIME, HANDLE, INVALID_HANDLE_VALUE,
    MAX_PATH,
};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_DWORD,
    REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ,
};
#[cfg(target_pointer_width = "64")]
use windows_sys::Win32::System::Threading::IsWow64Process;
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, TerminateProcess,
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    PROCESS_VM_READ,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW_FLAG: u32 = 0x0800_0000;

#[cfg(target_pointer_width = "64")]
#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        process_handle: HANDLE,
        process_information_class: u32,
        process_information: *mut c_void,
        process_information_length: u32,
        return_length: *mut u32,
    ) -> i32;
}

#[cfg(target_pointer_width = "64")]
#[repr(C)]
struct ProcessBasicInformation {
    reserved1: *mut c_void,
    peb_base_address: *mut c_void,
    reserved2: [*mut c_void; 2],
    unique_process_id: usize,
    reserved3: *mut c_void,
}

#[cfg(target_pointer_width = "64")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct UnicodeString64 {
    length: u16,
    maximum_length: u16,
    _pad: u32,
    buffer: u64,
}

#[derive(Debug, Clone)]
pub struct ProcInfo {
    #[allow(dead_code)]
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub exe_path: Option<String>,
    pub cwd: Option<String>,
    pub cmdline: Option<String>,
    pub memory_mb: f64,
    pub started_at_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct KillResult {
    pub killed_pids: Vec<u32>,
    pub port_freed: bool,
    pub message: String,
}

const KNOWN_DEV_PROCS: &[&str] = &[
    "node.exe",
    "bun.exe",
    "deno.exe",
    "python.exe",
    "pythonw.exe",
    "py.exe",
    "php.exe",
    "ruby.exe",
    "java.exe",
    "javaw.exe",
    "dotnet.exe",
    "go.exe",
    "cargo.exe",
    "caddy.exe",
    "nginx.exe",
    "httpd.exe",
    "uvicorn.exe",
    "vite.exe",
    "esbuild.exe",
    "hugo.exe",
    "air.exe",
    "trunk.exe",
    "wslrelay.exe",
    "com.docker.backend.exe",
    "live-server.exe",
];

const SYSTEM_AND_DESKTOP_PROCS: &[&str] = &[
    "svchost.exe",
    "system",
    "lsass.exe",
    "services.exe",
    "wininit.exe",
    "spoolsv.exe",
    "searchhost.exe",
    "dashost.exe",
    "language_server.exe",
    "code.exe",
    "cursor.exe",
    "antigravity.exe",
    "windsurf.exe",
    "discord.exe",
    "spotify.exe",
    "teams.exe",
    "ms-teams.exe",
    "steam.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "portdock.exe",
];

const PROTECTED_PARENT_PROCS: &[&str] = &[
    "explorer.exe",
    "powershell.exe",
    "pwsh.exe",
    "windowsterminal.exe",
    "wt.exe",
    "conhost.exe",
    "code.exe",
    "cursor.exe",
    "antigravity.exe",
    "windsurf.exe",
    "svchost.exe",
    "services.exe",
    "winlogon.exe",
    "wsl.exe",
    "bash.exe",
    "sshd.exe",
    "portdock.exe",
];

const DEV_WATCHER_PARENTS: &[&str] = &[
    "node.exe",
    "python.exe",
    "pythonw.exe",
    "py.exe",
    "uv.exe",
    "pnpm.exe",
    "bun.exe",
    "deno.exe",
    "ruby.exe",
    "php.exe",
    "dotnet.exe",
    "cargo.exe",
    "go.exe",
    "air.exe",
];

const DEV_CMD_KEYWORDS: &[&str] = &[
    "npm", "pnpm", "yarn", "npx", "vite", "next", "python", "uvicorn", "flask", "django", "php",
    "dotnet", "cargo", "go", "bun", "deno", "nodemon", "tsx", "ts-node",
];

pub fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_slice_to_string(slice: &[u16]) -> String {
    let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end])
}

pub fn normalize_path_key(path: &str) -> String {
    let mut s = path.trim().replace('/', "\\").to_lowercase();
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    s
}

fn clean_cwd(mut s: String) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    s = trimmed.to_string();
    while s.len() > 3 && (s.ends_with('\\') || s.ends_with('/')) {
        s.pop();
    }
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn snapshot_processes() -> HashMap<u32, (u32, String)> {
    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE || snap.is_null() {
            return map;
        }

        let mut pe: PROCESSENTRY32W = std::mem::zeroed();
        pe.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

        if Process32FirstW(snap, &mut pe) != FALSE {
            loop {
                let name = wide_slice_to_string(&pe.szExeFile);
                map.insert(pe.th32ProcessID, (pe.th32ParentProcessID, name));
                if Process32NextW(snap, &mut pe) == FALSE {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    map
}

#[cfg(target_pointer_width = "64")]
unsafe fn read_remote_bytes<T: Copy>(handle: HANDLE, addr: u64) -> Option<T> {
    if addr == 0 {
        return None;
    }
    let mut val: T = std::mem::zeroed();
    let mut read = 0usize;
    let ok = ReadProcessMemory(
        handle,
        addr as *const c_void,
        &mut val as *mut T as *mut c_void,
        std::mem::size_of::<T>(),
        &mut read,
    );
    if ok != FALSE && read == std::mem::size_of::<T>() {
        Some(val)
    } else {
        None
    }
}

#[cfg(target_pointer_width = "64")]
unsafe fn read_remote_unicode_string(handle: HANDLE, us: UnicodeString64) -> Option<String> {
    if us.length == 0 || us.buffer == 0 {
        return None;
    }
    let byte_len = (us.length as usize).min(32768);
    let mut buf = vec![0u8; byte_len];
    let mut read = 0usize;
    let ok = ReadProcessMemory(
        handle,
        us.buffer as *const c_void,
        buf.as_mut_ptr() as *mut c_void,
        byte_len,
        &mut read,
    );
    if ok == FALSE || read < 2 {
        return None;
    }
    let u16_len = read / 2;
    let mut wide = Vec::with_capacity(u16_len);
    for chunk in buf[..u16_len * 2].chunks_exact(2) {
        wide.push(u16::from_le_bytes([chunk[0], chunk[1]]));
    }
    let s = wide_slice_to_string(&wide);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn read_process_details(pid: u32, ppid: u32, name: String) -> ProcInfo {
    let mut info = ProcInfo {
        pid,
        ppid,
        name: if name.is_empty() {
            format!("PID {pid}")
        } else {
            name
        },
        exe_path: None,
        cwd: None,
        cmdline: None,
        memory_mb: 0.0,
        started_at_ms: None,
    };

    if pid == 0 || pid == 4 {
        if pid == 4 {
            info.name = "System".to_string();
        }
        return info;
    }

    unsafe {
        let mut has_vm_read = true;
        let mut handle = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, FALSE, pid);
        if handle.is_null() {
            has_vm_read = false;
            handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        }
        if handle.is_null() {
            return info;
        }

        // Process creation timestamp -> Unix epoch ms
        let mut creation: FILETIME = std::mem::zeroed();
        let mut exit: FILETIME = std::mem::zeroed();
        let mut kernel: FILETIME = std::mem::zeroed();
        let mut user: FILETIME = std::mem::zeroed();
        if GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) != FALSE {
            let ticks = ((creation.dwHighDateTime as u64) << 32) | (creation.dwLowDateTime as u64);
            info.started_at_ms = ticks
                .checked_sub(116_444_736_000_000_000)
                .map(|d| d / 10_000);
        }

        // Full image path
        let mut path_buf = vec![0u16; MAX_PATH as usize * 4];
        let mut len = path_buf.len() as u32;
        if QueryFullProcessImageNameW(handle, 0, path_buf.as_mut_ptr(), &mut len) != FALSE && len > 0
        {
            let full = String::from_utf16_lossy(&path_buf[..len as usize]);
            if let Some(file_name) = Path::new(&full).file_name().and_then(|n| n.to_str()) {
                if info.name.starts_with("PID ") || info.name.is_empty() {
                    info.name = file_name.to_string();
                }
            }
            info.exe_path = Some(full);
        }

        // Memory working set
        let mut pmc: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        if K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) != FALSE {
            let mb = pmc.WorkingSetSize as f64 / (1024.0 * 1024.0);
            info.memory_mb = (mb * 10.0).round() / 10.0;
        }

        // PEB inspection (64-bit native process)
        #[cfg(target_pointer_width = "64")]
        if has_vm_read {
            let mut is_wow64: BOOL = FALSE;
            let wow64_ok = IsWow64Process(handle, &mut is_wow64) != FALSE;
            if wow64_ok && is_wow64 == FALSE {
                let mut pbi: ProcessBasicInformation = std::mem::zeroed();
                let mut ret_len: u32 = 0;
                let status = NtQueryInformationProcess(
                    handle,
                    0,
                    &mut pbi as *mut _ as *mut c_void,
                    std::mem::size_of::<ProcessBasicInformation>() as u32,
                    &mut ret_len,
                );
                if status == 0 && !pbi.peb_base_address.is_null() {
                    let peb_addr = pbi.peb_base_address as u64;
                    if let Some(proc_params) = read_remote_bytes::<u64>(handle, peb_addr + 0x20) {
                        if proc_params != 0 {
                            if let Some(us_cwd) =
                                read_remote_bytes::<UnicodeString64>(handle, proc_params + 0x38)
                            {
                                info.cwd =
                                    read_remote_unicode_string(handle, us_cwd).and_then(clean_cwd);
                            }
                            if let Some(us_cmd) =
                                read_remote_bytes::<UnicodeString64>(handle, proc_params + 0x70)
                            {
                                info.cmdline = read_remote_unicode_string(handle, us_cmd)
                                    .map(|s| s.trim().to_string())
                                    .filter(|s| !s.is_empty());
                            }
                        }
                    }
                }
            }
        }
        #[cfg(not(target_pointer_width = "64"))]
        let _ = has_vm_read;

        CloseHandle(handle);
    }

    info
}

pub fn attribute_spawner(
    pid: u32,
    snap: &HashMap<u32, (u32, String)>,
    is_managed: bool,
) -> (String, Option<String>) {
    if is_managed {
        return ("PortDock".to_string(), Some("portdock.exe".to_string()));
    }

    let Some(&(ppid, _)) = snap.get(&pid) else {
        return ("Bên ngoài".to_string(), None);
    };

    if ppid > 4 && !snap.contains_key(&ppid) {
        return ("Mồ côi".to_string(), None);
    }

    let immediate_parent_name = snap
        .get(&ppid)
        .map(|(_, n)| n.clone())
        .filter(|n| !n.is_empty());

    let mut ancestors_lower = Vec::new();
    let mut cur = pid;
    let mut seen = HashSet::from([pid]);

    for _ in 0..16 {
        let Some(&(parent_id, _)) = snap.get(&cur) else {
            break;
        };
        if parent_id == 0 || parent_id == 4 || !seen.insert(parent_id) {
            break;
        }
        let Some((_, ref pname)) = snap.get(&parent_id) else {
            break;
        };
        ancestors_lower.push(pname.to_lowercase());
        cur = parent_id;
    }

    let has_any = |pred: &dyn Fn(&str) -> bool| ancestors_lower.iter().any(|n| pred(n.as_str()));

    let spawner = if has_any(&|n| n.contains("claude")) {
        "Claude Code"
    } else if has_any(&|n| n.contains("codex")) {
        "Codex"
    } else if has_any(&|n| n.contains("antigravity")) {
        "Antigravity"
    } else if has_any(&|n| n == "cursor.exe") {
        "Cursor"
    } else if has_any(&|n| n == "code.exe" || n == "code - insiders.exe") {
        "VS Code"
    } else if has_any(&|n| n == "windsurf.exe") {
        "Windsurf"
    } else if has_any(&|n| {
        matches!(
            n,
            "windowsterminal.exe"
                | "wt.exe"
                | "wezterm-gui.exe"
                | "alacritty.exe"
                | "warp.exe"
                | "mintty.exe"
        )
    }) {
        "Terminal"
    } else if has_any(&|n| n.contains("docker") || n == "wslhost.exe" || n.starts_with("vmmem")) {
        "Docker / WSL"
    } else if has_any(&|n| n == "powershell.exe" || n == "pwsh.exe") {
        "PowerShell"
    } else if has_any(&|n| n == "cmd.exe") {
        "CMD"
    } else {
        "Bên ngoài"
    };

    (spawner.to_string(), immediate_parent_name)
}

pub fn is_known_system_proc_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    SYSTEM_AND_DESKTOP_PROCS.iter().any(|&p| p == lower)
}

fn is_internal_background_process(info: &ProcInfo) -> bool {
    if is_known_system_proc_name(&info.name) {
        return true;
    }
    let lower_name = info.name.to_lowercase();

    let is_known_runtime = KNOWN_DEV_PROCS.iter().any(|&p| p == lower_name);

    if let Some(exe) = &info.exe_path {
        let lower_exe = exe.replace('/', "\\").to_lowercase();
        if lower_exe.contains("\\windows\\system32\\")
            || lower_exe.contains("\\windows\\syswow64\\")
        {
            return true;
        }
        if !is_known_runtime
            && (lower_exe.contains("\\appdata\\local\\programs\\")
                || lower_exe.contains("\\program files\\")
                || lower_exe.contains("\\program files (x86)\\")
                || lower_exe.contains("\\windows\\")
                || lower_exe.contains("\\resources\\app\\")
                || lower_exe.contains("\\resources\\bin\\")
                || lower_exe.contains("\\.lmstudio\\"))
        {
            return true;
        }
    }

    if let Some(cwd) = &info.cwd {
        let cwd_norm = normalize_path_key(cwd);
        const INTERNAL_CWD_MARKERS: &[&str] = &[
            "\\windows\\system32",
            "\\windows\\syswow64",
            "\\appdata\\local\\programs",
            "\\appdata\\local\\uv\\cache",
            "\\appdata\\roaming\\code",
            "\\appdata\\roaming\\cursor",
            "\\program files\\",
            "\\program files (x86)\\",
            "\\.vscode\\extensions",
            "\\.cursor\\extensions",
            "\\.gemini\\",
            "\\.antigravity\\",
            "\\.lmstudio\\",
        ];
        if INTERNAL_CWD_MARKERS.iter().any(|m| cwd_norm.contains(m))
            || cwd_norm.ends_with("\\program files")
            || cwd_norm.ends_with("\\program files (x86)")
            || cwd_norm.ends_with("\\.gemini")
            || cwd_norm.ends_with("\\.antigravity")
            || cwd_norm.ends_with("\\.lmstudio")
        {
            return true;
        }
    }

    if let Some(cmd) = &info.cmdline {
        let lower_cmd = cmd.replace('/', "\\").to_lowercase();
        const INTERNAL_CMD_MARKERS: &[&str] = &[
            "\\uv\\cache\\",
            "colab-mcp",
            "-mcp.exe",
            "_mcp.exe",
            "mcp-server",
            "mcp_server",
            "language_server",
            "language-server",
            "languageserver",
            "extensionhost",
            "tsserver",
            "pylance",
            "pyright",
            "debugpy",
            "ipykernel",
            "vscode-eslint",
            "\\resources\\app\\",
            "\\resources\\bin\\",
            "sidecar_sdk",
            "--no-webui",
        ];
        if INTERNAL_CMD_MARKERS.iter().any(|m| lower_cmd.contains(m)) {
            return true;
        }
    }

    false
}

pub fn classify_port(
    info: &ProcInfo,
    port: u16,
    is_managed: bool,
    matched_project: bool,
) -> &'static str {
    if is_managed || matched_project {
        return "dev";
    }
    if is_internal_background_process(info) {
        return "system";
    }
    if port >= 49152 {
        return "system";
    }
    let lower_name = info.name.to_lowercase();
    if KNOWN_DEV_PROCS.iter().any(|&p| p == lower_name) {
        return "dev";
    }
    if info.exe_path.is_none() && info.cwd.is_none() && info.cmdline.is_none() {
        return "system";
    }
    if (1024..=49151).contains(&port) {
        "dev"
    } else {
        "system"
    }
}

pub fn split_cmdline_tokens(cmd: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;

    for ch in cmd.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
            }
            c if c.is_whitespace() && !in_quotes => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

pub fn derive_project_name(cwd: Option<&str>, cmdline: Option<&str>, proc_name: &str) -> String {
    if let Some(dir) = cwd {
        let lower = dir.to_lowercase();
        let is_system_dir = lower.ends_with("\\system32")
            || lower.ends_with("\\syswow64")
            || lower.ends_with("\\windows");
        let is_user_profile_root = std::env::var("USERPROFILE")
            .ok()
            .map(|u| normalize_path_key(&u) == normalize_path_key(dir))
            .unwrap_or(false);

        if !is_system_dir && !is_user_profile_root {
            if let Some(seg) = Path::new(dir).file_name().and_then(|s| s.to_str()) {
                if !seg.is_empty() {
                    return seg.to_string();
                }
            }
        }
    }

    if let Some(cmd) = cmdline {
        let tokens = split_cmdline_tokens(cmd);
        for tok in tokens.iter().skip(1) {
            let cleaned = tok.trim_matches('\'').trim();
            if cleaned.starts_with('-') || cleaned.is_empty() {
                continue;
            }
            if cleaned.contains('.') || cleaned.contains('\\') || cleaned.contains('/') {
                if let Some(name) = Path::new(cleaned).file_name().and_then(|s| s.to_str()) {
                    if !name.is_empty() {
                        return name.to_string();
                    }
                }
            }
        }
    }

    Path::new(proc_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(proc_name)
        .to_string()
}

fn is_cmd_dev_launcher(cmdline: Option<&str>) -> bool {
    let Some(cmd) = cmdline else {
        return false;
    };
    let lower = cmd.to_lowercase();
    if !lower.contains("/c") && !lower.contains("/k") {
        return false;
    }
    DEV_CMD_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

fn collect_descendants_pre_order(
    root_pid: u32,
    snap: &HashMap<u32, (u32, String)>,
    visited: &mut HashSet<u32>,
    out: &mut Vec<u32>,
) {
    if !visited.insert(root_pid) {
        return;
    }
    // Terminate parents/watchers before children so nodemon/uvicorn --reload cannot respawn mid-kill
    out.push(root_pid);
    let mut children: Vec<u32> = snap
        .iter()
        .filter_map(|(&pid, &(ppid, _))| {
            if ppid == root_pid && pid != root_pid {
                Some(pid)
            } else {
                None
            }
        })
        .collect();
    children.sort_unstable();
    for child in children {
        collect_descendants_pre_order(child, snap, visited, out);
    }
}

pub fn collect_subtree_pids(root_pid: u32, snap: &HashMap<u32, (u32, String)>) -> HashSet<u32> {
    let mut visited = HashSet::new();
    let mut out = Vec::new();
    collect_descendants_pre_order(root_pid, snap, &mut visited, &mut out);
    out.into_iter().collect()
}

pub fn kill_process_subtree_by_root(root_pid: u32, snap: &HashMap<u32, (u32, String)>) -> Vec<u32> {
    let self_pid = std::process::id();
    let mut visited = HashSet::new();
    let mut to_kill = Vec::new();
    collect_descendants_pre_order(root_pid, snap, &mut visited, &mut to_kill);

    let mut killed = Vec::new();
    for pid in to_kill {
        if pid == 0 || pid == 4 || pid == self_pid {
            continue;
        }
        unsafe {
            let handle = OpenProcess(PROCESS_TERMINATE, FALSE, pid);
            if !handle.is_null() {
                if TerminateProcess(handle, 1) != FALSE {
                    killed.push(pid);
                }
                CloseHandle(handle);
            }
        }
    }
    killed
}

pub fn kill_external_process_tree(target_pid: u32, port: u16) -> Result<KillResult, String> {
    let self_pid = std::process::id();
    if target_pid == 0 || target_pid == 4 || target_pid == self_pid {
        return Err("Không thể tắt tiến trình hệ thống hoặc chính PortDock.".to_string());
    }

    let listeners = win_net::list_listening_tcp_ports();
    if !listeners.iter().any(|p| p.pid == target_pid && p.port == port) {
        if !listeners.iter().any(|p| p.port == port) {
            return Ok(KillResult {
                killed_pids: Vec::new(),
                port_freed: true,
                message: format!("Cổng :{} đã được giải phóng trước đó.", port),
            });
        }
        return Err(format!(
            "Tiến trình PID {} không còn giữ cổng :{} (vui lòng quét lại Radar).",
            target_pid, port
        ));
    }

    let snap = snapshot_processes();
    let Some(&(target_ppid, ref target_name)) = snap.get(&target_pid) else {
        return Err(format!("Tiến trình PID {} không còn tồn tại.", target_pid));
    };

    let target_info = read_process_details(target_pid, target_ppid, target_name.clone());
    let target_cwd_key = target_info.cwd.as_deref().map(normalize_path_key);

    // Safely walk up to find launcher/watcher root without ever touching shells/IDEs/OS processes
    let mut root_pid = target_pid;
    let mut current_pid = target_pid;
    let mut seen = HashSet::from([target_pid]);

    for _ in 0..8 {
        let Some(&(ppid, _)) = snap.get(&current_pid) else {
            break;
        };
        if ppid == 0 || ppid == 4 || ppid == self_pid || !seen.insert(ppid) {
            break;
        }
        let Some(&(ppp_pid, ref parent_name)) = snap.get(&ppid) else {
            break;
        };
        let lower_parent = parent_name.to_lowercase();
        if PROTECTED_PARENT_PROCS.iter().any(|&p| p == lower_parent) {
            break;
        }

        let parent_info = read_process_details(ppid, ppp_pid, parent_name.clone());
        let is_eligible_parent = if DEV_WATCHER_PARENTS.iter().any(|&p| p == lower_parent) {
            true
        } else if lower_parent == "cmd.exe" {
            is_cmd_dev_launcher(parent_info.cmdline.as_deref())
        } else {
            false
        };

        if !is_eligible_parent {
            break;
        }

        match (&target_cwd_key, &parent_info.cwd) {
            (Some(ref t_cwd), Some(ref p_cwd)) if normalize_path_key(p_cwd) == *t_cwd => {}
            _ => break,
        }

        root_pid = ppid;
        current_pid = ppid;
    }

    let mut killed_pids = kill_process_subtree_by_root(root_pid, &snap);
    if killed_pids.is_empty() {
        return Err(format!(
            "Không thể dừng PID {} (có thể cần quyền Administrator hoặc tiến trình đã tự thoát).",
            target_pid
        ));
    }

    // Verify port freed within 800ms, performing a follow-up subtree sweep if needed
    let mut port_freed = !win_net::is_port_listening(port);
    let mut reswept = false;
    if !port_freed {
        for tick in 0..16 {
            std::thread::sleep(Duration::from_millis(50));
            if !win_net::is_port_listening(port) {
                port_freed = true;
                break;
            }
            if tick == 2 && !reswept {
                reswept = true;
                let snap2 = snapshot_processes();
                let subtree2 = collect_subtree_pids(root_pid, &snap2);
                let live_on_port: Vec<u32> = win_net::list_listening_tcp_ports()
                    .into_iter()
                    .filter(|p| {
                        p.port == port && (subtree2.contains(&p.pid) || p.pid == target_pid)
                    })
                    .map(|p| p.pid)
                    .collect();
                for stray_pid in live_on_port {
                    let extra = kill_process_subtree_by_root(stray_pid, &snap2);
                    for k in extra {
                        if !killed_pids.contains(&k) {
                            killed_pids.push(k);
                        }
                    }
                }
            }
        }
    }

    let message = if port_freed {
        format!(
            "Đã tắt {} tiến trình và giải phóng cổng :{}.",
            killed_pids.len(),
            port
        )
    } else {
        format!(
            "Đã gửi lệnh tắt {} tiến trình nhưng cổng :{} vẫn đang được giữ.",
            killed_pids.len(),
            port
        )
    };

    Ok(KillResult {
        killed_pids,
        port_freed,
        message,
    })
}

fn expand_env_string(raw: &str) -> String {
    let wide = to_wide_null(raw);
    unsafe {
        let needed = ExpandEnvironmentStringsW(wide.as_ptr(), std::ptr::null_mut(), 0);
        if needed == 0 {
            return raw.to_string();
        }
        let mut buf = vec![0u16; needed as usize];
        let written = ExpandEnvironmentStringsW(wide.as_ptr(), buf.as_mut_ptr(), needed);
        if written == 0 {
            return raw.to_string();
        }
        wide_slice_to_string(&buf)
    }
}

const AUTOSTART_RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AUTOSTART_APPROVED_SUBKEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const AUTOSTART_VALUE_NAME: &str = "PortDock";

fn read_registry_raw_string(root: HKEY, subkey: &str, value_name: &str) -> Option<(u32, String)> {
    let subkey_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }

        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        );
        if rc != 0 || byte_len == 0 {
            RegCloseKey(hkey);
            return None;
        }

        let mut buf = vec![0u8; byte_len as usize];
        let rc2 = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            buf.as_mut_ptr(),
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if rc2 != 0 || (reg_type != REG_SZ && reg_type != REG_EXPAND_SZ) {
            return None;
        }

        let u16_len = (byte_len as usize) / 2;
        let mut wide = Vec::with_capacity(u16_len);
        for chunk in buf[..u16_len * 2].chunks_exact(2) {
            wide.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        let s = wide_slice_to_string(&wide);
        if s.is_empty() {
            return None;
        }
        Some((reg_type, s))
    }
}

fn read_registry_env_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
    let (reg_type, s) = read_registry_raw_string(root, subkey, value_name)?;
    if reg_type == REG_EXPAND_SZ || s.contains('%') {
        Some(expand_env_string(&s))
    } else {
        Some(s)
    }
}

fn read_registry_binary(root: HKEY, subkey: &str, value_name: &str) -> Option<Vec<u8>> {
    let subkey_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }

        let mut reg_type: u32 = 0;
        let mut byte_len: u32 = 0;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        );
        if rc != 0 || byte_len == 0 {
            RegCloseKey(hkey);
            return None;
        }

        let mut buf = vec![0u8; byte_len as usize];
        let rc2 = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            buf.as_mut_ptr(),
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if rc2 != 0 || reg_type != REG_BINARY {
            return None;
        }
        buf.truncate(byte_len as usize);
        Some(buf)
    }
}

fn delete_registry_value_best_effort(root: HKEY, subkey: &str, value_name: &str) {
    let subkey_w = to_wide_null(subkey);
    let val_w = to_wide_null(value_name);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_SET_VALUE, &mut hkey) == 0 {
            let _ = RegDeleteValueW(hkey, val_w.as_ptr());
            RegCloseKey(hkey);
        }
    }
}

pub fn format_autostart_command(exe_path: &Path) -> Result<String, String> {
    let path_str = exe_path.to_string_lossy();
    let trimmed = path_str.trim();
    if trimmed.is_empty() || trimmed.contains(['"', '\r', '\n', '\0']) {
        return Err("Đường dẫn tệp thực thi không hợp lệ để đăng ký khởi động.".to_string());
    }
    Ok(format!("\"{}\" --autostart", trimmed))
}

pub fn is_startup_approved_enabled(bytes: &[u8]) -> bool {
    bytes.first().map(|&b| (b & 1) == 0).unwrap_or(true)
}

pub fn is_launch_at_login_enabled() -> bool {
    let has_run_entry =
        read_registry_raw_string(HKEY_CURRENT_USER, AUTOSTART_RUN_SUBKEY, AUTOSTART_VALUE_NAME)
            .map(|(_, s)| !s.trim().is_empty())
            .unwrap_or(false);
    if !has_run_entry {
        return false;
    }
    match read_registry_binary(
        HKEY_CURRENT_USER,
        AUTOSTART_APPROVED_SUBKEY,
        AUTOSTART_VALUE_NAME,
    ) {
        Some(bytes) => is_startup_approved_enabled(&bytes),
        None => true,
    }
}

pub fn set_launch_at_login_enabled(enabled: bool) -> Result<(), String> {
    let run_subkey_w = to_wide_null(AUTOSTART_RUN_SUBKEY);
    let val_w = to_wide_null(AUTOSTART_VALUE_NAME);

    if enabled {
        let exe_path = std::env::current_exe()
            .map_err(|e| format!("Không xác định được đường dẫn ứng dụng: {}", e))?;
        let cmd = format_autostart_command(&exe_path)?;
        let cmd_wide = to_wide_null(&cmd);
        let mut cmd_bytes = Vec::with_capacity(cmd_wide.len() * 2);
        for unit in cmd_wide {
            cmd_bytes.extend_from_slice(&unit.to_le_bytes());
        }

        unsafe {
            let mut hkey: HKEY = std::ptr::null_mut();
            let rc = RegCreateKeyExW(
                HKEY_CURRENT_USER,
                run_subkey_w.as_ptr(),
                0,
                std::ptr::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                std::ptr::null(),
                &mut hkey,
                std::ptr::null_mut(),
            );
            if rc != 0 {
                return Err(format!("Không mở được Registry Startup (mã {}).", rc));
            }
            let rc_set = RegSetValueExW(
                hkey,
                val_w.as_ptr(),
                0,
                REG_SZ,
                cmd_bytes.as_ptr(),
                cmd_bytes.len() as u32,
            );
            RegCloseKey(hkey);
            if rc_set != 0 {
                return Err(format!("Không ghi được khóa khởi động (mã {}).", rc_set));
            }
        }

        delete_registry_value_best_effort(
            HKEY_CURRENT_USER,
            AUTOSTART_APPROVED_SUBKEY,
            AUTOSTART_VALUE_NAME,
        );
        return Ok(());
    }

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            run_subkey_w.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        );
        if rc == ERROR_FILE_NOT_FOUND {
            delete_registry_value_best_effort(
                HKEY_CURRENT_USER,
                AUTOSTART_APPROVED_SUBKEY,
                AUTOSTART_VALUE_NAME,
            );
            return Ok(());
        }
        if rc != 0 {
            return Err(format!("Không mở được Registry Startup (mã {}).", rc));
        }
        let rc_del = RegDeleteValueW(hkey, val_w.as_ptr());
        RegCloseKey(hkey);
        if rc_del != 0 && rc_del != ERROR_FILE_NOT_FOUND {
            return Err(format!("Không xóa được khóa khởi động (mã {}).", rc_del));
        }
    }

    delete_registry_value_best_effort(
        HKEY_CURRENT_USER,
        AUTOSTART_APPROVED_SUBKEY,
        AUTOSTART_VALUE_NAME,
    );
    Ok(())
}

pub fn parse_abgr_accent_color(abgr: u32) -> String {
    let r = abgr & 0xFF;
    let g = (abgr >> 8) & 0xFF;
    let b = (abgr >> 16) & 0xFF;
    format!("#{:02x}{:02x}{:02x}", r, g, b)
}

pub fn get_system_accent_color() -> Option<String> {
    let subkey_w = to_wide_null(r"Software\Microsoft\Windows\DWM");
    let val_w = to_wide_null("AccentColor");

    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey_w.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }

        let mut reg_type: u32 = 0;
        let mut val: u32 = 0;
        let mut byte_len: u32 = std::mem::size_of::<u32>() as u32;
        let rc = RegQueryValueExW(
            hkey,
            val_w.as_ptr(),
            std::ptr::null(),
            &mut reg_type,
            &mut val as *mut u32 as *mut u8,
            &mut byte_len,
        );
        RegCloseKey(hkey);

        if rc == 0 && reg_type == REG_DWORD && byte_len == 4 {
            Some(parse_abgr_accent_color(val))
        } else {
            None
        }
    }
}

fn merged_fresh_path() -> Vec<String> {
    let machine_path = read_registry_env_string(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment",
        "Path",
    )
    .unwrap_or_default();
    let user_path =
        read_registry_env_string(HKEY_CURRENT_USER, "Environment", "Path").unwrap_or_default();
    let current_path = std::env::var("PATH").unwrap_or_default();

    let mut path_parts = Vec::new();
    let mut seen_paths = HashSet::new();
    for source in [&machine_path, &user_path, &current_path] {
        for segment in source.split(';') {
            let trimmed = segment.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = normalize_path_key(trimmed);
            if seen_paths.insert(key) {
                path_parts.push(trimmed.to_string());
            }
        }
    }
    path_parts
}

pub fn build_fresh_env_block_with_overrides(extra_env: &[(String, String)]) -> Vec<u16> {
    let merged_path = merged_fresh_path().join(";");

    let mut env_entries: Vec<(String, String)> = Vec::new();
    for (k_os, v_os) in std::env::vars_os() {
        let k = k_os.to_string_lossy().into_owned();
        if k.is_empty() || k.starts_with('=') {
            continue;
        }
        if k.eq_ignore_ascii_case("PATH")
            || k.eq_ignore_ascii_case("PYTHONUNBUFFERED")
            || k.eq_ignore_ascii_case("FORCE_COLOR")
            || k.eq_ignore_ascii_case("NO_COLOR")
            || k.eq_ignore_ascii_case("CLICOLOR_FORCE")
        {
            continue;
        }
        let v = v_os.to_string_lossy().into_owned();
        env_entries.push((k, v));
    }

    if !merged_path.is_empty() {
        env_entries.push(("Path".to_string(), merged_path));
    }
    env_entries.push(("PYTHONUNBUFFERED".to_string(), "1".to_string()));
    env_entries.push(("FORCE_COLOR".to_string(), "1".to_string()));
    env_entries.push(("CLICOLOR_FORCE".to_string(), "1".to_string()));

    let user_wants_no_color = extra_env
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("NO_COLOR") && !v.is_empty() && !v.contains('\0'));
    let user_sets_force_color = extra_env.iter().any(|(k, v)| {
        (k.eq_ignore_ascii_case("FORCE_COLOR") || k.eq_ignore_ascii_case("CLICOLOR_FORCE"))
            && !v.contains('\0')
    });
    if user_wants_no_color && !user_sets_force_color {
        env_entries.retain(|(ek, _)| {
            !ek.eq_ignore_ascii_case("FORCE_COLOR") && !ek.eq_ignore_ascii_case("CLICOLOR_FORCE")
        });
    }

    for (k, v) in extra_env {
        if k.is_empty() || k.contains(['=', '\0']) || v.contains('\0') {
            continue;
        }
        env_entries.retain(|(ek, _)| !ek.eq_ignore_ascii_case(k));
        env_entries.push((k.clone(), v.clone()));
    }

    env_entries.sort_by(|a, b| a.0.to_uppercase().cmp(&b.0.to_uppercase()));

    let mut block: Vec<u16> = Vec::new();
    for (k, v) in env_entries {
        let line = format!("{}={}", k, v);
        block.extend(line.encode_utf16());
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    block
}

#[allow(dead_code)]
pub fn build_fresh_env_block() -> Vec<u16> {
    build_fresh_env_block_with_overrides(&[])
}

pub fn open_url_native(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '"')
    {
        return Err("URL chứa ký tự không hợp lệ.".to_string());
    }
    let lower = trimmed.to_ascii_lowercase();
    let host_rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    let Some(rest) = host_rest else {
        return Err("URL không hợp lệ (chỉ hỗ trợ http:// hoặc https://).".to_string());
    };
    if rest.is_empty() || rest.starts_with('/') {
        return Err("URL thiếu địa chỉ máy chủ hợp lệ.".to_string());
    }
    let verb = to_wide_null("open");
    let target = to_wide_null(trimmed);
    unsafe {
        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        if (res as isize) <= 32 {
            return Err(format!("Không thể mở URL: {}", trimmed));
        }
    }
    Ok(())
}

pub fn open_path_native(path: &str) -> Result<(), String> {
    let trimmed = path.trim();
    if trimmed.is_empty() || !Path::new(trimmed).is_dir() {
        return Err(format!("Thư mục không tồn tại: {}", trimmed));
    }
    let verb = to_wide_null("open");
    let target = to_wide_null(trimmed);
    unsafe {
        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        if (res as isize) <= 32 {
            return Err(format!("Không thể mở đường dẫn: {}", trimmed));
        }
    }
    Ok(())
}

pub fn sanitize_dir_for_quoted_arg(dir: &str) -> String {
    let mut s = dir.trim().replace('/', "\\");
    while s.len() > 3 && s.ends_with('\\') {
        s.pop();
    }
    if s.ends_with('\\') {
        s.push('\\');
    }
    s
}

pub fn open_terminal_native(dir: &str) -> Result<(), String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() || trimmed.contains(['"', '\r', '\n']) || !Path::new(trimmed).is_dir() {
        return Err(format!("Thư mục không tồn tại hoặc không hợp lệ: {}", trimmed));
    }

    // Use current_dir + "-d ." so ';' in NTFS folder names never triggers wt.exe subcommand parsing.
    if Command::new("wt.exe")
        .current_dir(trimmed)
        .args(["-d", "."])
        .spawn()
        .is_ok()
    {
        return Ok(());
    }

    let verb = to_wide_null("open");
    let wt = to_wide_null("wt.exe");
    let wt_params = to_wide_null("-d .");
    let dir_wide = to_wide_null(trimmed);
    unsafe {
        let res = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            wt.as_ptr(),
            wt_params.as_ptr(),
            dir_wide.as_ptr(),
            SW_SHOWNORMAL,
        );
        if (res as isize) > 32 {
            return Ok(());
        }

        let ps = to_wide_null("powershell.exe");
        let ps_params = to_wide_null("-NoExit");
        let res_ps = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            ps.as_ptr(),
            ps_params.as_ptr(),
            dir_wide.as_ptr(),
            SW_SHOWNORMAL,
        );
        if (res_ps as isize) > 32 {
            return Ok(());
        }
    }
    Err(format!("Không thể mở Terminal tại: {}", trimmed))
}

struct EditorSpec {
    id: &'static str,
    label: &'static str,
    exe_names: &'static [&'static str],
    cmd_names: &'static [&'static str],
    rel_paths: &'static [&'static str],
}

const EDITOR_SPECS: &[EditorSpec] = &[
    EditorSpec {
        id: "vscode",
        label: "VS Code",
        exe_names: &["Code.exe", "Code - Insiders.exe"],
        cmd_names: &["code.cmd", "code-insiders.cmd"],
        rel_paths: &[
            r"Programs\Microsoft VS Code\Code.exe",
            r"Microsoft VS Code\Code.exe",
            r"Programs\Microsoft VS Code Insiders\Code - Insiders.exe",
            r"Microsoft VS Code Insiders\Code - Insiders.exe",
        ],
    },
    EditorSpec {
        id: "cursor",
        label: "Cursor",
        exe_names: &["Cursor.exe"],
        cmd_names: &["cursor.cmd"],
        rel_paths: &[r"Programs\cursor\Cursor.exe", r"cursor\Cursor.exe"],
    },
    EditorSpec {
        id: "windsurf",
        label: "Windsurf",
        exe_names: &["Windsurf.exe"],
        cmd_names: &["windsurf.cmd"],
        rel_paths: &[r"Programs\Windsurf\Windsurf.exe", r"Windsurf\Windsurf.exe"],
    },
    EditorSpec {
        id: "antigravity",
        label: "Antigravity",
        exe_names: &["Antigravity.exe"],
        cmd_names: &["antigravity.cmd"],
        rel_paths: &[r"Programs\Antigravity\Antigravity.exe", r"Antigravity\Antigravity.exe"],
    },
];

fn find_single_editor_executable(spec: &EditorSpec) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["LOCALAPPDATA", "ProgramFiles", "ProgramFiles(x86)"] {
        if let Ok(base) = std::env::var(env_key) {
            for rel in spec.rel_paths {
                candidates.push(PathBuf::from(&base).join(rel));
            }
        }
    }
    for c in candidates {
        if c.is_file() {
            return Some(c);
        }
    }

    let path_dirs = merged_fresh_path();
    // Pass 1: prefer native .exe directly or via parent of bin/*.cmd
    for dir in &path_dirs {
        let base = Path::new(dir);
        for exe_name in spec.exe_names {
            let p_exe = base.join(exe_name);
            if p_exe.is_file() {
                return Some(p_exe);
            }
        }
        for cmd_name in spec.cmd_names {
            let p_cmd = base.join(cmd_name);
            if p_cmd.is_file() {
                if let Some(root_dir) = p_cmd.parent().and_then(|p| p.parent()) {
                    for exe_name in spec.exe_names {
                        let parent_exe = root_dir.join(exe_name);
                        if parent_exe.is_file() {
                            return Some(parent_exe);
                        }
                    }
                }
            }
        }
    }
    // Pass 2: fallback to .cmd only if no native .exe was found anywhere
    for dir in &path_dirs {
        let base = Path::new(dir);
        for cmd_name in spec.cmd_names {
            let p_cmd = base.join(cmd_name);
            if p_cmd.is_file() {
                return Some(p_cmd);
            }
        }
    }
    None
}

fn find_editor_executable(preferred_editor: &str) -> Option<(&'static str, PathBuf)> {
    if preferred_editor == "auto" || preferred_editor.is_empty() {
        for spec in EDITOR_SPECS {
            if let Some(path) = find_single_editor_executable(spec) {
                return Some((spec.label, path));
            }
        }
        return None;
    }
    EDITOR_SPECS
        .iter()
        .find(|spec| spec.id == preferred_editor)
        .and_then(|spec| find_single_editor_executable(spec).map(|p| (spec.label, p)))
}

pub fn open_editor_native(dir: &str, preferred_editor: &str) -> Result<(), String> {
    let trimmed = dir.trim();
    if trimmed.is_empty() || trimmed.contains(['"', '\r', '\n']) || !Path::new(trimmed).is_dir() {
        return Err(format!("Thư mục không tồn tại hoặc không hợp lệ: {}", trimmed));
    }

    if let Some((label, editor_bin)) = find_editor_executable(preferred_editor) {
        let is_cmd = editor_bin
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"))
            .unwrap_or(false);
        if is_cmd {
            let bin_str = editor_bin.to_string_lossy();
            if bin_str.contains(['"', '%', '\r', '\n']) || trimmed.contains('%') {
                return Err(format!(
                    "Không thể mở {} qua .cmd vì đường dẫn chứa ký tự không an toàn (% hoặc \").",
                    label
                ));
            }
            let raw = format!(
                "/D /S /C \"\"{}\" \"{}\"\"",
                bin_str,
                sanitize_dir_for_quoted_arg(trimmed)
            );
            Command::new("cmd.exe")
                .creation_flags(CREATE_NO_WINDOW_FLAG)
                .raw_arg(raw)
                .spawn()
                .map_err(|e| format!("Không thể mở {}: {}", label, e))?;
            return Ok(());
        }
        Command::new(&editor_bin)
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Không thể mở {}: {}", label, e))?;
        return Ok(());
    }

    if let Some(spec) = EDITOR_SPECS.iter().find(|s| s.id == preferred_editor) {
        return Err(format!("Không tìm thấy {} trên máy.", spec.label));
    }
    Err("Không tìm thấy trình soạn thảo (VS Code, Cursor, Windsurf, Antigravity) trên máy.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn test_peb_self_cwd_and_cmdline() {
        let pid = std::process::id();
        let snap = snapshot_processes();
        let (ppid, name) = snap.get(&pid).cloned().unwrap_or((0, "test.exe".to_string()));
        let details = read_process_details(pid, ppid, name);

        let expected_cwd = std::env::current_dir().unwrap();
        assert_eq!(
            details.cwd.as_deref().map(normalize_path_key),
            Some(normalize_path_key(&expected_cwd.to_string_lossy())),
            "PEB CWD {:?} did not match current_dir {:?}",
            details.cwd,
            expected_cwd
        );
        assert!(
            details.cmdline.as_deref().map(|s| !s.is_empty()).unwrap_or(false),
            "PEB cmdline should not be empty"
        );
        assert!(
            details.started_at_ms.unwrap_or(0) > 1_600_000_000_000,
            "GetProcessTimes should report valid epoch ms"
        );
    }

    #[test]
    fn test_kill_external_tree_frees_port() {
        let probe = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = probe.local_addr().unwrap().port();
        drop(probe);

        let script = format!(
            "const http=require('http');const s=http.createServer((q,r)=>r.end('ok'));s.listen({},'127.0.0.1',()=>console.log('LISTENING'));setInterval(()=>{{}},60000);",
            port
        );
        let mut child = Command::new("node")
            .args(["-e", &script])
            .spawn()
            .expect("node should be installed for test");
        let child_pid = child.id();

        let mut listening = false;
        for _ in 0..40 {
            if win_net::is_port_listening(port) {
                listening = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(listening, "External node test server did not bind port {}", port);

        let res = kill_external_process_tree(child_pid, port)
            .expect("kill_external_process_tree should succeed");
        let _ = child.wait();
        assert!(res.port_freed, "Expected port {} to be freed: {}", port, res.message);
        assert!(!win_net::is_port_listening(port));
    }

    #[test]
    fn test_classify_port_filters_internal_mcp_and_ephemeral_but_keeps_real_dev() {
        let make_proc = |name: &str, exe: Option<&str>, cwd: Option<&str>, cmd: Option<&str>| ProcInfo {
            pid: 9999,
            ppid: 1,
            name: name.to_string(),
            exe_path: exe.map(str::to_string),
            cwd: cwd.map(str::to_string),
            cmdline: cmd.map(str::to_string),
            memory_mb: 50.0,
            started_at_ms: None,
        };

        let colab_mcp = make_proc(
            "python.exe",
            Some(r"C:\Users\dev\AppData\Roaming\uv\python\cpython-3.13\python.exe"),
            Some(r"C:\Users\dev\AppData\Local\Programs\antigravity"),
            Some(r#""C:\Users\dev\AppData\Local\uv\cache\archive-v0\demo\Scripts\colab-mcp.exe""#),
        );
        assert_eq!(classify_port(&colab_mcp, 51705, false, false), "system");
        assert_eq!(classify_port(&colab_mcp, 8080, false, false), "system");

        let random_desktop_app = make_proc(
            "helper_daemon.exe",
            Some(r"C:\Program Files\Vendor\helper_daemon.exe"),
            Some(r"C:\Users\dev"),
            Some(r#""C:\Program Files\Vendor\helper_daemon.exe" --daemon"#),
        );
        assert_eq!(classify_port(&random_desktop_app, 9123, false, false), "system");

        let ephemeral_node = make_proc(
            "node.exe",
            Some(r"C:\Program Files\nodejs\node.exe"),
            Some(r"C:\Projects\demo-web"),
            Some("node server.js"),
        );
        assert_eq!(classify_port(&ephemeral_node, 51705, false, false), "system");
        assert_eq!(classify_port(&ephemeral_node, 55000, true, false), "dev");

        let real_vite = make_proc(
            "node.exe",
            Some(r"C:\Program Files\nodejs\node.exe"),
            Some(r"C:\Projects\demo-web"),
            Some("node node_modules/vite/bin/vite.js"),
        );
        assert_eq!(classify_port(&real_vite, 5173, false, false), "dev");

        let real_python = make_proc(
            "python.exe",
            Some(r"C:\Users\dev\AppData\Local\Programs\Python\Python313\python.exe"),
            Some(r"C:\Projects\demo-api"),
            Some("python -m uvicorn main:app --reload"),
        );
        assert_eq!(classify_port(&real_python, 8000, false, false), "dev");

        let mcp_named_project = make_proc(
            "node.exe",
            Some(r"C:\Program Files\nodejs\node.exe"),
            Some(r"C:\Projects\my-mcp-dashboard"),
            Some("node server.js"),
        );
        assert_eq!(classify_port(&mcp_named_project, 3000, false, false), "dev");
    }

    #[test]
    fn test_derive_project_name_quoted_spaces() {
        let user_profile =
            std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Windows\System32".to_string());
        assert_eq!(
            derive_project_name(
                Some(&user_profile),
                Some(r#""C:\Program Files\nodejs\node.exe" my-api/server.js"#),
                "node.exe"
            ),
            "server.js"
        );
        assert_eq!(
            derive_project_name(
                Some(&user_profile),
                Some(r#""C:\Program Files\nodejs\node.exe""#),
                "node.exe"
            ),
            "node"
        );
    }

    #[test]
    fn test_attribute_spawner_identifies_ai_ide_and_orphan() {
        let mut snap = HashMap::new();
        snap.insert(100, (1, "explorer.exe".to_string()));
        snap.insert(200, (100, "Cursor.exe".to_string()));
        snap.insert(300, (200, "powershell.exe".to_string()));
        snap.insert(400, (300, "node.exe".to_string()));
        snap.insert(500, (99999, "node.exe".to_string()));

        assert_eq!(
            attribute_spawner(400, &snap, true),
            ("PortDock".to_string(), Some("portdock.exe".to_string()))
        );
        assert_eq!(
            attribute_spawner(400, &snap, false),
            ("Cursor".to_string(), Some("powershell.exe".to_string()))
        );
        assert_eq!(
            attribute_spawner(500, &snap, false),
            ("Mồ côi".to_string(), None)
        );
    }

    #[test]
    fn test_parse_abgr_accent_color() {
        assert_eq!(parse_abgr_accent_color(0xFFB56720), "#2067b5");
    }

    #[test]
    fn test_sanitize_dir_for_quoted_arg() {
        assert_eq!(sanitize_dir_for_quoted_arg(r"C:\"), r"C:\\");
        assert_eq!(sanitize_dir_for_quoted_arg(r"C:\Projects\"), r"C:\Projects");
        assert_eq!(sanitize_dir_for_quoted_arg(r"  C:/R&D/app/ "), r"C:\R&D\app");
    }

    #[test]
    fn test_open_path_native_rejects_regular_file() {
        let exe = std::env::current_exe().unwrap();
        let res = open_path_native(&exe.to_string_lossy());
        assert!(res.is_err());
    }

    #[test]
    fn test_kill_external_rejects_pid_not_listening_on_port() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();

        let mut dummy = Command::new("node")
            .args(["-e", "setInterval(()=>{},60000)"])
            .spawn()
            .expect("node should be installed for test");
        let dummy_pid = dummy.id();

        // Port is owned by current test process, not dummy_pid
        let err = kill_external_process_tree(dummy_pid, port);
        assert!(err.is_err(), "Should reject killing PID not owning the port");
        assert!(
            dummy.try_wait().unwrap().is_none(),
            "Dummy process should remain alive"
        );

        drop(listener);
        let ok = kill_external_process_tree(dummy_pid, port)
            .expect("Should report already freed when port is no longer listening");
        assert!(ok.port_freed);
        assert!(ok.killed_pids.is_empty());

        let _ = dummy.kill();
        let _ = dummy.wait();
    }

    #[test]
    fn test_classify_port_marks_unreadable_system_services_as_system() {
        let elevated_service = ProcInfo {
            pid: 2222,
            ppid: 4,
            name: "postgres.exe".to_string(),
            exe_path: None,
            cwd: None,
            cmdline: None,
            memory_mb: 0.0,
            started_at_ms: None,
        };
        assert_eq!(classify_port(&elevated_service, 5432, false, false), "system");
        assert_eq!(classify_port(&elevated_service, 5432, false, true), "dev");
    }

    #[test]
    fn test_attribute_spawner_prefers_claude_and_codex_over_ide() {
        let mut snap = HashMap::new();
        snap.insert(10, (1, "Code.exe".to_string()));
        snap.insert(20, (10, "powershell.exe".to_string()));
        snap.insert(30, (20, "claude.exe".to_string()));
        snap.insert(40, (30, "node.exe".to_string()));
        snap.insert(50, (20, "codex.exe".to_string()));
        snap.insert(60, (50, "python.exe".to_string()));

        assert_eq!(
            attribute_spawner(40, &snap, false),
            ("Claude Code".to_string(), Some("claude.exe".to_string()))
        );
        assert_eq!(
            attribute_spawner(60, &snap, false),
            ("Codex".to_string(), Some("codex.exe".to_string()))
        );
    }

    #[test]
    fn test_open_url_native_validates_scheme_and_dangerous_chars() {
        assert!(open_url_native("").is_err());
        assert!(open_url_native("file:///C:/Windows/notepad.exe").is_err());
        assert!(open_url_native("http://").is_err());
        assert!(open_url_native("https:///path").is_err());
        assert!(open_url_native("http://localhost:5173 foo").is_err());
        assert!(open_url_native("http://localhost:5173\"calc").is_err());
        assert!(open_url_native("http://localhost:5173\ncalc").is_err());
    }

    #[test]
    fn test_build_fresh_env_block_with_overrides_case_insensitive_and_no_color() {
        let block = build_fresh_env_block_with_overrides(&[
            ("PORTDOCK_CUSTOM".to_string(), "alpha".to_string()),
            ("portdock_custom".to_string(), "beta".to_string()),
            ("NO_COLOR".to_string(), "1".to_string()),
        ]);

        let decoded: Vec<String> = block
            .split(|&u| u == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect();

        let custom_matches: Vec<&String> = decoded
            .iter()
            .filter(|s| s.to_ascii_lowercase().starts_with("portdock_custom="))
            .collect();
        assert_eq!(custom_matches, vec!["portdock_custom=beta"]);
        assert!(decoded.iter().any(|s| s == "NO_COLOR=1"));
        assert!(!decoded
            .iter()
            .any(|s| s.to_ascii_uppercase().starts_with("FORCE_COLOR=")));
        assert!(!decoded
            .iter()
            .any(|s| s.to_ascii_uppercase().starts_with("CLICOLOR_FORCE=")));
    }

    #[test]
    fn test_format_autostart_command_and_startup_approved() {
        let cmd = format_autostart_command(Path::new(r"C:\Program Files\PortDock\PortDock.exe"))
            .expect("valid exe path should format cleanly");
        assert_eq!(
            cmd,
            "\"C:\\Program Files\\PortDock\\PortDock.exe\" --autostart"
        );
        assert!(format_autostart_command(Path::new("")).is_err());
        assert!(format_autostart_command(Path::new("C:\\Bad\"Path\\PortDock.exe")).is_err());

        assert!(is_startup_approved_enabled(&[]));
        assert!(is_startup_approved_enabled(&[0x02, 0x00, 0x00]));
        assert!(is_startup_approved_enabled(&[0x06, 0x00]));
        assert!(!is_startup_approved_enabled(&[0x03, 0x00, 0x00]));
        assert!(!is_startup_approved_enabled(&[0x07, 0x00]));
    }
}
