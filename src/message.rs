//! Notification message JSON normalization, word counting, and model response parsing.

use std::collections::BTreeMap;

use cgs::{CONTRACT, answer};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::brief::{NotificationBrief, Recipient, Severity, is_http_url};

/// Canonical JSON output for `notification.message` (`role: "message"`, `application/json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MessageOutput {
    pub contract: u16,
    pub recipient: Recipient,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    pub title: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub data: BTreeMap<String, Value>,
}

/// Counts alphanumeric words in `text`.
pub fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

pub(crate) fn opt_trimmed(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// Builds a normalized [`MessageOutput`] from a caller-written [`NotificationBrief`].
pub fn build_message_from_written(
    brief: &NotificationBrief,
    language: Option<&str>,
) -> MessageOutput {
    let written = brief.written.as_ref().expect("written brief required");
    MessageOutput {
        contract: CONTRACT,
        recipient: brief.recipient,
        severity: brief.severity,
        channel: opt_trimmed(brief.channel.as_deref()),
        language: opt_trimmed(language),
        title: written.title.trim().to_owned(),
        body: written.body.trim().to_owned(),
        action: opt_trimmed(written.action.as_deref())
            .or_else(|| opt_trimmed(brief.action.as_deref())),
        action_url: opt_trimmed(written.action_url.as_deref())
            .or_else(|| opt_trimmed(brief.action_url.as_deref())),
        tags: brief.tags.iter().map(|t| t.trim().to_owned()).collect(),
        facts: brief.facts.iter().map(|f| f.trim().to_owned()).collect(),
        data: written.data.clone(),
    }
}

/// Model JSON answer shape for `notification.message`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RawModelMessage {
    /// Single-line notification title.
    pub title: String,
    /// Notification body stating what happened and what is next.
    pub body: String,
    /// Concrete next step for the recipient.
    #[serde(default)]
    pub action: Option<String>,
    /// Optional http:// or https:// URL for the action.
    #[serde(default)]
    pub action_url: Option<String>,
    /// Structured key/value facts when recipient is model.
    #[serde(default)]
    pub data: BTreeMap<String, Value>,
}

/// Parses and normalizes a model's `notification.message` JSON response.
pub fn parse_message_response(
    raw: &[u8],
    brief: &NotificationBrief,
    language: Option<&str>,
) -> Result<MessageOutput, String> {
    let parsed = answer::read::<RawModelMessage>(raw).map_err(|e| e.to_string())?;
    if parsed.title.trim().is_empty() {
        return Err("notification message title is blank".to_owned());
    }
    if parsed.body.trim().is_empty() {
        return Err("notification message body is blank".to_owned());
    }
    let action_url = match opt_trimmed(brief.action_url.as_deref()) {
        Some(authoritative) => Some(authoritative),
        None => match opt_trimmed(parsed.action_url.as_deref()) {
            Some(url) if is_http_url(&url) => Some(url),
            Some(bad) => {
                return Err(format!(
                    "model output actionUrl {bad:?} is not a valid http:// or https:// URL"
                ));
            }
            None => None,
        },
    };
    Ok(MessageOutput {
        contract: CONTRACT,
        recipient: brief.recipient,
        severity: brief.severity,
        channel: opt_trimmed(brief.channel.as_deref()),
        language: opt_trimmed(language),
        title: parsed.title.trim().to_owned(),
        body: parsed.body.trim().to_owned(),
        action: opt_trimmed(parsed.action.as_deref())
            .or_else(|| opt_trimmed(brief.action.as_deref())),
        action_url,
        tags: brief.tags.iter().map(|t| t.trim().to_owned()).collect(),
        facts: brief.facts.iter().map(|f| f.trim().to_owned()).collect(),
        data: parsed.data,
    })
}
