use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::paths;

pub const DEFAULT_SHORTCUT: &str = "Ctrl+Alt+Space";
pub const DEFAULT_POLISH_SHORTCUT: &str = "CommandOrControl+Shift+P";
pub const DEFAULT_SPELL_SHORTCUT: &str = "CommandOrControl+Alt+S";
/// Default Groq chat model for polish and meeting summaries.
///
/// Must stay in the live catalog (`GET /openai/v1/models`). Prefer fetching the
/// list at selection time; this is only the offline / first-run default.
pub const DEFAULT_POLISH_MODEL: &str = "openai/gpt-oss-20b";
pub const DEFAULT_DUCKING_VOLUME: u8 = 35;
pub const DEFAULT_UPDATE_INTERVAL_MINUTES: u64 = 180;
/// Sarvam Batch model for meetings: long audio, diarization, code-mixed speech.
pub const DEFAULT_MEETING_MODEL: &str = "saaras:v3";
/// Floor for the update-check interval: GitHub rate-limits unauthenticated API
/// calls, and a listener polling every minute would burn that allowance for nothing.
pub const MIN_UPDATE_INTERVAL_MINUTES: u64 = 15;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Provider {
    #[serde(rename = "groq")]
    Groq,
    #[serde(rename = "elevenlabs")]
    ElevenLabs,
    #[serde(rename = "sarvam")]
    Sarvam,
    #[serde(rename = "nextbase-codex")]
    NextbaseCodex,
}

impl Provider {
    pub const ALL: [Provider; 4] = [
        Provider::Groq,
        Provider::ElevenLabs,
        Provider::Sarvam,
        Provider::NextbaseCodex,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            Provider::Groq => "groq",
            Provider::ElevenLabs => "elevenlabs",
            Provider::Sarvam => "sarvam",
            Provider::NextbaseCodex => "nextbase-codex",
        }
    }

    /// Prompt wording differs for the Nextbase gateway, which issues `nbmg_` keys
    /// rather than a vendor API key.
    pub fn key_prompt(&self) -> String {
        match self {
            Provider::NextbaseCodex => "Paste Nextbase gateway key (nbmg_...)".to_string(),
            other => format!("Paste {} API key", other.as_str()),
        }
    }
}

impl fmt::Display for Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Provider {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value {
            "groq" => Ok(Provider::Groq),
            "elevenlabs" => Ok(Provider::ElevenLabs),
            "sarvam" => Ok(Provider::Sarvam),
            "nextbase-codex" => Ok(Provider::NextbaseCodex),
            other => anyhow::bail!("Unknown provider: {other}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModelOption {
    pub label: &'static str,
    pub provider: Provider,
    pub model: &'static str,
}

pub const MODEL_OPTIONS: [ModelOption; 4] = [
    ModelOption {
        label: "Groq Whisper Large v3 Turbo",
        provider: Provider::Groq,
        model: "whisper-large-v3-turbo",
    },
    ModelOption {
        label: "ElevenLabs Scribe v2",
        provider: Provider::ElevenLabs,
        model: "scribe_v2",
    },
    ModelOption {
        label: "Sarvam Saaras v3",
        provider: Provider::Sarvam,
        model: "saaras:v3",
    },
    ModelOption {
        label: "Nextbase Codex Transcribe",
        provider: Provider::NextbaseCodex,
        model: "codex-transcribe",
    },
];

/// A meeting transcription model, and whether it accepts a `mode`.
///
/// Only Sarvam appears here: meetings need the Batch API for long audio and speaker
/// labels, which no other configured provider offers.
#[derive(Debug, Clone)]
pub struct MeetingModelOption {
    pub label: &'static str,
    pub model: &'static str,
    /// `mode` (transcribe/codemix) is a `saaras:v3` parameter. Sending it with a model
    /// that does not take it is an error, and the sample gate's A/B comparison is
    /// meaningless without it.
    pub supports_mode: bool,
}

pub const MEETING_MODEL_OPTIONS: [MeetingModelOption; 2] = [
    MeetingModelOption {
        label: "Sarvam Saaras v3 — diarization, code-mix modes (recommended)",
        model: "saaras:v3",
        supports_mode: true,
    },
    MeetingModelOption {
        label: "Sarvam Saarika v2.5 — no transcribe/codemix choice",
        model: "saarika:v2.5",
        supports_mode: false,
    },
];

/// Offline fallback for meeting summary pickers when the Groq Models API is
/// unreachable. Prefer `groq::chat_models_for_picker` so the list stays current.
pub const SUMMARY_MODEL_OPTIONS: [&str; 4] = [
    "openai/gpt-oss-20b",
    "openai/gpt-oss-120b",
    "qwen/qwen3.6-27b",
    "groq/compound-mini",
];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<Provider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polish_shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spell_shortcut: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys: BTreeMap<String, String>,
    /// Standby keys per provider, tried in order when the primary one is spent.
    ///
    /// Kept apart from `keys` on purpose: the primary stays a single unambiguous value,
    /// so `key <provider>` still replaces exactly one thing and nothing that reads
    /// `key_for` has to learn about a list.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fallback_keys: BTreeMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autostart: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_polish: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polish_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_ducking: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_ducking_volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_update_interval_minutes: Option<u64>,

    // ---- Meeting Agent ----
    /// Record the microphone. Off would mean capturing only the far side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_capture_mic: Option<bool>,
    /// Record system output — the other participants on a call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_capture_system: Option<bool>,
    /// Also keep an unmixed WAV per source, for diagnosing which side went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_keep_tracks: Option<bool>,
    /// Require sample approval before every full transcription. Defaults to on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_gate: Option<bool>,
    /// Transcription model for meetings.
    ///
    /// Separate from `model`, which is Wisper's. The two tools share this file and the
    /// API keys in it, but not their model choices: Wisper wants a fast short-clip model
    /// and a meeting wants Sarvam Batch, so writing one would silently change the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_model: Option<String>,
    /// Chat model for meeting summaries, separate from Wisper's polish model for the
    /// same reason.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_summary_model: Option<String>,
    /// Transcription mode the last approved sample settled on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_mode: Option<String>,
    /// Recorded once the user has agreed that meeting audio is uploaded to Sarvam.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting_consent: Option<bool>,

    /// Anything this build does not know about is carried through untouched, so
    /// writing config from the Rust CLI never drops a setting the TypeScript CLI
    /// still owns.
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Config {
    pub fn key_for(&self, provider: Provider) -> Option<&str> {
        self.keys.get(provider.as_str()).map(String::as_str)
    }

    pub fn set_key(&mut self, provider: Provider, key: impl Into<String>) {
        self.keys.insert(provider.as_str().to_string(), key.into());
    }

    /// The standby keys for a provider, in the order they should be tried.
    pub fn fallback_keys_for(&self, provider: Provider) -> &[String] {
        self.fallback_keys
            .get(provider.as_str())
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Every key for a provider, primary first, blanks and repeats removed.
    ///
    /// Order is the whole point: the primary is what the user chose, and a standby is
    /// only reached once the one before it has nothing left on it.
    pub fn keys_for(&self, provider: Provider) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        let candidates = self
            .key_for(provider)
            .into_iter()
            .chain(self.fallback_keys_for(provider).iter().map(String::as_str));
        for key in candidates {
            let key = key.trim();
            if !key.is_empty() && !keys.iter().any(|seen| seen == key) {
                keys.push(key.to_string());
            }
        }
        keys
    }

    /// Add a standby key. Returns false when it is blank or already saved.
    ///
    /// A duplicate is refused rather than stored: rotating onto the same spent balance
    /// would cost a second full upload to fail the same way.
    pub fn add_fallback_key(&mut self, provider: Provider, key: impl Into<String>) -> bool {
        let key = key.into().trim().to_string();
        if key.is_empty() || self.keys_for(provider).contains(&key) {
            return false;
        }
        self.fallback_keys
            .entry(provider.as_str().to_string())
            .or_default()
            .push(key);
        true
    }

    /// Drop the standby key at `index`, counting from 1 as the CLI displays them.
    pub fn remove_fallback_key(&mut self, provider: Provider, position: usize) -> Option<String> {
        let list = self.fallback_keys.get_mut(provider.as_str())?;
        let index = position.checked_sub(1)?;
        if index >= list.len() {
            return None;
        }
        let removed = list.remove(index);
        if list.is_empty() {
            self.fallback_keys.remove(provider.as_str());
        }
        Some(removed)
    }

    pub fn shortcut_or_default(&self) -> &str {
        self.shortcut.as_deref().unwrap_or(DEFAULT_SHORTCUT)
    }

    pub fn polish_shortcut_or_default(&self) -> &str {
        self.polish_shortcut
            .as_deref()
            .unwrap_or(DEFAULT_POLISH_SHORTCUT)
    }

    pub fn spell_shortcut_or_default(&self) -> &str {
        self.spell_shortcut
            .as_deref()
            .unwrap_or(DEFAULT_SPELL_SHORTCUT)
    }

    pub fn polish_model_or_default(&self) -> &str {
        self.polish_model.as_deref().unwrap_or(DEFAULT_POLISH_MODEL)
    }

    /// Which sources a meeting records. Both default to on: a meeting recorded from
    /// the microphone alone transcribes half a conversation.
    pub fn meeting_capture(&self) -> (bool, bool) {
        (
            self.meeting_capture_mic != Some(false),
            self.meeting_capture_system != Some(false),
        )
    }

    /// The meeting transcription model. Never falls back to Wisper's `model`.
    pub fn meeting_model_or_default(&self) -> &str {
        self.meeting_model
            .as_deref()
            .filter(|model| !model.is_empty())
            .unwrap_or(DEFAULT_MEETING_MODEL)
    }

    /// The meeting summary model. Never falls back to Wisper's `polish_model`.
    pub fn meeting_summary_model_or_default(&self) -> &str {
        self.meeting_summary_model
            .as_deref()
            .filter(|model| !model.is_empty())
            .unwrap_or(DEFAULT_POLISH_MODEL)
    }

    /// Whether the chosen meeting model accepts a `mode` parameter.
    ///
    /// Drives both what is sent to the API and whether the sample gate can compare
    /// `transcribe` against `codemix` at all.
    pub fn meeting_model_supports_mode(&self) -> bool {
        let model = self.meeting_model_or_default();
        MEETING_MODEL_OPTIONS
            .iter()
            .find(|option| option.model == model)
            // An unrecognised model is assumed to take a mode only if it is a saaras
            // build, since that is where the parameter lives.
            .map(|option| option.supports_mode)
            .unwrap_or_else(|| model.starts_with("saaras"))
    }

    /// Whether a sample must be approved before the full transcription runs.
    pub fn meeting_gate_enabled(&self) -> bool {
        self.meeting_gate != Some(false)
    }

    pub fn is_configured(&self) -> bool {
        match self.provider {
            Some(provider) => self.key_for(provider).is_some_and(|key| !key.is_empty()),
            None => false,
        }
    }
}

/// A missing or unreadable config is an empty config, matching the TypeScript
/// behaviour: setup should start clean rather than fail.
pub fn load() -> Config {
    let Ok(raw) = std::fs::read_to_string(paths::config_file()) else {
        return Config::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save(config: &Config) -> Result<()> {
    let dir = paths::wisper_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("Could not create {}", dir.display()))?;

    let body = serde_json::to_string_pretty(config)?;
    let target = paths::config_file();
    let temp = dir.join(format!("config.json.{}.tmp", std::process::id()));
    std::fs::write(&temp, body.as_bytes())?;
    std::fs::rename(&temp, &target)
        .with_context(|| format!("Could not write {}", target.display()))?;
    Ok(())
}

/// Read, mutate, write. Mirrors `updateConfig` in the TypeScript CLI.
pub fn update(edit: impl FnOnce(&mut Config)) -> Result<Config> {
    let mut config = load();
    edit(&mut config);
    save(&config)?;
    Ok(config)
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_meeting_model_never_borrows_wispers() {
        // Wisper wants a fast short-clip model; a meeting needs Sarvam Batch. Sharing
        // one field meant setting up either tool silently changed the other.
        let mut config = Config {
            model: Some("whisper-large-v3-turbo".into()),
            polish_model: Some("openai/gpt-oss-20b".into()),
            ..Default::default()
        };
        assert_eq!(config.meeting_model_or_default(), DEFAULT_MEETING_MODEL);
        assert_eq!(
            config.meeting_summary_model_or_default(),
            DEFAULT_POLISH_MODEL
        );

        config.meeting_model = Some("saarika:v2.5".into());
        config.meeting_summary_model = Some("openai/gpt-oss-120b".into());
        assert_eq!(config.meeting_model_or_default(), "saarika:v2.5");
        // Wisper's own settings are untouched by any of this.
        assert_eq!(config.model.as_deref(), Some("whisper-large-v3-turbo"));
        assert_eq!(config.polish_model_or_default(), "openai/gpt-oss-20b");
    }

    #[test]
    fn an_empty_meeting_model_falls_back_rather_than_sending_nothing() {
        let config = Config {
            meeting_model: Some(String::new()),
            ..Default::default()
        };
        assert_eq!(config.meeting_model_or_default(), DEFAULT_MEETING_MODEL);
    }
    use super::*;

    #[test]
    fn unknown_fields_survive_a_round_trip() {
        let raw = r#"{"provider":"groq","futureSetting":{"nested":true},"keys":{"groq":"k"}}"#;
        let config: Config = serde_json::from_str(raw).unwrap();
        let written = serde_json::to_string(&config).unwrap();
        assert!(
            written.contains("futureSetting"),
            "unknown settings must be preserved, got {written}"
        );
    }

    #[test]
    fn camel_case_matches_the_typescript_file() {
        let config = Config {
            polish_shortcut: Some("CommandOrControl+Shift+P".into()),
            auto_update_interval_minutes: Some(180),
            ..Default::default()
        };
        let written = serde_json::to_string(&config).unwrap();
        assert!(written.contains("polishShortcut"));
        assert!(written.contains("autoUpdateIntervalMinutes"));
    }

    #[test]
    fn absent_settings_are_not_written_as_null() {
        let written = serde_json::to_string(&Config::default()).unwrap();
        assert_eq!(written, "{}");
    }

    #[test]
    fn keys_are_tried_primary_first_then_standbys_in_order() {
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "primary");
        assert!(config.add_fallback_key(Provider::Sarvam, "second"));
        assert!(config.add_fallback_key(Provider::Sarvam, "third"));

        assert_eq!(
            config.keys_for(Provider::Sarvam),
            vec!["primary", "second", "third"]
        );
        // The primary is still one unambiguous value; nothing that reads it changed.
        assert_eq!(config.key_for(Provider::Sarvam), Some("primary"));
    }

    #[test]
    fn a_duplicate_or_blank_standby_key_is_refused() {
        // Rotating onto a key already in the list means a second full upload against a
        // balance that was already spent.
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "primary");

        assert!(!config.add_fallback_key(Provider::Sarvam, "primary"));
        assert!(!config.add_fallback_key(Provider::Sarvam, "   "));
        assert!(config.add_fallback_key(Provider::Sarvam, " second "));
        // Stored trimmed, so the same key pasted with a stray space is still a duplicate.
        assert!(!config.add_fallback_key(Provider::Sarvam, "second"));
        assert_eq!(config.keys_for(Provider::Sarvam), vec!["primary", "second"]);
    }

    #[test]
    fn replacing_the_primary_key_leaves_the_standbys_alone() {
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "old");
        config.add_fallback_key(Provider::Sarvam, "standby");

        config.set_key(Provider::Sarvam, "new");
        assert_eq!(config.keys_for(Provider::Sarvam), vec!["new", "standby"]);
    }

    #[test]
    fn standby_keys_are_removed_by_the_position_the_cli_shows() {
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "primary");
        config.add_fallback_key(Provider::Sarvam, "second");
        config.add_fallback_key(Provider::Sarvam, "third");

        assert_eq!(
            config.remove_fallback_key(Provider::Sarvam, 1).as_deref(),
            Some("second")
        );
        assert_eq!(config.keys_for(Provider::Sarvam), vec!["primary", "third"]);
        // Out of range and zero are refused rather than removing something else.
        assert_eq!(config.remove_fallback_key(Provider::Sarvam, 0), None);
        assert_eq!(config.remove_fallback_key(Provider::Sarvam, 9), None);
        // Emptying the list drops the entry, so config.json does not keep a husk.
        assert_eq!(
            config.remove_fallback_key(Provider::Sarvam, 1).as_deref(),
            Some("third")
        );
        assert!(config.fallback_keys.is_empty());
    }

    #[test]
    fn keys_for_a_provider_with_nothing_saved_is_empty_not_a_blank_key() {
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "");
        assert!(config.keys_for(Provider::Sarvam).is_empty());
        assert!(config.keys_for(Provider::Groq).is_empty());
    }

    #[test]
    fn standby_keys_round_trip_as_camel_case_and_stay_absent_when_unused() {
        let mut config = Config::default();
        config.set_key(Provider::Sarvam, "primary");
        config.add_fallback_key(Provider::Sarvam, "second");

        let written = serde_json::to_string(&config).unwrap();
        assert!(written.contains("fallbackKeys"), "{written}");
        let back: Config = serde_json::from_str(&written).unwrap();
        assert_eq!(back.keys_for(Provider::Sarvam), vec!["primary", "second"]);

        // A config that never used them must not grow the field.
        let plain = serde_json::to_string(&Config::default()).unwrap();
        assert!(!plain.contains("fallbackKeys"), "{plain}");
    }
}
