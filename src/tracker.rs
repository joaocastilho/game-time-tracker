use crate::config::data_dir;
use crate::models::{Game, Session, State};
use crate::process::{normalize_exe, ProcessMonitor};
use crate::store::{self, CachedFile, StoreError};
use chrono::{DateTime, Utc};
use log::{error, info, warn};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::time::Duration;

const MIN_SESSION_DURATION_SECS: u64 = 60;
const MAX_SESSIONS_PER_GAME: usize = 100;
const GAP_THRESHOLD_SECS: i64 = 600;

type GameStartedCallback = Arc<dyn Fn(&Game) + Send + Sync>;

pub struct AppTracker {
    monitor: ProcessMonitor,
    active_count: Arc<AtomicUsize>,
    should_stop: Arc<std::sync::atomic::AtomicBool>,
    stop_rx: std::sync::mpsc::Receiver<()>,
    on_game_started: Option<GameStartedCallback>,
}

fn prune_sessions(sessions: &mut HashMap<String, Vec<Session>>) {
    for game_sessions in sessions.values_mut() {
        if game_sessions.len() > MAX_SESSIONS_PER_GAME {
            game_sessions.sort_by_key(|s| std::cmp::Reverse(s.start));
            game_sessions.truncate(MAX_SESSIONS_PER_GAME);
        }
    }
}

fn load_or_default<T>(path: &Path) -> T
where
    T: serde::de::DeserializeOwned + Default,
{
    match store::load(path) {
        Ok(Some(v)) => v,
        Ok(None) => T::default(),
        Err(e) => {
            warn!("Failed to load {}: {} — using default", path.display(), e);
            T::default()
        }
    }
}

fn load_sessions_or_default(path: &Path) -> HashMap<String, Vec<Session>> {
    load_or_default(path)
}

pub(crate) fn recover_pending_sessions_in(dir: &Path) -> Result<(), StoreError> {
    let state_path = dir.join("state.json");
    let sessions_path = dir.join("sessions.json");

    let state: State = load_or_default(&state_path);

    if state.active_sessions.is_empty() {
        return Ok(());
    }

    info!(
        "Recovering {} pending sessions...",
        state.active_sessions.len()
    );

    let mut all_sessions: HashMap<String, Vec<Session>> = load_sessions_or_default(&sessions_path);

    // If last_seen is None, the tracker crashed before any state was persisted
    // with timestamps. Use each session's own start as end (zero duration) to
    // avoid inflating a random session's duration due to HashMap iteration order.
    for (game_id, mut session) in state.active_sessions.into_iter() {
        let sess_end = state.last_seen.unwrap_or(session.start);
        session.end = Some(sess_end);
        session.duration_secs = (sess_end - session.start).num_seconds().max(0) as u64;

        if session.duration_secs >= MIN_SESSION_DURATION_SECS {
            all_sessions.entry(game_id).or_default().push(session);
        }
    }

    prune_sessions(&mut all_sessions);
    store::save(&all_sessions, &sessions_path)?;

    let new_state = State::default();
    store::save(&new_state, &state_path)?;

    Ok(())
}

/// Execute a single tracking tick against `dir` using a pre-collected set of
/// normalized running executable names and explicit `now` timestamp.
/// Returns the list of games that transitioned from idle to active on this tick.
pub(crate) fn process_tick(
    dir: &Path,
    state: &mut State,
    games_cache: &mut CachedFile<Vec<Game>>,
    running: &HashSet<String>,
    now: DateTime<Utc>,
    active_count: &AtomicUsize,
) -> Vec<Game> {
    let games_path = dir.join("games.json");
    let state_path = dir.join("state.json");
    let sessions_path = dir.join("sessions.json");
    let mut started_games: Vec<Game> = Vec::new();

    let (games, games_load_ok): (Vec<Game>, bool) = match games_cache.load_or_refresh(&games_path) {
        Ok(Some(v)) => (v, true),
        Ok(None) => (Vec::new(), true),
        Err(e) => {
            warn!(
                "Failed to load games.json: {} — deferring zombie handling to avoid data loss",
                e
            );
            (Vec::new(), false)
        }
    };

    let mut state_changed = false;
    let mut sessions_changed = false;
    let mut all_sessions: Option<HashMap<String, Vec<Session>>> = None;

    // Detect sleep/resume gaps: if last_seen is more than 10 minutes
    // behind, close active sessions (the tracker was paused/frozen and
    // the wall-clock duration would be inflated by the sleep period).
    if let Some(last_seen) = state.last_seen {
        let gap_secs = (now - last_seen).num_seconds();
        if gap_secs > GAP_THRESHOLD_SECS && !state.active_sessions.is_empty() {
            info!(
                "Detected tracking gap of {}s — closing active sessions",
                gap_secs
            );
            if all_sessions.is_none() {
                all_sessions = Some(load_sessions_or_default(&sessions_path));
            }
            let ended: Vec<(String, Session)> = state.active_sessions.drain().collect();
            for (game_id, mut session) in ended {
                session.end = Some(last_seen);
                session.duration_secs = (last_seen - session.start).num_seconds().max(0) as u64;
                if session.duration_secs >= MIN_SESSION_DURATION_SECS {
                    if let Some(sessions) = all_sessions.as_mut() {
                        sessions.entry(game_id).or_default().push(session);
                        sessions_changed = true;
                    }
                }
            }
            active_count.store(0, Ordering::SeqCst);
            state.last_seen = Some(now);
            state_changed = true;
        }
    }

    for game in &games {
        let should_track = !game.archived && running.contains(&normalize_exe(&game.executable));
        let game_id = game.id.as_str();
        let is_active = state.active_sessions.contains_key(game_id);

        if should_track && !is_active {
            info!("Started tracking session for game: {}", game.name);
            state.active_sessions.insert(
                game_id.to_owned(),
                Session {
                    start: now,
                    end: None,
                    duration_secs: 0,
                },
            );
            started_games.push(game.clone());
            state_changed = true;
            active_count.store(state.active_sessions.len(), Ordering::SeqCst);
        } else if !should_track && is_active {
            info!(
                "Ended session for game: {}{}",
                game.name,
                if game.archived { " (archived)" } else { "" }
            );
            let Some(mut session) = state.active_sessions.remove(game_id) else {
                continue;
            };
            session.end = Some(now);
            session.duration_secs = (now - session.start).num_seconds().max(0) as u64;

            if all_sessions.is_none() {
                all_sessions = Some(load_sessions_or_default(&sessions_path));
            }

            if session.duration_secs >= MIN_SESSION_DURATION_SECS {
                if let Some(sessions) = all_sessions.as_mut() {
                    sessions
                        .entry(game_id.to_owned())
                        .or_default()
                        .push(session);
                    sessions_changed = true;
                }
            }

            state_changed = true;
            active_count.store(state.active_sessions.len(), Ordering::SeqCst);
        }
    }

    // End any active sessions whose game has been removed from games.json.
    // If games.json failed to load (corrupted), defer zombie handling to
    // avoid wiping all active_sessions as zombies (data loss).
    let current_ids: HashSet<&str> = games.iter().map(|g| g.id.as_str()).collect();
    let zombie_ids: Vec<String> = state
        .active_sessions
        .keys()
        .filter(|id| !current_ids.contains(id.as_str()))
        .cloned()
        .collect();
    if !games_load_ok && !state.active_sessions.is_empty() {
        warn!(
            "Skipping zombie check due to games.json load failure — preserving {} active session(s)",
            state.active_sessions.len()
        );
    }
    if games_load_ok && !zombie_ids.is_empty() {
        info!(
            "Ending {} zombie session(s) for removed game(s)",
            zombie_ids.len()
        );
        if all_sessions.is_none() {
            all_sessions = Some(load_sessions_or_default(&sessions_path));
        }
        for zombie_id in zombie_ids {
            if let Some(mut session) = state.active_sessions.remove(&zombie_id) {
                session.end = Some(now);
                session.duration_secs = (now - session.start).num_seconds().max(0) as u64;
                if session.duration_secs >= MIN_SESSION_DURATION_SECS {
                    if let Some(sessions) = all_sessions.as_mut() {
                        sessions.entry(zombie_id).or_default().push(session);
                        sessions_changed = true;
                    }
                }
                state_changed = true;
            }
        }
        active_count.store(state.active_sessions.len(), Ordering::SeqCst);
    }

    if !state.active_sessions.is_empty() {
        state.last_seen = Some(now);
        state_changed = true;
    }

    if state_changed {
        if let Err(e) = store::save(state, &state_path) {
            error!("Failed to save state: {}", e);
        }
    }
    if sessions_changed {
        if let Some(mut sessions) = all_sessions {
            prune_sessions(&mut sessions);
            if let Err(e) = store::save(&sessions, &sessions_path) {
                error!("Failed to save sessions: {}", e);
            }
        }
    }

    started_games
}

impl AppTracker {
    pub fn new(
        active_count: Arc<AtomicUsize>,
        should_stop: Arc<std::sync::atomic::AtomicBool>,
        stop_rx: std::sync::mpsc::Receiver<()>,
    ) -> Self {
        Self {
            monitor: ProcessMonitor::new(),
            active_count,
            should_stop,
            stop_rx,
            on_game_started: None,
        }
    }

    pub fn with_on_game_started<F>(mut self, callback: F) -> Self
    where
        F: Fn(&Game) + Send + Sync + 'static,
    {
        self.on_game_started = Some(Arc::new(callback));
        self
    }

    pub fn recover_pending_sessions(&self) -> Result<(), StoreError> {
        recover_pending_sessions_in(&data_dir())
    }

    pub fn run(&mut self) -> Result<(), StoreError> {
        let dir = data_dir();
        if let Err(e) = recover_pending_sessions_in(&dir) {
            error!("Failed to recover pending sessions: {}", e);
        }

        let state_path = dir.join("state.json");
        let mut state: State = load_or_default(&state_path);
        let mut games_cache: CachedFile<Vec<Game>> = CachedFile::new();

        loop {
            if self.should_stop.load(Ordering::SeqCst) {
                info!("Shutdown signal received, stopping tracker");
                break Ok(());
            }

            self.monitor.refresh();
            let running = self.monitor.running_normalized();
            let started = process_tick(
                &dir,
                &mut state,
                &mut games_cache,
                &running,
                Utc::now(),
                &self.active_count,
            );
            if let Some(cb) = self.on_game_started.as_ref() {
                for game in &started {
                    cb(game);
                }
            }

            // Interruptible sleep: wakes immediately when a stop signal arrives,
            // rather than blocking the full 5 seconds on Quit.
            match self.stop_rx.recv_timeout(Duration::from_secs(5)) {
                Ok(()) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                    info!("Stop channel disconnected, stopping tracker");
                    break Ok(());
                }
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicU64};
    use std::thread::sleep;

    fn unique_temp_dir(label: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gtt_tracker_test_{}_{}_{}",
            label,
            std::process::id(),
            n
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn make_tracker(
        should_stop_init: bool,
    ) -> (
        AppTracker,
        std::sync::mpsc::Sender<()>,
        Arc<std::sync::atomic::AtomicBool>,
    ) {
        let active_count = Arc::new(AtomicUsize::new(0));
        let should_stop = Arc::new(AtomicBool::new(should_stop_init));
        let (stop_tx, stop_rx) = std::sync::mpsc::channel();
        let tracker = AppTracker::new(active_count, should_stop.clone(), stop_rx);
        (tracker, stop_tx, should_stop)
    }

    fn running_set(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| normalize_exe(n)).collect()
    }

    #[test]
    fn test_app_tracker_initialization() {
        let active_count = Arc::new(AtomicUsize::new(0));
        let should_stop = Arc::new(AtomicBool::new(false));
        let (_stop_tx, stop_rx) = std::sync::mpsc::channel();
        let tracker = AppTracker::new(active_count.clone(), should_stop.clone(), stop_rx);

        assert_eq!(active_count.load(Ordering::Relaxed), 0);
        assert!(!should_stop.load(Ordering::SeqCst));

        std::mem::forget(tracker);
    }

    #[test]
    fn test_app_tracker_stops_on_signal() {
        let (mut tracker, _stop_tx, _) = make_tracker(true);
        let result = tracker.run();
        assert!(result.is_ok());
    }

    #[test]
    fn test_active_count_tracking() {
        let active_count = Arc::new(AtomicUsize::new(0));
        let should_stop = Arc::new(AtomicBool::new(true));
        let (_stop_tx, stop_rx) = std::sync::mpsc::channel();
        let _tracker = AppTracker::new(active_count.clone(), should_stop, stop_rx);

        active_count.store(3, Ordering::Relaxed);
        assert_eq!(active_count.load(Ordering::Relaxed), 3);
    }

    #[test]
    fn test_tracker_stops_quickly_on_channel_signal() {
        let (mut tracker, stop_tx, should_stop) = make_tracker(false);

        let handle = std::thread::spawn(move || tracker.run());
        sleep(Duration::from_millis(300));

        let signal_time = std::time::Instant::now();
        should_stop.store(true, Ordering::SeqCst);
        let _ = stop_tx.send(());

        let result = handle.join().expect("tracker thread panicked");
        assert!(result.is_ok());
        assert!(
            signal_time.elapsed() < Duration::from_secs(1),
            "Tracker took {:?} to stop after signal (expected < 1s)",
            signal_time.elapsed()
        );
    }

    #[test]
    fn test_tracker_stops_on_sender_drop() {
        let (mut tracker, stop_tx, _should_stop) = make_tracker(false);

        let handle = std::thread::spawn(move || tracker.run());
        sleep(Duration::from_millis(300));

        let signal_time = std::time::Instant::now();
        drop(stop_tx);

        let result = handle.join().expect("tracker thread panicked");
        assert!(result.is_ok());
        assert!(
            signal_time.elapsed() < Duration::from_secs(1),
            "Tracker took {:?} to stop after sender drop (expected < 1s)",
            signal_time.elapsed()
        );
    }

    #[test]
    fn test_full_session_lifecycle_records_valid_duration() {
        let dir = unique_temp_dir("lifecycle");
        let games = vec![Game {
            id: "elden-ring".into(),
            name: "Elden Ring".into(),
            executable: "EldenRing.exe".into(),
            archived: false,
        }];
        store::save(&games, dir.join("games.json")).unwrap();

        let mut state = State::default();
        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(0);
        let t0 = Utc::now();

        // Tick 1: game starts -> reported in started_games
        let started = process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["eldenring.exe"]),
            t0,
            &active_count,
        );
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].id, "elden-ring");
        assert_eq!(active_count.load(Ordering::SeqCst), 1);
        assert!(state.active_sessions.contains_key("elden-ring"));

        // Tick 1b: game still running -> must NOT re-emit started notification
        let started_again = process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["eldenring.exe"]),
            t0 + ChronoDuration::seconds(5),
            &active_count,
        );
        assert!(started_again.is_empty());

        // Tick 2: game stops after 125 seconds -> saved to sessions.json
        let t1 = t0 + ChronoDuration::seconds(125);
        let started_on_stop = process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&[]),
            t1,
            &active_count,
        );
        assert!(started_on_stop.is_empty());
        assert_eq!(active_count.load(Ordering::SeqCst), 0);
        assert!(state.active_sessions.is_empty());

        let saved: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(saved["elden-ring"].len(), 1);
        assert_eq!(saved["elden-ring"][0].duration_secs, 125);
        assert_eq!(saved["elden-ring"][0].end, Some(t1));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_short_session_under_60s_is_discarded() {
        let dir = unique_temp_dir("short");
        let games = vec![Game {
            id: "quick".into(),
            name: "Quick".into(),
            executable: "quick.exe".into(),
            archived: false,
        }];
        store::save(&games, dir.join("games.json")).unwrap();

        let mut state = State::default();
        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(0);
        let t0 = Utc::now();

        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["quick.exe"]),
            t0,
            &active_count,
        );
        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&[]),
            t0 + ChronoDuration::seconds(59),
            &active_count,
        );

        let saved: Option<HashMap<String, Vec<Session>>> =
            store::load(dir.join("sessions.json")).unwrap();
        assert!(saved.is_none());
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_sleep_resume_gap_closes_sessions_at_last_seen() {
        let dir = unique_temp_dir("sleep_gap");
        let games = vec![Game {
            id: "poe2".into(),
            name: "Path of Exile 2".into(),
            executable: "PathOfExileSteam.exe".into(),
            archived: false,
        }];
        store::save(&games, dir.join("games.json")).unwrap();

        let t0 = Utc::now();
        let last_seen = t0 + ChronoDuration::seconds(300);
        let mut state = State::default();
        state.active_sessions.insert(
            "poe2".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        state.last_seen = Some(last_seen);

        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(1);

        // Resume 2 hours later (gap > 600s) with game no longer running
        let t_resume = last_seen + ChronoDuration::seconds(7200);
        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&[]),
            t_resume,
            &active_count,
        );

        assert_eq!(active_count.load(Ordering::SeqCst), 0);
        assert!(state.active_sessions.is_empty());

        let saved: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        // Duration must be 300s (start..last_seen), NOT 7500s!
        assert_eq!(saved["poe2"].len(), 1);
        assert_eq!(saved["poe2"][0].duration_secs, 300);
        assert_eq!(saved["poe2"][0].end, Some(last_seen));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_zombie_session_closed_when_game_removed() {
        let dir = unique_temp_dir("zombie");
        let games = vec![Game {
            id: "kept-game".into(),
            name: "Kept Game".into(),
            executable: "kept.exe".into(),
            archived: false,
        }];
        store::save(&games, dir.join("games.json")).unwrap();

        let t0 = Utc::now();
        let mut state = State::default();
        state.active_sessions.insert(
            "removed-game".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        state.active_sessions.insert(
            "kept-game".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        state.last_seen = Some(t0);

        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(2);
        let t1 = t0 + ChronoDuration::seconds(180);

        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["kept.exe"]),
            t1,
            &active_count,
        );

        assert_eq!(active_count.load(Ordering::SeqCst), 1);
        assert!(state.active_sessions.contains_key("kept-game"));
        assert!(!state.active_sessions.contains_key("removed-game"));

        let saved: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(saved["removed-game"].len(), 1);
        assert_eq!(saved["removed-game"][0].duration_secs, 180);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_corrupted_games_json_preserves_active_sessions() {
        let dir = unique_temp_dir("corrupted_games");
        std::fs::write(dir.join("games.json"), "{corrupted json!!!").unwrap();

        let t0 = Utc::now();
        let mut state = State::default();
        state.active_sessions.insert(
            "running-game".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        state.last_seen = Some(t0);

        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(1);

        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["game.exe"]),
            t0 + ChronoDuration::seconds(30),
            &active_count,
        );

        // Must NOT treat running-game as a zombie when games.json failed to parse
        assert!(state.active_sessions.contains_key("running-game"));
        assert_eq!(active_count.load(Ordering::SeqCst), 1);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_recover_pending_sessions_with_and_without_last_seen() {
        let dir = unique_temp_dir("recover");
        let t0 = Utc::now();
        let last_seen = t0 + ChronoDuration::seconds(420);

        // Case 1: valid last_seen -> session >= 60s saved, < 60s dropped, state cleared
        let mut state = State::default();
        state.active_sessions.insert(
            "long-game".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        state.active_sessions.insert(
            "brief-game".into(),
            Session {
                start: last_seen - ChronoDuration::seconds(20),
                end: None,
                duration_secs: 0,
            },
        );
        state.last_seen = Some(last_seen);
        store::save(&state, dir.join("state.json")).unwrap();

        recover_pending_sessions_in(&dir).unwrap();

        let recovered_state: State = store::load(dir.join("state.json")).unwrap().unwrap();
        assert!(recovered_state.active_sessions.is_empty());

        let sessions: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(sessions["long-game"].len(), 1);
        assert_eq!(sessions["long-game"][0].duration_secs, 420);
        assert!(!sessions.contains_key("brief-game"));

        // Case 2: last_seen is None -> zero duration -> not recorded, state cleared
        let mut state_no_ts = State::default();
        state_no_ts.active_sessions.insert(
            "no-ts-game".into(),
            Session {
                start: t0,
                end: None,
                duration_secs: 0,
            },
        );
        store::save(&state_no_ts, dir.join("state.json")).unwrap();

        recover_pending_sessions_in(&dir).unwrap();
        let sessions2: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert!(!sessions2.contains_key("no-ts-game"));

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_prune_sessions_keeps_most_recent_100() {
        let base = Utc::now();
        let mut map: HashMap<String, Vec<Session>> = HashMap::new();
        let list: Vec<Session> = (0..120)
            .map(|i| {
                let start = base + ChronoDuration::minutes(i);
                Session {
                    start,
                    end: Some(start + ChronoDuration::seconds(120)),
                    duration_secs: 120,
                }
            })
            .collect();
        map.insert("heavy-game".into(), list);

        prune_sessions(&mut map);
        let kept = &map["heavy-game"];
        assert_eq!(kept.len(), MAX_SESSIONS_PER_GAME);
        // Most recent (i=119) is kept, oldest (i=0..19) are dropped
        assert_eq!(kept[0].start, base + ChronoDuration::minutes(119));
        assert_eq!(kept[99].start, base + ChronoDuration::minutes(20));
    }

    #[test]
    fn test_archived_game_not_tracked_and_shared_exe_counts_unarchived() {
        let dir = unique_temp_dir("archived_shared_exe");
        let games = vec![
            Game {
                id: "minecraft-modpack-a".into(),
                name: "Minecraft Modpack A".into(),
                executable: "javaw.exe".into(),
                archived: true,
            },
            Game {
                id: "minecraft-modpack-b".into(),
                name: "Minecraft Modpack B".into(),
                executable: "javaw.exe".into(),
                archived: false,
            },
        ];
        store::save(&games, dir.join("games.json")).unwrap();

        let mut state = State::default();
        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(0);
        let t0 = Utc::now();

        // Tick 1: javaw.exe is running -> only unarchived entry (B) starts
        let started = process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["javaw.exe"]),
            t0,
            &active_count,
        );
        assert_eq!(started.len(), 1);
        assert_eq!(started[0].id, "minecraft-modpack-b");
        assert_eq!(active_count.load(Ordering::SeqCst), 1);
        assert!(!state.active_sessions.contains_key("minecraft-modpack-a"));
        assert!(state.active_sessions.contains_key("minecraft-modpack-b"));

        // Tick 2: unarchive A while javaw.exe is still running -> both A and B are now active
        let games_both_active = vec![
            Game {
                id: "minecraft-modpack-a".into(),
                name: "Minecraft Modpack A".into(),
                executable: "javaw.exe".into(),
                archived: false,
            },
            Game {
                id: "minecraft-modpack-b".into(),
                name: "Minecraft Modpack B".into(),
                executable: "javaw.exe".into(),
                archived: false,
            },
        ];
        store::save(&games_both_active, dir.join("games.json")).unwrap();

        let t1 = t0 + ChronoDuration::seconds(100);
        let started2 = process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["javaw.exe"]),
            t1,
            &active_count,
        );
        assert_eq!(started2.len(), 1);
        assert_eq!(started2[0].id, "minecraft-modpack-a");
        assert_eq!(active_count.load(Ordering::SeqCst), 2);
        assert!(state.active_sessions.contains_key("minecraft-modpack-a"));
        assert!(state.active_sessions.contains_key("minecraft-modpack-b"));

        // Tick 3: javaw.exe stops after 120s more -> both sessions are recorded independently
        let t2 = t1 + ChronoDuration::seconds(120);
        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&[]),
            t2,
            &active_count,
        );
        assert_eq!(active_count.load(Ordering::SeqCst), 0);
        assert!(state.active_sessions.is_empty());

        let saved: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(saved["minecraft-modpack-a"].len(), 1);
        assert_eq!(saved["minecraft-modpack-a"][0].duration_secs, 120);
        assert_eq!(saved["minecraft-modpack-b"].len(), 1);
        assert_eq!(saved["minecraft-modpack-b"][0].duration_secs, 220);

        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn test_archiving_running_game_ends_active_session() {
        let dir = unique_temp_dir("archive_while_running");
        let games = vec![Game {
            id: "running-game".into(),
            name: "Running Game".into(),
            executable: "game.exe".into(),
            archived: false,
        }];
        store::save(&games, dir.join("games.json")).unwrap();

        let mut state = State::default();
        let mut cache = CachedFile::new();
        let active_count = AtomicUsize::new(0);
        let t0 = Utc::now();

        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["game.exe"]),
            t0,
            &active_count,
        );
        assert_eq!(active_count.load(Ordering::SeqCst), 1);

        // Archive the game while game.exe is still running
        let archived_games = vec![Game {
            id: "running-game".into(),
            name: "Running Game".into(),
            executable: "game.exe".into(),
            archived: true,
        }];
        store::save(&archived_games, dir.join("games.json")).unwrap();

        let t1 = t0 + ChronoDuration::seconds(150);
        process_tick(
            &dir,
            &mut state,
            &mut cache,
            &running_set(&["game.exe"]),
            t1,
            &active_count,
        );
        assert_eq!(active_count.load(Ordering::SeqCst), 0);
        assert!(state.active_sessions.is_empty());

        let saved: HashMap<String, Vec<Session>> =
            store::load(dir.join("sessions.json")).unwrap().unwrap();
        assert_eq!(saved["running-game"].len(), 1);
        assert_eq!(saved["running-game"][0].duration_secs, 150);

        std::fs::remove_dir_all(dir).ok();
    }
}
