use crate::win_proc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: String,
    pub command: String,
    pub port: Option<u16>,
    pub stack: String,
    pub auto_open: bool,
    pub notes: String,
    pub env: String,
    pub pinned: bool,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            path: String::new(),
            command: String::new(),
            port: None,
            stack: String::new(),
            auto_open: false,
            notes: String::new(),
            env: String::new(),
            pinned: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    pub language: String,
    pub theme: String,
    pub always_on_top: bool,
    pub scan_interval_ms: u64,
    pub confirm_external_kill: bool,
    pub auto_open_browser: bool,
    pub close_action: String,
    pub launch_at_login: bool,
    pub preferred_editor: String,
    pub radar_sort: String,
    pub projects_sort: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            language: "vi".to_string(),
            theme: "system".to_string(),
            always_on_top: false,
            scan_interval_ms: 1500,
            confirm_external_kill: true,
            auto_open_browser: false,
            close_action: "tray".to_string(),
            launch_at_login: false,
            preferred_editor: "auto".to_string(),
            radar_sort: "default".to_string(),
            projects_sort: "running-first".to_string(),
        }
    }
}

pub fn parse_env_overrides_localized(
    raw: &str,
    is_en: bool,
) -> Result<Vec<(String, String)>, String> {
    let mut entries: Vec<(String, String)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let line_no = idx + 1;
        let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cleaned = if let Some(rest) = trimmed.strip_prefix("export") {
            if rest.starts_with(|c: char| c.is_ascii_whitespace()) {
                rest.trim_start()
            } else {
                trimmed
            }
        } else {
            trimmed
        };
        let Some((key_raw, val_raw)) = cleaned.split_once('=') else {
            return Err(if is_en {
                format!("Env line {} is missing '='.", line_no)
            } else {
                format!("Dòng {} biến môi trường thiếu dấu '='.", line_no)
            });
        };
        let key = key_raw.trim();
        if key.is_empty() {
            return Err(if is_en {
                format!("Env line {} is missing variable name before '='.", line_no)
            } else {
                format!(
                    "Dòng {} biến môi trường thiếu tên biến trước dấu '='.",
                    line_no
                )
            });
        }
        if key
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '=' || c == '\0')
        {
            return Err(if is_en {
                format!("Env line {} has invalid variable name \"{}\".", line_no, key)
            } else {
                format!(
                    "Dòng {} tên biến môi trường \"{}\" không hợp lệ.",
                    line_no, key
                )
            });
        }
        let val_trimmed = val_raw.trim();
        if val_trimmed.contains('\0') {
            return Err(if is_en {
                format!("Env line {} value for \"{}\" contains invalid character.", line_no, key)
            } else {
                format!(
                    "Dòng {} giá trị biến \"{}\" chứa ký tự không hợp lệ.",
                    line_no, key
                )
            });
        }
        let val = if val_trimmed.len() >= 2
            && ((val_trimmed.starts_with('"') && val_trimmed.ends_with('"'))
                || (val_trimmed.starts_with('\'') && val_trimmed.ends_with('\'')))
        {
            &val_trimmed[1..val_trimmed.len() - 1]
        } else {
            val_trimmed
        };
        entries.retain(|(ek, _)| !ek.eq_ignore_ascii_case(key));
        entries.push((key.to_string(), val.to_string()));
    }
    Ok(entries)
}

#[allow(dead_code)]
pub fn parse_env_overrides(raw: &str) -> Result<Vec<(String, String)>, String> {
    parse_env_overrides_localized(raw, false)
}

pub fn sanitize_settings(settings: &mut UiSettings) {
    if !matches!(settings.language.as_str(), "vi" | "en") {
        settings.language = "vi".to_string();
    }
    if !matches!(settings.theme.as_str(), "system" | "light" | "dark") {
        settings.theme = "system".to_string();
    }
    if settings.scan_interval_ms == 0 {
        settings.scan_interval_ms = 1500;
    } else {
        settings.scan_interval_ms = settings.scan_interval_ms.clamp(500, 60_000);
    }
    if !matches!(settings.close_action.as_str(), "tray" | "quit") {
        settings.close_action = "tray".to_string();
    }
    if !matches!(
        settings.preferred_editor.as_str(),
        "auto" | "vscode" | "cursor" | "windsurf" | "antigravity"
    ) {
        settings.preferred_editor = "auto".to_string();
    }
    if !matches!(
        settings.radar_sort.as_str(),
        "default" | "port-asc" | "ram-desc"
    ) {
        settings.radar_sort = "default".to_string();
    }
    if !matches!(
        settings.projects_sort.as_str(),
        "running-first" | "name-asc" | "saved-order"
    ) {
        settings.projects_sort = "running-first".to_string();
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AppConfig {
    pub projects: Vec<Project>,
    pub settings: UiSettings,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommandPreset {
    pub label: String,
    pub command: String,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DetectedProject {
    pub name: String,
    pub path: String,
    pub stack: String,
    pub command: String,
    pub presets: Vec<CommandPreset>,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScannedProject {
    pub name: String,
    pub path: String,
    pub stack: String,
    pub command: String,
    pub port: Option<u16>,
    pub already_saved: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceScanResult {
    pub items: Vec<ScannedProject>,
    pub truncated: bool,
}

pub fn resolve_config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("Không lấy được thư mục cấu hình: {}", e))?;
    fs::create_dir_all(&dir).map_err(|e| format!("Không tạo được thư mục cấu hình: {}", e))?;
    Ok(dir)
}

pub fn config_file_path(dir: &Path) -> PathBuf {
    dir.join("config.json")
}

pub struct LoadedConfig {
    pub config: AppConfig,
    pub recovered_from_corrupt: bool,
    pub backup_path: Option<String>,
}

pub fn load_config_with_status(dir: &Path) -> LoadedConfig {
    let path = config_file_path(dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return LoadedConfig {
            config: AppConfig::default(),
            recovered_from_corrupt: false,
            backup_path: None,
        };
    };
    match serde_json::from_str::<AppConfig>(&raw) {
        Ok(mut cfg) => {
            sanitize_settings(&mut cfg.settings);
            LoadedConfig {
                config: cfg,
                recovered_from_corrupt: false,
                backup_path: None,
            }
        }
        Err(_) => {
            let mut backup_path = None;
            if !raw.trim().is_empty() {
                let bak = dir.join("config.json.bak");
                if fs::copy(&path, &bak).is_ok() {
                    backup_path = Some(bak.to_string_lossy().into_owned());
                }
            }
            LoadedConfig {
                config: AppConfig::default(),
                recovered_from_corrupt: !raw.trim().is_empty(),
                backup_path,
            }
        }
    }
}

pub fn save_config(dir: &Path, cfg: &AppConfig) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Không tạo được thư mục cấu hình: {}", e))?;
    let target = config_file_path(dir);
    let tmp = dir.join("config.json.tmp");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Không serialize được config: {}", e))?;
    if let Err(e) = fs::write(&tmp, json) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("Không ghi được file tạm: {}", e));
    }

    let mut last_err = None;
    for attempt in 0..3 {
        match fs::rename(&tmp, &target) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
            }
        }
    }

    let _ = fs::remove_file(&tmp);
    Err(format!(
        "Không lưu được config.json: {}",
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "lỗi không xác định".to_string())
    ))
}

fn read_text_head(path: &Path, max_bytes: usize) -> String {
    let Ok(file) = fs::File::open(path) else {
        return String::new();
    };
    let mut buf = Vec::with_capacity(max_bytes.min(4096));
    let _ = file.take(max_bytes as u64).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).to_lowercase()
}

fn read_env_port(dir: &Path) -> Option<u16> {
    for fname in [".env.local", ".env"] {
        let p = dir.join(fname);
        if !p.is_file() {
            continue;
        }
        let text = read_text_head(&p, 16384);
        for line in text.lines() {
            let trimmed = line.trim().trim_start_matches('\u{feff}').trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cleaned = trimmed.strip_prefix("export ").unwrap_or(trimmed).trim();
            if let Some((key, rest)) = cleaned.split_once('=') {
                if key.trim() == "port" {
                    let val = rest
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_matches('"')
                        .trim_matches('\'');
                    if let Ok(port) = val.parse::<u16>() {
                        if port > 0 {
                            return Some(port);
                        }
                    }
                }
            }
        }
    }
    None
}

fn extract_port_from_script(script: &str) -> Option<u16> {
    let tokens: Vec<&str> = script.split_whitespace().collect();
    for (i, tok) in tokens.iter().enumerate() {
        if let Some(rest) = tok.strip_prefix("--port=") {
            if let Ok(p) = rest.trim_matches('"').parse::<u16>() {
                if p > 0 {
                    return Some(p);
                }
            }
        }
        if let Some(rest) = tok.strip_prefix("-p=") {
            if let Ok(p) = rest.trim_matches('"').parse::<u16>() {
                if p > 0 {
                    return Some(p);
                }
            }
        }
        if let Some(rest) = tok.strip_prefix("PORT=") {
            if let Ok(p) = rest.trim_matches('"').parse::<u16>() {
                if p > 0 {
                    return Some(p);
                }
            }
        }
        if (*tok == "--port" || *tok == "-p" || *tok == "-l") && i + 1 < tokens.len() {
            if let Ok(p) = tokens[i + 1].trim_matches('"').parse::<u16>() {
                if p > 0 {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn infer_node_framework_and_port(
    script_body: &str,
    pkg: &Value,
    env_port: Option<u16>,
) -> (&'static str, Option<u16>) {
    let lower_script = script_body.to_lowercase();
    let has_dep = |name: &str| -> bool {
        pkg.get("dependencies")
            .and_then(|d| d.get(name))
            .is_some()
            || pkg
                .get("devDependencies")
                .and_then(|d| d.get(name))
                .is_some()
    };

    let explicit = extract_port_from_script(script_body);
    let resolve_port = |default_port: Option<u16>| explicit.or(env_port).or(default_port);

    if lower_script.contains("vite") || has_dep("vite") {
        let stack = if has_dep("svelte") || has_dep("@sveltejs/kit") {
            "Node / Svelte + Vite"
        } else if has_dep("vue") {
            "Node / Vue + Vite"
        } else if has_dep("react") {
            "Node / React + Vite"
        } else {
            "Node / Vite"
        };
        let default_port = if lower_script.contains("preview") {
            4173
        } else {
            5173
        };
        return (stack, resolve_port(Some(default_port)));
    }
    if lower_script.contains("next") || has_dep("next") {
        return ("Node / Next.js", resolve_port(Some(3000)));
    }
    if lower_script.contains("astro") || has_dep("astro") {
        return ("Node / Astro", resolve_port(Some(4321)));
    }
    if lower_script.contains("nuxt") || has_dep("nuxt") {
        return ("Node / Nuxt", resolve_port(Some(3000)));
    }
    if lower_script.contains("ng serve") || has_dep("@angular/core") {
        return ("Node / Angular", resolve_port(Some(4200)));
    }
    if lower_script.contains("remix") || has_dep("@remix-run/dev") {
        return ("Node / Remix", resolve_port(Some(5173)));
    }
    if lower_script.contains("react-scripts") || has_dep("react-scripts") {
        return ("Node / React", resolve_port(Some(3000)));
    }
    if lower_script.contains("webpack") {
        return ("Node / Webpack", resolve_port(Some(8080)));
    }
    if lower_script.contains("nest start") || has_dep("@nestjs/core") {
        return ("Node / NestJS", resolve_port(Some(3000)));
    }
    if has_dep("express") || has_dep("fastify") {
        return ("Node / Backend", resolve_port(Some(3000)));
    }
    ("Node.js", resolve_port(None))
}

pub fn detect_project_in_folder(folder: &str) -> Result<DetectedProject, String> {
    detect_project_in_folder_inner(folder, true)
}

fn detect_project_in_folder_inner(
    folder: &str,
    allow_static_html: bool,
) -> Result<DetectedProject, String> {
    let dir = Path::new(folder.trim());
    if !dir.is_dir() {
        return Err(format!("Thư mục không tồn tại: {}", folder));
    }

    let name = dir
        .file_name()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("web-project")
        .to_string();

    let env_port = read_env_port(dir);
    let mut presets: Vec<CommandPreset> = Vec::new();
    let mut stack = String::new();

    // 1. Node.js / JS / TS
    let pkg_path = dir.join("package.json");
    if pkg_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&pkg_path) {
            if let Ok(pkg) = serde_json::from_str::<Value>(&raw) {
                let pm = if dir.join("pnpm-lock.yaml").is_file() {
                    "pnpm"
                } else if dir.join("yarn.lock").is_file() {
                    "yarn"
                } else if dir.join("bun.lock").is_file() || dir.join("bun.lockb").is_file() {
                    "bun"
                } else {
                    "npm"
                };

                if let Some(scripts) = pkg.get("scripts").and_then(|s| s.as_object()) {
                    for script_name in ["dev", "start:dev", "start", "serve", "preview"] {
                        if let Some(body_val) = scripts.get(script_name) {
                            let body = body_val.as_str().unwrap_or("");
                            let (fw_stack, port) =
                                infer_node_framework_and_port(body, &pkg, env_port);
                            if stack.is_empty() {
                                stack = fw_stack.to_string();
                            }
                            let cmd = match (pm, script_name) {
                                ("npm", "start") => "npm start".to_string(),
                                ("npm", s) => format!("npm run {}", s),
                                ("pnpm", s) => format!("pnpm {}", s),
                                ("yarn", s) => format!("yarn {}", s),
                                ("bun", s) => format!("bun run {}", s),
                                (_, s) => format!("{} run {}", pm, s),
                            };
                            presets.push(CommandPreset {
                                label: format!("{} ({})", script_name, pm),
                                command: cmd,
                                port,
                            });
                        }
                    }
                }
                if stack.is_empty() {
                    stack = "Node.js".to_string();
                }
            }
        }
    }

    // 2. Python (with uv / .venv / venv awareness)
    let use_uv = dir.join("uv.lock").is_file();
    let py_bin = if dir.join(".venv").join("Scripts").join("python.exe").is_file() {
        r".\.venv\Scripts\python.exe"
    } else if dir.join("venv").join("Scripts").join("python.exe").is_file() {
        r".\venv\Scripts\python.exe"
    } else {
        "python"
    };

    if dir.join("manage.py").is_file() {
        if stack.is_empty() {
            stack = "Python / Django".to_string();
        }
        let cmd = if use_uv {
            "uv run python manage.py runserver".to_string()
        } else {
            format!("{} manage.py runserver", py_bin)
        };
        presets.push(CommandPreset {
            label: "Django runserver".to_string(),
            command: cmd,
            port: env_port.or(Some(8000)),
        });
    } else if dir.join("pyproject.toml").is_file()
        || dir.join("requirements.txt").is_file()
        || dir.join("main.py").is_file()
        || dir.join("app.py").is_file()
    {
        let py_meta = format!(
            "{}\n{}\n{}\n{}",
            read_text_head(&dir.join("pyproject.toml"), 16384),
            read_text_head(&dir.join("requirements.txt"), 16384),
            read_text_head(&dir.join("main.py"), 8192),
            read_text_head(&dir.join("app.py"), 8192),
        );
        let entry_mod = if dir.join("main.py").is_file() {
            "main:app"
        } else if dir.join("app.py").is_file() {
            "app:app"
        } else {
            "main:app"
        };
        let entry_file = if dir.join("app.py").is_file() {
            "app.py"
        } else {
            "main.py"
        };

        if py_meta.contains("fastapi") || py_meta.contains("uvicorn") {
            if stack.is_empty() {
                stack = "Python / FastAPI".to_string();
            }
            let cmd = if use_uv {
                format!("uv run uvicorn {} --reload", entry_mod)
            } else {
                format!("{} -m uvicorn {} --reload", py_bin, entry_mod)
            };
            presets.push(CommandPreset {
                label: "Uvicorn reload".to_string(),
                command: cmd,
                port: env_port.or(Some(8000)),
            });
        } else if py_meta.contains("flask") {
            if stack.is_empty() {
                stack = "Python / Flask".to_string();
            }
            let cmd = if use_uv {
                "uv run flask run".to_string()
            } else {
                format!("{} -m flask run", py_bin)
            };
            presets.push(CommandPreset {
                label: "Flask run".to_string(),
                command: cmd,
                port: env_port.or(Some(5000)),
            });
        } else if py_meta.contains("streamlit") {
            if stack.is_empty() {
                stack = "Python / Streamlit".to_string();
            }
            let cmd = if use_uv {
                format!("uv run streamlit run {}", entry_file)
            } else {
                format!("{} -m streamlit run {}", py_bin, entry_file)
            };
            presets.push(CommandPreset {
                label: "Streamlit".to_string(),
                command: cmd,
                port: env_port.or(Some(8501)),
            });
        } else if dir.join("main.py").is_file() || dir.join("app.py").is_file() {
            if stack.is_empty() {
                stack = "Python".to_string();
            }
            let cmd = if use_uv {
                format!("uv run python {}", entry_file)
            } else {
                format!("{} {}", py_bin, entry_file)
            };
            presets.push(CommandPreset {
                label: format!("python {}", entry_file),
                command: cmd,
                port: env_port,
            });
        }
    }

    // 3. PHP
    if dir.join("artisan").is_file() {
        if stack.is_empty() {
            stack = "PHP / Laravel".to_string();
        }
        presets.push(CommandPreset {
            label: "Laravel serve".to_string(),
            command: "php artisan serve".to_string(),
            port: env_port.or(Some(8000)),
        });
    } else if dir.join("index.php").is_file() {
        if stack.is_empty() {
            stack = "PHP".to_string();
        }
        let port = env_port.unwrap_or(8000);
        presets.push(CommandPreset {
            label: "PHP built-in".to_string(),
            command: format!("php -S localhost:{}", port),
            port: Some(port),
        });
    }

    // 4. .NET
    if let Ok(entries) = fs::read_dir(dir) {
        let has_csproj = entries.flatten().any(|e| {
            e.path()
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("csproj"))
                .unwrap_or(false)
        });
        if has_csproj {
            if stack.is_empty() {
                stack = ".NET".to_string();
            }
            presets.push(CommandPreset {
                label: "dotnet run".to_string(),
                command: "dotnet run".to_string(),
                port: env_port.or(Some(5000)),
            });
        }
    }

    // 5. Go
    if dir.join("go.mod").is_file() {
        if stack.is_empty() {
            stack = "Go".to_string();
        }
        presets.push(CommandPreset {
            label: "go run .".to_string(),
            command: "go run .".to_string(),
            port: env_port.or(Some(8080)),
        });
    }

    // 6. Rust / Cargo / Tauri
    if dir.join("src-tauri").join("tauri.conf.json").is_file() {
        if stack.is_empty() {
            stack = "Rust / Tauri".to_string();
        }
        presets.push(CommandPreset {
            label: "cargo tauri dev".to_string(),
            command: "cargo tauri dev".to_string(),
            port: env_port,
        });
    } else if dir.join("Cargo.toml").is_file() {
        let cargo_head = read_text_head(&dir.join("Cargo.toml"), 16384);
        const RUST_WEB_CRATES: &[&str] =
            &["axum", "actix-web", "rocket", "warp", "poem", "tide", "tonic"];
        if RUST_WEB_CRATES.iter().any(|c| cargo_head.contains(c)) {
            if stack.is_empty() {
                stack = "Rust / Cargo".to_string();
            }
            presets.push(CommandPreset {
                label: "cargo run".to_string(),
                command: "cargo run".to_string(),
                port: env_port,
            });
        }
    }

    // 7. Static HTML
    if allow_static_html && dir.join("index.html").is_file() && presets.is_empty() {
        if stack.is_empty() {
            stack = "Static HTML".to_string();
        }
        let port = env_port.unwrap_or(8000);
        presets.push(CommandPreset {
            label: "Python HTTP".to_string(),
            command: format!("python -m http.server {}", port),
            port: Some(port),
        });
        presets.push(CommandPreset {
            label: "npx serve".to_string(),
            command: format!("npx --yes serve -l {}", env_port.unwrap_or(3000)),
            port: Some(env_port.unwrap_or(3000)),
        });
    }

    // Deduplicate presets by exact command
    let mut deduped: Vec<CommandPreset> = Vec::new();
    for p in presets {
        if !deduped.iter().any(|x| x.command == p.command) {
            deduped.push(p);
        }
    }

    if stack.is_empty() {
        stack = "Custom".to_string();
    }

    let default_cmd = deduped
        .first()
        .map(|p| p.command.clone())
        .unwrap_or_default();
    let default_port = deduped.first().and_then(|p| p.port);

    Ok(DetectedProject {
        name,
        path: dir.to_string_lossy().into_owned(),
        stack,
        command: default_cmd,
        presets: deduped,
        port: default_port,
    })
}

const IGNORED_SCAN_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    "target",
    "dist",
    "build",
    ".venv",
    "venv",
    "bin",
    "obj",
    ".next",
    ".nuxt",
    "__pycache__",
    ".cache",
    "vendor",
];

const INTERNAL_PROJECT_SUBDIRS: &[&str] = &[
    "src",
    "public",
    "static",
    "assets",
    "docs",
    "doc",
    "test",
    "tests",
    "__tests__",
    "examples",
    "example",
    "scripts",
    "config",
    "migrations",
    "templates",
    "views",
    "components",
    "lib",
    "include",
    "resources",
    "src-tauri",
];

fn has_project_manifest(dir: &Path) -> bool {
    if dir.join("package.json").is_file()
        || dir.join("manage.py").is_file()
        || dir.join("pyproject.toml").is_file()
        || dir.join("requirements.txt").is_file()
        || dir.join("artisan").is_file()
        || dir.join("go.mod").is_file()
        || dir.join("Cargo.toml").is_file()
        || dir.join("src-tauri").join("tauri.conf.json").is_file()
    {
        return true;
    }
    if let Ok(entries) = fs::read_dir(dir) {
        return entries.flatten().any(|e| {
            e.path()
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("csproj"))
                .unwrap_or(false)
        });
    }
    false
}

pub fn scan_workspace_projects(
    root_dir: &str,
    existing_paths: &HashSet<String>,
) -> Result<WorkspaceScanResult, String> {
    let root = Path::new(root_dir.trim());
    if !root.is_dir() {
        return Err(format!("Thư mục không tồn tại: {}", root_dir));
    }

    const MAX_SCAN_DIRS: usize = 500;
    let mut queue: Vec<(PathBuf, u8, bool)> = vec![(root.to_path_buf(), 0, false)];
    let mut idx = 0usize;
    let mut truncated = false;
    let mut seen_keys = HashSet::new();
    let mut found = Vec::new();

    while idx < queue.len() {
        let (dir_path, depth, parent_is_project) = queue[idx].clone();
        idx += 1;

        let dir_str = dir_path.to_string_lossy().into_owned();
        let norm = win_proc::normalize_path_key(&dir_str);
        if !seen_keys.insert(norm.clone()) {
            continue;
        }

        if let Ok(detected) = detect_project_in_folder_inner(&dir_str, !parent_is_project) {
            if !detected.command.trim().is_empty() {
                let already_saved = existing_paths.contains(&norm);
                found.push(ScannedProject {
                    name: detected.name,
                    path: detected.path,
                    stack: detected.stack,
                    command: detected.command,
                    port: detected.port,
                    already_saved,
                });
            }
        }

        if depth >= 2 {
            continue;
        }
        if queue.len() >= MAX_SCAN_DIRS {
            truncated = true;
            continue;
        }

        let current_is_project = has_project_manifest(&dir_path);
        let Ok(entries) = fs::read_dir(&dir_path) else {
            continue;
        };
        for entry in entries.flatten() {
            let is_real_dir = entry
                .file_type()
                .map(|ft| ft.is_dir() && !ft.is_symlink())
                .unwrap_or(false);
            if !is_real_dir {
                continue;
            }
            let child = entry.path();
            let Some(name) = child.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let lower = name.to_lowercase();
            if name.starts_with('.') || IGNORED_SCAN_DIRS.iter().any(|&ig| ig == lower) {
                continue;
            }
            if current_is_project && INTERNAL_PROJECT_SUBDIRS.iter().any(|&sub| sub == lower) {
                continue;
            }
            if queue.len() >= MAX_SCAN_DIRS {
                truncated = true;
                break;
            }
            queue.push((child, depth + 1, parent_is_project || current_is_project));
        }
    }

    found.sort_by(|a, b| {
        a.already_saved
            .cmp(&b.already_saved)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok(WorkspaceScanResult {
        items: found,
        truncated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn make_temp_dir(suffix: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("portdock_test_{}_{}", suffix, nanos));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_detect_project_types() {
        // 1. Node Vite + pnpm
        let node_dir = make_temp_dir("node");
        fs::write(
            node_dir.join("package.json"),
            r#"{"name":"shop","scripts":{"dev":"vite","build":"vite build"},"devDependencies":{"vite":"^5.0.0","react":"^18.0.0"}}"#,
        )
        .unwrap();
        fs::write(node_dir.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();

        let detected_node = detect_project_in_folder(node_dir.to_str().unwrap()).unwrap();
        assert_eq!(detected_node.command, "pnpm dev");
        assert_eq!(detected_node.port, Some(5173));
        assert!(detected_node.stack.contains("Vite"));
        fs::remove_dir_all(&node_dir).unwrap();

        // 2. Python Django
        let py_dir = make_temp_dir("django");
        fs::write(py_dir.join("manage.py"), "#!/usr/bin/env python\n").unwrap();
        let detected_py = detect_project_in_folder(py_dir.to_str().unwrap()).unwrap();
        assert_eq!(detected_py.command, "python manage.py runserver");
        assert_eq!(detected_py.port, Some(8000));
        assert!(detected_py.stack.contains("Django"));
        fs::remove_dir_all(&py_dir).unwrap();

        // 3. Static HTML
        let html_dir = make_temp_dir("static");
        fs::write(html_dir.join("index.html"), "<h1>Hello</h1>").unwrap();
        let detected_html = detect_project_in_folder(html_dir.to_str().unwrap()).unwrap();
        assert_eq!(detected_html.command, "python -m http.server 8000");
        assert_eq!(detected_html.port, Some(8000));
        assert_eq!(detected_html.presets.len(), 2);
        fs::remove_dir_all(&html_dir).unwrap();
    }

    #[test]
    fn test_scan_workspace_projects_and_env_port() {
        let ws = make_temp_dir("workspace");

        // Subproject A: NestJS with .env PORT=4242
        let api_dir = ws.join("nest-api");
        fs::create_dir_all(&api_dir).unwrap();
        fs::write(
            api_dir.join("package.json"),
            r#"{"scripts":{"start:dev":"nest start --watch"},"dependencies":{"@nestjs/core":"^10.0.0"}}"#,
        )
        .unwrap();
        fs::write(api_dir.join(".env"), "PORT=4242\n").unwrap();

        // Subproject B: FastAPI inside .venv
        let py_dir = ws.join("py-api");
        fs::create_dir_all(py_dir.join(".venv").join("Scripts")).unwrap();
        fs::write(py_dir.join(".venv").join("Scripts").join("python.exe"), "").unwrap();
        fs::write(py_dir.join("requirements.txt"), "fastapi\nuvicorn\n").unwrap();
        fs::write(py_dir.join("main.py"), "app = None\n").unwrap();

        // Ignored node_modules nested package (should NOT appear)
        let ignored = api_dir.join("node_modules").join("fake-pkg");
        fs::create_dir_all(&ignored).unwrap();
        fs::write(ignored.join("index.html"), "<h1>ignored</h1>").unwrap();

        // Subproject C: Rust axum server
        let rs_dir = ws.join("rust-srv");
        fs::create_dir_all(&rs_dir).unwrap();
        fs::write(
            rs_dir.join("Cargo.toml"),
            "[package]\nname = \"srv\"\n[dependencies]\naxum = \"0.7\"\n",
        )
        .unwrap();

        let existing = HashSet::from([win_proc::normalize_path_key(api_dir.to_str().unwrap())]);
        let scan_res = scan_workspace_projects(ws.to_str().unwrap(), &existing).unwrap();
        let scanned = scan_res.items;
        assert!(!scan_res.truncated);

        assert_eq!(scanned.len(), 3);
        let nest = scanned.iter().find(|p| p.name == "nest-api").unwrap();
        assert_eq!(nest.command, "npm run start:dev");
        assert_eq!(nest.port, Some(4242));
        assert!(nest.already_saved);

        let fastapi = scanned.iter().find(|p| p.name == "py-api").unwrap();
        assert_eq!(
            fastapi.command,
            r".\.venv\Scripts\python.exe -m uvicorn main:app --reload"
        );
        assert_eq!(fastapi.port, Some(8000));
        assert!(!fastapi.already_saved);

        let rust_srv = scanned.iter().find(|p| p.name == "rust-srv").unwrap();
        assert_eq!(rust_srv.command, "cargo run");

        fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn test_sanitize_settings_clamps_values() {
        let mut s = UiSettings {
            language: "fr".to_string(),
            theme: "purple".to_string(),
            always_on_top: true,
            scan_interval_ms: 100,
            confirm_external_kill: false,
            auto_open_browser: true,
            close_action: "minimize".to_string(),
            launch_at_login: false,
            preferred_editor: "notepad".to_string(),
            radar_sort: "invalid".to_string(),
            projects_sort: "invalid".to_string(),
        };
        sanitize_settings(&mut s);
        assert_eq!(s.language, "vi");
        assert_eq!(s.theme, "system");
        assert_eq!(s.scan_interval_ms, 500);
        assert_eq!(s.close_action, "tray");
        assert_eq!(s.preferred_editor, "auto");
        assert_eq!(s.radar_sort, "default");
        assert_eq!(s.projects_sort, "running-first");

        s.scan_interval_ms = 0;
        sanitize_settings(&mut s);
        assert_eq!(s.scan_interval_ms, 1500);

        s.scan_interval_ms = 999_999;
        sanitize_settings(&mut s);
        assert_eq!(s.scan_interval_ms, 60_000);
    }

    #[test]
    fn test_legacy_config_deserializes_with_new_defaults() {
        let dir = make_temp_dir("legacy_cfg");
        let legacy_json = r#"{
            "projects": [
                {
                    "id": "p1",
                    "name": "legacy-app",
                    "path": "C:\\Projects\\legacy-app",
                    "command": "npm run dev",
                    "port": 5173
                }
            ],
            "settings": {
                "theme": "dark"
            }
        }"#;
        fs::write(config_file_path(&dir), legacy_json).unwrap();

        let loaded = load_config_with_status(&dir);
        assert!(!loaded.recovered_from_corrupt);
        assert_eq!(loaded.config.projects.len(), 1);
        assert!(!loaded.config.projects[0].pinned);
        assert!(loaded.config.projects[0].env.is_empty());
        assert_eq!(loaded.config.settings.language, "vi");
        assert_eq!(loaded.config.settings.theme, "dark");
        assert!(!loaded.config.settings.launch_at_login);
        assert_eq!(loaded.config.settings.radar_sort, "default");
        assert_eq!(loaded.config.settings.projects_sort, "running-first");

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_load_corrupt_config_reports_recovery_and_creates_backup() {
        let dir = make_temp_dir("corrupt_cfg");
        fs::write(config_file_path(&dir), "{ not valid json !!!").unwrap();

        let loaded = load_config_with_status(&dir);
        assert!(loaded.recovered_from_corrupt);
        assert!(loaded.backup_path.is_some());
        assert!(dir.join("config.json.bak").is_file());
        assert!(loaded.config.projects.is_empty());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_scan_workspace_skips_internal_src_public_and_keeps_monorepo() {
        let ws = make_temp_dir("monorepo_scan");

        let single = ws.join("portdock-like");
        fs::create_dir_all(single.join("src")).unwrap();
        fs::create_dir_all(single.join("public")).unwrap();
        fs::write(
            single.join("package.json"),
            r#"{"scripts":{"dev":"vite","preview":"vite preview"},"devDependencies":{"vite":"^5.0.0"}}"#,
        )
        .unwrap();
        fs::write(single.join("src").join("index.html"), "<h1>App</h1>").unwrap();
        fs::write(single.join("public").join("index.html"), "<h1>Public</h1>").unwrap();

        let mono = ws.join("mono");
        fs::create_dir_all(mono.join("apps").join("web")).unwrap();
        fs::write(mono.join("package.json"), r#"{"name":"mono-root","private":true}"#).unwrap();
        fs::write(
            mono.join("apps").join("web").join("package.json"),
            r#"{"scripts":{"dev":"next dev"},"dependencies":{"next":"^14.0.0"}}"#,
        )
        .unwrap();

        let res = scan_workspace_projects(ws.to_str().unwrap(), &HashSet::new()).unwrap();
        let names: Vec<&str> = res.items.iter().map(|p| p.name.as_str()).collect();
        assert!(names.contains(&"portdock-like"));
        assert!(!names.contains(&"src"), "src/ must not be detected as Static HTML: {:?}", names);
        assert!(!names.contains(&"public"), "public/ must not be detected as Static HTML: {:?}", names);

        // Scanning the monorepo root (depth 0 -> apps depth 1 -> web depth 2) discovers subpackages
        let mono_res = scan_workspace_projects(mono.to_str().unwrap(), &HashSet::new()).unwrap();
        let mono_names: Vec<&str> = mono_res.items.iter().map(|p| p.name.as_str()).collect();
        assert!(mono_names.contains(&"web"), "monorepo subpackage should be found: {:?}", mono_names);

        fs::remove_dir_all(&ws).unwrap();
    }

    #[test]
    fn test_vite_preview_env_bom_and_zero_port_handling() {
        let dir = make_temp_dir("vite_preview_env");
        fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"preview":"vite preview"},"devDependencies":{"vite":"^5.0.0"}}"#,
        )
        .unwrap();
        let d_default = detect_project_in_folder(dir.to_str().unwrap()).unwrap();
        assert_eq!(d_default.port, Some(4173));

        fs::write(dir.join(".env"), "\u{feff}PORT = 4321 # custom\n").unwrap();
        let d_env = detect_project_in_folder(dir.to_str().unwrap()).unwrap();
        assert_eq!(d_env.port, Some(4321));

        assert_eq!(extract_port_from_script("vite --port 0"), None);
        assert_eq!(extract_port_from_script("vite --port=0"), None);
        assert_eq!(extract_port_from_script("vite --port 5175"), Some(5175));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn test_parse_env_overrides_valid_and_invalid() {
        let raw = "\u{feff}\n# Comment line\n  export PORT = \"4000\"\nexported=1\nDATA_DIR='C:\\data\\app'\nHEX=#ff0000\nfoo=first\nFOO=second\nEMPTY=\n";
        let parsed = parse_env_overrides(raw).expect("Valid env lines should parse");
        assert_eq!(
            parsed,
            vec![
                ("PORT".to_string(), "4000".to_string()),
                ("exported".to_string(), "1".to_string()),
                ("DATA_DIR".to_string(), r"C:\data\app".to_string()),
                ("HEX".to_string(), "#ff0000".to_string()),
                ("FOO".to_string(), "second".to_string()),
                ("EMPTY".to_string(), "".to_string()),
            ]
        );

        assert!(parse_env_overrides("MISSING_EQUALS").is_err());
        assert!(parse_env_overrides("=value").is_err());
        assert!(parse_env_overrides("BAD KEY=1").is_err());

        let en_err = parse_env_overrides_localized("MISSING_EQUALS", true).unwrap_err();
        assert!(en_err.contains("missing '='"));
        assert!(parse_env_overrides_localized("=value", true)
            .unwrap_err()
            .contains("missing variable name"));
        assert!(parse_env_overrides_localized("BAD KEY=1", true)
            .unwrap_err()
            .contains("invalid variable name"));
    }
}
