mod config;
mod job_runner;
mod win_net;
mod win_proc;

use config::{AppConfig, DetectedProject, Project, UiSettings, WorkspaceScanResult};
use job_runner::{lock_or_recover, LogEntry, ProcessManager, StopResult};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, Theme, WindowEvent};

static ID_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_project_id() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = ID_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("proj_{}_{}", now, seq)
}

pub struct AppState {
    pub config: Mutex<AppConfig>,
    pub config_dir: PathBuf,
    pub config_recovered: bool,
    pub config_backup_path: Option<String>,
    pub started_hidden: bool,
    pub last_tray_count: AtomicUsize,
    pub runner: Arc<Mutex<ProcessManager>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrayStartErrorPayload {
    pub project_id: String,
    pub project_name: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManagedRunInfo {
    pub pid: u32,
    pub expected_port: Option<u16>,
    pub detected_port: Option<u16>,
    pub detected_url: Option<String>,
    pub started_at_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LivePort {
    pub port: u16,
    pub pid: u32,
    pub ppid: u32,
    pub process_name: String,
    pub project_name: String,
    pub cwd: Option<String>,
    pub cmdline: Option<String>,
    pub exe_path: Option<String>,
    pub local_addr: String,
    pub protocol: String,
    pub bind_addrs: Vec<String>,
    pub is_lan_exposed: bool,
    pub memory_mb: f64,
    pub started_at_ms: Option<u64>,
    pub spawner: String,
    pub parent_name: Option<String>,
    pub category: String,
    pub source: String,
    pub managed_project_id: Option<String>,
    pub saved_project_id: Option<String>,
    pub saved_project_name: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PortConflict {
    pub port: u16,
    pub pid: u32,
    pub process_name: String,
    pub project_name: String,
    pub spawner: String,
    pub managed_project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanResult {
    pub ports: Vec<LivePort>,
    pub managed_running: HashMap<String, ManagedRunInfo>,
    pub total_ports: usize,
    pub dev_ports: usize,
}

pub fn update_tray_tooltip(app: &AppHandle, active_count: usize) {
    let mut is_en = false;
    if let Some(state) = app.try_state::<AppState>() {
        is_en = lock_or_recover(&state.runner).is_language_en();
        if state.last_tray_count.swap(active_count, Ordering::Relaxed) == active_count {
            return;
        }
    }
    if let Some(tray) = app.tray_by_id("main-tray") {
        let tip = if active_count == 0 {
            if is_en {
                "PortDock — Ready".to_string()
            } else {
                "PortDock — Sẵn sàng".to_string()
            }
        } else if is_en {
            if active_count == 1 {
                "PortDock — 1 project running".to_string()
            } else {
                format!("PortDock — {} projects running", active_count)
            }
        } else {
            format!("PortDock — {} dự án đang chạy", active_count)
        };
        let _ = tray.set_tooltip(Some(&tip));
    }
}

pub fn sync_tray_state(app: &AppHandle) {
    let state = app.state::<AppState>();
    let (active_snap, is_en) = {
        let g = lock_or_recover(&state.runner);
        (g.active_snapshot(), g.is_language_en())
    };
    let projects = lock_or_recover(&state.config).projects.clone();
    let active_count = active_snap.len();

    update_tray_tooltip(app, active_count);

    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };

    let show_label = if is_en { "Open PortDock" } else { "Mở PortDock" };
    let Ok(show_item) = MenuItemBuilder::with_id("show", show_label).build(app) else {
        return;
    };
    let mut builder = MenuBuilder::new(app).item(&show_item);

    if active_count > 0 {
        let mut active_rows: Vec<(String, String, Option<u16>)> = active_snap
            .iter()
            .map(|(id, (_pid, expected_port, detected_port, _detected_url, _started))| {
                let name = projects
                    .iter()
                    .find(|p| &p.id == id)
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| id.clone());
                let port = (*detected_port).or(*expected_port);
                (id.clone(), name, port)
            })
            .collect();
        active_rows.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));

        builder = builder.separator();
        for (id, name, port_opt) in active_rows.into_iter().take(8) {
            let submenu_title = match port_opt {
                Some(port) => format!("{} (:{})", name, port),
                None => name.clone(),
            };
            let mut sub = SubmenuBuilder::new(app, submenu_title);
            let open_label = if is_en {
                "Open in browser"
            } else {
                "Mở trên trình duyệt"
            };
            if let Ok(open_item) =
                MenuItemBuilder::with_id(format!("tray_open::{}", id), open_label).build(app)
            {
                sub = sub.item(&open_item);
            }
            let stop_label = if is_en { "Stop project" } else { "Dừng dự án" };
            if let Ok(stop_item) =
                MenuItemBuilder::with_id(format!("tray_stop::{}", id), stop_label).build(app)
            {
                sub = sub.item(&stop_item);
            }
            if let Ok(built_sub) = sub.build() {
                builder = builder.item(&built_sub);
            }
        }
        if active_count > 8 {
            let more_label = if is_en {
                format!("... (+{} more)", active_count - 8)
            } else {
                format!("... (+{} dự án khác)", active_count - 8)
            };
            if let Ok(more_item) = MenuItemBuilder::with_id("tray_more", more_label)
                .enabled(false)
                .build(app)
            {
                builder = builder.item(&more_item);
            }
        }

        let stop_all_label = if is_en {
            format!("Stop all ({})", active_count)
        } else {
            format!("Dừng tất cả ({})", active_count)
        };
        if let Ok(stop_all_item) = MenuItemBuilder::with_id("stop_all", stop_all_label).build(app) {
            builder = builder.separator().item(&stop_all_item);
        }
    }

    let mut pinned_idle: Vec<Project> = projects
        .iter()
        .filter(|p| p.pinned && !active_snap.contains_key(&p.id))
        .cloned()
        .collect();
    pinned_idle.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    if !pinned_idle.is_empty() {
        let pinned_total = pinned_idle.len();
        builder = builder.separator();
        let pinned_header = if is_en {
            "Pinned — Quick Launch"
        } else {
            "Ghim — Bật nhanh"
        };
        if let Ok(header) = MenuItemBuilder::with_id("tray_pinned_header", pinned_header)
            .enabled(false)
            .build(app)
        {
            builder = builder.item(&header);
        }
        for proj in pinned_idle.into_iter().take(8) {
            let verb = if is_en { "Start" } else { "Bật" };
            let label = match proj.port {
                Some(port) => format!("{} {} (:{})", verb, proj.name, port),
                None => format!("{} {}", verb, proj.name),
            };
            if let Ok(item) =
                MenuItemBuilder::with_id(format!("tray_start::{}", proj.id), label).build(app)
            {
                builder = builder.item(&item);
            }
        }
        if pinned_total > 8 {
            let more_pinned_label = if is_en {
                format!("... (+{} more pinned)", pinned_total - 8)
            } else {
                format!("... (+{} dự án ghim khác)", pinned_total - 8)
            };
            if let Ok(more_pinned) = MenuItemBuilder::with_id("tray_pinned_more", more_pinned_label)
                .enabled(false)
                .build(app)
            {
                builder = builder.item(&more_pinned);
            }
        }
    }

    let quit_label = if is_en {
        "Stop all & Quit"
    } else {
        "Tắt tất cả & Thoát"
    };
    if let Ok(quit_item) = MenuItemBuilder::with_id("quit", quit_label).build(app) {
        builder = builder.separator().item(&quit_item);
    }

    if let Ok(menu) = builder.build() {
        let _ = tray.set_menu(Some(menu));
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(st) = app.try_state::<AppState>() {
        lock_or_recover(&st.runner).set_window_visible(true);
    }
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        let _ = win.emit("window-shown", ());
    }
}

fn find_managed_project_for_pid(
    pid: u32,
    snap: &HashMap<u32, (u32, String)>,
    root_pid_to_project: &HashMap<u32, String>,
) -> Option<String> {
    if let Some(id) = root_pid_to_project.get(&pid) {
        return Some(id.clone());
    }
    let mut current = pid;
    let mut visited = HashSet::from([pid]);
    for _ in 0..16 {
        let Some(&(ppid, _)) = snap.get(&current) else {
            break;
        };
        if ppid == 0 || ppid == 4 || !visited.insert(ppid) {
            break;
        }
        if let Some(id) = root_pid_to_project.get(&ppid) {
            return Some(id.clone());
        }
        current = ppid;
    }
    None
}

#[tauri::command]
async fn scan_ports(
    app: AppHandle,
    state: State<'_, AppState>,
    show_all: bool,
) -> Result<ScanResult, String> {
    let active_snap = lock_or_recover(&state.runner).active_snapshot();
    let projects = lock_or_recover(&state.config).projects.clone();
    let runner_clone = Arc::clone(&state.runner);
    let app_clone = app.clone();

    tauri::async_runtime::spawn_blocking(move || {
        let raw_ports = win_net::list_listening_tcp_ports();
        let total_ports = raw_ports.len();
        let snap = win_proc::snapshot_processes();

        update_tray_tooltip(&app_clone, active_snap.len());

        let mut root_pid_to_project: HashMap<u32, String> = HashMap::new();
        let mut managed_running: HashMap<String, ManagedRunInfo> = HashMap::new();
        for (proj_id, (root_pid, expected_port, detected_port, detected_url, started_at_ms)) in
            active_snap
        {
            root_pid_to_project.insert(root_pid, proj_id.clone());
            managed_running.insert(
                proj_id,
                ManagedRunInfo {
                    pid: root_pid,
                    expected_port,
                    detected_port,
                    detected_url,
                    started_at_ms,
                },
            );
        }

        let mut pid_details_cache: HashMap<u32, win_proc::ProcInfo> = HashMap::new();
        let mut all_enriched = Vec::with_capacity(raw_ports.len());
        let mut dev_ports = 0usize;
        let mut tcp_candidates: HashMap<String, Vec<(u16, String)>> = HashMap::new();

        for raw in raw_ports {
            let managed_project_id =
                find_managed_project_for_pid(raw.pid, &snap, &root_pid_to_project);

            if !show_all && managed_project_id.is_none() {
                let snap_name = snap.get(&raw.pid).map(|(_, n)| n.as_str()).unwrap_or("");
                if raw.pid == 0
                    || raw.pid == 4
                    || win_proc::is_known_system_proc_name(snap_name)
                    || (projects.is_empty() && raw.port >= 49152)
                {
                    continue;
                }
            }

            let info = pid_details_cache
                .entry(raw.pid)
                .or_insert_with(|| {
                    let (ppid, name) = snap
                        .get(&raw.pid)
                        .cloned()
                        .unwrap_or((0, String::new()));
                    win_proc::read_process_details(raw.pid, ppid, name)
                })
                .clone();

            let saved_match = if let Some(ref mid) = managed_project_id {
                projects.iter().find(|p| &p.id == mid)
            } else if let Some(ref cwd) = info.cwd {
                let cwd_key = win_proc::normalize_path_key(cwd);
                let mut cwd_matches = projects
                    .iter()
                    .filter(|p| win_proc::normalize_path_key(&p.path) == cwd_key)
                    .collect::<Vec<_>>();
                if cwd_matches.len() > 1 {
                    cwd_matches
                        .iter()
                        .copied()
                        .find(|p| p.port == Some(raw.port))
                        .or_else(|| cwd_matches.iter().copied().find(|p| p.port.is_none()))
                } else {
                    cwd_matches.pop()
                }
            } else {
                None
            };

            let is_managed = managed_project_id.is_some();
            let matched_project = saved_match.is_some();
            let category = win_proc::classify_port(&info, raw.port, is_managed, matched_project);
            if category == "dev" {
                dev_ports += 1;
            }

            if !show_all && category != "dev" {
                continue;
            }

            let project_name = if let Some(proj) = saved_match {
                proj.name.clone()
            } else {
                win_proc::derive_project_name(
                    info.cwd.as_deref(),
                    info.cmdline.as_deref(),
                    &info.name,
                )
            };

            let (spawner, parent_name) = win_proc::attribute_spawner(raw.pid, &snap, is_managed);
            let url = win_net::preferred_url(raw.port, &raw.local_addr);

            if let Some(ref mid) = managed_project_id {
                tcp_candidates
                    .entry(mid.clone())
                    .or_default()
                    .push((raw.port, url.clone()));
            }

            all_enriched.push(LivePort {
                port: raw.port,
                pid: raw.pid,
                ppid: info.ppid,
                process_name: info.name,
                project_name,
                cwd: info.cwd,
                cmdline: info.cmdline,
                exe_path: info.exe_path,
                local_addr: raw.local_addr,
                protocol: raw.protocol,
                bind_addrs: raw.bind_addrs,
                is_lan_exposed: raw.is_lan_exposed,
                memory_mb: info.memory_mb,
                started_at_ms: info.started_at_ms,
                spawner,
                parent_name,
                category: category.to_string(),
                source: if is_managed {
                    "managed".to_string()
                } else {
                    "external".to_string()
                },
                managed_project_id,
                saved_project_id: saved_match.map(|p| p.id.clone()),
                saved_project_name: saved_match.map(|p| p.name.clone()),
                url,
            });
        }

        if !tcp_candidates.is_empty() {
            let mut picked_tcp: Vec<(String, u16, String)> = Vec::new();
            for (mid, candidates) in tcp_candidates {
                let expected = managed_running.get(&mid).and_then(|r| r.expected_port);
                let picked = expected
                    .and_then(|ep| candidates.iter().find(|(p, _)| *p == ep))
                    .or_else(|| candidates.iter().find(|(p, _)| *p < 49152))
                    .or_else(|| candidates.first())
                    .cloned();
                if let Some((port, url)) = picked {
                    picked_tcp.push((mid, port, url));
                }
            }

            let mut resolved_urls: Vec<(String, u16, String)> = Vec::with_capacity(picked_tcp.len());
            let tray_changed = {
                let mut guard = lock_or_recover(&runner_clone);
                let mut changed = false;
                for (mid, port, url) in picked_tcp {
                    let (c, resolved_url) = guard.sync_tcp_detected_port(&mid, port, url);
                    if c {
                        changed = true;
                    }
                    resolved_urls.push((mid, port, resolved_url));
                }
                changed
            };

            for (mid, port, resolved_url) in resolved_urls {
                if let Some(run_info) = managed_running.get_mut(&mid) {
                    run_info.detected_port = Some(port);
                    run_info.detected_url = Some(resolved_url.clone());
                }
                for lp in &mut all_enriched {
                    if lp.managed_project_id.as_deref() == Some(mid.as_str()) && lp.port == port {
                        lp.url = resolved_url.clone();
                    }
                }
            }

            if tray_changed {
                sync_tray_state(&app_clone);
            }
        }

        ScanResult {
            ports: all_enriched,
            managed_running,
            total_ports,
            dev_ports,
        }
    })
    .await
    .map_err(|e| format!("Lỗi quét cổng: {}", e))
}

#[tauri::command]
async fn check_port_conflict(
    state: State<'_, AppState>,
    port: u16,
) -> Result<Option<PortConflict>, String> {
    let active_snap = lock_or_recover(&state.runner).active_snapshot();

    tauri::async_runtime::spawn_blocking(move || {
        let listeners = win_net::list_listening_tcp_ports();
        let Some(hit) = listeners.into_iter().find(|p| p.port == port) else {
            return None;
        };

        let snap = win_proc::snapshot_processes();
        let (ppid, name) = snap.get(&hit.pid).cloned().unwrap_or((0, String::new()));
        let info = win_proc::read_process_details(hit.pid, ppid, name);

        let mut root_pid_to_project: HashMap<u32, String> = HashMap::new();
        for (proj_id, (root_pid, _, _, _, _)) in active_snap {
            root_pid_to_project.insert(root_pid, proj_id);
        }
        let managed_project_id =
            find_managed_project_for_pid(hit.pid, &snap, &root_pid_to_project);
        let is_managed = managed_project_id.is_some();
        let (spawner, _) = win_proc::attribute_spawner(hit.pid, &snap, is_managed);
        let project_name =
            win_proc::derive_project_name(info.cwd.as_deref(), info.cmdline.as_deref(), &info.name);

        Some(PortConflict {
            port,
            pid: hit.pid,
            process_name: info.name,
            project_name,
            spawner,
            managed_project_id,
        })
    })
    .await
    .map_err(|e| format!("Lỗi kiểm tra xung đột cổng: {}", e))
}

#[tauri::command]
async fn kill_port(
    app: AppHandle,
    state: State<'_, AppState>,
    pid: u32,
    port: u16,
    managed_project_id: Option<String>,
) -> Result<win_proc::KillResult, String> {
    let runner = Arc::clone(&state.runner);
    let is_en = lock_or_recover(&runner).is_language_en();

    tauri::async_runtime::spawn_blocking(move || {
        if let Some(proj_id) = managed_project_id {
            let is_managed_now = lock_or_recover(&runner).is_running(&proj_id);
            if is_managed_now {
                let stop_res = job_runner::stop_project(&runner, Some(&app), &proj_id)?;
                sync_tray_state(&app);
                return Ok(win_proc::KillResult {
                    killed_pids: vec![pid],
                    port_freed: stop_res.port_freed,
                    message: stop_res.message,
                });
            }
        }
        let mut res = win_proc::kill_external_process_tree(pid, port)?;
        if is_en {
            res.message = if res.port_freed {
                format!(
                    "Stopped {} process(es) and freed port :{}.",
                    res.killed_pids.len(),
                    port
                )
            } else {
                format!(
                    "Sent stop signal to {} process(es), but port :{} is still busy.",
                    res.killed_pids.len(),
                    port
                )
            };
        }
        sync_tray_state(&app);
        Ok(res)
    })
    .await
    .map_err(|e| {
        if is_en {
            format!("Failed to stop process: {}", e)
        } else {
            format!("Lỗi tắt tiến trình: {}", e)
        }
    })?
}

#[derive(Debug, Clone, Serialize)]
pub struct AppInfo {
    pub version: String,
    pub config_path: String,
    pub accent_color: Option<String>,
    pub config_recovered: bool,
    pub config_backup_path: Option<String>,
    pub started_hidden: bool,
}

fn apply_window_appearance(app: &AppHandle, settings: &UiSettings) {
    if let Some(win) = app.get_webview_window("main") {
        let win_theme = match settings.theme.as_str() {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        };
        let _ = win.set_theme(win_theme);
        let _ = win.set_always_on_top(settings.always_on_top);
    }
}

#[tauri::command]
fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_path: config::config_file_path(&state.config_dir)
            .to_string_lossy()
            .into_owned(),
        accent_color: win_proc::get_system_accent_color(),
        config_recovered: state.config_recovered,
        config_backup_path: state.config_backup_path.clone(),
        started_hidden: state.started_hidden,
    }
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    lock_or_recover(&state.config).clone()
}

#[derive(Debug, Clone, Serialize)]
pub struct BatchUpsertResult {
    pub projects: Vec<Project>,
    pub added_count: usize,
}

#[tauri::command]
fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    mut settings: UiSettings,
) -> Result<UiSettings, String> {
    config::sanitize_settings(&mut settings);
    let (prev_launch, prev_lang) = {
        let cfg = lock_or_recover(&state.config);
        (cfg.settings.launch_at_login, cfg.settings.language.clone())
    };
    let launch_changed = settings.launch_at_login != prev_launch;
    if launch_changed {
        win_proc::set_launch_at_login_enabled(settings.launch_at_login)?;
    }

    let mut cfg = lock_or_recover(&state.config);
    let mut next_cfg = cfg.clone();
    next_cfg.settings = settings.clone();
    if let Err(err) = config::save_config(&state.config_dir, &next_cfg) {
        if launch_changed {
            let _ = win_proc::set_launch_at_login_enabled(prev_launch);
        }
        return Err(err);
    }
    *cfg = next_cfg;
    drop(cfg);

    let is_en = settings.language == "en";
    lock_or_recover(&state.runner).set_language_en(is_en);
    if settings.language != prev_lang {
        state.last_tray_count.store(usize::MAX, Ordering::Relaxed);
        sync_tray_state(&app);
    }

    apply_window_appearance(&app, &settings);
    Ok(settings)
}

#[tauri::command]
fn upsert_project(
    app: AppHandle,
    state: State<'_, AppState>,
    mut project: Project,
) -> Result<Vec<Project>, String> {
    let is_en = lock_or_recover(&state.runner).is_language_en();
    project.name = project.name.trim().to_string();
    project.path = project.path.trim().to_string();
    project.command = project.command.trim().to_string();
    project.env = project.env.replace("\r\n", "\n").trim().to_string();

    if project.name.is_empty() {
        return Err(if is_en {
            "Project name cannot be empty.".to_string()
        } else {
            "Tên dự án không được để trống.".to_string()
        });
    }
    if project.path.is_empty() {
        return Err(if is_en {
            "Project directory cannot be empty.".to_string()
        } else {
            "Thư mục dự án không được để trống.".to_string()
        });
    }
    if !std::path::Path::new(&project.path).is_dir() {
        return Err(if is_en {
            format!("Project directory does not exist: {}", project.path)
        } else {
            format!("Thư mục dự án không tồn tại: {}", project.path)
        });
    }
    if project.command.is_empty() {
        return Err(if is_en {
            "Launch command cannot be empty.".to_string()
        } else {
            "Lệnh chạy dự án không được để trống.".to_string()
        });
    }
    if project.port == Some(0) {
        return Err(if is_en {
            "Port must be an integer between 1 and 65535.".to_string()
        } else {
            "Port phải là số nguyên trong khoảng 1–65535.".to_string()
        });
    }
    config::parse_env_overrides_localized(&project.env, is_en)?;

    if project.id.trim().is_empty() {
        project.id = next_project_id();
    }

    let mut cfg = lock_or_recover(&state.config);
    let mut next_cfg = cfg.clone();
    if let Some(existing) = next_cfg.projects.iter_mut().find(|p| p.id == project.id) {
        *existing = project;
    } else {
        next_cfg.projects.push(project);
    }
    config::save_config(&state.config_dir, &next_cfg)?;
    let list = next_cfg.projects.clone();
    *cfg = next_cfg;
    drop(cfg);
    sync_tray_state(&app);
    Ok(list)
}

#[tauri::command]
fn upsert_projects_batch(
    app: AppHandle,
    state: State<'_, AppState>,
    projects: Vec<Project>,
) -> Result<BatchUpsertResult, String> {
    let mut cfg = lock_or_recover(&state.config);
    let mut next_cfg = cfg.clone();
    let mut existing_paths: HashSet<String> = next_cfg
        .projects
        .iter()
        .map(|p| win_proc::normalize_path_key(&p.path))
        .collect();

    let mut added_count = 0usize;
    for mut project in projects {
        project.name = project.name.trim().to_string();
        project.path = project.path.trim().to_string();
        project.command = project.command.trim().to_string();
        project.env = project.env.replace("\r\n", "\n").trim().to_string();
        if project.name.is_empty()
            || project.path.is_empty()
            || project.command.is_empty()
            || project.port == Some(0)
            || !std::path::Path::new(&project.path).is_dir()
            || config::parse_env_overrides(&project.env).is_err()
        {
            continue;
        }
        let norm = win_proc::normalize_path_key(&project.path);
        if !existing_paths.insert(norm) {
            continue;
        }
        if project.id.trim().is_empty() {
            project.id = next_project_id();
        }
        next_cfg.projects.push(project);
        added_count += 1;
    }

    config::save_config(&state.config_dir, &next_cfg)?;
    let list = next_cfg.projects.clone();
    *cfg = next_cfg;
    drop(cfg);
    sync_tray_state(&app);
    Ok(BatchUpsertResult {
        projects: list,
        added_count,
    })
}

#[tauri::command]
async fn delete_project(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<Project>, String> {
    let runner = Arc::clone(&state.runner);
    let (is_running, is_starting, is_en) = {
        let g = lock_or_recover(&runner);
        let running = g.is_running(&id);
        let starting = !running && g.is_running_or_starting(&id);
        (running, starting, g.is_language_en())
    };
    if is_starting {
        return Err(if is_en {
            "Project is starting, please wait a moment before deleting.".to_string()
        } else {
            "Dự án đang khởi động, vui lòng đợi giây lát trước khi xóa.".to_string()
        });
    }
    if is_running {
        let app_c = app.clone();
        let id_c = id.clone();
        let runner_c = Arc::clone(&runner);
        let _ = tauri::async_runtime::spawn_blocking(move || {
            job_runner::stop_project(&runner_c, Some(&app_c), &id_c)
        })
        .await;
    }

    let list = {
        let mut cfg = lock_or_recover(&state.config);
        let mut next_cfg = cfg.clone();
        next_cfg.projects.retain(|p| p.id != id);
        config::save_config(&state.config_dir, &next_cfg)?;
        let list = next_cfg.projects.clone();
        *cfg = next_cfg;
        list
    };
    lock_or_recover(&state.runner).remove_project_logs(&id);
    sync_tray_state(&app);
    Ok(list)
}

#[tauri::command]
fn toggle_project_pin(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<Project>, String> {
    let is_en = lock_or_recover(&state.runner).is_language_en();
    let mut cfg = lock_or_recover(&state.config);
    let mut next_cfg = cfg.clone();
    let Some(proj) = next_cfg.projects.iter_mut().find(|p| p.id == id) else {
        return Err(if is_en {
            "Project not found.".to_string()
        } else {
            "Không tìm thấy dự án.".to_string()
        });
    };
    proj.pinned = !proj.pinned;
    config::save_config(&state.config_dir, &next_cfg)?;
    let list = next_cfg.projects.clone();
    *cfg = next_cfg;
    drop(cfg);
    sync_tray_state(&app);
    Ok(list)
}

fn spawn_project_blocking(
    app: &AppHandle,
    runner: &Arc<Mutex<ProcessManager>>,
    project: Project,
    global_auto_open: bool,
    active_snap: &HashMap<String, (u32, Option<u16>, Option<u16>, Option<String>, u64)>,
    kill_conflict: bool,
) -> Result<u32, String> {
    if kill_conflict {
        if let Some(port) = project.port {
            let self_pid = std::process::id();
            let listeners: Vec<win_net::RawListeningPort> = win_net::list_listening_tcp_ports()
                .into_iter()
                .filter(|p| p.port == port)
                .collect();
            if !listeners.is_empty() {
                let snap = win_proc::snapshot_processes();
                let mut root_pid_to_project: HashMap<u32, String> = HashMap::new();
                for (pid_k, (root_pid, _, _, _, _)) in active_snap {
                    root_pid_to_project.insert(*root_pid, pid_k.clone());
                }
                let mut handled_pids = HashSet::new();
                let mut stopped_managed = HashSet::new();
                for occ in listeners {
                    if occ.pid == 0
                        || occ.pid == 4
                        || occ.pid == self_pid
                        || !handled_pids.insert(occ.pid)
                    {
                        continue;
                    }
                    if let Some(other_id) =
                        find_managed_project_for_pid(occ.pid, &snap, &root_pid_to_project)
                    {
                        if other_id != project.id && stopped_managed.insert(other_id.clone()) {
                            let _ = job_runner::stop_project(runner, Some(app), &other_id)?;
                        }
                    } else {
                        let _ = win_proc::kill_external_process_tree(occ.pid, port)?;
                    }
                }
            }
        }
    }

    let is_en = lock_or_recover(runner).is_language_en();
    let env_overrides = config::parse_env_overrides_localized(&project.env, is_en)?;

    let pid = job_runner::spawn_project(
        runner,
        Some(app.clone()),
        project.id.clone(),
        project.command.clone(),
        project.path.clone(),
        project.port,
        &env_overrides,
    )?;

    if project.auto_open || global_auto_open {
        let runner_clone = Arc::clone(runner);
        let app_c = app.clone();
        let proj_id = project.id.clone();
        let expected_port = project.port;
        std::thread::spawn(move || {
            for tick in 0..60 {
                let (still_alive, detected_url) = {
                    let guard = lock_or_recover(&runner_clone);
                    (
                        guard.is_pid_running(&proj_id, pid),
                        guard.get_detected_url(&proj_id),
                    )
                };
                if !still_alive {
                    return;
                }
                if let Some(url) = detected_url {
                    let _ = win_proc::open_url_native(&url);
                    return;
                }
                let snap = win_proc::snapshot_processes();
                let own_pids = win_proc::collect_subtree_pids(pid, &snap);
                let own_ports = win_net::find_ports_for_pids(&own_pids);
                let target = expected_port
                    .and_then(|ep| own_ports.iter().find(|p| p.port == ep))
                    .or_else(|| {
                        if expected_port.is_none() || tick >= 20 {
                            own_ports.iter().find(|p| p.port < 49152)
                        } else {
                            None
                        }
                    });
                if let Some(lp) = target {
                    let url = win_net::preferred_url(lp.port, &lp.local_addr);
                    let (changed, resolved_url) = lock_or_recover(&runner_clone)
                        .sync_tcp_detected_port(&proj_id, lp.port, url);
                    if changed {
                        sync_tray_state(&app_c);
                    }
                    let _ = win_proc::open_url_native(&resolved_url);
                    return;
                }
                let sleep_ms = if tick < 20 { 250 } else { 750 };
                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
    }

    Ok(pid)
}

#[tauri::command]
async fn start_project(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    kill_conflict: Option<bool>,
) -> Result<u32, String> {
    let is_en = lock_or_recover(&state.runner).is_language_en();
    let (project, global_auto_open) = {
        let cfg = lock_or_recover(&state.config);
        let proj = cfg
            .projects
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| {
                if is_en {
                    "Project not found.".to_string()
                } else {
                    "Không tìm thấy dự án.".to_string()
                }
            })?;
        (proj, cfg.settings.auto_open_browser)
    };
    let runner = Arc::clone(&state.runner);
    let active_snap = lock_or_recover(&runner).active_snapshot();
    let do_kill = kill_conflict.unwrap_or(false);

    tauri::async_runtime::spawn_blocking(move || {
        spawn_project_blocking(
            &app,
            &runner,
            project,
            global_auto_open,
            &active_snap,
            do_kill,
        )
    })
    .await
    .map_err(|e| {
        if is_en {
            format!("Failed to start project: {}", e)
        } else {
            format!("Lỗi khởi chạy dự án: {}", e)
        }
    })?
}

#[tauri::command]
async fn stop_project(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<StopResult, String> {
    let runner = Arc::clone(&state.runner);
    let is_en = lock_or_recover(&runner).is_language_en();
    tauri::async_runtime::spawn_blocking(move || job_runner::stop_project(&runner, Some(&app), &id))
        .await
        .map_err(|e| {
            if is_en {
                format!("Failed to stop project: {}", e)
            } else {
                format!("Lỗi dừng dự án: {}", e)
            }
        })?
}

#[tauri::command]
async fn restart_project(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<u32, String> {
    let is_en = lock_or_recover(&state.runner).is_language_en();
    let (project, global_auto_open) = {
        let cfg = lock_or_recover(&state.config);
        let proj = cfg
            .projects
            .iter()
            .find(|p| p.id == id)
            .cloned()
            .ok_or_else(|| {
                if is_en {
                    "Project not found.".to_string()
                } else {
                    "Không tìm thấy dự án.".to_string()
                }
            })?;
        (proj, cfg.settings.auto_open_browser)
    };
    let runner = Arc::clone(&state.runner);

    tauri::async_runtime::spawn_blocking(move || {
        if lock_or_recover(&runner).is_running(&id) {
            let _ = job_runner::stop_project(&runner, Some(&app), &id)?;
            std::thread::sleep(Duration::from_millis(150));
        }
        let active_snap = lock_or_recover(&runner).active_snapshot();
        spawn_project_blocking(
            &app,
            &runner,
            project,
            global_auto_open,
            &active_snap,
            false,
        )
    })
    .await
    .map_err(|e| {
        if is_en {
            format!("Failed to restart project: {}", e)
        } else {
            format!("Lỗi khởi động lại: {}", e)
        }
    })?
}

#[tauri::command]
async fn stop_all_projects(app: AppHandle, state: State<'_, AppState>) -> Result<usize, String> {
    let runner = Arc::clone(&state.runner);
    let is_en = lock_or_recover(&runner).is_language_en();
    tauri::async_runtime::spawn_blocking(move || job_runner::stop_all(&runner, Some(&app), true))
        .await
        .map_err(|e| {
            if is_en {
                format!("Failed to stop all projects: {}", e)
            } else {
                format!("Lỗi dừng tất cả: {}", e)
            }
        })
}

#[tauri::command]
fn get_project_logs(
    state: State<'_, AppState>,
    id: String,
    subscribe: Option<bool>,
) -> Vec<LogEntry> {
    lock_or_recover(&state.runner).get_logs_and_subscribe(&id, subscribe.unwrap_or(false))
}

#[tauri::command]
fn set_active_log_project(state: State<'_, AppState>, id: Option<String>) {
    lock_or_recover(&state.runner).set_active_log_target(id);
}

#[tauri::command]
fn clear_project_logs(state: State<'_, AppState>, id: String) {
    lock_or_recover(&state.runner).clear_logs(&id);
}

#[tauri::command]
async fn detect_project(folder: String) -> Result<DetectedProject, String> {
    tauri::async_runtime::spawn_blocking(move || config::detect_project_in_folder(&folder))
        .await
        .map_err(|e| format!("Lỗi nhận diện dự án: {}", e))?
}

#[tauri::command]
async fn scan_workspace_projects(
    state: State<'_, AppState>,
    root_dir: String,
) -> Result<WorkspaceScanResult, String> {
    let existing_paths: HashSet<String> = {
        let cfg = lock_or_recover(&state.config);
        cfg.projects
            .iter()
            .map(|p| win_proc::normalize_path_key(&p.path))
            .collect()
    };

    tauri::async_runtime::spawn_blocking(move || {
        config::scan_workspace_projects(&root_dir, &existing_paths)
    })
    .await
    .map_err(|e| format!("Lỗi quét thư mục: {}", e))?
}

#[tauri::command]
async fn pick_folder(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let is_en = lock_or_recover(&state.runner).is_language_en();
    let main_win = app.get_webview_window("main");
    let title = if is_en {
        "Select web project folder"
    } else {
        "Chọn thư mục dự án web"
    };
    tauri::async_runtime::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some(ref win) = main_win {
            dialog = dialog.set_parent(win);
        }
        dialog
            .pick_folder()
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| {
        if is_en {
            format!("Failed to open folder picker: {}", e)
        } else {
            format!("Lỗi mở hộp thoại chọn thư mục: {}", e)
        }
    })
}

#[tauri::command]
fn open_config_dir(state: State<'_, AppState>) -> Result<(), String> {
    win_proc::open_path_native(&state.config_dir.to_string_lossy())
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    win_proc::open_url_native(&url)
}

#[tauri::command]
fn open_folder(path: String) -> Result<(), String> {
    win_proc::open_path_native(&path)
}

#[tauri::command]
async fn open_terminal(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || win_proc::open_terminal_native(&path))
        .await
        .map_err(|e| format!("Lỗi mở Terminal: {}", e))?
}

#[tauri::command]
async fn open_in_editor(state: State<'_, AppState>, path: String) -> Result<(), String> {
    let preferred_editor = lock_or_recover(&state.config)
        .settings
        .preferred_editor
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        win_proc::open_editor_native(&path, &preferred_editor)
    })
    .await
    .map_err(|e| format!("Lỗi mở trình soạn thảo: {}", e))?
}

#[tauri::command]
async fn quit_and_stop_all(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let runner = Arc::clone(&state.runner);
    let _ = tauri::async_runtime::spawn_blocking(move || {
        job_runner::stop_all(&runner, None, false);
    })
    .await;
    app.exit(0);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }));
    }

    let app = builder
        .setup(|app| {
            let launched_autostart = std::env::args().any(|a| a == "--autostart");
            let cfg_dir = config::resolve_config_dir(app.handle())
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
            let mut loaded = config::load_config_with_status(&cfg_dir);
            loaded.config.settings.launch_at_login = win_proc::is_launch_at_login_enabled();
            apply_window_appearance(app.handle(), &loaded.config.settings);

            let runner = Arc::new(Mutex::new(ProcessManager::new()));
            let is_en = loaded.config.settings.language == "en";
            lock_or_recover(&runner).set_language_en(is_en);
            if launched_autostart {
                lock_or_recover(&runner).set_window_visible(false);
            }

            app.manage(AppState {
                config: Mutex::new(loaded.config),
                config_dir: cfg_dir,
                config_recovered: loaded.recovered_from_corrupt,
                config_backup_path: loaded.backup_path,
                started_hidden: launched_autostart,
                last_tray_count: AtomicUsize::new(usize::MAX),
                runner,
            });

            let show_item = MenuItemBuilder::with_id(
                "show",
                if is_en { "Open PortDock" } else { "Mở PortDock" },
            )
            .build(app)?;
            let quit_item = MenuItemBuilder::with_id(
                "quit",
                if is_en {
                    "Stop all & Quit"
                } else {
                    "Tắt tất cả & Thoát"
                },
            )
            .build(app)?;

            let tray_menu = MenuBuilder::new(app)
                .item(&show_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let mut tray_builder = TrayIconBuilder::with_id("main-tray")
                .menu(&tray_menu)
                .tooltip(if is_en {
                    "PortDock — Ready"
                } else {
                    "PortDock — Sẵn sàng"
                })
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let event_id = event.id().as_ref().to_string();
                    if event_id == "show" {
                        show_main_window(app);
                    } else if event_id == "stop_all" {
                        let state = app.state::<AppState>();
                        let runner = Arc::clone(&state.runner);
                        let app_c = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            job_runner::stop_all(&runner, Some(&app_c), true);
                        });
                    } else if event_id == "quit" {
                        let state = app.state::<AppState>();
                        let runner = Arc::clone(&state.runner);
                        let app_c = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            job_runner::stop_all(&runner, None, false);
                            app_c.exit(0);
                        });
                    } else if let Some(proj_id) = event_id.strip_prefix("tray_open::") {
                        let proj_id = proj_id.to_string();
                        let state = app.state::<AppState>();
                        let runner = Arc::clone(&state.runner);
                        let config_projects = lock_or_recover(&state.config).projects.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            let snap = lock_or_recover(&runner).active_snapshot();
                            let Some(&(root_pid, expected_port, detected_port, ref detected_url, _)) =
                                snap.get(&proj_id)
                            else {
                                return;
                            };
                            if let Some(u) = detected_url {
                                let _ = win_proc::open_url_native(u);
                                return;
                            }
                            let fallback_port = detected_port.or(expected_port).or_else(|| {
                                config_projects
                                    .iter()
                                    .find(|p| p.id == proj_id)
                                    .and_then(|p| p.port)
                            });
                            if let Some(p) = fallback_port {
                                let _ = win_proc::open_url_native(&format!("http://localhost:{}", p));
                                return;
                            }
                            let p_snap = win_proc::snapshot_processes();
                            let subtree = win_proc::collect_subtree_pids(root_pid, &p_snap);
                            if let Some(lp) = win_net::find_ports_for_pids(&subtree).first() {
                                let _ = win_proc::open_url_native(&win_net::preferred_url(
                                    lp.port,
                                    &lp.local_addr,
                                ));
                            }
                        });
                    } else if let Some(proj_id) = event_id.strip_prefix("tray_stop::") {
                        let proj_id = proj_id.to_string();
                        let state = app.state::<AppState>();
                        let runner = Arc::clone(&state.runner);
                        let app_c = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            let _ = job_runner::stop_project(&runner, Some(&app_c), &proj_id);
                        });
                    } else if let Some(proj_id) = event_id.strip_prefix("tray_start::") {
                        let proj_id = proj_id.to_string();
                        let state = app.state::<AppState>();
                        let (project_opt, global_auto_open) = {
                            let cfg = lock_or_recover(&state.config);
                            (
                                cfg.projects.iter().find(|p| p.id == proj_id).cloned(),
                                cfg.settings.auto_open_browser,
                            )
                        };
                        let Some(project) = project_opt else {
                            return;
                        };
                        let runner = Arc::clone(&state.runner);
                        let app_c = app.clone();
                        tauri::async_runtime::spawn_blocking(move || {
                            if lock_or_recover(&runner).is_running_or_starting(&proj_id) {
                                return;
                            }
                            if let Some(port) = project.port {
                                let has_conflict = win_net::list_listening_tcp_ports()
                                    .into_iter()
                                    .any(|p| p.port == port);
                                if has_conflict {
                                    show_main_window(&app_c);
                                    let _ = app_c.emit("tray-start-conflict", proj_id.clone());
                                    return;
                                }
                            }
                            let active_snap = lock_or_recover(&runner).active_snapshot();
                            if let Err(err) = spawn_project_blocking(
                                &app_c,
                                &runner,
                                project.clone(),
                                global_auto_open,
                                &active_snap,
                                false,
                            ) {
                                show_main_window(&app_c);
                                let _ = app_c.emit(
                                    "tray-start-error",
                                    TrayStartErrorPayload {
                                        project_id: project.id,
                                        project_name: project.name,
                                        message: err,
                                    },
                                );
                            }
                        });
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon().cloned() {
                tray_builder = tray_builder.icon(icon);
            }

            tray_builder.build(app)?;
            sync_tray_state(app.handle());

            if !launched_autostart {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let app_handle = window.app_handle().clone();
                let state = app_handle.state::<AppState>();
                let close_action = lock_or_recover(&state.config).settings.close_action.clone();
                if close_action == "quit" {
                    let has_active = !lock_or_recover(&state.runner).active_snapshot().is_empty();
                    if has_active {
                        show_main_window(&app_handle);
                        let _ = window.emit("close-confirm-quit", ());
                    } else {
                        app_handle.exit(0);
                    }
                } else {
                    lock_or_recover(&state.runner).set_window_visible(false);
                    let _ = window.hide();
                    let _ = window.emit("window-hidden", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            scan_ports,
            check_port_conflict,
            kill_port,
            get_app_info,
            get_config,
            save_settings,
            upsert_project,
            upsert_projects_batch,
            delete_project,
            toggle_project_pin,
            start_project,
            stop_project,
            restart_project,
            stop_all_projects,
            get_project_logs,
            set_active_log_project,
            clear_project_logs,
            detect_project,
            scan_workspace_projects,
            pick_folder,
            open_config_dir,
            open_url,
            open_folder,
            open_terminal,
            open_in_editor,
            quit_and_stop_all,
        ])
        .build(tauri::generate_context!())
        .expect("error while building PortDock");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            job_runner::stop_all(&state.runner, None, false);
        }
    });
}
