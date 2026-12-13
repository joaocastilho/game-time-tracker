# Game Time Tracker

[![CI](https://github.com/joaocastilho/game-time-tracker/actions/workflows/ci.yml/badge.svg)](https://github.com/joaocastilho/game-time-tracker/actions/workflows/ci.yml)

A fast, zero-friction Windows system tray application that automatically tracks how long you play games across every launcher. Built with **Rust** and **Tauri 2.0**, it runs silently in the background, stores all data locally in human-readable JSON, and provides a native desktop ledger for inspecting and managing your game library and session history.

---

## Features

### Automatic Background Tracking
- **Minimal-overhead polling**: Scans running processes every 5 seconds using `sysinfo` with minimal `ProcessRefreshKind::nothing()` refreshes (skipping CPU, memory, disk, environment, and GPU counter queries) and O(1) normalized lookup per game.
- **Crash & sleep resilient**:
  - Persists active sessions to `state.json` with `last_seen` timestamps so unexpected shutdowns or crashes recover cleanly on next launch.
  - Detects sleep/hibernate gaps (`> 600s`) and closes active sessions at `last_seen` rather than inflating duration with sleep time.
  - Discards accidental launches shorter than 60 seconds and prunes histories to the 100 most recent sessions per game.
  - Uses atomic writes (`*.tmp.<pid>-<nanos>-<seq>` + `fsync` + same-directory rename) and falls back gracefully on malformed JSON without crashing or wiping active sessions.
- **Desktop tracking notifications**: Displays a sleek, non-focus-stealing, always-on-top corner popup (`"Tracking started"`, game title, lifetime hours logged, executable, live countdown bar, and dismiss button) whenever a game launches so you know tracking is active. Configure on/off, display duration (`1–60s`, default `5s`), and screen corner (`Bottom right`, `Top right`, `Bottom left`, `Top left`) via the header bell icon, the bottom status bar, or `settings.json`, with a **Test on desktop** preview button.
- **Stat-cached JSON reads**: Caches deserialized files by `(mtime, length, save_epoch)` so idle UI polls and tracker ticks skip redundant disk reads and JSON parsing while picking up manual external edits immediately.

### Desktop Interface
- **Playtime overview & 14-day sparkbar**: Opens straight into your total tracked playtime (live-ticking with `tabular-nums` when a game is running), library/session/average metrics, and a 14-day daily activity bar strip.
- **Search & 1-click sorting**: Filter by game title or executable (`/` shortcut) and switch instantly between **Playtime**, **Recent**, **A–Z**, and **Running** order.
- **Dedicated Sessions view**: Click any game to open its full telemetry header (total playtime, session count, average, longest, executable copy button, and live active-session banner) and a date-grouped session ledger (`Today`, `Yesterday`, calendar date) with daily subtotals and `Newest` / `Oldest` ordering.
- **Fast game & session management**:
  - **Add / Edit Game modal** with a keyboard-navigable combobox of currently running non-system `.exe` apps (ordered by most recently launched), 1-click quick-pick rows, and automatic game-name suggestions.
  - **Log / Edit Session modal** with quick duration presets (`15m`, `30m`, `1h`, `2h`, `3h`), hours/minutes inputs that compute `Start` from `End`, direct `datetime-local` editing (to the second), and live duration validation.
  - **Orphaned history support**: Sessions belonging to removed games remain inspectable in a read-only section with 1-click cleanup.
- **Dark & Light themes**: Obsidian dark theme by default with a high-contrast light theme toggle in the header, zero-flicker live updates, custom confirmation dialogs, toast notifications, and remembered window size.
- **Keyboard shortcuts**: `/` filter games, `N` add game (or log session in detail view), `,` notification settings, `R` refresh library, `Esc` / `Alt+Left` return to library.

### System Tray & Auto-Start
- **Single-instance tray app**: Left-clicking or double-clicking the tray icon (or launching `gtt.exe` again) restores and focuses the window. Closing the window hides it to the tray without stopping tracking.
- **Tray menu (right-click)**:
  - **Manage Games**: Opens the management window.
  - **Edit Sessions**: Opens `sessions.json` in your default text editor.
  - **Open Data Folder**: Opens `%APPDATA%\game-time-tracker\` in Explorer (also available from the header folder button).
  - **Quit**: Signals clean tracker shutdown and exits.
- **Windows startup integration**: `gtt install` copies the binary to `%APPDATA%\game-time-tracker\gtt.exe`, adds the folder to your user `PATH`, and registers `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

---

## Installation & CLI

Download the latest Windows release (`gtt.exe`) or build from source, then run:

```powershell
# Start the tracker and system tray icon
gtt

# Install to %APPDATA%\game-time-tracker, add to user PATH, and enable auto-start on login
gtt install

# Remove auto-start entry and PATH entry (preserves your JSON data files)
gtt uninstall
```

---

## Data Storage

All data is stored locally as plain, editable JSON in `%APPDATA%\game-time-tracker\` (falling back to `%TEMP%\game-time-tracker\` if unavailable):

| File | Purpose |
| --- | --- |
| `games.json` | Tracked game rules (`id`, `name`, `executable`) |
| `sessions.json` | Completed session history per game ID (`start`, `end`, `duration_secs`) |
| `state.json` | Active in-progress sessions and `last_seen` timestamp for crash recovery |
| `settings.json` | Desktop notification preferences (`notifications_enabled`, `notification_duration_secs`, `notification_position`) |

---

## Development & Building from Source

### Requirements
- **OS**: Windows 10 or later (WebView2 is pre-installed on Windows 10/11)
- **Toolchain**: Rust stable (MSRV 1.85+)

### Commands

```powershell
# Run local CI checks (rustfmt, clippy -D warnings, all tests)
cargo run --bin ci

# Run individual checks
cargo fmt -- --check
cargo clippy -- -D warnings
cargo test --all-targets

# Build debug / optimized release binary (bundles ui/ automatically)
cargo build
cargo build --release
```

The release binary is output to `target/release/gtt.exe` (built with `strip = true`, `lto = "thin"`, and `codegen-units = 1`).
