//! Brief types, JSON Schema (2020-12), and all-faults-at-once validation for `cgsn`.

use std::collections::{BTreeMap, BTreeSet};

use cgs::{Refusal, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const KIND_MESSAGE: &str = "notification.message";

/// Rights carried into `CreationInfo.rights`, stated explicitly by whoever orders.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BriefRights {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub holder: String,
    /// An SPDX licence expression.
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub license: String,
    /// ISO 3166-1 alpha-2 codes, or `001` for the world.
    #[schemars(length(min = 1))]
    pub territories: Vec<String>,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub audience: String,
}

impl BriefRights {
    fn collect_faults(&self, faults: &mut Vec<String>) {
        if self.holder.trim().is_empty() {
            faults.push("rights.holder: must not be blank (state the rights holder)".to_owned());
        }
        if self.license.trim().is_empty() {
            faults.push("rights.license: must not be blank (state an SPDX licence)".to_owned());
        }
        if self.audience.trim().is_empty() {
            faults.push("rights.audience: must not be blank (state intended audience)".to_owned());
        }
        if self.territories.is_empty() || self.territories.iter().any(|t| t.trim().is_empty()) {
            faults.push(
                "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
            );
        }
    }
}

/// Intended receiver of the notification: a person (e.g. owner/operator) or a higher-up model.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Recipient {
    Person,
    Model,
}

impl Recipient {
    pub fn as_str(self) -> &'static str {
        match self {
            Recipient::Person => "person",
            Recipient::Model => "model",
        }
    }
}

/// Urgency level of the notification message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    Info,
    Warning,
    Action,
    Urgent,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Info => "info",
            Severity::Warning => "warning",
            Severity::Action => "action",
            Severity::Urgent => "urgent",
        }
    }
}

/// Caller-written notification message payload when the caller writes the copy directly.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WrittenMessage {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub title: String,
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub data: BTreeMap<String, Value>,
}

/// Brief for `notification.message`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NotificationBrief {
    #[schemars(length(min = 1), regex(pattern = r"\S"))]
    pub topic: String,
    pub recipient: Recipient,
    pub severity: Severity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub facts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_url: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max_title_chars: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max_body_chars: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1))]
    pub max_body_words: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Message written directly by whoever runs the skill; skips model calls when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub written: Option<WrittenMessage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub rights: BriefRights,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
}

fn check_unknown_keys(
    map: &Map<String, Value>,
    known: &[&str],
    context: &str,
    faults: &mut Vec<String>,
) {
    let known_set: BTreeSet<&str> = known.iter().copied().collect();
    for key in map.keys() {
        if !known_set.contains(key.as_str()) {
            faults.push(format!(
                "unknown brief field {key:?} ({context}; allowed fields: {})",
                known.join(", ")
            ));
        }
    }
}

fn collect_opt_nonblank(
    map: &Map<String, Value>,
    key: &str,
    prefix: &str,
    faults: &mut Vec<String>,
) {
    if let Some(val) = map.get(key)
        && !val.is_null()
        && val.as_str().is_none_or(|s| s.trim().is_empty())
    {
        faults.push(format!(
            "{prefix}{key}: must be a non-empty string when set (or omit it)"
        ));
    }
}

fn collect_opt_pos_u32(map: &Map<String, Value>, key: &str, faults: &mut Vec<String>) {
    if let Some(val) = map.get(key)
        && !val.is_null()
        && val.as_u64().is_none_or(|n| n == 0 || n > u32::MAX as u64)
    {
        faults.push(format!("{key}: must be an integer >= 1"));
    }
}

fn collect_opt_u64(map: &Map<String, Value>, key: &str, faults: &mut Vec<String>) {
    if let Some(val) = map.get(key)
        && !val.is_null()
        && val.as_u64().is_none()
    {
        faults.push(format!("{key}: must be a non-negative integer"));
    }
}

fn collect_string_array(map: &Map<String, Value>, key: &str, faults: &mut Vec<String>) {
    if let Some(val) = map.get(key) {
        let ok = val.as_array().is_some_and(|arr| {
            arr.iter()
                .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
        });
        if !ok {
            faults.push(format!(
                "{key}: must be an array of non-empty strings (remove blank items)"
            ));
        }
    }
}

/// Returns `true` when `url` is an `http://` or `https://` URL with a non-empty host and no spaces.
pub(crate) fn is_http_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
    else {
        return false;
    };
    if rest.is_empty() || rest.starts_with('/') || rest.chars().any(char::is_whitespace) {
        return false;
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty()
}

fn collect_opt_url(map: &Map<String, Value>, key: &str, prefix: &str, faults: &mut Vec<String>) {
    if let Some(val) = map.get(key)
        && !val.is_null()
    {
        match val.as_str() {
            Some(s) if is_http_url(s) => {}
            _ => faults.push(format!(
                "{prefix}{key}: must be an http:// or https:// URL without spaces"
            )),
        }
    }
}

fn collect_rights_raw_faults(map: &Map<String, Value>, faults: &mut Vec<String>) {
    match map.get("rights") {
        None => faults
            .push("rights: required object { holder, license, territories, audience }".to_owned()),
        Some(Value::Object(r)) => {
            check_unknown_keys(
                r,
                &["holder", "license", "territories", "audience"],
                "rights",
                faults,
            );
            for k in ["holder", "license", "audience"] {
                if r.get(k)
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty())
                {
                    faults.push(format!("rights.{k}: must be a non-empty string"));
                }
            }
            match r.get("territories").and_then(Value::as_array) {
                Some(arr)
                    if !arr.is_empty()
                        && arr
                            .iter()
                            .all(|v| v.as_str().is_some_and(|s| !s.trim().is_empty())) => {}
                _ => faults.push(
                    "rights.territories: list at least one territory (e.g. [\"001\"])".to_owned(),
                ),
            }
        }
        Some(_) => faults.push("rights: must be an object".to_owned()),
    }
}

fn collect_written_raw_faults(map: &Map<String, Value>, faults: &mut Vec<String>) {
    let Some(written) = map.get("written") else {
        return;
    };
    if written.is_null() {
        return;
    }
    let Some(obj) = written.as_object() else {
        faults.push(
            "written: must be an object { title, body, action?, actionUrl?, data? }".to_owned(),
        );
        return;
    };
    check_unknown_keys(
        obj,
        &["title", "body", "action", "actionUrl", "data"],
        "written",
        faults,
    );
    if obj
        .get("title")
        .and_then(Value::as_str)
        .is_none_or(|s| s.trim().is_empty() || s.contains('\n') || s.contains('\r'))
    {
        faults.push("written.title: must be a non-empty single-line string".to_owned());
    }
    if obj
        .get("body")
        .and_then(Value::as_str)
        .is_none_or(|s| s.trim().is_empty())
    {
        faults.push("written.body: must be a non-empty string".to_owned());
    }
    collect_opt_nonblank(obj, "action", "written.", faults);
    collect_opt_url(obj, "actionUrl", "written.", faults);
    if let Some(data) = obj.get("data")
        && !data.is_null()
        && !data.is_object()
    {
        faults.push("written.data: must be a JSON object of key/value pairs".to_owned());
    }
}

fn collect_message_raw_faults(map: &Map<String, Value>, faults: &mut Vec<String>) {
    if map
        .get("topic")
        .and_then(Value::as_str)
        .is_none_or(|s| s.trim().is_empty())
    {
        faults.push("topic: non-empty summary of what the notification reports".to_owned());
    }
    match map.get("recipient") {
        None => faults.push("recipient: required (person or model)".to_owned()),
        Some(v) => match v.as_str() {
            Some("person" | "model") => {}
            Some(other) => faults.push(format!(
                "recipient {other:?} is invalid; write person or model"
            )),
            None => faults.push("recipient: must be a string (person or model)".to_owned()),
        },
    }
    match map.get("severity") {
        None => faults.push("severity: required (info, warning, action, or urgent)".to_owned()),
        Some(v) => match v.as_str() {
            Some("info" | "warning" | "action" | "urgent") => {}
            Some(other) => faults.push(format!(
                "severity {other:?} is invalid; write info, warning, action, or urgent"
            )),
            None => faults
                .push("severity: must be a string (info, warning, action, or urgent)".to_owned()),
        },
    }
    for k in ["channel", "purpose", "action", "context", "alt"] {
        collect_opt_nonblank(map, k, "", faults);
    }
    collect_opt_url(map, "actionUrl", "", faults);
    for k in ["facts", "tags"] {
        collect_string_array(map, k, faults);
    }
    for k in ["maxTitleChars", "maxBodyChars", "maxBodyWords"] {
        collect_opt_pos_u32(map, k, faults);
    }
    collect_opt_u64(map, "seed", faults);
    if map.get("written").is_some_and(|v| !v.is_null())
        && map.get("seed").is_some_and(|v| !v.is_null())
    {
        faults
            .push("seed: omit seed when brief.written is provided (no model is called)".to_owned());
    }
    collect_written_raw_faults(map, faults);
    collect_rights_raw_faults(map, faults);
}

impl NotificationBrief {
    /// Parses and validates a `notification.message` brief, returning all faults at once.
    pub fn from_map(map: &Map<String, Value>) -> Result<Self> {
        let mut faults = Vec::new();
        check_unknown_keys(
            map,
            &[
                "topic",
                "recipient",
                "severity",
                "channel",
                "purpose",
                "facts",
                "action",
                "actionUrl",
                "tags",
                "maxTitleChars",
                "maxBodyChars",
                "maxBodyWords",
                "context",
                "written",
                "seed",
                "rights",
                "alt",
            ],
            KIND_MESSAGE,
            &mut faults,
        );
        collect_message_raw_faults(map, &mut faults);
        match serde_json::from_value::<Self>(Value::Object(map.clone())) {
            Ok(val) => {
                val.rights.collect_faults(&mut faults);
                if faults.is_empty() {
                    Ok(val)
                } else {
                    Err(Refusal::invalid(faults.join("; ")))
                }
            }
            Err(e) => {
                let msg = e.to_string();
                if faults.is_empty() || !faults.iter().any(|f| msg.contains(f.as_str())) {
                    faults.push(msg);
                }
                Err(Refusal::invalid(faults.join("; ")))
            }
        }
    }
}

/// Validates a brief JSON object for any `cgsn` kind.
pub fn validate(kind: &str, map: &Map<String, Value>) -> Result<()> {
    match kind {
        KIND_MESSAGE => NotificationBrief::from_map(map).map(|_| ()),
        other => Err(Refusal::invalid(format!("cgsn makes no kind {other:?}"))),
    }
}

/// JSON Schema 2020-12 for a `cgsn` kind.
pub fn schema_for(kind: &str) -> Result<Value> {
    if kind != KIND_MESSAGE {
        return Err(Refusal::invalid(format!("cgsn makes no kind {kind:?}")));
    }
    let rights = json!({
        "holder": "House",
        "license": "CC-BY-4.0",
        "territories": ["001"],
        "audience": "owner"
    });
    let mut val = schemars::schema_for!(NotificationBrief).to_value();
    if let Some(obj) = val.as_object_mut() {
        obj.insert(
            "examples".to_owned(),
            json!([
                {
                    "topic": "build pipeline stopped on verify job",
                    "recipient": "person",
                    "severity": "action",
                    "channel": "ci/stuck",
                    "facts": ["repo=cgsn", "job=verify"],
                    "action": "Inspect the verify log in Forgejo",
                    "written": {
                        "title": "cgsn verify stopped",
                        "body": "The verify job stopped on cgsn. Check the build log in Forgejo.",
                        "action": "Inspect the verify log in Forgejo"
                    },
                    "rights": rights
                }
            ]),
        );
    }
    Ok(val)
}

/// Committed schema file names and pretty-printed contents.
pub fn schema_files() -> Vec<(&'static str, String)> {
    let mut text = serde_json::to_string_pretty(&schema_for(KIND_MESSAGE).expect("valid schema"))
        .expect("JSON serializes");
    text.push('\n');
    vec![("notification.message.brief.json", text)]
}
