#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

pub mod config;
pub mod icon;
pub mod models;
pub mod notify;
pub mod process;
pub mod store;
pub mod tracker;

use clap::{Parser, Subcommand};
use log::{error, info};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Manager,
};

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // `show()` alone is a no-op while the window is minimized to the
        // taskbar, so restore it first. Order: show (un-hide) -> unminimize
        // (restore) -> focus (bring to front).
        if let Err(e) = window.show() {
            log::warn!("Failed to show main window: {}", e);
        }
        if let Err(e) = window.unminimize() {
            log::warn!("Failed to unminimize main window: {}", e);
        }
        if let Err(e) = window.set_focus() {
            log::warn!("Failed to focus main window: {}", e);
        }
    } else {
        log::warn!("Main window not found when trying to show it");
    }
}

fn normalize_windows_path(path: &Path) -> String {
    let path_str = path.to_string_lossy();
    if let Some(stripped) = path_str.strip_prefix("\\\\?\\") {
        stripped.to_string()
    } else {
        path_str.to_string()
    }
}

/// Release builds run with `windows_subsystem`, so there is no console and
/// `println!` output from `install`/`uninstall` goes nowhere. Reattach to the
/// parent console (e.g. PowerShell/CMD) so CLI feedback is visible.
#[cfg(windows)]
fn attach_parent_console() {
    const ATTACH_PARENT_PROCESS: u32 = 0xFFFF_FFFF;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(dwProcessId: u32) -> i32;
    }
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_parent_console() {}

use models::{
    Game, NotificationPosition, Session, Settings, State, MAX_NOTIFICATION_DURATION_SECS,
    MIN_NOTIFICATION_DURATION_SECS,
};
use tracker::AppTracker;
use winreg::enums::*;
use winreg::RegKey;

#[derive(Parser)]
#[command(author, version, about, long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    Install,
    Uninstall,
    /// Show a one-shot desktop tracking notification and exit (useful for testing)
    #[command(hide = true)]
    TestNotification {
        #[arg(long, default_value = "Path of Exile 2")]
        game: String,
        #[arg(long, default_value = "PathOfExileSteam.exe")]
        exe: String,
        #[arg(long, default_value_t = 5)]
        duration: u64,
        #[arg(long, default_value_t = 62952)]
        total_secs: u64,
        #[arg(long, default_value_t = 5)]
        sessions: usize,
        #[arg(long, default_value = "bottom-right")]
        position: String,
        #[arg(long)]
        theme: Option<String>,
    },
}

// Data payload returned to the UI
#[derive(serde::Serialize)]
struct UiData {
    games: Vec<Game>,
    sessions: HashMap<String, Vec<Session>>,
    state: State,
}

#[derive(Default)]
struct UiFileCaches {
    games: store::CachedFile<Vec<Game>>,
    sessions: store::CachedFile<HashMap<String, Vec<Session>>>,
    state: store::CachedFile<State>,
    settings: store::CachedFile<Settings>,
}

fn ui_caches() -> &'static Mutex<UiFileCaches> {
    static CACHES: OnceLock<Mutex<UiFileCaches>> = OnceLock::new();
    CACHES.get_or_init(|| Mutex::new(UiFileCaches::default()))
}

fn shared_process_monitor() -> &'static Mutex<process::ProcessMonitor> {
    static MONITOR: OnceLock<Mutex<process::ProcessMonitor>> = OnceLock::new();
    MONITOR.get_or_init(|| Mutex::new(process::ProcessMonitor::new()))
}

fn get_ui_data_in(dir: &Path, caches: &mut UiFileCaches) -> Result<UiData, String> {
    let games: Vec<Game> = match caches.games.load_or_refresh(dir.join("games.json")) {
        Ok(opt) => opt.unwrap_or_default(),
        Err(e) => {
            log::warn!("Failed to load games.json: {} — using default", e);
            Vec::new()
        }
    };
    let sessions: HashMap<String, Vec<Session>> =
        match caches.sessions.load_or_refresh(dir.join("sessions.json")) {
            Ok(opt) => opt.unwrap_or_default(),
            Err(e) => {
                log::warn!("Failed to load sessions.json: {} — using default", e);
                Default::default()
            }
        };
    let state: State = match caches.state.load_or_refresh(dir.join("state.json")) {
        Ok(opt) => opt.unwrap_or_default(),
        Err(e) => {
            log::warn!("Failed to load state.json: {} — using default", e);
            State::default()
        }
    };

    Ok(UiData {
        games,
        sessions,
        state,
    })
}

#[tauri::command]
fn get_ui_data() -> Result<UiData, String> {
    let dir = config::data_dir();
    let mut guard = ui_caches()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    get_ui_data_in(&dir, &mut guard)
}

fn validate_game_fields(name: &str, executable: &str) -> Result<(String, String), String> {
    let trimmed_name = name.trim().to_string();
    let trimmed_exec = executable.trim().to_string();

    if trimmed_name.is_empty() || trimmed_exec.is_empty() {
        return Err("All fields must be filled out".into());
    }
    if trimmed_name.chars().count() > 100 {
        return Err("Name must be at most 100 characters".into());
    }
    if trimmed_exec.chars().count() > 100 {
        return Err("Executable must be at most 100 characters".into());
    }
    if !trimmed_name.chars().any(|c| c.is_alphanumeric()) {
        return Err("Name must contain alphanumeric characters".into());
    }
    if trimmed_exec.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
        return Err("Executable name contains invalid characters".into());
    }
    if !trimmed_exec.to_lowercase().ends_with(".exe") {
        return Err("Executable must have .exe extension".into());
    }

    Ok((trimmed_name, trimmed_exec))
}

fn add_game_in(dir: &Path, name: String, executable: String) -> Result<(), String> {
    let games_path = dir.join("games.json");
    let mut games: Vec<Game> = store::load(&games_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let (trimmed_name, trimmed_exec) = validate_game_fields(&name, &executable)?;

    let game_id = Game::generate_id(&trimmed_name);
    if game_id.is_empty() {
        return Err("Name must contain alphanumeric characters".into());
    }

    if games.iter().any(|g| g.id == game_id) {
        return Err("Game already exists".into());
    }
    if games
        .iter()
        .any(|g| !g.archived && g.executable.eq_ignore_ascii_case(&trimmed_exec))
    {
        return Err("Executable already tracked for another game".into());
    }

    games.push(Game {
        id: game_id,
        name: trimmed_name,
        executable: trimmed_exec,
        archived: false,
    });

    store::save(&games, &games_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn add_game(name: String, executable: String) -> Result<(), String> {
    add_game_in(&config::data_dir(), name, executable)
}

fn get_orphaned_sessions_in(dir: &Path) -> Result<HashMap<String, Vec<Session>>, String> {
    let sessions: HashMap<String, Vec<Session>> = match store::load(dir.join("sessions.json")) {
        Ok(opt) => opt.unwrap_or_default(),
        Err(e) => {
            log::warn!("Failed to load sessions.json: {} — using default", e);
            Default::default()
        }
    };
    let games: Vec<Game> = match store::load(dir.join("games.json")) {
        Ok(opt) => opt.unwrap_or_default(),
        Err(e) => {
            log::warn!("Failed to load games.json: {} — using default", e);
            Vec::new()
        }
    };
    let game_ids: HashSet<String> = games.into_iter().map(|g| g.id).collect();

    let orphaned: HashMap<String, Vec<Session>> = sessions
        .into_iter()
        .filter(|(id, _)| !game_ids.contains(id))
        .collect();

    Ok(orphaned)
}

#[tauri::command]
fn get_orphaned_sessions() -> Result<HashMap<String, Vec<Session>>, String> {
    get_orphaned_sessions_in(&config::data_dir())
}

fn remove_orphaned_session_in(dir: &Path, game_id: String) -> Result<(), String> {
    let sessions_path = dir.join("sessions.json");
    let games_path = dir.join("games.json");

    // Only allow deleting orphaned sessions (games that no longer exist)
    let games: Vec<Game> = match store::load(&games_path) {
        Ok(opt) => opt.unwrap_or_default(),
        Err(e) => {
            log::warn!("Failed to load games.json for orphan check: {}", e);
            Vec::new()
        }
    };
    if games.iter().any(|g| g.id == game_id) {
        return Err("Cannot delete sessions for an active game — remove the game first".into());
    }

    let mut sessions: HashMap<String, Vec<Session>> = store::load(&sessions_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    if sessions.remove(&game_id).is_none() {
        return Err("No orphaned sessions found for this game".into());
    }

    store::save(&sessions, &sessions_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn remove_orphaned_session(game_id: String) -> Result<(), String> {
    remove_orphaned_session_in(&config::data_dir(), game_id)
}

fn remove_game_in(dir: &Path, id: String) -> Result<(), String> {
    let games_path = dir.join("games.json");
    let sessions_path = dir.join("sessions.json");
    let state_path = dir.join("state.json");

    let mut games: Vec<Game> = store::load(&games_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let original_len = games.len();
    games.retain(|g| g.id != id);
    if games.len() == original_len {
        return Err("Game not found".into());
    }

    store::save(&games, &games_path).map_err(|e| format!("Save error: {}", e))?;

    // Remove sessions for the removed game – log but don't fail the whole op
    match store::load::<HashMap<String, Vec<Session>>, _>(&sessions_path) {
        Ok(Some(mut sessions)) => {
            if sessions.remove(&id).is_some() {
                if let Err(e) = store::save(&sessions, &sessions_path) {
                    log::warn!("Failed to clean sessions for removed game {}: {}", id, e);
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            log::warn!("Failed to load sessions for cleanup: {}", e);
        }
    }

    match store::load::<models::State, _>(&state_path) {
        Ok(Some(mut state)) => {
            if state.active_sessions.remove(&id).is_some() {
                if let Err(e) = store::save(&state, &state_path) {
                    log::warn!("Failed to clean state for removed game {}: {}", id, e);
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            log::warn!("Failed to load state for cleanup: {}", e);
        }
    }

    Ok(())
}

#[tauri::command]
fn remove_game(id: String) -> Result<(), String> {
    remove_game_in(&config::data_dir(), id)
}

#[tauri::command]
fn open_data_folder() -> Result<(), String> {
    open::that(config::data_dir()).map_err(|e| format!("Failed to open data folder: {}", e))
}

#[tauri::command]
fn get_running_processes() -> Result<Vec<String>, String> {
    let mut monitor = shared_process_monitor()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(monitor.list_processes())
}

fn update_game_in(dir: &Path, id: String, name: String, executable: String) -> Result<(), String> {
    let games_path = dir.join("games.json");
    let mut games: Vec<Game> = store::load(&games_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let pos = games
        .iter()
        .position(|g| g.id == id)
        .ok_or("Game not found")?;

    let (trimmed_name, trimmed_exec) = validate_game_fields(&name, &executable)?;

    let exec_changed = !games[pos].executable.eq_ignore_ascii_case(&trimmed_exec);
    if !games[pos].archived
        && exec_changed
        && games.iter().enumerate().any(|(i, g)| {
            i != pos && !g.archived && g.executable.eq_ignore_ascii_case(&trimmed_exec)
        })
    {
        return Err("Executable already tracked for another game".into());
    }

    games[pos].name = trimmed_name;
    games[pos].executable = trimmed_exec;

    store::save(&games, &games_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn update_game(id: String, name: String, executable: String) -> Result<(), String> {
    update_game_in(&config::data_dir(), id, name, executable)
}

fn set_game_archived_in(dir: &Path, id: String, archived: bool) -> Result<(), String> {
    let games_path = dir.join("games.json");
    let state_path = dir.join("state.json");

    let mut games: Vec<Game> = store::load(&games_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let game = games
        .iter_mut()
        .find(|g| g.id == id)
        .ok_or("Game not found")?;

    game.archived = archived;

    store::save(&games, &games_path).map_err(|e| format!("Save error: {}", e))?;

    // When archiving, clear any active session entry from state.json so the UI
    // immediately reflects that tracking has stopped. The tracker thread keeps
    // its in-memory state and will finalize & persist the session on its next tick.
    if archived {
        match store::load::<models::State, _>(&state_path) {
            Ok(Some(mut state)) => {
                if state.active_sessions.remove(&id).is_some() {
                    if let Err(e) = store::save(&state, &state_path) {
                        log::warn!("Failed to clean state for archived game {}: {}", id, e);
                    }
                }
            }
            Ok(None) => {}
            Err(e) => {
                log::warn!("Failed to load state for archive cleanup: {}", e);
            }
        }
    }

    Ok(())
}

#[tauri::command]
fn set_game_archived(id: String, archived: bool) -> Result<(), String> {
    set_game_archived_in(&config::data_dir(), id, archived)
}

fn parse_session_datetime(s: &str) -> Result<chrono::DateTime<chrono::Utc>, String> {
    s.parse::<chrono::DateTime<chrono::Utc>>()
        .map_err(|e| format!("Invalid datetime '{}': {}", s, e))
}

fn build_session(start: &str, end: &Option<String>) -> Result<Session, String> {
    let start_dt = parse_session_datetime(start)?;
    let end_dt = match end {
        Some(e) if !e.trim().is_empty() => Some(parse_session_datetime(e)?),
        _ => None,
    };

    if let Some(end_val) = end_dt {
        if end_val < start_dt {
            return Err("End time must be after start time".into());
        }
    }

    let duration_secs = if let Some(end_val) = end_dt {
        (end_val - start_dt).num_seconds().max(0) as u64
    } else {
        0
    };

    Ok(Session {
        start: start_dt,
        end: end_dt,
        duration_secs,
    })
}

fn update_session_in(
    dir: &Path,
    game_id: String,
    index: usize,
    start: String,
    end: Option<String>,
) -> Result<(), String> {
    let sessions_path = dir.join("sessions.json");

    let mut sessions: HashMap<String, Vec<Session>> = store::load(&sessions_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let list = sessions
        .get_mut(&game_id)
        .ok_or("No sessions for this game")?;

    if index >= list.len() {
        return Err("Session index out of bounds".into());
    }

    list[index] = build_session(&start, &end)?;

    store::save(&sessions, &sessions_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn update_session(
    game_id: String,
    index: usize,
    start: String,
    end: Option<String>,
) -> Result<(), String> {
    update_session_in(&config::data_dir(), game_id, index, start, end)
}

fn delete_session_in(dir: &Path, game_id: String, index: usize) -> Result<(), String> {
    let sessions_path = dir.join("sessions.json");

    let mut sessions: HashMap<String, Vec<Session>> = store::load(&sessions_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    let list = sessions
        .get_mut(&game_id)
        .ok_or("No sessions for this game")?;

    if index >= list.len() {
        return Err("Session index out of bounds".into());
    }

    list.remove(index);
    if list.is_empty() {
        sessions.remove(&game_id);
    }

    store::save(&sessions, &sessions_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn delete_session(game_id: String, index: usize) -> Result<(), String> {
    delete_session_in(&config::data_dir(), game_id, index)
}

fn add_session_in(
    dir: &Path,
    game_id: String,
    start: String,
    end: Option<String>,
) -> Result<(), String> {
    let sessions_path = dir.join("sessions.json");
    let games_path = dir.join("games.json");

    let games: Vec<Game> = store::load(&games_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();
    if !games.iter().any(|g| g.id == game_id) {
        return Err("Game not found".into());
    }

    let session = build_session(&start, &end)?;

    let mut sessions: HashMap<String, Vec<Session>> = store::load(&sessions_path)
        .map_err(|e| format!("Load error: {}", e))?
        .unwrap_or_default();

    sessions.entry(game_id).or_default().push(session);

    store::save(&sessions, &sessions_path).map_err(|e| format!("Save error: {}", e))?;
    Ok(())
}

#[tauri::command]
fn add_session(game_id: String, start: String, end: Option<String>) -> Result<(), String> {
    add_session_in(&config::data_dir(), game_id, start, end)
}

fn get_settings_in(dir: &Path, cache: &mut store::CachedFile<Settings>) -> Settings {
    match cache.load_or_refresh(dir.join("settings.json")) {
        Ok(Some(s)) => s,
        Ok(None) => Settings::default(),
        Err(e) => {
            log::warn!("Failed to load settings.json: {} — using default", e);
            Settings::default()
        }
    }
}

fn update_settings_in(
    dir: &Path,
    notifications_enabled: bool,
    notification_duration_secs: u64,
    notification_position: NotificationPosition,
) -> Result<Settings, String> {
    if !(MIN_NOTIFICATION_DURATION_SECS..=MAX_NOTIFICATION_DURATION_SECS)
        .contains(&notification_duration_secs)
    {
        return Err(format!(
            "Notification duration must be between {} and {} seconds",
            MIN_NOTIFICATION_DURATION_SECS, MAX_NOTIFICATION_DURATION_SECS
        ));
    }

    let settings = Settings {
        notifications_enabled,
        notification_duration_secs,
        notification_position,
    };
    store::save(&settings, dir.join("settings.json")).map_err(|e| format!("Save error: {}", e))?;
    Ok(settings)
}

#[tauri::command]
fn get_settings() -> Result<Settings, String> {
    let dir = config::data_dir();
    let mut guard = ui_caches()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Ok(get_settings_in(&dir, &mut guard.settings))
}

#[tauri::command]
fn update_settings(
    notifications_enabled: bool,
    notification_duration_secs: u64,
    notification_position: Option<NotificationPosition>,
) -> Result<Settings, String> {
    let dir = config::data_dir();
    let pos = match notification_position {
        Some(p) => p,
        None => {
            let mut guard = ui_caches()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            get_settings_in(&dir, &mut guard.settings).notification_position
        }
    };
    update_settings_in(&dir, notifications_enabled, notification_duration_secs, pos)
}

fn game_session_summary(sessions: &HashMap<String, Vec<Session>>, game_id: &str) -> (u64, usize) {
    match sessions.get(game_id) {
        Some(list) => {
            let total: u64 = list.iter().map(|s| s.duration_secs).sum();
            (total, list.len())
        }
        None => (0, 0),
    }
}

#[tauri::command]
async fn test_tracking_notification(
    app: tauri::AppHandle,
    duration_secs: Option<u64>,
    position: Option<NotificationPosition>,
    theme: Option<String>,
) -> Result<(), String> {
    let dir = config::data_dir();
    let (settings, sample_game, total_secs, session_count) = {
        let mut guard = ui_caches()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let s = get_settings_in(&dir, &mut guard.settings);
        let sessions = guard
            .sessions
            .load_or_refresh(dir.join("sessions.json"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let sample = guard
            .games
            .load_or_refresh(dir.join("games.json"))
            .ok()
            .flatten()
            .and_then(|list| {
                // Pick the most-played active game if any exist, falling back to any game
                let active_best = list
                    .iter()
                    .filter(|g| !g.archived)
                    .max_by_key(|g| game_session_summary(&sessions, &g.id).0)
                    .cloned();
                active_best.or_else(|| {
                    list.into_iter()
                        .max_by_key(|g| game_session_summary(&sessions, &g.id).0)
                })
            });
        let (tot, cnt) = sample
            .as_ref()
            .map(|g| game_session_summary(&sessions, &g.id))
            .unwrap_or((15120, 4));
        (s, sample, tot, cnt)
    };

    let dur = duration_secs
        .unwrap_or_else(|| settings.effective_duration_secs())
        .clamp(
            MIN_NOTIFICATION_DURATION_SECS,
            MAX_NOTIFICATION_DURATION_SECS,
        );
    let pos = position.unwrap_or(settings.notification_position);
    let (name, exe) = match sample_game {
        Some(g) => (g.name, g.executable),
        None => ("Elden Ring".to_string(), "eldenring.exe".to_string()),
    };

    notify::show_tracking_notification(
        &app,
        notify::TrackingNotificationPayload {
            game_name: name,
            executable: exe,
            total_secs,
            session_count,
            duration_secs: dur,
            position: pos,
            theme,
        },
    );
    Ok(())
}

#[tauri::command]
fn reveal_notification_window(app: tauri::AppHandle) -> Result<(), String> {
    notify::reveal_tracking_notification(&app);
    Ok(())
}

#[tauri::command]
fn dismiss_notification(app: tauri::AppHandle) -> Result<(), String> {
    notify::dismiss_tracking_notification(&app);
    Ok(())
}

fn calculate_md5(path: &Path) -> Result<String, anyhow::Error> {
    let mut file = fs::File::open(path)?;
    // Stream to avoid OOM on large files
    let mut ctx = md5::Context::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = std::io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        ctx.consume(&buf[..n]);
    }
    let digest = ctx.finalize();
    Ok(format!("{:x}", digest))
}

fn decode_registry_path_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    // REG_SZ / REG_EXPAND_SZ are UTF-16LE with trailing 0x00 0x00.
    // Decode as UTF-16LE, handling odd length gracefully.
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let mut s = String::from_utf16_lossy(&wide);
    // Trim trailing nulls (the REG_SZ terminator) and any embedded nulls
    s = s.trim_end_matches('\0').to_string();
    s.replace('\0', "")
}

fn add_to_path(dir: &Path) -> Result<(), anyhow::Error> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;

    let (current_path, orig_type) = if let Ok(raw) = env.get_raw_value("Path") {
        (decode_registry_path_bytes(&raw.bytes), raw.vtype)
    } else {
        (String::new(), winreg::enums::RegType::REG_EXPAND_SZ)
    };

    let dir_str = dir.to_string_lossy();
    let normalized_dir = dir_str.trim_end_matches('\\').to_string();

    let mut parts: Vec<String> = current_path
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| {
            let normalized = s.trim_end_matches('\\');
            !normalized.is_empty() && !normalized.eq_ignore_ascii_case(&normalized_dir)
        })
        .collect();

    // Avoid duplicate – only push if not already present (case-insensitive)
    if !parts.iter().any(|p| {
        p.trim_end_matches('\\')
            .eq_ignore_ascii_case(&normalized_dir)
    }) {
        parts.push(normalized_dir);
    }
    let new_path = parts.join(";");

    // Preserve original type if it was REG_SZ, otherwise use EXPAND_SZ
    let vtype = if orig_type == winreg::enums::RegType::REG_SZ {
        winreg::enums::RegType::REG_SZ
    } else {
        winreg::enums::RegType::REG_EXPAND_SZ
    };

    let utf16_bytes: Vec<u8> = std::ffi::OsString::from(new_path)
        .encode_wide()
        .chain(std::iter::once(0))
        .flat_map(|u| u.to_le_bytes())
        .collect();

    env.set_raw_value(
        "Path",
        &winreg::RegValue {
            vtype,
            bytes: utf16_bytes.into(),
        },
    )?;

    let _ = std::process::Command::new("powershell")
        .args(["-Command", "[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"])
        .creation_flags(0x08000000)
        .spawn();

    Ok(())
}

fn remove_from_path(dir: &Path) -> Result<(), anyhow::Error> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let env = hkcu.open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE)?;

    let (current_path, orig_type) = if let Ok(raw) = env.get_raw_value("Path") {
        (decode_registry_path_bytes(&raw.bytes), raw.vtype)
    } else {
        (String::new(), winreg::enums::RegType::REG_EXPAND_SZ)
    };

    let dir_str = dir.to_string_lossy();
    let normalized_dir = dir_str.trim_end_matches('\\').to_string();

    let parts: Vec<String> = current_path
        .split(';')
        .map(|s| s.trim().to_string())
        .filter(|s| {
            let normalized = s.trim_end_matches('\\');
            !normalized.is_empty() && !normalized.eq_ignore_ascii_case(&normalized_dir)
        })
        .collect();

    let new_path = parts.join(";");
    // Compare decoded forms to avoid false positive when original had stray nulls/spaces
    let cleaned_decoded = current_path
        .split(';')
        .map(|s| s.trim().trim_end_matches('\\').to_string())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(";");
    if new_path != cleaned_decoded {
        let vtype = if orig_type == winreg::enums::RegType::REG_SZ {
            winreg::enums::RegType::REG_SZ
        } else {
            winreg::enums::RegType::REG_EXPAND_SZ
        };
        let utf16_bytes: Vec<u8> = std::ffi::OsString::from(new_path)
            .encode_wide()
            .chain(std::iter::once(0))
            .flat_map(|u| u.to_le_bytes())
            .collect();

        env.set_raw_value(
            "Path",
            &winreg::RegValue {
                vtype,
                bytes: utf16_bytes.into(),
            },
        )?;

        let _ = std::process::Command::new("powershell")
            .args(["-Command", "[Environment]::SetEnvironmentVariable('Path', [Environment]::GetEnvironmentVariable('Path', 'User'), 'User')"])
            .creation_flags(0x08000000)
            .spawn();
    }
    Ok(())
}

fn install_logic(silent: bool) -> Result<(), anyhow::Error> {
    let current_exe = env::current_exe()?;
    let install_dir = config::bin_dir();
    let target_exe = install_dir.join("gtt.exe");

    let current_exe_str = normalize_windows_path(&current_exe);
    let target_exe_str = normalize_windows_path(&target_exe);

    let mut needs_copy = false;

    if !target_exe.exists() {
        needs_copy = true;
    } else if !current_exe_str.eq_ignore_ascii_case(&target_exe_str) {
        let current_hash = calculate_md5(&current_exe)?;
        let target_hash = calculate_md5(&target_exe)?;
        if current_hash != target_hash {
            if !silent {
                println!("Version mismatch detected, updating installed executable.");
            }
            needs_copy = true;
        }
    }

    if needs_copy {
        if !install_dir.exists() {
            fs::create_dir_all(&install_dir)?;
        }

        if !current_exe_str.eq_ignore_ascii_case(&target_exe_str) {
            if !silent {
                println!(
                    "Installing/Updating executable to: {}",
                    target_exe.display()
                );
            }
            fs::copy(&current_exe, &target_exe)?;
        }
    }

    // Ensure startup registry key exists and points to the target_exe
    // Quote the path because %APPDATA% often contains spaces (e.g. "C:\Users\First Last\...")
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_path = r#"Software\Microsoft\Windows\CurrentVersion\Run"#;
    match hkcu.open_subkey_with_flags(run_path, KEY_SET_VALUE) {
        Ok(key) => {
            let exe_str = normalize_windows_path(&target_exe);
            let exe_quoted = format!("\"{}\"", exe_str);
            if let Err(e) = key.set_value("GameTimeTracker", &exe_quoted) {
                log::warn!("Failed to set autostart registry value: {}", e);
            }
        }
        Err(e) => {
            log::warn!("Failed to open Run registry key: {}", e);
        }
    }

    // Add to PATH
    if let Err(e) = add_to_path(&install_dir) {
        log::warn!("Failed to add to PATH: {}", e);
    }

    if !silent {
        println!("Successfully installed.");
    }

    Ok(())
}

fn uninstall_logic() -> Result<(), anyhow::Error> {
    // Remove from PATH
    let install_dir = config::bin_dir();
    if let Err(e) = remove_from_path(&install_dir) {
        log::warn!("Failed to remove from PATH: {}", e);
    }

    // Remove startup key
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let run_path = r#"Software\Microsoft\Windows\CurrentVersion\Run"#;
    if let Ok(key) = hkcu.open_subkey_with_flags(run_path, KEY_SET_VALUE) {
        key.delete_value("GameTimeTracker").ok();
    }

    println!("Successfully uninstalled. You can now manually delete the data folder if desired.");
    Ok(())
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("error")).init();

    let cli = Cli::parse();
    match &cli.command {
        Some(Commands::Install) => {
            attach_parent_console();
            if let Err(e) = install_logic(false) {
                error!("Installation failed: {}", e);
            }
            return;
        }
        Some(Commands::Uninstall) => {
            attach_parent_console();
            if let Err(e) = uninstall_logic() {
                error!("Uninstallation failed: {}", e);
            }
            return;
        }
        Some(Commands::TestNotification {
            game,
            exe,
            duration,
            total_secs,
            sessions,
            position,
            theme,
        }) => {
            let pos = NotificationPosition::from_str_opt(position)
                .unwrap_or(NotificationPosition::BottomRight);
            let dur = (*duration).clamp(
                MIN_NOTIFICATION_DURATION_SECS,
                MAX_NOTIFICATION_DURATION_SECS,
            );
            let payload = notify::TrackingNotificationPayload {
                game_name: game.clone(),
                executable: exe.clone(),
                total_secs: *total_secs,
                session_count: *sessions,
                duration_secs: dur,
                position: pos,
                theme: theme.clone(),
            };
            let app = tauri::Builder::default()
                .setup(move |app| {
                    let handle = app.handle().clone();
                    notify::show_tracking_notification(&handle, payload.clone());
                    let exit_handle = handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(dur * 1000 + 600));
                        exit_handle.exit(0);
                    });
                    Ok(())
                })
                .invoke_handler(tauri::generate_handler![
                    reveal_notification_window,
                    dismiss_notification
                ])
                .build(tauri::generate_context!())
                .unwrap_or_else(|e| {
                    error!("Failed to build notification preview app: {}", e);
                    std::process::exit(1);
                });
            app.run(|_, _| {});
            return;
        }
        None => {}
    }

    info!("Starting Game Time Tracker daemon mapped to Tauri.");

    let active_count = Arc::new(AtomicUsize::new(0));
    let should_stop = Arc::new(AtomicBool::new(false));
    let should_stop_run = should_stop.clone();
    let (stop_tx, stop_rx) = std::sync::mpsc::channel::<()>();
    let stop_tx_run = stop_tx.clone();

    let tauri_app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .setup(move |app| {
            // Setup system tray menu
            let manage_i = MenuItemBuilder::with_id("manage", "Manage Games").build(app)?;
            let sessions_i = MenuItemBuilder::with_id("sessions", "Edit Sessions").build(app)?;
            let data_i = MenuItemBuilder::with_id("data", "Open Data Folder").build(app)?;
            let quit_i = MenuItemBuilder::with_id("quit", "Quit").build(app)?;

            let menu = MenuBuilder::new(app)
                .items(&[&manage_i, &sessions_i, &data_i, &quit_i])
                .build()?;

            let active_clone = active_count.clone();
            let should_stop_menu = should_stop.clone();
            let stop_tx_menu = stop_tx.clone();

            let idle_tray_icon = icon::tray_icon_for_state(icon::TrayIconState::Idle);
            let tracking_tray_icon = icon::tray_icon_for_state(icon::TrayIconState::Tracking);

            // Keep the main window titlebar/taskbar icon in exact color sync with the tray icon
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.set_icon(idle_tray_icon.clone());
            }

            let tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Game Time Tracker (Idle)")
                .icon(idle_tray_icon.clone())
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| match event {
                    TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        show_main_window(tray.app_handle());
                    }
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } => {
                        show_main_window(tray.app_handle());
                    }
                    _ => {}
                })
                .on_menu_event(move |app_handle, event| {
                    if event.id() == "manage" {
                        show_main_window(app_handle);
                    } else if event.id() == "sessions" {
                        let _ = open::that(config::data_dir().join("sessions.json"));
                    } else if event.id() == "data" {
                        let _ = open::that(config::data_dir());
                    } else if event.id() == "quit" {
                        should_stop_menu.store(true, Ordering::SeqCst);
                        let _ = stop_tx_menu.send(());
                        app_handle.exit(0);
                    }
                })
                .build(app)?;

            // Background thread setup
            let active_count_tracker = active_count.clone();
            let should_stop_tracker = should_stop.clone();
            let notify_app_handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut tracker =
                    AppTracker::new(active_count_tracker, should_stop_tracker, stop_rx)
                        .with_on_game_started(move |game| {
                            let dir = config::data_dir();
                            let (settings, total_secs, session_count) = {
                                let mut guard = ui_caches()
                                    .lock()
                                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                                let s = get_settings_in(&dir, &mut guard.settings);
                                let sessions = guard
                                    .sessions
                                    .load_or_refresh(dir.join("sessions.json"))
                                    .ok()
                                    .flatten()
                                    .unwrap_or_default();
                                let (tot, cnt) = game_session_summary(&sessions, &game.id);
                                (s, tot, cnt)
                            };
                            if settings.notifications_enabled {
                                notify::show_tracking_notification(
                                    &notify_app_handle,
                                    notify::TrackingNotificationPayload {
                                        game_name: game.name.clone(),
                                        executable: game.executable.clone(),
                                        total_secs,
                                        session_count,
                                        duration_secs: settings.effective_duration_secs(),
                                        position: settings.notification_position,
                                        theme: None,
                                    },
                                );
                            }
                        });
                if let Err(e) = tracker.run() {
                    error!("Tracker stopped: {}", e);
                }
            });

            // Update tray tooltip, live tray icon, and main window icon based on active count
            let tray_handle = tray.clone();
            let icon_app_handle = app.handle().clone();
            let should_stop_tooltip = should_stop.clone();
            std::thread::spawn(move || {
                let mut last_count = usize::MAX;
                let mut last_active: Option<bool> = None;
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    if should_stop_tooltip.load(Ordering::SeqCst) {
                        break;
                    }
                    let current = active_clone.load(Ordering::SeqCst);
                    if current != last_count {
                        last_count = current;
                        let tooltip = match current {
                            0 => "Game Time Tracker (Idle)".to_string(),
                            1 => "Game Time Tracker (Tracking 1 game)".to_string(),
                            n => format!("Game Time Tracker (Tracking {} games)", n),
                        };
                        let _ = tray_handle.set_tooltip(Some(tooltip));

                        let is_active = current > 0;
                        if last_active != Some(is_active) {
                            last_active = Some(is_active);
                            let next_icon = if is_active {
                                tracking_tray_icon.clone()
                            } else {
                                idle_tray_icon.clone()
                            };
                            let _ = tray_handle.set_icon(Some(next_icon.clone()));
                            if let Some(main_win) = icon_app_handle.get_webview_window("main") {
                                let _ = main_win.set_icon(next_icon);
                            }
                        }
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_ui_data,
            add_game,
            remove_game,
            get_orphaned_sessions,
            remove_orphaned_session,
            get_running_processes,
            update_game,
            set_game_archived,
            update_session,
            delete_session,
            add_session,
            open_data_folder,
            get_settings,
            update_settings,
            test_tracking_notification,
            reveal_notification_window,
            dismiss_notification
        ])
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    // When the user clicks the "X" button, hide the main window instead of killing the app
                    let _ = window.hide();
                    api.prevent_close();
                }
            }
        })
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            error!("Failed to build tauri application: {}", e);
            std::process::exit(1);
        });

    tauri_app.run(move |_app_handle, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            // Clean shutdown for tracker
            should_stop_run.store(true, Ordering::SeqCst);
            let _ = stop_tx_run.send(());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicU64;

    fn unique_temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gtt_main_test_{}_{}_{}",
            label,
            std::process::id(),
            id
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn test_normalize_windows_path_strips_verbatim_prefix() {
        assert_eq!(
            normalize_windows_path(Path::new(r"\\?\C:\Users\Test\gtt.exe")),
            r"C:\Users\Test\gtt.exe"
        );
        assert_eq!(
            normalize_windows_path(Path::new(r"C:\Games\gtt.exe")),
            r"C:\Games\gtt.exe"
        );
    }

    #[test]
    fn test_decode_registry_path_bytes_utf16le() {
        let input = r"C:\Tools;D:\Bin";
        let bytes: Vec<u8> = std::ffi::OsString::from(input)
            .encode_wide()
            .chain(std::iter::once(0))
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(decode_registry_path_bytes(&bytes), input);
        assert_eq!(decode_registry_path_bytes(&[]), "");
        // Odd byte count handled gracefully
        let mut odd = bytes.clone();
        odd.push(0x41);
        assert_eq!(decode_registry_path_bytes(&odd), input);
    }

    #[test]
    fn test_calculate_md5_known_vector() {
        let dir = unique_temp_dir("md5");
        let file = dir.join("hello.txt");
        fs::write(&file, b"hello world").unwrap();
        let digest = calculate_md5(&file).unwrap();
        assert_eq!(digest, "5eb63bbbe01eeed093cb22bb8f5acdc3");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_add_game_validation_and_persistence() {
        let dir = unique_temp_dir("add_game");

        // Empty fields
        assert!(add_game_in(&dir, "".into(), "a.exe".into()).is_err());
        assert!(add_game_in(&dir, "Game".into(), "  ".into()).is_err());
        // Over 100 chars
        assert!(add_game_in(&dir, "a".repeat(101), "a.exe".into()).is_err());
        assert!(add_game_in(&dir, "Game".into(), format!("{}.exe", "b".repeat(97))).is_err());
        // Non-alphanumeric name
        assert!(add_game_in(&dir, "!!!".into(), "a.exe".into()).is_err());
        // Invalid path characters in executable
        assert!(add_game_in(&dir, "Game".into(), r"C:\game.exe".into()).is_err());
        assert!(add_game_in(&dir, "Game".into(), "bad/name.exe".into()).is_err());
        // Missing .exe extension
        assert!(add_game_in(&dir, "Game".into(), "game.bin".into()).is_err());

        // Valid add
        add_game_in(&dir, "  Elden Ring  ".into(), "  EldenRing.exe ".into()).unwrap();

        // Duplicate game ID
        assert!(add_game_in(&dir, "elden ring!".into(), "other.exe".into()).is_err());
        // Duplicate executable (case-insensitive)
        assert!(add_game_in(&dir, "Another".into(), "eldenring.EXE".into()).is_err());

        let mut caches = UiFileCaches::default();
        let ui = get_ui_data_in(&dir, &mut caches).unwrap();
        assert_eq!(ui.games.len(), 1);
        assert_eq!(ui.games[0].id, "elden-ring");
        assert_eq!(ui.games[0].name, "Elden Ring");
        assert_eq!(ui.games[0].executable, "EldenRing.exe");

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_update_game_validation_and_success() {
        let dir = unique_temp_dir("update_game");
        add_game_in(&dir, "Game One".into(), "one.exe".into()).unwrap();
        add_game_in(&dir, "Game Two".into(), "two.exe".into()).unwrap();

        // Missing game
        assert!(update_game_in(&dir, "nope".into(), "X".into(), "x.exe".into()).is_err());
        // Colliding executable with another game
        assert!(
            update_game_in(&dir, "game-one".into(), "Game 1".into(), "TWO.EXE".into()).is_err()
        );
        // Updating own executable (same name, different case) is allowed
        update_game_in(
            &dir,
            "game-one".into(),
            "Game One HD".into(),
            "ONE.EXE".into(),
        )
        .unwrap();

        let games: Vec<Game> = store::load(dir.join("games.json")).unwrap().unwrap();
        assert_eq!(games[0].name, "Game One HD");
        assert_eq!(games[0].executable, "ONE.EXE");

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_remove_game_cleans_games_sessions_and_active_state() {
        let dir = unique_temp_dir("remove_game");
        add_game_in(&dir, "BioShock".into(), "bioshock.exe".into()).unwrap();
        add_session_in(
            &dir,
            "bioshock".into(),
            "2026-12-13T10:00:00Z".into(),
            Some("2026-12-13T11:00:00Z".into()),
        )
        .unwrap();

        let mut state = State::default();
        state.active_sessions.insert(
            "bioshock".into(),
            Session {
                start: chrono::Utc::now(),
                end: None,
                duration_secs: 0,
            },
        );
        store::save(&state, dir.join("state.json")).unwrap();

        // Removing unknown game returns error
        assert!(remove_game_in(&dir, "missing".into()).is_err());

        remove_game_in(&dir, "bioshock".into()).unwrap();

        let games: Vec<Game> = store::load(dir.join("games.json")).unwrap().unwrap();
        assert!(games.is_empty());
        let sessions: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert!(!sessions.contains_key("bioshock"));
        let state_after: State = store::load(dir.join("state.json")).unwrap().unwrap();
        assert!(!state_after.active_sessions.contains_key("bioshock"));

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_session_crud_and_validation() {
        let dir = unique_temp_dir("session_crud");
        add_game_in(&dir, "Hades 2".into(), "hades2.exe".into()).unwrap();

        // Unknown game rejected
        assert!(add_session_in(
            &dir,
            "unknown".into(),
            "2026-12-13T10:00:00Z".into(),
            Some("2026-12-13T11:00:00Z".into())
        )
        .is_err());

        // End before start rejected
        assert!(add_session_in(
            &dir,
            "hades-2".into(),
            "2026-12-13T12:00:00Z".into(),
            Some("2026-12-13T11:00:00Z".into())
        )
        .is_err());

        // Invalid datetime rejected
        assert!(add_session_in(&dir, "hades-2".into(), "not-a-date".into(), None).is_err());

        // Add completed session (3600s) and ongoing session (0s)
        add_session_in(
            &dir,
            "hades-2".into(),
            "2026-12-13T10:00:00Z".into(),
            Some("2026-12-13T11:00:00Z".into()),
        )
        .unwrap();
        add_session_in(&dir, "hades-2".into(), "2026-12-13T14:00:00Z".into(), None).unwrap();

        let map: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(map["hades-2"].len(), 2);
        assert_eq!(map["hades-2"][0].duration_secs, 3600);
        assert_eq!(map["hades-2"][1].duration_secs, 0);
        assert!(map["hades-2"][1].end.is_none());

        // Update session 0 -> 5400s
        update_session_in(
            &dir,
            "hades-2".into(),
            0,
            "2026-12-13T10:00:00Z".into(),
            Some("2026-12-13T11:30:00Z".into()),
        )
        .unwrap();
        // Out of bounds index rejected
        assert!(update_session_in(
            &dir,
            "hades-2".into(),
            9,
            "2026-12-13T10:00:00Z".into(),
            None
        )
        .is_err());

        let map2: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(map2["hades-2"][0].duration_secs, 5400);

        // Delete both sessions -> game key removed cleanly
        delete_session_in(&dir, "hades-2".into(), 1).unwrap();
        assert!(delete_session_in(&dir, "hades-2".into(), 5).is_err());
        delete_session_in(&dir, "hades-2".into(), 0).unwrap();

        let map3: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert!(!map3.contains_key("hades-2"));

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_orphaned_sessions_listing_and_removal_guards() {
        let dir = unique_temp_dir("orphaned");
        add_game_in(&dir, "Active Game".into(), "active.exe".into()).unwrap();

        let mut raw_sessions: HashMap<String, Vec<Session>> = HashMap::new();
        let sess = Session {
            start: parse_session_datetime("2026-12-10T10:00:00Z").unwrap(),
            end: Some(parse_session_datetime("2026-12-10T11:00:00Z").unwrap()),
            duration_secs: 3600,
        };
        raw_sessions.insert("active-game".into(), vec![sess.clone()]);
        raw_sessions.insert("removed-game".into(), vec![sess]);
        store::save(&raw_sessions, dir.join("sessions.json")).unwrap();

        let orphaned = get_orphaned_sessions_in(&dir).unwrap();
        assert_eq!(orphaned.len(), 1);
        assert!(orphaned.contains_key("removed-game"));

        // Verify get_ui_data includes orphaned keys in sessions so UI can derive them in one IPC call
        let mut caches = UiFileCaches::default();
        let ui = get_ui_data_in(&dir, &mut caches).unwrap();
        assert!(ui.sessions.contains_key("removed-game"));
        assert!(!ui.games.iter().any(|g| g.id == "removed-game"));

        // Must refuse deleting sessions belonging to an active game
        assert!(remove_orphaned_session_in(&dir, "active-game".into()).is_err());
        // Must refuse unknown orphan
        assert!(remove_orphaned_session_in(&dir, "never-existed".into()).is_err());

        // Succeeds for actual orphaned game
        remove_orphaned_session_in(&dir, "removed-game".into()).unwrap();
        assert!(get_orphaned_sessions_in(&dir).unwrap().is_empty());

        // Active game's sessions remain untouched
        let remaining: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(remaining["active-game"].len(), 1);

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_get_ui_data_handles_malformed_json_gracefully() {
        let dir = unique_temp_dir("ui_malformed");
        fs::write(dir.join("games.json"), "{bad").unwrap();
        fs::write(dir.join("sessions.json"), "[bad").unwrap();
        fs::write(dir.join("state.json"), "bad").unwrap();

        let mut caches = UiFileCaches::default();
        let data = get_ui_data_in(&dir, &mut caches).unwrap();
        assert!(data.games.is_empty());
        assert!(data.sessions.is_empty());
        assert!(data.state.active_sessions.is_empty());

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_settings_defaults_validation_and_persistence() {
        let dir = unique_temp_dir("settings");
        let mut cache = store::CachedFile::new();

        // Missing file -> defaults (enabled=true, duration=5s)
        let defaults = get_settings_in(&dir, &mut cache);
        assert!(defaults.notifications_enabled);
        assert_eq!(defaults.notification_duration_secs, 5);

        // Out-of-range duration rejected
        assert!(update_settings_in(&dir, true, 0, NotificationPosition::BottomRight).is_err());
        assert!(update_settings_in(&dir, true, 61, NotificationPosition::BottomRight).is_err());

        // Valid update persisted and reflected immediately via cache
        let saved = update_settings_in(&dir, false, 12, NotificationPosition::TopLeft).unwrap();
        assert!(!saved.notifications_enabled);
        assert_eq!(saved.notification_duration_secs, 12);
        assert_eq!(saved.notification_position, NotificationPosition::TopLeft);
        let reloaded = get_settings_in(&dir, &mut cache);
        assert_eq!(reloaded, saved);

        // Malformed settings.json falls back cleanly to defaults
        fs::write(dir.join("settings.json"), "{broken").unwrap();
        let fallback = get_settings_in(&dir, &mut cache);
        assert_eq!(fallback, Settings::default());

        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_archive_unarchive_and_shared_executable() {
        let dir = unique_temp_dir("archive_game");

        // Add first game
        add_game_in(&dir, "Season 1".into(), "game.exe".into()).unwrap();
        // While active, duplicate executable is blocked
        assert!(add_game_in(&dir, "Season 2".into(), "GAME.EXE".into()).is_err());

        // Missing game returns error
        assert!(set_game_archived_in(&dir, "does-not-exist".into(), true).is_err());

        // Simulate an active session in state.json
        let mut state = State::default();
        state.active_sessions.insert(
            "season-1".into(),
            Session {
                start: chrono::Utc::now(),
                end: None,
                duration_secs: 0,
            },
        );
        store::save(&state, dir.join("state.json")).unwrap();

        // Archive Season 1 -> succeeds and clears active_sessions in state.json
        set_game_archived_in(&dir, "season-1".into(), true).unwrap();
        let state_after: State = store::load(dir.join("state.json")).unwrap().unwrap();
        assert!(!state_after.active_sessions.contains_key("season-1"));

        // Now adding Season 2 with the same executable succeeds!
        add_game_in(&dir, "Season 2".into(), "GAME.EXE".into()).unwrap();

        // Unarchiving Season 1 also succeeds even though Season 2 uses the same exe
        set_game_archived_in(&dir, "season-1".into(), false).unwrap();

        let games: Vec<Game> = store::load(dir.join("games.json")).unwrap().unwrap();
        assert_eq!(games.len(), 2);
        assert!(!games[0].archived);
        assert!(!games[1].archived);

        // Renaming Season 1 while both are unarchived and share game.exe succeeds
        update_game_in(
            &dir,
            "season-1".into(),
            "Season 1 (Original)".into(),
            "game.exe".into(),
        )
        .unwrap();

        fs::remove_dir_all(dir).ok();
    }
}
