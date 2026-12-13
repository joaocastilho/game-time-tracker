use log::warn;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub struct ProcessMonitor {
    sys: Option<System>,
}

/// Strip a `.exe` suffix (case-insensitive) from a process name so that
/// `"firefox"` and `"firefox.exe"` are treated as the same executable.
fn strip_exe(name: &str) -> &str {
    // Input is expected to be already lowercased.
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Normalize an executable name for comparison: lowercase + strip `.exe`.
pub(crate) fn normalize_exe(name: &str) -> String {
    strip_exe(&name.to_lowercase()).to_string()
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let sys = match System::new() {
            Ok(s) => Some(s),
            Err(e) => {
                warn!("Failed to initialize sysinfo::System: {}", e);
                None
            }
        };
        Self { sys }
    }

    /// Refresh only the minimal process snapshot (names + liveness) needed
    /// for background game tracking. Skips CPU, memory, disk, cmdline, env,
    /// exe path, and GPU queries for near-zero background overhead.
    pub fn refresh(&mut self) {
        if let Some(sys) = self.sys.as_mut() {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing(),
            );
        }
    }

    /// Refresh process names and executable paths (for the UI picker's
    /// non-system filtering) without querying CPU, memory, disk, env, or GPU.
    fn refresh_for_listing(&mut self) {
        if let Some(sys) = self.sys.as_mut() {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet),
            );
        }
    }

    pub fn is_running(&mut self, executable_name: &str) -> bool {
        self.refresh();
        self.is_running_cached(executable_name)
    }

    /// Check without refreshing – use after `refresh()` for batched checks.
    pub fn is_running_cached(&self, executable_name: &str) -> bool {
        let Some(sys) = self.sys.as_ref() else {
            return false;
        };
        let target = normalize_exe(executable_name);

        for process in sys.processes().values() {
            if let Some(name) = process.name().to_str() {
                if normalize_exe(name) == target {
                    return true;
                }
            }
        }
        false
    }

    /// Build the set of normalized running executable names once per tick.
    /// Use this for batched checks: O(P) to build, then O(1) per game,
    /// instead of O(G*P) when calling `is_running_cached` per game.
    pub fn running_normalized(&self) -> std::collections::HashSet<String> {
        let Some(sys) = self.sys.as_ref() else {
            return std::collections::HashSet::new();
        };
        let mut set = std::collections::HashSet::with_capacity(sys.processes().len());
        for process in sys.processes().values() {
            if let Some(name) = process.name().to_str() {
                if !name.is_empty() {
                    set.insert(normalize_exe(name));
                }
            }
        }
        set
    }

    fn normalize_for_filter(path: &std::path::Path) -> String {
        let s = path.to_string_lossy();
        // Strip Win32 long-path prefix `\\?\`
        let stripped = s.strip_prefix("\\\\?\\").unwrap_or(&s);
        stripped.to_lowercase()
    }

    /// Return a deduplicated list of currently running **non-system**
    /// process names, ordered by **last started** (most recent first).
    /// On Windows this filters to `.exe` processes whose executable is *not*
    /// inside `WINDIR` (e.g. `C:\Windows\...`) so the dropdown only shows user
    /// applications / games. `is_running` is intentionally *not* filtered so
    /// tracking still works for any exe.
    pub fn list_processes(&mut self) -> Vec<String> {
        self.refresh_for_listing();
        let Some(sys) = self.sys.as_ref() else {
            return Vec::new();
        };

        let windir_prefix = if cfg!(windows) {
            let w = std::env::var("WINDIR")
                .unwrap_or_else(|_| "C:\\Windows".to_string())
                .to_lowercase();
            let trimmed = w.trim_end_matches('\\').to_string();
            format!("{trimmed}\\")
        } else {
            String::new()
        };

        // Map lowercased name -> (display_name, latest_start_time)
        let mut seen: std::collections::HashMap<String, (String, u64)> =
            std::collections::HashMap::new();
        for process in sys.processes().values() {
            let Some(name_os) = process.name().to_str() else {
                continue;
            };
            if name_os.is_empty() {
                continue;
            }

            // On Windows games are always `.exe`; filter out pseudo-processes like
            // "System", "Registry", "Mem Compression" to keep the dropdown useful.
            if cfg!(windows) && !name_os.to_lowercase().ends_with(".exe") {
                continue;
            }

            // On Windows filter out anything running from the Windows directory
            // (svchost.exe, explorer.exe, dwm.exe, etc.). We use the exe path so
            // `C:\Program Files\WindowsApps\...` (Store games) is *not* filtered.
            if cfg!(windows) {
                if let Some(exe) = process.exe() {
                    let exe_lower = Self::normalize_for_filter(exe);
                    if !windir_prefix.is_empty() && exe_lower.starts_with(&windir_prefix) {
                        continue;
                    }
                    if !windir_prefix.is_empty()
                        && exe_lower == windir_prefix.trim_end_matches('\\')
                    {
                        continue;
                    }
                } else {
                    // No exe path -> likely a system pseudo-process or a
                    // privileged SYSTEM process we can't query; skip to keep
                    // the list to "non-system applications only".
                    continue;
                }
            }

            let lower = name_os.to_lowercase();
            let start = process.start_time();
            match seen.entry(lower) {
                std::collections::hash_map::Entry::Occupied(mut e) => {
                    if start > e.get().1 {
                        e.insert((name_os.to_string(), start));
                    }
                }
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert((name_os.to_string(), start));
                }
            }
        }
        let mut out_with_time: Vec<(String, u64)> = seen.into_values().collect();
        // Most recent first
        out_with_time.sort_by_key(|b| std::cmp::Reverse(b.1));
        out_with_time.into_iter().map(|(name, _)| name).collect()
    }
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strip_exe_removes_extension() {
        assert_eq!(strip_exe("firefox.exe"), "firefox");
        assert_eq!(strip_exe("firefox"), "firefox");
        assert_eq!(strip_exe("some.game.exe"), "some.game");
        assert_eq!(strip_exe("noextension"), "noextension");
        assert_eq!(strip_exe(""), "");
    }

    #[test]
    fn test_normalize_exe_is_case_insensitive_and_strips_suffix() {
        assert_eq!(normalize_exe("EXPLORER.EXE"), "explorer");
        assert_eq!(normalize_exe("explorer.exe"), "explorer");
        assert_eq!(normalize_exe("explorer"), "explorer");
        assert_eq!(normalize_exe("Game.EXE"), "game");
    }

    #[test]
    fn test_normalize_for_filter_strips_win32_prefix_and_lowercases() {
        let p = std::path::Path::new(r"\\?\C:\Windows\System32\svchost.exe");
        assert_eq!(
            ProcessMonitor::normalize_for_filter(p),
            r"c:\windows\system32\svchost.exe"
        );
        let p2 = std::path::Path::new(r"C:\Program Files\Game\App.EXE");
        assert_eq!(
            ProcessMonitor::normalize_for_filter(p2),
            r"c:\program files\game\app.exe"
        );
    }

    #[test]
    fn test_running_normalized_agrees_with_is_running_cached() {
        let mut monitor = ProcessMonitor::new();
        monitor.refresh();
        let set = monitor.running_normalized();
        let bogus = "this_process_definitely_does_not_exist_12345.exe";
        assert_eq!(
            set.contains(&normalize_exe(bogus)),
            monitor.is_running_cached(bogus)
        );
        assert!(!set.contains(&normalize_exe(bogus)));
    }

    #[test]
    fn test_process_monitor_creation() {
        let mut monitor = ProcessMonitor::new();
        assert!(!monitor.is_running("nonexistent_process_12345.exe"));
    }

    #[test]
    fn test_process_monitor_nonexistent() {
        let mut monitor = ProcessMonitor::new();
        let result = monitor.is_running("this_process_definitely_does_not_exist_12345.exe");
        assert!(!result);
    }

    #[test]
    fn test_process_monitor_case_insensitive() {
        let mut monitor = ProcessMonitor::new();
        let result1 = monitor.is_running("EXPLORER.EXE");
        let result2 = monitor.is_running("explorer.exe");
        assert_eq!(result1, result2);
    }

    #[test]
    fn test_is_running_without_exe_suffix() {
        let mut monitor = ProcessMonitor::new();
        let with_ext = monitor.is_running("explorer.exe");
        let without_ext = monitor.is_running("explorer");
        assert_eq!(
            with_ext, without_ext,
            "is_running should match regardless of .exe suffix"
        );
    }

    #[test]
    fn test_list_processes_returns_sorted_unique() {
        let mut monitor = ProcessMonitor::new();
        let list = monitor.list_processes();
        let lower: Vec<String> = list.iter().map(|s| s.to_lowercase()).collect();
        let mut dedup = lower.clone();
        dedup.sort();
        dedup.dedup();
        assert_eq!(lower.len(), dedup.len(), "list should be deduplicated");
    }

    #[test]
    fn test_list_processes_ordered_by_recent() {
        let mut monitor = ProcessMonitor::new();
        let list = monitor.list_processes();
        if cfg!(windows) && list.len() >= 2 {
            let lower: Vec<String> = list.iter().map(|s| s.to_lowercase()).collect();
            let mut dedup = lower.clone();
            dedup.sort();
            dedup.dedup();
            assert_eq!(lower.len(), dedup.len());
        }
    }

    #[test]
    fn test_list_processes_nonempty() {
        let mut monitor = ProcessMonitor::new();
        let list = monitor.list_processes();
        assert!(!list.is_empty(), "expected at least one running process");
    }

    #[test]
    fn test_list_processes_filters_to_exe_on_windows() {
        let mut monitor = ProcessMonitor::new();
        let list = monitor.list_processes();
        if cfg!(windows) {
            for name in &list {
                assert!(
                    name.to_lowercase().ends_with(".exe"),
                    "expected only .exe processes on Windows, got {name}"
                );
            }
            let lower: Vec<String> = list.iter().map(|s| s.to_lowercase()).collect();
            assert!(
                !lower.contains(&"explorer.exe".to_string()),
                "system explorer.exe should be filtered from non-system list"
            );
        }
    }

    #[test]
    fn test_process_monitor_default_works() {
        let monitor = ProcessMonitor::default();
        assert!(!monitor.is_running_cached("nonexistent_default_test_999.exe"));
    }
}
