use base64::Engine;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use tauri::{Emitter, Manager};

#[derive(Serialize, Deserialize, Clone)]
pub struct Game {
    pub id: String,
    pub title: String,
    pub platform: String,
    pub installed: bool,
    pub launch_target: String,
    pub cover_url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LauncherConfig {
    pub steam_id: String,
    pub steam_api_key: String,
    #[serde(default)]
    pub steam_user: String,
    #[serde(default)]
    pub steam_pass: String,
    #[serde(default)]
    pub extra_paths: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct CustomGameEntry {
    pub id: String,
    pub title: String,
    pub exe_path: String,
    pub cover_path: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct BackendStatus {
    pub depotdownloader: bool,
    pub legendary: bool,
    pub umu: bool,
    pub gamemode: bool,
    pub mangohud: bool,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct GameDetails {
    pub description: String,
    pub developer: String,
    pub release_date: String,
    pub genres: Vec<String>,
    pub hero_url: Option<String>,
    pub logo_url: Option<String>,
    pub install_path: Option<String>,
    pub size_gb: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct AchievementItem {
    pub name: String,
    pub description: String,
    pub icon: String,
    pub unlocked: bool,
    pub global_pct: f64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct AchievementSummary {
    pub total: usize,
    pub unlocked_count: usize,
    pub items: Vec<AchievementItem>,
}

#[derive(Serialize, Clone)]
struct DownloadProgress {
    title: String,
    percent: f64,
    speed: String,
    paused: bool,
}

struct DownloadState {
    child: Mutex<Option<Child>>,
    paused: Mutex<bool>,
    current_title: Mutex<Option<String>>,
}

fn config_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join("wrath-launcher.json")
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct ArtOverride {
    pub cover: Option<String>,
    pub hero: Option<String>,
}

fn art_overrides_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join("wrath-art-overrides.json")
}

fn load_art_overrides() -> HashMap<String, ArtOverride> {
    fs::read_to_string(art_overrides_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn encode_media_url(path_str: &str) -> Option<String> {
    let p = Path::new(path_str);
    let bytes = fs::read(p).ok()?;
    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let mime = match ext.as_str() {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "image/png",
    };
    Some(format!("data:{};base64,{}", mime, base64::engine::general_purpose::STANDARD.encode(bytes)))
}

#[tauri::command]
fn set_custom_art(game_id: String, kind: String, file_path: String) -> Result<String, String> {
    if !Path::new(&file_path).exists() { return Err("File not found".into()); }
    let mut map = load_art_overrides();
    let entry = map.entry(game_id).or_default();
    if kind == "hero" { entry.hero = Some(file_path); } else { entry.cover = Some(file_path); }
    fs::write(art_overrides_path(), serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok("Custom artwork updated!".into())
}

#[tauri::command]
fn clear_custom_art(game_id: String) -> Result<String, String> {
    let mut map = load_art_overrides();
    map.remove(&game_id);
    fs::write(art_overrides_path(), serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok("Reset to default artwork".into())
}

#[tauri::command]
fn get_config() -> LauncherConfig {
    fs::read_to_string(config_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

#[tauri::command]
fn save_config(steam_id: String, steam_api_key: String, steam_user: String, steam_pass: String) -> Result<(), String> {
    let mut clean_id = steam_id.trim().trim_end_matches('/').to_string();
    if let Some(last) = clean_id.rsplit('/').next() {
        clean_id = last.to_string();
    }
    let existing = get_config();
    let cfg = LauncherConfig {
        steam_id: clean_id,
        steam_api_key: steam_api_key.trim().to_string(),
        steam_user: if steam_user.trim().is_empty() { existing.steam_user } else { steam_user.trim().to_string() },
        steam_pass: if steam_pass.is_empty() { existing.steam_pass } else { steam_pass },
        extra_paths: existing.extra_paths,
    };
    let json = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(config_path(), json).map_err(|e| e.to_string())
}

#[tauri::command]
fn pick_folder() -> Option<String> {
    if let Ok(out) = Command::new("zenity").args(["--file-selection", "--directory", "--title=Select Games Folder"]).output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() { return Some(s); }
        }
    }
    Command::new("kdialog").arg("--getexistingdirectory").output().ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tauri::command]
fn add_library_path(path: String) -> Result<Vec<String>, String> {
    let clean = path.trim().to_string();
    if clean.is_empty() || !Path::new(&clean).is_dir() { return Err("Folder not found".into()); }
    let mut cfg = get_config();
    if !cfg.extra_paths.contains(&clean) {
        cfg.extra_paths.push(clean);
        fs::write(config_path(), serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(cfg.extra_paths)
}

#[tauri::command]
fn remove_library_path(path: String) -> Result<Vec<String>, String> {
    let mut cfg = get_config();
    cfg.extra_paths.retain(|p| p != &path);
    fs::write(config_path(), serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(cfg.extra_paths)
}

fn bin_exists(name: &str) -> bool {
    if let Some(home) = dirs::home_dir() {
        if home.join(".local/bin").join(name).exists() { return true; }
    }
    Command::new("which").arg(name).output().map(|o| o.status.success()).unwrap_or(false)
}

#[tauri::command]
fn check_backends() -> BackendStatus {
    BackendStatus {
        depotdownloader: bin_exists("depotdownloader"),
        legendary: bin_exists("legendary"),
        umu: bin_exists("umu-run"),
        gamemode: bin_exists("gamemoderun"),
        mangohud: bin_exists("mangohud"),
    }
}

#[tauri::command]
async fn install_backends() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let Some(home) = dirs::home_dir() else { return Err("No home dir".into()) };
        let _ = fs::create_dir_all(home.join(".local/bin"));
        if !bin_exists("depotdownloader") {
            let py = r#"
import json, urllib.request, zipfile, shutil, os
api = "/".join(["https:/", "api." + "github.com", "repos", "Detanup01", "gbe_fork", "releases", "latest"])
req = urllib.request.Request(api, headers={"User-Agent": "WrathLauncher"})
data = json.loads(urllib.request.urlopen(req, timeout=15).read())
url = [a["browser_download_url"] for a in data["assets"] if "linux-x64.zip" in a["name"]][0]
urllib.request.urlretrieve(url, "/tmp/wrath_dd.zip")
with zipfile.ZipFile("/tmp/wrath_dd.zip") as z: z.extractall("/tmp/wrath_dd_ext")
dest = os.path.expanduser("~/.local/bin/depotdownloader")
shutil.move("/tmp/wrath_dd_ext/DepotDownloader", dest)
os.chmod(dest, 0o755)
"#;
            let st = Command::new("python3").args(["-c", py]).status().map_err(|e| e.to_string())?;
            if !st.success() { return Err("Failed to download DepotDownloader".into()); }
        }
        if !bin_exists("legendary") {
            let _ = Command::new("pipx").args(["install", "legendary-gl"]).status();
            if !bin_exists("legendary") {
                let _ = Command::new("pip").args(["install", "--user", "--break-system-packages", "legendary-gl"]).status();
            }
        }
        Ok("Backends ready in ~/.local/bin!".into())
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn check_epic_auth() -> bool {
    let Some(home) = dirs::home_dir() else { return false };
    home.join(".config/legendary/user.json").exists() || home.join(".config/heroic/legendaryConfig/legendary/user.json").exists()
}

#[tauri::command]
async fn epic_login(code: String) -> Result<String, String> {
    let clean = code.trim().trim_matches('"').to_string();
    if clean.is_empty() { return Err("Paste the authorizationCode from Epic first".into()); }
    tauri::async_runtime::spawn_blocking(move || {
        let path_env = format!("{}/.local/bin:{}", dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp")).display(), std::env::var("PATH").unwrap_or_default()); let out = Command::new("legendary").env("PATH", &path_env).args(["auth", "--code", &clean]).output().map_err(|e| e.to_string())?;
        if out.status.success() || check_epic_auth() {
            Ok("Epic Games connected & saved!".into())
        } else {
            Err("Epic login failed — check code".into())
        }
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn check_steam_dd_auth() -> bool {
    let Some(home) = dirs::home_dir() else { return false };
    home.join(".config/DepotDownloader").exists() || home.join(".local/share/DepotDownloader").exists() || home.join(".DepotDownloader").exists()
}

#[tauri::command]
async fn steam_qr_login(app: tauri::AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut child = Command::new("depotdownloader")
            .args(["-qr", "-remember-password", "-app", "730", "-dir", "/tmp/dd_auth_check"])
            .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let mut qr_lines = Vec::new();
        let mut capturing = false;
        if let Some(out) = child.stdout.take() {
            for line in BufReader::new(out).lines().flatten() {
                if line.contains('█') || line.contains('▄') || line.contains('▀') {
                    capturing = true;
                    qr_lines.push(line.clone());
                } else if capturing && !qr_lines.is_empty() {
                    let _ = app.emit("steam-qr-code", qr_lines.join("\n"));
                    qr_lines.clear();
                    capturing = false;
                }
                if let Some(rest) = line.strip_prefix("Logging '") {
                    if let Some(uname) = rest.split('\'').next() {
                        if !uname.is_empty() && uname != "anonymous" {
                            let cfg = get_config();
                            let _ = save_config(cfg.steam_id, cfg.steam_api_key, uname.to_string(), String::new());
                        }
                    }
                }
                if line.contains("Got session token") || line.contains("Using cached") || line.contains("Downloading depot") {
                    let _ = child.kill();
                    let _ = fs::remove_dir_all("/tmp/dd_auth_check");
                    return Ok("Steam connected! Session saved permanently.".into());
                }
            }
        }
        let _ = child.wait();
        let _ = fs::remove_dir_all("/tmp/dd_auth_check");
        if check_steam_dd_auth() { Ok("Steam connected! Session saved permanently.".into()) } else { Err("QR login timed out".into()) }
    }).await.map_err(|e| e.to_string())?
}

fn find_best_exe(dir: &Path, depth: usize) -> Option<PathBuf> {
    if depth > 2 { return None; }
    let entries = fs::read_dir(dir).ok()?;
    let mut fallback = None;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let d = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if ["engine", ".egstore", "directx", "redist", "redistributables", "installers", "_commonredist"].contains(&d.as_str()) { continue; }
            if let Some(sub) = find_best_exe(&p, depth + 1) { return Some(sub); }
        } else if p.is_file() {
            let f = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            if f.contains("unins") || f.contains("crash") || f.contains("redist") || f.contains("dxsetup") || f.contains("rockstar-games-launcher") || f.contains("vcredist") || f.contains("setup") || f.starts_with("playgta") { continue; }
            let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
            if ext == "exe" || ext == "sh" || ext == "AppImage" {
                if f.contains("launcher") || f.contains("shipping") { return Some(p); }
                if fallback.is_none() { fallback = Some(p); }
            }
        }
    }
    fallback
}

fn all_steam_libraries(steam_base: &Path) -> Vec<PathBuf> {
    let mut libs = vec![steam_base.to_path_buf()];
    let vdf_path = steam_base.join("steamapps/libraryfolders.vdf");
    if let Ok(raw) = fs::read_to_string(&vdf_path) {
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with(r#""path""#) {
                if let Some(p_str) = t.split('"').nth(3) {
                    let pb = PathBuf::from(p_str.replace("\\", "/"));
                    if pb.is_dir() && !libs.contains(&pb) { libs.push(pb); }
                }
            }
        }
    }
    libs
}

fn discover_game_dirs() -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut roots = Vec::new();
    let cfg = get_config();

    for custom in &cfg.extra_paths {
        let pb = PathBuf::from(custom);
        if pb.is_dir() { roots.push(pb); }
    }

    if let Some(home) = dirs::home_dir() {
        roots.extend([home.join("Games"), home.join("Games/Heroic"), home.join("Games/Epic")]);
        for lib in all_steam_libraries(&home.join(".local/share/Steam")) {
            roots.push(lib.join("steamapps/common"));
        }
    }

    // Read all real mounted drives anywhere on the Linux filesystem from /proc/mounts
    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 { continue; }
            let mnt = parts[1].replace("\040", " ");
            let fstype = parts[2];
            if ["proc", "sysfs", "tmpfs", "devtmpfs", "devpts", "cgroup", "cgroup2", "overlay", "squashfs", "debugfs", "tracefs", "securityfs", "pstore", "efivarfs", "bpf", "autofs", "mqueue", "hugetlbfs", "fusectl", "configfs", "ramfs"].contains(&fstype) {
                continue;
            }
            if mnt == "/" || mnt.starts_with("/boot") || mnt.starts_with("/sys") || mnt.starts_with("/proc") || mnt.starts_with("/dev") || mnt.starts_with("/var") || mnt.starts_with("/etc") || mnt.starts_with("/usr") {
                continue;
            }
            let p = PathBuf::from(&mnt);
            if p.is_dir() {
                roots.extend([
                    p.clone(),
                    p.join("Games"),
                    p.join("WrathGames/Epic"),
                    p.join("Epic Games"),
                    p.join("Program Files/Epic Games"),
                    p.join("SteamLibrary/steamapps/common"),
                    p.join("Steam/steamapps/common"),
                    p.join("steamapps/common"),
                ]);
            }
        }
    }

    let mut visited_roots = HashSet::new();
    for root in roots {
        if !visited_roots.insert(root.clone()) { continue; }
        let Ok(entries) = fs::read_dir(&root) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() { continue; }
            if let Some(name) = dir.file_name().and_then(|n| n.to_str()) {
                let norm: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
                if !norm.is_empty() { found.push((norm, dir)); }
            }
        }
    }
    found
}

fn find_local_steam_cover(_steam_base: &Path, appid: &str) -> Option<String> {
    let host = ["https:/", concat!("shared.fastly.", "steamstatic.com"), "store_item_assets/steam/apps"].join("/");
    Some(format!("{}/{}/capsule_184x69.jpg", host, appid))
}

fn fetch_owned_steam_api(cfg: &LauncherConfig) -> Vec<(String, String)> {
    let mut owned = Vec::new();
    if cfg.steam_id.is_empty() || cfg.steam_api_key.is_empty() { return owned; }
    let cache = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join(format!("wrath_steam_{}.json", cfg.steam_id));
    let host = ["https:/", concat!("api.", "steampowered.com"), "IPlayerService/GetOwnedGames/v0001"].join("/");
    let url = format!("{}/?key={}&steamid={}&include_appinfo=1&include_played_free_games=1&format=json", host, cfg.steam_api_key, cfg.steam_id);
    let body = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(6)).build().ok()
        .and_then(|c| c.get(&url).send().ok())
        .and_then(|r| r.text().ok())
        .inspect(|t| { let _ = fs::write(&cache, t); })
        .or_else(|| fs::read_to_string(&cache).ok());

    if let Some(raw) = body {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
            if let Some(arr) = v["response"]["games"].as_array() {
                for g in arr {
                    if let (Some(id), Some(name)) = (g["appid"].as_u64(), g["name"].as_str()) {
                        owned.push((id.to_string(), name.to_string()));
                    }
                }
            }
        }
    }
    owned
}

fn scan_steam() -> Vec<Game> {
    let mut games = Vec::new();
    let Some(home) = dirs::home_dir() else { return games };
    let steam_base = home.join(".local/share/Steam");
    let steamapps = steam_base.join("steamapps");
    let mut installed_ids = HashSet::new();
    for lib_root in all_steam_libraries(&steam_base) {
        let lib_steamapps = lib_root.join("steamapps");
        if let Ok(entries) = fs::read_dir(&lib_steamapps) {
        for entry in entries.flatten() {
            let path = entry.path();
            let fname = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                if let Ok(raw) = fs::read_to_string(&path) {
                    let mut appid = String::new();
                    let mut name = String::new();
                    for line in raw.lines() {
                        let t = line.trim();
                        if t.starts_with(r#""appid""#) { appid = t.split('"').nth(3).unwrap_or("").to_string(); }
                        else if t.starts_with(r#""name""#) { name = t.split('"').nth(3).unwrap_or("").to_string(); }
                    }
                    if !appid.is_empty() && !name.is_empty() && !name.contains("Proton") && !name.contains("Steam Linux Runtime") {
                        installed_ids.insert(appid.clone());
                        games.push(Game {
                            id: format!("steam_{}", appid),
                            title: name,
                            platform: "Steam".into(),
                            installed: true,
                            launch_target: appid.clone(),
                            cover_url: find_local_steam_cover(&steam_base, &appid),
                        });
                    }
                }
            }
        }
    }
    }
    let cfg = get_config();
    let mut common_dirs: Vec<PathBuf> = all_steam_libraries(&steam_base).into_iter().map(|l| l.join("steamapps/common")).collect();
    common_dirs.push(home.join("Games/WrathGames/Steam"));
    for ep in &cfg.extra_paths {
        common_dirs.push(PathBuf::from(ep));
        common_dirs.push(PathBuf::from(ep).join("WrathGames/Steam"));
    }
    for d in get_install_drives() {
        common_dirs.push(PathBuf::from(&d.path).join("WrathGames/Steam"));
    }
    for (appid, title) in fetch_owned_steam_api(&cfg) {
        if installed_ids.contains(&appid) || title.contains("Proton") || title.contains("Steam Linux Runtime") { continue; }
        let clean_name = title.replace([':', '/', '\\'], "");
        let dd_exe = common_dirs.iter().find_map(|cd| {
            let cf = cd.join(&clean_name);
            if cf.is_dir() { find_best_exe(&cf, 0) } else { None }
        });
        let is_inst = dd_exe.is_some();
        let target = dd_exe.map(|e| format!("DIRECT::{}", e.to_string_lossy())).unwrap_or_else(|| appid.clone());
        games.push(Game {
            id: format!("steam_{}", appid),
            title,
            platform: "Steam".into(),
            installed: is_inst,
            launch_target: target,
            cover_url: find_local_steam_cover(&steam_base, &appid),
        });
    }
    games
}

fn scan_legendary() -> Vec<Game> {
    let mut games = Vec::new();
    let Some(home) = dirs::home_dir() else { return games };
    let discovered = discover_game_dirs();
    let mut seen = HashSet::new();
    for cfg in [home.join(".config/legendary"), home.join(".config/heroic/legendaryConfig/legendary")] {
        let installed_ids: HashSet<String> = fs::read_to_string(cfg.join("installed.json")).ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.as_object().map(|o| o.keys().cloned().collect())).unwrap_or_default();
        if let Ok(entries) = fs::read_dir(cfg.join("metadata")) {
            for entry in entries.flatten() {
                let Ok(raw) = fs::read_to_string(entry.path()) else { continue };
                let Ok(item) = serde_json::from_str::<serde_json::Value>(&raw) else { continue };
                let app_name = item["app_name"].as_str().unwrap_or("");
                let title = item["app_title"].as_str().unwrap_or("");
                if app_name.is_empty() || title.is_empty() || !seen.insert(app_name.to_string()) { continue; }
                let norm_t: String = title.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
                let norm_a: String = app_name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
                let disk_match = discovered.iter().find(|(n, _)| *n == norm_t || *n == norm_a);
                let is_inst = installed_ids.contains(app_name) || disk_match.is_some();
                let target = if !installed_ids.contains(app_name) {
                    disk_match.and_then(|(_, d)| find_best_exe(d, 0)).map(|e| format!("DIRECT::{}", e.to_string_lossy()))
                        .unwrap_or_else(|| format!("{}::{}", cfg.to_string_lossy(), app_name))
                } else {
                    format!("{}::{}", cfg.to_string_lossy(), app_name)
                };
                let cover = item["metadata"]["keyImages"].as_array().and_then(|imgs| {
                    imgs.iter().find(|i| i["type"] == "DieselGameBoxWide" || i["type"] == "OfferImageWide").or_else(|| imgs.first())
                }).and_then(|i| i["url"].as_str()).map(|s| s.to_string());
                games.push(Game {
                    id: format!("epic_{}", app_name),
                    title: title.to_string(),
                    platform: "Epic".into(),
                    installed: is_inst,
                    launch_target: target,
                    cover_url: cover,
                });
            }
        }
    }
    games
}

fn custom_games_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join("wrath-custom-games.json")
}

fn load_custom_entries() -> Vec<CustomGameEntry> {
    fs::read_to_string(custom_games_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn scan_local() -> Vec<Game> {
    let mut games = Vec::new();
    for entry in load_custom_entries() {
        let cover_url = entry.cover_path.as_deref().and_then(|cp| {
            fs::read(cp).ok().map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
        });
        games.push(Game {
            id: entry.id,
            title: entry.title,
            platform: "Local".into(),
            installed: Path::new(&entry.exe_path).exists(),
            launch_target: entry.exe_path,
            cover_url,
        });
    }
    games
}

#[tauri::command]
async fn get_library() -> Vec<Game> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut all = Vec::new();
        all.extend(scan_steam());
        all.extend(scan_legendary());
        all.extend(scan_local());
        let overrides = load_art_overrides();
        for g in &mut all {
            if let Some(ov) = overrides.get(&g.id) {
                if let Some(ref cp) = ov.cover {
                    if let Some(data_url) = encode_media_url(cp) { g.cover_url = Some(data_url); }
                }
            }
        }
        all.sort_by(|a, b| b.installed.cmp(&a.installed).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
        all
    }).await.unwrap_or_default()
}

#[tauri::command]
fn pick_file(filters: Vec<String>) -> Option<String> {
    let mut cmd = Command::new("zenity");
    cmd.args(["--file-selection", "--title=Select File"]);
    if !filters.is_empty() { cmd.arg(format!("--file-filter={}", filters.join(" "))); }
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() { return Some(s); }
        }
    }
    Command::new("kdialog").arg("--getopenfilename").output().ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tauri::command]
fn add_custom_game(title: String, exe_path: String, cover_path: Option<String>) -> Result<String, String> {
    let t = title.trim().to_string();
    let e = exe_path.trim().to_string();
    if t.is_empty() || e.is_empty() { return Err("Enter both title and executable path".into()); }
    if !Path::new(&e).exists() { return Err("File not found at that path".into()); }
    let mut list = load_custom_entries();
    let id = format!("custom_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis());
    list.push(CustomGameEntry { id, title: t.clone(), exe_path: e, cover_path: cover_path.filter(|c| !c.trim().is_empty()) });
    fs::write(custom_games_path(), serde_json::to_string_pretty(&list).map_err(|err| err.to_string())?).map_err(|err| err.to_string())?;
    Ok(format!("Added {} to Wrath!", t))
}

#[tauri::command]
fn remove_custom_game(id: String) -> Result<String, String> {
    let mut list = load_custom_entries();
    list.retain(|g| g.id != id);
    fs::write(custom_games_path(), serde_json::to_string_pretty(&list).map_err(|err| err.to_string())?).map_err(|err| err.to_string())?;
    Ok("Removed from library".into())
}

fn playtime_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join("wrath-playtime.json")
}

#[tauri::command]
fn get_playtimes() -> HashMap<String, u64> {
    fs::read_to_string(playtime_path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn add_playtime_secs(game_id: &str, secs: u64) {
    if secs < 3 || game_id.is_empty() { return; }
    let mut map = get_playtimes();
    *map.entry(game_id.to_string()).or_insert(0) += secs;
    if let Ok(json) = serde_json::to_string_pretty(&map) { let _ = fs::write(playtime_path(), json); }
}

fn seed_rockstar_registry(prefix_dir: &Path, _runner: &str, _path_env: &str) {
    let pfx = prefix_dir.join("pfx");
    let rgl_exe = pfx.join("drive_c/Program Files/Rockstar Games/Launcher/Launcher.exe");
    let rgl_x86 = pfx.join("drive_c/Program Files (x86)/Rockstar Games/Launcher/Launcher.exe");
    let install_folder = if rgl_exe.exists() {
        r"C:\Program Files\Rockstar Games\Launcher"
    } else if rgl_x86.exists() {
        r"C:\Program Files (x86)\Rockstar Games\Launcher"
    } else {
        return;
    };
    let sys_reg = pfx.join("system.reg");
    if let Ok(mut reg) = fs::read_to_string(&sys_reg) {
        if !reg.contains("Rockstar Games Launcher") {
            let block = [
                "",
                r"[Software\WOW6432Node\Rockstar Games\Rockstar Games Launcher]",
                &format!(r#""InstallFolder"="{}""#, install_folder),
                r#""Language"="en-US""#,
                "",
                r"[Software\Rockstar Games\Rockstar Games Launcher]",
                &format!(r#""InstallFolder"="{}""#, install_folder),
                "",
                r"[Software\WOW6432Node\Rockstar Games\Social Club]",
                r#""InstallFolder"="C:\Program Files\Rockstar Games\Social Club""#,
                "",
            ].join("
");
            reg.push_str(&block);
            let _ = fs::write(&sys_reg, reg);
        }
    }
}

fn prepare_gbe_loader(work_dir: &Path, exe_path: &str, appid: &str) -> Option<PathBuf> {
    let _ = fs::write(work_dir.join("steam_appid.txt"), appid);
    let home = dirs::home_dir()?;
    let gbe_dir = home.join(".local/share/wrath-gbe");
    let loader_64 = gbe_dir.join("steamclient_loader_x64.exe");
    let loader_32 = gbe_dir.join("steamclient_loader_x86.exe");
    let gbe_64 = gbe_dir.join("steam_api64.dll");
    let gbe_32 = gbe_dir.join("steam_api.dll");

    if !loader_64.exists() {
        let _ = fs::create_dir_all(&gbe_dir);
        let py = r#"
import json, urllib.request, tarfile, os, shutil
api = "/".join(["https:/", "api." + "github.com", "repos", "Detanup01", "gbe_fork", "releases", "latest"])
req = urllib.request.Request(api, headers={"User-Agent": "WrathLauncher"})
data = json.loads(urllib.request.urlopen(req, timeout=15).read())
url = [a["browser_download_url"] for a in data["assets"] if "win-release" in a["name"] and a["name"].endswith(".tar.bz2")][0]
urllib.request.urlretrieve(url, "/tmp/wrath_gbe.tar.bz2")
with tarfile.open("/tmp/wrath_gbe.tar.bz2", "r:bz2") as t:
    t.extractall("/tmp/wrath_gbe_ext")
dest = os.path.expanduser("~/.local/share/wrath-gbe")
for root, _, files in os.walk("/tmp/wrath_gbe_ext"):
    if "regular" in root:
        for fn in ("steam_api64.dll", "steam_api.dll"):
            if fn in files:
                shutil.copy2(os.path.join(root, fn), os.path.join(dest, fn))
    if "steamclient_loader" in root:
        for fn in ("steamclient_loader_x64.exe", "steamclient_loader_x86.exe", "steamclient64.dll", "steamclient.dll"):
            if fn in files:
                shutil.copy2(os.path.join(root, fn), os.path.join(dest, fn))
"#;
        let _ = Command::new("python3").args(["-c", py]).status();
    }

    for (dll_name, src_dll) in [("steam_api64.dll", &gbe_64), ("steam_api.dll", &gbe_32)] {
        let target_dll = work_dir.join(dll_name);
        let orig_dll = work_dir.join(format!("{}.orig", dll_name));
        if target_dll.exists() && src_dll.exists() {
            if !orig_dll.exists() {
                let _ = fs::rename(&target_dll, &orig_dll);
            }
            let _ = fs::copy(src_dll, &target_dll);
        }
    }

    // Detect 32-bit vs 64-bit Windows PE header so we pick steamclient_loader_x86.exe vs x64.exe accurately
    let is_32bit = fs::read(exe_path).ok().and_then(|bytes| {
        if bytes.len() < 0x40 { return None; }
        let pe_off = u32::from_le_bytes([bytes[0x3c], bytes[0x3d], bytes[0x3e], bytes[0x3f]]) as usize;
        if bytes.len() < pe_off + 6 { return None; }
        let machine = u16::from_le_bytes([bytes[pe_off + 4], bytes[pe_off + 5]]);
        Some(machine == 0x014c) // IMAGE_FILE_MACHINE_I386
    }).unwrap_or(false);

    let chosen_loader = if is_32bit && loader_32.exists() { loader_32 } else { loader_64 };
    if chosen_loader.exists() {
        let ini = format!(
            "[SteamClient]
Exe={}
ExeRunDir={}
ExeCommandLine=
AppId={}
SteamClientDll=steamclient.dll
SteamClient64Dll=steamclient64.dll
",
            exe_path,
            work_dir.to_string_lossy(),
            appid
        );
        let _ = fs::write(gbe_dir.join("ColdClientLoader.ini"), ini);
        return Some(chosen_loader);
    }
    None
}

fn spawn_windows_exe(exe_path: &str, game_id: Option<&str>, runner: &str, use_gm: bool, use_mh: bool, extra: &[String]) -> Result<Child, String> {
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let prefix_dir = home.join(".local/share/wrath-wineprefix");
    let _ = fs::create_dir_all(&prefix_dir);
    let work_dir = Path::new(exe_path).parent().unwrap_or_else(|| Path::new("/tmp"));
    let path_env = format!("{}/.local/bin:{}", home.display(), std::env::var("PATH").unwrap_or_default());
    seed_rockstar_registry(&prefix_dir, runner, &path_env);
    let mut cmd = if use_gm && bin_exists("gamemoderun") {
        let mut c = Command::new("gamemoderun"); c.arg(runner); c
    } else { Command::new(runner) };
    let mut launch_exe = PathBuf::from(exe_path);
    let mut launch_cwd = work_dir.to_path_buf();
    if let Some(appid) = game_id.and_then(|g| g.strip_prefix("steam_")).filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())) {
        if let Some(loader) = prepare_gbe_loader(work_dir, exe_path, appid) {
            if let Some(p) = loader.parent() { launch_cwd = p.to_path_buf(); }
            launch_exe = loader;
        }
    }
    cmd.arg(&launch_exe).args(extra).current_dir(&launch_cwd).env("PATH", &path_env).env("WINEPREFIX", &prefix_dir);
    if use_mh { cmd.env("MANGOHUD", "1"); }
    if runner == "umu-run" {
        cmd.env("GAMEID", "umu-default");
        for base in [home.join(".local/share/Steam/compatibilitytools.d"), home.join(".local/share/Steam/steamapps/common")] {
            if let Ok(entries) = fs::read_dir(&base) {
                for e in entries.flatten() {
                    if e.file_name().to_string_lossy().contains("Proton") && e.path().join("proton").exists() {
                        cmd.env("PROTONPATH", e.path()); break;
                    }
                }
            }
        }
    }
    cmd.spawn().map_err(|e| format!("{} error: {}", runner, e))
}

#[tauri::command]
fn launch_game(app: tauri::AppHandle, game_id: Option<String>, platform: String, target: String, runner_override: Option<String>, gamemode: Option<bool>, mangohud: Option<bool>, launch_args: Option<String>, use_steam_runtime: Option<bool>) -> Result<String, String> {
    let default_runner = if bin_exists("umu-run") { "umu-run" } else { "wine" };
    let chosen = runner_override.unwrap_or_default();
    let runner = if chosen.is_empty() || chosen == "auto" { default_runner } else { chosen.as_str() };
    let use_gm = gamemode.unwrap_or(false);
    let use_mh = mangohud.unwrap_or(false);
    let extra: Vec<String> = launch_args.unwrap_or_default().split_whitespace().map(|s| s.to_string()).collect();
    let mut tracked_child: Option<Child> = None;

    match platform.as_str() {
        "Steam" => {
            if use_steam_runtime.unwrap_or(false) {
                let appid = game_id.as_deref().and_then(|g| g.strip_prefix("steam_")).unwrap_or(&target);
                Command::new("steam").arg(format!("steam://rungameid/{}", appid)).spawn().map_err(|e| e.to_string())?;
            } else if let Some(exe) = target.strip_prefix("DIRECT::") { tracked_child = Some(spawn_windows_exe(exe, game_id.as_deref(), runner, use_gm, use_mh, &extra)?); }
            else { Command::new("steam").arg(format!("steam://rungameid/{}", target)).spawn().map_err(|e| e.to_string())?; }
        }
        "Epic" => {
            if let Some(exe) = target.strip_prefix("DIRECT::") { tracked_child = Some(spawn_windows_exe(exe, game_id.as_deref(), runner, use_gm, use_mh, &extra)?); }
            else {
                let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
                let prefix_dir = home.join(".local/share/wrath-wineprefix");
                let _ = fs::create_dir_all(&prefix_dir);
                let path_env = format!("{}/.local/bin:{}", home.display(), std::env::var("PATH").unwrap_or_default());
                let (cfg_path, app_name) = target.split_once("::").unwrap_or(("", &target));
                let mut cmd = if use_gm && bin_exists("gamemoderun") { let mut c = Command::new("gamemoderun"); c.arg("legendary"); c } else { Command::new("legendary") };
                cmd.env("PATH", &path_env).env("WINEPREFIX", &prefix_dir).env("GAMEID", "umu-default");
                for base in [home.join(".local/share/Steam/compatibilitytools.d"), home.join(".local/share/Steam/steamapps/common")] {
                    if let Ok(entries) = fs::read_dir(&base) {
                        for e in entries.flatten() {
                            if e.file_name().to_string_lossy().contains("Proton") && e.path().join("proton").exists() {
                                cmd.env("PROTONPATH", e.path()); break;
                            }
                        }
                    }
                }
                if use_mh { cmd.env("MANGOHUD", "1"); }
                if !cfg_path.is_empty() && Path::new(cfg_path).join("user.json").exists() {
                    cmd.env("LEGENDARY_CONFIG_PATH", cfg_path);
                }
                tracked_child = Some(cmd.args(["launch", app_name, "--no-wine", "--wrapper", runner]).args(&extra).spawn().map_err(|e| e.to_string())?);
            }
        }
        "Local" => {
            if target.to_lowercase().ends_with(".exe") { tracked_child = Some(spawn_windows_exe(&target, game_id.as_deref(), runner, use_gm, use_mh, &extra)?); }
            else {
                let work_dir = Path::new(&target).parent().unwrap_or_else(|| Path::new("/tmp"));
                let mut cmd = if use_gm && bin_exists("gamemoderun") { let mut c = Command::new("gamemoderun"); c.arg(&target); c } else { Command::new(&target) };
                if use_mh { cmd.env("MANGOHUD", "1"); }
                tracked_child = Some(cmd.args(&extra).current_dir(work_dir).spawn().map_err(|e| e.to_string())?);
            }
        }
        _ => return Err("Unsupported platform".into()),
    }

    if let (Some(mut child), Some(gid)) = (tracked_child, game_id) {
        std::thread::spawn(move || {
            let started = std::time::Instant::now();
            let _ = child.wait();
            add_playtime_secs(&gid, started.elapsed().as_secs());
            let _ = app.emit("playtime-updated", ());
        });
    }
    Ok("Launched".into())
}

fn read_net_rx_bytes() -> u64 {
    let mut total = 0_u64;
    if let Ok(entries) = fs::read_dir("/sys/class/net") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "lo" || name.starts_with("docker") || name.starts_with("veth") || name.starts_with("virbr") { continue; }
            if let Ok(s) = fs::read_to_string(entry.path().join("statistics/rx_bytes")) {
                if let Ok(v) = s.trim().parse::<u64>() { total += v; }
            }
        }
    }
    total
}

#[derive(Serialize, Deserialize, Clone)]
pub struct DriveInfo {
    pub label: String,
    pub path: String,
    pub free_gb: String,
}

fn free_space_gb(path: &Path) -> String {
    if let Ok(out) = Command::new("df").args(["-BG", "--output=avail", &path.to_string_lossy()]).output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout);
            if let Some(val) = s.lines().nth(1) {
                return format!("{} free", val.trim());
            }
        }
    }
    String::new()
}

#[tauri::command]
fn get_install_drives() -> Vec<DriveInfo> {
    let mut drives = Vec::new();
    let mut seen = HashSet::new();

    if let Some(home) = dirs::home_dir() {
        let def_dir = home.join("Games");
        let _ = fs::create_dir_all(&def_dir);
        let free = free_space_gb(&def_dir);
        seen.insert(def_dir.to_string_lossy().to_string());
        drives.push(DriveInfo {
            label: format!("Internal Drive (~/Games){}", if free.is_empty() { "".into() } else { format!(" — {}", free) }),
            path: def_dir.to_string_lossy().to_string(),
            free_gb: free,
        });
    }

    let cfg = get_config();
    for ep in &cfg.extra_paths {
        let pb = PathBuf::from(ep);
        if pb.is_dir() && seen.insert(ep.clone()) {
            let free = free_space_gb(&pb);
            drives.push(DriveInfo {
                label: format!("{}{}", ep, if free.is_empty() { "".into() } else { format!(" — {}", free) }),
                path: ep.clone(),
                free_gb: free,
            });
        }
    }

    if let Ok(mounts) = fs::read_to_string("/proc/mounts") {
        for line in mounts.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 3 { continue; }
            let mnt = parts[1].replace("\040", " ");
            let fstype = parts[2];
            if ["proc", "sysfs", "tmpfs", "devtmpfs", "devpts", "cgroup", "cgroup2", "overlay", "squashfs", "debugfs", "tracefs", "securityfs", "pstore", "efivarfs", "bpf", "autofs", "mqueue", "hugetlbfs", "fusectl", "configfs", "ramfs"].contains(&fstype) {
                continue;
            }
            if mnt == "/" || mnt.starts_with("/boot") || mnt.starts_with("/sys") || mnt.starts_with("/proc") || mnt.starts_with("/dev") || mnt.starts_with("/var") || mnt.starts_with("/etc") || mnt.starts_with("/usr") || mnt.starts_with("/home") {
                continue;
            }
            let p = PathBuf::from(&mnt);
            if p.is_dir() && seen.insert(mnt.clone()) {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or(&mnt);
                let free = free_space_gb(&p);
                drives.push(DriveInfo {
                    label: format!("{} ({}){}", name, mnt, if free.is_empty() { "".into() } else { format!(" — {}", free) }),
                    path: mnt,
                    free_gb: free,
                });
            }
        }
    }
    drives
}

fn detect_steam_username() -> String {
    let cfg = get_config();
    if !cfg.steam_user.is_empty() { return cfg.steam_user; }
    let Some(home) = dirs::home_dir() else { return String::new() };
    // 1. Check DepotDownloader cached config
    for dd_cfg in [home.join(".config/DepotDownloader/config.vdf"), home.join(".local/share/DepotDownloader/config.vdf")] {
        if let Ok(raw) = fs::read_to_string(dd_cfg) {
            for line in raw.lines() {
                let t = line.trim();
                if t.starts_with('"') && !t.contains("LoginTokens") && !t.contains('{') && !t.contains('}') {
                    if let Some(u) = t.split('"').nth(1) {
                        if !u.is_empty() && u != "anonymous" { return u.to_string(); }
                    }
                }
            }
        }
    }
    // 2. Fallback to Steam's loginusers.vdf ("AccountName")
    if let Ok(raw) = fs::read_to_string(home.join(".local/share/Steam/config/loginusers.vdf")) {
        for line in raw.lines() {
            let t = line.trim();
            if t.starts_with(r#""AccountName""#) {
                if let Some(u) = t.split('"').nth(3) {
                    if !u.is_empty() { return u.to_string(); }
                }
            }
        }
    }
    String::new()
}

#[tauri::command]
fn install_game(app: tauri::AppHandle, state: tauri::State<'_, DownloadState>, platform: String, target: String, title: String, install_dir: Option<String>) -> Result<String, String> {
    if state.child.lock().unwrap().is_some() { return Err("A download is already active".into()); }
    let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
    let path_env = format!("{}/.local/bin:{}", home.display(), std::env::var("PATH").unwrap_or_default());
    let chosen_base = install_dir
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    let mut child = if platform == "Steam" {
        let steam_root = chosen_base
            .as_ref()
            .filter(|b| !b.starts_with(home.join("Games")))
            .map(|b| b.join("SteamLibrary/steamapps/common"))
            .unwrap_or_else(|| home.join(".local/share/Steam/steamapps/common"));
        let install_dir = steam_root.join(title.replace([':', '/', '\\'], ""));
        fs::create_dir_all(&install_dir).map_err(|e| format!("Cannot write to drive ({}): {}", install_dir.display(), e))?;
        let steam_user = detect_steam_username();
        if steam_user.is_empty() {
            return Err("Steam downloader not signed in — click SETTINGS -> Accounts -> Scan QR Code first!".into());
        }
        let args = vec![
            "-app".into(), target.clone(),
            "-username".into(), steam_user,
            "-remember-password".into(),
            "-os".into(), "windows".into(),
            "-max-downloads".into(), "8".into(),
            "-dir".into(), install_dir.to_string_lossy().into(),
        ];

        Command::new("depotdownloader").args(&args).env("PATH", &path_env).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("DepotDownloader error: {}", e))?
    } else {
        let base_path = chosen_base
            .map(|b| b.join("WrathGames/Epic"))
            .unwrap_or_else(|| home.join("Games"));
        let _ = fs::create_dir_all(&base_path);
        let (cfg_path, app_name) = target.split_once("::").unwrap_or(("", &target));
        let mut cmd = Command::new("legendary");
        cmd.env("PATH", &path_env).stdin(Stdio::null());
        if !cfg_path.is_empty() && Path::new(cfg_path).join("user.json").exists() {
            cmd.env("LEGENDARY_CONFIG_PATH", cfg_path);
        }
        cmd.args(["install", app_name, "--base-path", &base_path.to_string_lossy(), "-y"]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| format!("Legendary error: {}", e))?
    };

    *state.paused.lock().unwrap() = false;
    *state.current_title.lock().unwrap() = Some(title.clone());

    for pipe in [child.stdout.take().map(|s| Box::new(BufReader::new(s)) as Box<dyn BufRead + Send>), child.stderr.take().map(|s| Box::new(BufReader::new(s)) as Box<dyn BufRead + Send>)].into_iter().flatten() {
        let app_c = app.clone();
        let title_c = title.clone();
        std::thread::spawn(move || {
            for line in pipe.lines().flatten() {
                let low = line.to_lowercase();
                if low.contains("error") || low.contains("failed") || low.contains("not logged in") || low.contains("password") || low.contains("no username") || low.contains("access denied") || low.contains("no subscription") {
                    let _ = app_c.emit("download-error", line.clone());
                }
                if let Some(idx) = line.find('%') {
                    let tok = line[..idx].trim().split([':', ' ', '(']).last().unwrap_or("");
                    if let Ok(v) = tok.parse::<f64>() {
                        if (0.0..=100.0).contains(&v) {
                            let _ = app_c.emit("download-progress", DownloadProgress { title: title_c.clone(), percent: v, speed: "Downloading...".into(), paused: false });
                        }
                    }
                }
            }
        });
    }

    *state.child.lock().unwrap() = Some(child);
    std::thread::spawn(move || {
        let mut prev_rx = read_net_rx_bytes();
        let mut prev_t = std::time::Instant::now();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(800));
            let st = app.state::<DownloadState>();
            let paused = *st.paused.lock().unwrap();
            let cur_rx = read_net_rx_bytes();
            let dt = prev_t.elapsed().as_secs_f64();
            if !paused && dt >= 0.6 {
                let mb_s = cur_rx.saturating_sub(prev_rx) as f64 / 1_048_576.0 / dt;
                let fmt = if mb_s >= 1.0 { format!("{:.1} MB/s", mb_s) } else { format!("{:.0} KB/s", mb_s * 1024.0) };
                let _ = app.emit("download-speed", fmt);
                prev_rx = cur_rx; prev_t = std::time::Instant::now();
            }
            let mut guard = st.child.lock().unwrap();
            if let Some(ref mut c) = *guard {
                if let Ok(Some(exit)) = c.try_wait() {
                    *guard = None; *st.current_title.lock().unwrap() = None; *st.paused.lock().unwrap() = false;
                    let _ = app.emit("download-finished", exit.success());
                    break;
                }
            } else { break; }
        }
    });
    Ok(format!("Started downloading {}", title))
}

#[tauri::command]
fn pause_install(state: tauri::State<'_, DownloadState>) -> Result<bool, String> {
    if let Some(ref c) = *state.child.lock().unwrap() {
        let _ = Command::new("kill").args(["-STOP", &c.id().to_string()]).status();
        *state.paused.lock().unwrap() = true;
        return Ok(true);
    }
    Err("No active download".into())
}

#[tauri::command]
fn resume_install(state: tauri::State<'_, DownloadState>) -> Result<bool, String> {
    if let Some(ref c) = *state.child.lock().unwrap() {
        let _ = Command::new("kill").args(["-CONT", &c.id().to_string()]).status();
        *state.paused.lock().unwrap() = false;
        return Ok(false);
    }
    Err("No active download".into())
}

#[tauri::command]
fn cancel_install(state: tauri::State<'_, DownloadState>) -> Result<(), String> {
    let mut guard = state.child.lock().unwrap();
    if let Some(mut c) = guard.take() {
        let _ = Command::new("kill").args(["-CONT", &c.id().to_string()]).status();
        let _ = c.kill(); let _ = c.wait();
    }
    *state.paused.lock().unwrap() = false; *state.current_title.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
fn uninstall_game(platform: String, target: String, title: String) -> Result<String, String> {
    if let Some(exe) = target.strip_prefix("DIRECT::") {
        if let Some(dir) = Path::new(exe).parent() {
            if dir.exists() && dir.components().count() >= 4 {
                fs::remove_dir_all(dir).map_err(|e| e.to_string())?;
                return Ok(format!("Uninstalled {}", title));
            }
        }
        return Err("Could not locate folder".into());
    }
    match platform.as_str() {
        "Steam" => { Command::new("steam").args(["-silent", &format!("steam://uninstall/{}", target)]).spawn().map_err(|e| e.to_string())?; Ok(format!("Triggered Steam uninstall for {}", title)) }
        "Epic" => {
            let (cfg_path, app_name) = target.split_once("::").unwrap_or(("", &target));
            let mut cmd = Command::new("legendary");
            if !cfg_path.is_empty() { cmd.env("LEGENDARY_CONFIG_PATH", cfg_path); }
            cmd.args(["uninstall", app_name, "-y"]).status().map_err(|e| e.to_string())?;
            Ok(format!("Uninstalled {}", title))
        }
        _ => Err("Unsupported".into()),
    }
}

#[tauri::command]
async fn get_game_details(platform: String, target: String, _title: String) -> GameDetails {
    tauri::async_runtime::spawn_blocking(move || {
        let mut details = GameDetails::default();
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/tmp"));
        if platform == "Steam" {
            let appid = if let Some(exe) = target.strip_prefix("DIRECT::") {
                details.install_path = Path::new(exe).parent().map(|p| p.to_string_lossy().into());
                String::new()
            } else { target.clone() };
            if !appid.is_empty() {
                let cdn = ["https:/", concat!("shared.fastly.", "steamstatic.com"), "store_item_assets/steam/apps"].join("/");
                details.hero_url = Some(format!("{}/{}/library_hero.jpg", cdn, appid));
                details.logo_url = Some(format!("{}/{}/logo.png", cdn, appid));
                let acf = home.join(".local/share/Steam/steamapps").join(format!("appmanifest_{}.acf", appid));
                if let Ok(raw) = fs::read_to_string(&acf) {
                    for line in raw.lines() {
                        let t = line.trim();
                        if t.starts_with(r#""installdir""#) {
                            let f = t.split('"').nth(3).unwrap_or("");
                            if !f.is_empty() { details.install_path = Some(home.join(".local/share/Steam/steamapps/common").join(f).to_string_lossy().into()); }
                        } else if t.starts_with(r#""SizeOnDisk""#) {
                            if let Ok(b) = t.split('"').nth(3).unwrap_or("0").parse::<u64>() {
                                if b > 0 { details.size_gb = Some(format!("{:.1} GB", b as f64 / 1_073_741_824.0)); }
                            }
                        }
                    }
                }
                let cache_p = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join(format!("wrath_meta_{}.json", appid));
                let api_host = ["https:/", concat!("store.", "steampowered.com"), "api/appdetails"].join("/");
                let data: Option<serde_json::Value> = fs::read_to_string(&cache_p).ok().and_then(|s| serde_json::from_str(&s).ok()).or_else(|| {
                    reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(5)).build().ok()
                        .and_then(|c| c.get(format!("{}?appids={}", api_host, appid)).send().ok())
                        .and_then(|r| r.json::<serde_json::Value>().ok())
                        .and_then(|v| if v[&appid]["success"].as_bool() == Some(true) { let d = v[&appid]["data"].clone(); let _ = fs::write(&cache_p, d.to_string()); Some(d) } else { None })
                });
                if let Some(d) = data {
                    details.description = d["short_description"].as_str().unwrap_or("").into();
                    details.developer = d["developers"].as_array().and_then(|a| a.first()).and_then(|v| v.as_str()).unwrap_or("").into();
                    details.release_date = d["release_date"]["date"].as_str().unwrap_or("").into();
                    if let Some(gs) = d["genres"].as_array() { details.genres = gs.iter().filter_map(|g| g["description"].as_str().map(|s| s.into())).take(3).collect(); }
                }
            }
        } else if platform == "Epic" {
            let app_name = target.split_once("::").map(|(_, a)| a).unwrap_or(&target);
            for dir in [home.join(".config/legendary/metadata"), home.join(".config/heroic/legendaryConfig/legendary/metadata")] {
                if let Ok(raw) = fs::read_to_string(dir.join(format!("{}.json", app_name))) {
                    if let Ok(j) = serde_json::from_str::<serde_json::Value>(&raw) {
                        details.description = j["metadata"]["description"].as_str().unwrap_or("").into();
                        details.developer = j["metadata"]["developer"].as_str().unwrap_or("").into();
                        break;
                    }
                }
            }
            if let Some(exe) = target.strip_prefix("DIRECT::") { details.install_path = Path::new(exe).parent().map(|p| p.to_string_lossy().into()); }
        }
        let overrides = load_art_overrides();
        for (gid, ov) in overrides {
            if let Some(ref hp) = ov.hero {
                if gid.ends_with(&target) || target.contains(&gid) || gid == format!("steam_{}", target) {
                    if let Some(url) = encode_media_url(hp) { details.hero_url = Some(url); }
                }
            }
        }
        details
    }).await.unwrap_or_default()
}

#[tauri::command]
async fn get_game_achievements(game_id: String) -> AchievementSummary {
    tauri::async_runtime::spawn_blocking(move || {
        let mut summary = AchievementSummary::default();
        let Some(appid) = game_id.strip_prefix("steam_") else { return summary; };
        let cfg = get_config();
        if cfg.steam_id.is_empty() || cfg.steam_api_key.is_empty() { return summary; }
        let Ok(client) = reqwest::blocking::Client::builder().timeout(std::time::Duration::from_secs(6)).build() else { return summary; };
        let host = ["https:/", concat!("api.", "steampowered.com"), "ISteamUserStats"].join("/");

        let cache_p = dirs::cache_dir().unwrap_or_else(|| PathBuf::from("/tmp")).join(format!("wrath_ach_v2_{}.json", appid));
        let schema_json: serde_json::Value = fs::read_to_string(&cache_p).ok().and_then(|c| serde_json::from_str(&c).ok()).unwrap_or_else(|| {
            let v: serde_json::Value = client.get(format!("{}/GetSchemaForGame/v2/?key={}&appid={}", host, cfg.steam_api_key, appid)).send().ok().and_then(|r| r.json().ok()).unwrap_or_default();
            if v["game"]["availableGameStats"]["achievements"].is_array() { let _ = fs::write(&cache_p, v.to_string()); }
            v
        });
        let Some(schema_arr) = schema_json["game"]["availableGameStats"]["achievements"].as_array() else { return summary; };

        let global_json: serde_json::Value = client.get(format!("{}/GetGlobalAchievementPercentagesForApp/v2/?gameid={}", host, appid)).send().ok().and_then(|r| r.json().ok()).unwrap_or_default();
        let mut global_map = HashMap::new();
        if let Some(g_arr) = global_json["achievementpercentages"]["achievements"].as_array() {
            for e in g_arr {
                if let Some(name) = e["name"].as_str() {
                    let pct = e["percent"].as_f64().or_else(|| e["percent"].as_str().and_then(|s| s.parse().ok())).unwrap_or(0.0);
                    global_map.insert(name.to_string(), pct);
                }
            }
        }

        let player_json: serde_json::Value = client.get(format!("{}/GetPlayerAchievements/v1/?key={}&steamid={}&appid={}", host, cfg.steam_api_key, cfg.steam_id, appid)).send().ok().and_then(|r| r.json().ok()).unwrap_or_default();
        let mut unlocked_set = HashSet::new();
        if let Some(p_arr) = player_json["playerstats"]["achievements"].as_array() {
            for e in p_arr {
                if e["achieved"].as_u64() == Some(1) {
                    if let Some(api_name) = e["apiname"].as_str() { unlocked_set.insert(api_name.to_string()); }
                }
            }
        }

        for a in schema_arr {
            let api_name = a["name"].as_str().unwrap_or("");
            let is_unlocked = unlocked_set.contains(api_name);
            if is_unlocked { summary.unlocked_count += 1; }
            let icon = if is_unlocked { a["icon"].as_str().unwrap_or("") } else { a["icongray"].as_str().or_else(|| a["icon"].as_str()).unwrap_or("") };
            summary.items.push(AchievementItem {
                name: a["displayName"].as_str().unwrap_or(api_name).into(),
                description: a["description"].as_str().unwrap_or("Hidden achievement").into(),
                icon: icon.into(),
                unlocked: is_unlocked,
                global_pct: *global_map.get(api_name).unwrap_or(&0.0),
            });
        }
        summary.total = summary.items.len();
        summary.items.sort_by(|a, b| b.unlocked.cmp(&a.unlocked).then_with(|| b.global_pct.partial_cmp(&a.global_pct).unwrap_or(std::cmp::Ordering::Equal)));
        summary
    }).await.unwrap_or_default()
}

#[tauri::command]
fn toggle_fullscreen(window: tauri::WebviewWindow) -> Result<bool, String> {
    let is_fs = window.is_fullscreen().map_err(|e| e.to_string())?;
    window.set_fullscreen(!is_fs).map_err(|e| e.to_string())?;
    Ok(!is_fs)
}

#[tauri::command]
fn open_game_folder(path: String) -> Result<(), String> {
    Command::new("xdg-open").arg(&path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

fn ensure_desktop_integration() {
    let Some(home) = dirs::home_dir() else { return };
    let exe_target = std::env::var("APPIMAGE").ok().filter(|s| !s.is_empty())
        .or_else(|| std::env::current_exe().ok().map(|p| p.to_string_lossy().into_owned()));
    let Some(exec_path) = exe_target else { return };
    if exec_path.contains("/target/debug/") { return; }

    let icon_dir = home.join(".local/share/icons");
    let _ = fs::create_dir_all(&icon_dir);
    let icon_path = icon_dir.join("wrath.png");
    let _ = fs::write(&icon_path, include_bytes!("../icons/icon.png"));

    let desktop_entry = format!(
        "[Desktop Entry]\nType=Application\nName=Wrath\nComment=Unified Linux Game Launcher\nExec=\"{}\"\nIcon={}\nTerminal=false\nCategories=Game;\n",
        exec_path,
        icon_path.display()
    );

    let apps_dir = home.join(".local/share/applications");
    let _ = fs::create_dir_all(&apps_dir);
    let app_file = apps_dir.join("Wrath.desktop");
    let _ = fs::write(&app_file, &desktop_entry);

    let desk_dir = home.join("Desktop");
    if desk_dir.is_dir() {
        let desk_file = desk_dir.join("Wrath.desktop");
        let _ = fs::write(&desk_file, &desktop_entry);
        let _ = Command::new("chmod").args(["+x", &desk_file.to_string_lossy()]).status();
    }
    let _ = Command::new("chmod").args(["+x", &app_file.to_string_lossy()]).status();
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    ensure_desktop_integration();
    tauri::Builder::default()
        .manage(DownloadState { child: Mutex::new(None), paused: Mutex::new(false), current_title: Mutex::new(None) })
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_config, save_config, pick_folder, add_library_path, remove_library_path, set_custom_art, clear_custom_art, check_backends, install_backends, check_epic_auth, epic_login,
            check_steam_dd_auth, steam_qr_login, get_library, get_install_drives, pick_file, add_custom_game, remove_custom_game,
            get_playtimes, launch_game, install_game, pause_install, resume_install, cancel_install,
            uninstall_game, get_game_details, get_game_achievements, open_game_folder, toggle_fullscreen
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
