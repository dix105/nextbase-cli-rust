//! Groq Models API — the official way to discover what is still available.
//!
//! Hard-coded model IDs go stale (llama-3.3-70b-versatile and llama-3.1-8b-instant
//! already left the catalog). Polish and meeting summaries always call
//! `GET https://api.groq.com/openai/v1/models` when a key is present, and only fall
//! back to a short static list when the network is down.

use anyhow::{bail, Context, Result};
use serde::Deserialize;

/// Official list endpoint. Same URL key verification already hits.
pub const MODELS_URL: &str = "https://api.groq.com/openai/v1/models";

/// Used when the Models API is unreachable so setup is never blocked offline.
///
/// Keep this short and production-leaning; the live list is the source of truth.
pub const FALLBACK_CHAT_MODELS: &[&str] = &[
    "openai/gpt-oss-20b",
    "openai/gpt-oss-120b",
    "qwen/qwen3.6-27b",
    "groq/compound-mini",
];

#[derive(Debug, Clone, Deserialize)]
pub struct Model {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub active: Option<bool>,
    #[serde(default)]
    pub owned_by: Option<String>,
    #[serde(default)]
    pub context_window: Option<u64>,
    #[serde(default)]
    pub input_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub output_modalities: Option<Vec<String>>,
    #[serde(default)]
    pub supported_features: Option<Vec<String>>,
}

impl Model {
    /// Human label for pickers: `"GPT OSS 20B (openai/gpt-oss-20b)"` when Groq
    /// sent a display name, otherwise just the id.
    pub fn label(&self) -> String {
        match self.name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) if name != self.id => format!("{name} ({})", self.id),
            _ => self.id.clone(),
        }
    }

    /// True when this model can drive chat completions (polish / summaries).
    ///
    /// Uses the modalities Groq now returns on each row: text in, text out, and
    /// not speech/transcription. Guard/safeguard models are text-to-text but not
    /// useful for rewriting, so they are dropped by id.
    pub fn is_chat(&self) -> bool {
        if self.active == Some(false) {
            return false;
        }

        let id = self.id.to_ascii_lowercase();
        if id.contains("whisper")
            || id.contains("orpheus")
            || id.contains("playai")
            || id.contains("tts")
            || id.contains("guard")
            || id.contains("safeguard")
        {
            return false;
        }

        if let Some(outputs) = self.output_modalities.as_ref() {
            let has_text = outputs.iter().any(|m| m == "text");
            let is_speech_only = !outputs.is_empty() && outputs.iter().all(|m| m == "speech");
            let is_transcription = outputs.iter().any(|m| m == "transcription");
            if !has_text || is_speech_only || is_transcription {
                return false;
            }
        }

        if let Some(inputs) = self.input_modalities.as_ref() {
            if !inputs.is_empty() && !inputs.iter().any(|m| m == "text") {
                return false;
            }
        }

        true
    }
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    #[serde(default)]
    data: Vec<Model>,
}

/// Every model the key can see, unsorted, including STT/TTS.
pub async fn list_models(api_key: &str) -> Result<Vec<Model>> {
    if api_key.trim().is_empty() {
        bail!("No Groq API key.");
    }

    let response = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()?
        .get(MODELS_URL)
        .bearer_auth(api_key)
        .send()
        .await
        .context("Could not reach Groq Models API")?;

    let status = response.status();
    let body = response
        .text()
        .await
        .unwrap_or_else(|_| String::new());

    if !status.is_success() {
        let detail = serde_json::from_str::<serde_json::Value>(&body)
            .ok()
            .and_then(|v| {
                v.pointer("/error/message")
                    .and_then(|m| m.as_str())
                    .map(str::to_string)
            })
            .unwrap_or(body);
        bail!(
            "Groq Models API failed: HTTP {}{}",
            status.as_u16(),
            if detail.trim().is_empty() {
                String::new()
            } else {
                format!(" — {detail}")
            }
        );
    }

    let parsed: ModelsResponse =
        serde_json::from_str(&body).context("Groq Models API returned unexpected JSON")?;
    Ok(parsed.data)
}

/// Chat-capable models only, sorted by id — what polish and summaries should offer.
pub async fn list_chat_models(api_key: &str) -> Result<Vec<Model>> {
    let mut models: Vec<Model> = list_models(api_key)
        .await?
        .into_iter()
        .filter(Model::is_chat)
        .collect();
    models.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(models)
}

/// Prefer the live catalog; on failure return the offline fallback as synthetic rows.
///
/// Callers that want to tell the user the list is stale can check `from_api`.
pub async fn chat_models_for_picker(api_key: &str) -> (Vec<Model>, bool) {
    match list_chat_models(api_key).await {
        Ok(models) if !models.is_empty() => (models, true),
        Ok(_) => (fallback_models(), false),
        Err(_) => (fallback_models(), false),
    }
}

fn fallback_models() -> Vec<Model> {
    FALLBACK_CHAT_MODELS
        .iter()
        .map(|id| Model {
            id: (*id).to_string(),
            name: None,
            active: Some(true),
            owned_by: None,
            context_window: None,
            input_modalities: Some(vec!["text".into()]),
            output_modalities: Some(vec!["text".into()]),
            supported_features: None,
        })
        .collect()
}

/// Pick a sensible default from a chat-model list (live or fallback).
///
/// Prefers the workspace default when it is still offered; otherwise the first
/// production-looking id, otherwise whatever is first.
pub fn preferred_chat_model(models: &[Model], preferred: &str) -> String {
    if models.iter().any(|m| m.id == preferred) {
        return preferred.to_string();
    }
    for candidate in FALLBACK_CHAT_MODELS {
        if let Some(found) = models.iter().find(|m| m.id == *candidate) {
            return found.id.clone();
        }
    }
    models
        .first()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| preferred.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(
        id: &str,
        input: &[&str],
        output: &[&str],
        active: Option<bool>,
    ) -> Model {
        Model {
            id: id.into(),
            name: None,
            active,
            owned_by: None,
            context_window: None,
            input_modalities: Some(input.iter().map(|s| (*s).into()).collect()),
            output_modalities: Some(output.iter().map(|s| (*s).into()).collect()),
            supported_features: None,
        }
    }

    #[test]
    fn chat_filter_keeps_text_models() {
        assert!(model("openai/gpt-oss-20b", &["text"], &["text"], Some(true)).is_chat());
        assert!(model("qwen/qwen3.6-27b", &["text", "image"], &["text"], Some(true)).is_chat());
    }

    #[test]
    fn chat_filter_drops_stt_tts_and_guards() {
        assert!(!model("whisper-large-v3-turbo", &["audio"], &["transcription"], Some(true)).is_chat());
        assert!(!model(
            "canopylabs/orpheus-v1-english",
            &["text"],
            &["speech"],
            Some(true)
        )
        .is_chat());
        assert!(!model(
            "meta-llama/llama-prompt-guard-2-22m",
            &["text"],
            &["text"],
            Some(true)
        )
        .is_chat());
        assert!(!model(
            "openai/gpt-oss-safeguard-20b",
            &["text"],
            &["text"],
            Some(true)
        )
        .is_chat());
    }

    #[test]
    fn inactive_models_are_skipped() {
        assert!(!model("openai/gpt-oss-20b", &["text"], &["text"], Some(false)).is_chat());
    }

    #[test]
    fn preferred_falls_back_when_default_left_the_catalog() {
        let models = vec![
            model("openai/gpt-oss-120b", &["text"], &["text"], Some(true)),
            model("openai/gpt-oss-20b", &["text"], &["text"], Some(true)),
        ];
        assert_eq!(
            preferred_chat_model(&models, "llama-3.3-70b-versatile"),
            "openai/gpt-oss-20b".to_string()
        );
        assert_eq!(
            preferred_chat_model(&models, "openai/gpt-oss-120b"),
            "openai/gpt-oss-120b".to_string()
        );
    }

    #[test]
    fn label_prefers_display_name() {
        let mut m = model("openai/gpt-oss-20b", &["text"], &["text"], Some(true));
        m.name = Some("GPT OSS 20B".into());
        assert_eq!(m.label(), "GPT OSS 20B (openai/gpt-oss-20b)");
    }
}
