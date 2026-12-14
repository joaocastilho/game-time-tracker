use crate::models::{
    NotificationPosition, MAX_NOTIFICATION_DURATION_SECS, MIN_NOTIFICATION_DURATION_SECS,
};
use log::warn;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tauri::{
    webview::Color, Manager, PhysicalPosition, Position, WebviewUrl, WebviewWindowBuilder,
};

const TOAST_LABEL: &str = "toast";
const TOAST_LOGICAL_WIDTH: f64 = 416.0;
const TOAST_LOGICAL_HEIGHT: f64 = 136.0;
const TOAST_LOGICAL_MARGIN: f64 = 10.0;
const TOAST_EXIT_BUFFER_MS: u64 = 300;
const TOAST_REVEAL_FALLBACK_MS: u64 = 240;

static NOTIFICATION_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone)]
pub struct TrackingNotificationPayload {
    pub game_name: String,
    pub executable: String,
    pub total_secs: u64,
    pub session_count: usize,
    pub duration_secs: u64,
    pub position: NotificationPosition,
    pub theme: Option<String>,
}

/// Percent-encode a string for safe inclusion as a URL query parameter value.
pub(crate) fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Compute physical `(x, y)` coordinates anchored to the requested corner
/// of a monitor's work area (respecting taskbar placement and DPI scaling).
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_toast_position(
    work_x: i32,
    work_y: i32,
    work_w: u32,
    work_h: u32,
    scale: f64,
    logical_w: f64,
    logical_h: f64,
    logical_margin: f64,
    position: NotificationPosition,
) -> (i32, i32) {
    let safe_scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let w_px = (logical_w * safe_scale).round() as i32;
    let h_px = (logical_h * safe_scale).round() as i32;
    let m_px = (logical_margin * safe_scale).round() as i32;

    let left_x = work_x + m_px;
    let right_x = work_x + (work_w as i32) - w_px - m_px;
    let top_y = work_y + m_px;
    let bottom_y = work_y + (work_h as i32) - h_px - m_px;

    let (x, y) = match position {
        NotificationPosition::BottomRight => (right_x, bottom_y),
        NotificationPosition::TopRight => (right_x, top_y),
        NotificationPosition::BottomLeft => (left_x, bottom_y),
        NotificationPosition::TopLeft => (left_x, top_y),
    };

    (x.max(work_x), y.max(work_y))
}

fn build_toast_url(payload: &TrackingNotificationPayload, clamped_secs: u64) -> String {
    let mut url = format!(
        "toast.html?name={}&exe={}&total={}&sessions={}&duration={}&pos={}",
        encode_query_component(&payload.game_name),
        encode_query_component(&payload.executable),
        payload.total_secs,
        payload.session_count,
        clamped_secs,
        payload.position.as_str(),
    );
    if let Some(t) = payload.theme.as_deref() {
        url.push_str("&theme=");
        url.push_str(&encode_query_component(t));
    }
    url
}

/// Immediately dismiss any active desktop notification popup.
pub fn dismiss_tracking_notification(app: &tauri::AppHandle) {
    NOTIFICATION_SEQ.fetch_add(1, Ordering::SeqCst);
    if let Some(win) = app.get_webview_window(TOAST_LABEL) {
        if let Err(e) = win.destroy() {
            warn!("Failed to destroy notification window: {}", e);
        }
    }
}

/// Reveal the notification window once `toast.html` finishes painting its first
/// frame (prevents any blank flash on Windows WebView2).
pub fn reveal_tracking_notification(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window(TOAST_LABEL) {
        if let Err(e) = win.show() {
            warn!("Failed to reveal notification window: {}", e);
        }
    }
}

fn position_window(win: &tauri::WebviewWindow, position: NotificationPosition) {
    if let Ok(Some(monitor)) = win.primary_monitor() {
        let area = monitor.work_area();
        let (x, y) = compute_toast_position(
            area.position.x,
            area.position.y,
            area.size.width,
            area.size.height,
            monitor.scale_factor(),
            TOAST_LOGICAL_WIDTH,
            TOAST_LOGICAL_HEIGHT,
            TOAST_LOGICAL_MARGIN,
            position,
        );
        let _ = win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
    }
}

/// Display a non-focus-stealing, always-on-top desktop notification in the
/// configured corner of the primary monitor for `duration_secs` seconds.
///
/// Window creation is dispatched onto a worker thread so it can never deadlock
/// Windows WebView2 when invoked from synchronous commands or event handlers.
pub fn show_tracking_notification(app: &tauri::AppHandle, payload: TrackingNotificationPayload) {
    let clamped_secs = payload.duration_secs.clamp(
        MIN_NOTIFICATION_DURATION_SECS,
        MAX_NOTIFICATION_DURATION_SECS,
    );
    let seq = NOTIFICATION_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let app_handle = app.clone();

    std::thread::spawn(move || {
        if let Some(existing) = app_handle.get_webview_window(TOAST_LABEL) {
            position_window(&existing, payload.position);
            let js_payload = serde_json::json!({
                "name": payload.game_name,
                "exe": payload.executable,
                "total": payload.total_secs,
                "sessions": payload.session_count,
                "duration": clamped_secs,
                "pos": payload.position.as_str(),
                "theme": payload.theme,
            });
            let script = format!(
                "if (typeof window.__showTrackingToast === 'function') window.__showTrackingToast({});",
                js_payload
            );
            if let Err(e) = existing.eval(&script) {
                warn!("Failed to update existing notification window: {}", e);
            }
            let _ = existing.show();
        } else {
            let url = build_toast_url(&payload, clamped_secs);
            let builder =
                WebviewWindowBuilder::new(&app_handle, TOAST_LABEL, WebviewUrl::App(url.into()))
                    .title("Game Time Tracker Notification")
                    .inner_size(TOAST_LOGICAL_WIDTH, TOAST_LOGICAL_HEIGHT)
                    .decorations(false)
                    .transparent(true)
                    .background_color(Color(0, 0, 0, 0))
                    .shadow(false)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .focused(false)
                    .focusable(false)
                    .visible(false);

            match builder.build() {
                Ok(win) => {
                    position_window(&win, payload.position);
                    // `toast.html` invokes `reveal_notification_window` right after
                    // its first painted frame; this short fallback guarantees reveal
                    // even if IPC is delayed.
                    let reveal_app = app_handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(TOAST_REVEAL_FALLBACK_MS));
                        if NOTIFICATION_SEQ.load(Ordering::SeqCst) == seq {
                            reveal_tracking_notification(&reveal_app);
                        }
                    });
                }
                Err(e) => {
                    warn!("Failed to build desktop notification window: {}", e);
                    return;
                }
            }
        }

        std::thread::sleep(
            Duration::from_secs(clamped_secs) + Duration::from_millis(TOAST_EXIT_BUFFER_MS),
        );
        if NOTIFICATION_SEQ.load(Ordering::SeqCst) == seq {
            if let Some(win) = app_handle.get_webview_window(TOAST_LABEL) {
                let _ = win.destroy();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_encode_query_component_handles_reserved_and_unicode() {
        assert_eq!(encode_query_component("Elden Ring"), "Elden%20Ring");
        assert_eq!(encode_query_component("A&B=C#1?x"), "A%26B%3DC%231%3Fx");
        assert_eq!(encode_query_component("safe-file_1.exe"), "safe-file_1.exe");
        assert_eq!(encode_query_component("Café"), "Caf%C3%A9");
    }

    #[test]
    fn test_compute_toast_position_all_four_corners() {
        let (br_x, br_y) = compute_toast_position(
            0,
            0,
            1920,
            1040,
            1.0,
            384.0,
            112.0,
            18.0,
            NotificationPosition::BottomRight,
        );
        assert_eq!((br_x, br_y), (1920 - 384 - 18, 1040 - 112 - 18));

        let (tr_x, tr_y) = compute_toast_position(
            0,
            0,
            1920,
            1040,
            1.0,
            384.0,
            112.0,
            18.0,
            NotificationPosition::TopRight,
        );
        assert_eq!((tr_x, tr_y), (1920 - 384 - 18, 18));

        let (bl_x, bl_y) = compute_toast_position(
            0,
            0,
            1920,
            1040,
            1.0,
            384.0,
            112.0,
            18.0,
            NotificationPosition::BottomLeft,
        );
        assert_eq!((bl_x, bl_y), (18, 1040 - 112 - 18));

        let (tl_x, tl_y) = compute_toast_position(
            0,
            0,
            1920,
            1040,
            1.0,
            384.0,
            112.0,
            18.0,
            NotificationPosition::TopLeft,
        );
        assert_eq!((tl_x, tl_y), (18, 18));
    }

    #[test]
    fn test_compute_toast_position_hidpi_and_offset_monitor() {
        let (x, y) = compute_toast_position(
            100,
            48,
            2560,
            1392,
            1.5,
            384.0,
            112.0,
            18.0,
            NotificationPosition::BottomRight,
        );
        assert_eq!(x, 100 + 2560 - 576 - 27);
        assert_eq!(y, 48 + 1392 - 168 - 27);
    }

    #[test]
    fn test_compute_toast_position_clamps_small_screen_and_bad_scale() {
        let (x, y) = compute_toast_position(
            50,
            50,
            200,
            80,
            0.0,
            384.0,
            112.0,
            18.0,
            NotificationPosition::BottomRight,
        );
        assert_eq!(x, 50);
        assert_eq!(y, 50);
    }

    #[test]
    fn test_build_toast_url_contains_encoded_params() {
        let payload = TrackingNotificationPayload {
            game_name: "Path of Exile 2".into(),
            executable: "PathOfExileSteam.exe".into(),
            total_secs: 62940,
            session_count: 5,
            duration_secs: 5,
            position: NotificationPosition::TopRight,
            theme: Some("dark".into()),
        };
        let url = build_toast_url(&payload, 5);
        assert_eq!(
            url,
            "toast.html?name=Path%20of%20Exile%202&exe=PathOfExileSteam.exe&total=62940&sessions=5&duration=5&pos=top-right&theme=dark"
        );
    }
}
