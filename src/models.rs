use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Game {
    pub id: String,
    pub name: String,
    pub executable: String,
    #[serde(default)]
    pub archived: bool,
}

impl Game {
    pub fn generate_id(name: &str) -> String {
        let mut id = name
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");

        if id.is_empty() {
            id = "unnamed-game".to_string();
        }
        // Cap length to avoid JSON key bloat / path issues (64 chars is plenty)
        if id.len() > 64 {
            id.truncate(64);
            // Avoid trailing dash after truncation
            id = id.trim_end_matches('-').to_string();
            if id.is_empty() {
                id = "unnamed-game".to_string();
            }
        }
        id
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    pub start: DateTime<Utc>,
    #[serde(default)]
    pub end: Option<DateTime<Utc>>,
    #[serde(default)]
    pub duration_secs: u64,
}

pub const DEFAULT_NOTIFICATION_DURATION_SECS: u64 = 5;
pub const MIN_NOTIFICATION_DURATION_SECS: u64 = 1;
pub const MAX_NOTIFICATION_DURATION_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum NotificationPosition {
    #[default]
    BottomRight,
    TopRight,
    BottomLeft,
    TopLeft,
}

impl NotificationPosition {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BottomRight => "bottom-right",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::TopLeft => "top-left",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom-right" => Some(Self::BottomRight),
            "top-right" => Some(Self::TopRight),
            "bottom-left" => Some(Self::BottomLeft),
            "top-left" => Some(Self::TopLeft),
            _ => None,
        }
    }
}

fn default_notifications_enabled() -> bool {
    true
}

fn default_notification_duration_secs() -> u64 {
    DEFAULT_NOTIFICATION_DURATION_SECS
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    #[serde(default = "default_notifications_enabled")]
    pub notifications_enabled: bool,
    #[serde(default = "default_notification_duration_secs")]
    pub notification_duration_secs: u64,
    #[serde(default)]
    pub notification_position: NotificationPosition,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications_enabled: default_notifications_enabled(),
            notification_duration_secs: default_notification_duration_secs(),
            notification_position: NotificationPosition::default(),
        }
    }
}

impl Settings {
    /// Return a duration clamped safely to `[1, 60]` seconds.
    pub fn effective_duration_secs(&self) -> u64 {
        self.notification_duration_secs.clamp(
            MIN_NOTIFICATION_DURATION_SECS,
            MAX_NOTIFICATION_DURATION_SECS,
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct State {
    #[serde(default)]
    pub active_sessions: HashMap<String, Session>,
    #[serde(default)]
    pub last_seen: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_game_serialization() {
        let game = Game {
            id: "minecraft".to_string(),
            name: "Minecraft".to_string(),
            executable: "javaw.exe".to_string(),
            archived: false,
        };

        let json = serde_json::to_string(&game).unwrap();
        let loaded: Game = serde_json::from_str(&json).unwrap();

        assert_eq!(game.id, loaded.id);
        assert_eq!(game.name, loaded.name);
        assert_eq!(game.executable, loaded.executable);
        assert_eq!(game.archived, loaded.archived);

        // Legacy JSON without `archived` field defaults to false
        let legacy = r#"{"id":"mc","name":"MC","executable":"javaw.exe"}"#;
        let legacy_loaded: Game = serde_json::from_str(legacy).unwrap();
        assert!(!legacy_loaded.archived);
    }

    #[test]
    fn test_session_serialization() {
        let start = Utc::now();
        let session = Session {
            start,
            end: Some(Utc::now()),
            duration_secs: 3600,
        };

        let json = serde_json::to_string(&session).unwrap();
        let loaded: Session = serde_json::from_str(&json).unwrap();

        assert_eq!(session.duration_secs, loaded.duration_secs);
    }

    #[test]
    fn test_state_default() {
        let state = State::default();
        assert!(state.active_sessions.is_empty());
        assert!(state.last_seen.is_none());
    }

    #[test]
    fn test_state_serialization() {
        let mut state = State::default();
        state.active_sessions.insert(
            "game1".to_string(),
            Session {
                start: Utc::now(),
                end: None,
                duration_secs: 0,
            },
        );

        let json = serde_json::to_string(&state).unwrap();
        let loaded: State = serde_json::from_str(&json).unwrap();

        assert_eq!(state.active_sessions.len(), loaded.active_sessions.len());
    }

    #[test]
    fn test_generate_id_normal() {
        let id = Game::generate_id("Minecraft");
        assert_eq!(id, "minecraft");
    }

    #[test]
    fn test_generate_id_with_spaces() {
        let id = Game::generate_id("Grand Theft Auto");
        assert_eq!(id, "grand-theft-auto");
    }

    #[test]
    fn test_generate_id_with_special_chars() {
        // Special chars become dashes, which then get collapsed and stripped.
        let id = Game::generate_id("Game! @#$%");
        assert_eq!(id, "game");
    }

    #[test]
    fn test_generate_id_all_non_alphanumeric() {
        let id = Game::generate_id("!@#$%");
        assert_eq!(id, "unnamed-game");
    }

    #[test]
    fn test_generate_id_mixed() {
        // Parentheses collapse into a single dash.
        let id = Game::generate_id("Elden Ring (2022)");
        assert_eq!(id, "elden-ring-2022");
    }

    #[test]
    fn test_generate_id_consecutive_specials() {
        // Multiple consecutive special chars collapse to one dash.
        let id = Game::generate_id("Hello   World");
        assert_eq!(id, "hello-world");
    }

    #[test]
    fn test_generate_id_strips_edge_dashes() {
        let id = Game::generate_id("!Minecraft!");
        assert_eq!(id, "minecraft");
    }

    #[test]
    fn test_generate_id_truncates_over_64_chars_without_trailing_dash() {
        let long_name = "a".repeat(63) + " " + "bbbbbb";
        let id = Game::generate_id(&long_name);
        assert!(id.len() <= 64);
        assert!(!id.ends_with('-'));
        assert_eq!(id, "a".repeat(63));

        let super_long = "word ".repeat(30);
        let id2 = Game::generate_id(&super_long);
        assert!(id2.len() <= 64);
        assert!(!id2.ends_with('-'));
    }

    #[test]
    fn test_session_deserialization_defaults_optional_fields() {
        let raw = r#"{"start":"2026-12-13T10:00:00Z"}"#;
        let loaded: Session = serde_json::from_str(raw).unwrap();
        assert!(loaded.end.is_none());
        assert_eq!(loaded.duration_secs, 0);
    }

    #[test]
    fn test_settings_default_and_serde_defaults() {
        let defaults = Settings::default();
        assert!(defaults.notifications_enabled);
        assert_eq!(
            defaults.notification_duration_secs,
            DEFAULT_NOTIFICATION_DURATION_SECS
        );
        assert_eq!(defaults.effective_duration_secs(), 5);

        let from_empty: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(from_empty, defaults);

        let partial: Settings =
            serde_json::from_str(r#"{"notification_duration_secs":12}"#).unwrap();
        assert!(partial.notifications_enabled);
        assert_eq!(partial.notification_duration_secs, 12);
        assert_eq!(
            partial.notification_position,
            NotificationPosition::BottomRight
        );

        let with_pos: Settings =
            serde_json::from_str(r#"{"notification_position":"top-left"}"#).unwrap();
        assert_eq!(
            with_pos.notification_position,
            NotificationPosition::TopLeft
        );
    }

    #[test]
    fn test_settings_effective_duration_clamps_bounds() {
        let too_low = Settings {
            notifications_enabled: true,
            notification_duration_secs: 0,
            notification_position: NotificationPosition::BottomRight,
        };
        assert_eq!(
            too_low.effective_duration_secs(),
            MIN_NOTIFICATION_DURATION_SECS
        );

        let too_high = Settings {
            notifications_enabled: true,
            notification_duration_secs: 999,
            notification_position: NotificationPosition::TopRight,
        };
        assert_eq!(
            too_high.effective_duration_secs(),
            MAX_NOTIFICATION_DURATION_SECS
        );
    }
}
