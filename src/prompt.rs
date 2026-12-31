//! Prompt compiler (`compile`) joining notification brief, `cds` descriptions, verbatim
//! person words, inputs (by role/plain filename only) and, on a second try, `Make::again` into one
//! deterministic prompt. A prompting sheet's rules speak to whoever writes a prompt, so this code
//! follows them (`Generator::prompting_rules`) and never prints them.

use std::fmt::Write as _;

use cgs::models::ModelInput;
use cgs::noun::PersonNote;
use cgs::{Result, answer};

use crate::brief::{NotificationBrief, Recipient};
use crate::message::RawModelMessage;
use crate::style::ResolvedNoticeStyle;

fn push_opt(out: &mut String, label: &str, val: Option<&str>) {
    if let Some(v) = val.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = writeln!(out, "- {label}: {v}");
    }
}

fn append_person_words(out: &mut String, person_words: &[PersonNote], order_words: Option<&str>) {
    let mut lines: Vec<String> = person_words
        .iter()
        .map(|n| n.text.trim().to_owned())
        .filter(|t| !t.is_empty())
        .collect();
    if let Some(w) = order_words.map(str::trim).filter(|s| !s.is_empty())
        && !lines.iter().any(|existing| existing == w)
    {
        lines.push(w.to_owned());
    }
    if lines.is_empty() {
        return;
    }
    out.push_str("<person_words>\n");
    out.push_str(
        "The person's verbatim words below win over any derived description field when they disagree:\n",
    );
    for line in lines {
        let _ = writeln!(out, "- {line}");
    }
    out.push_str("</person_words>\n\n");
}

fn append_brief(out: &mut String, brief: &NotificationBrief, language: Option<&str>, rough: bool) {
    out.push_str("<task>\n");
    if rough {
        out.push_str("- Mode: ROUGH structural draft notification (not final copy).\n");
    }
    out.push_str("- Kind: notification.message\n");
    let _ = writeln!(out, "- Topic: {}", brief.topic.trim());
    let _ = writeln!(out, "- Recipient: {}", brief.recipient.as_str());
    let _ = writeln!(out, "- Severity: {}", brief.severity.as_str());
    push_opt(out, "Channel", brief.channel.as_deref());
    push_opt(out, "Purpose", brief.purpose.as_deref());
    push_opt(out, "Language", language);
    if !brief.facts.is_empty() {
        out.push_str("- Concrete facts (preserve verbatim, do not invent numbers):\n");
        for fact in &brief.facts {
            let _ = writeln!(out, "  * {}", fact.trim());
        }
    }
    push_opt(out, "Suggested action", brief.action.as_deref());
    push_opt(out, "Action URL", brief.action_url.as_deref());
    if !brief.tags.is_empty() {
        let _ = writeln!(out, "- Tags: {}", brief.tags.join(", "));
    }
    if let Some(n) = brief.max_title_chars {
        let _ = writeln!(out, "- Maximum title characters: {n}");
    }
    if let Some(n) = brief.max_body_chars {
        let _ = writeln!(out, "- Maximum body characters: {n}");
    }
    if let Some(n) = brief.max_body_words {
        let _ = writeln!(out, "- Maximum body words: {n}");
    }
    push_opt(out, "Context", brief.context.as_deref());

    match brief.recipient {
        Recipient::Person => {
            out.push_str(
                "- Audience rules (person): single-line scannable title, state what happened and what is next, no greetings or sign-offs, no bare codes without plain explanation, and never claim failure when a connection merely dropped.\n",
            );
        }
        Recipient::Model => {
            out.push_str(
                "- Audience rules (model): emit machine-usable structured key/value pairs in \"data\" alongside concise unambiguous \"title\", \"body\", and \"action\"; preserve every identifier, state, and count verbatim.\n",
            );
        }
    }
    out.push_str("</task>\n\n");
}

fn plain_file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn append_inputs(out: &mut String, inputs: &[ModelInput]) {
    if inputs.is_empty() {
        return;
    }
    out.push_str("<inputs>\n");
    for input in inputs {
        let name = plain_file_name(&input.path);
        let _ = writeln!(
            out,
            "- role={:?} name={:?} mediaType={:?}",
            input.role, name, input.media_type
        );
        if (input.media_type.starts_with("text/") || input.media_type == "application/json")
            && let Ok(text) = std::str::from_utf8(&input.bytes)
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                let _ = writeln!(out, "  content:\n{trimmed}");
            }
        }
    }
    out.push_str("</inputs>\n\n");
}

fn append_style(out: &mut String, style: &ResolvedNoticeStyle) {
    let mut body = String::new();
    if let Some(b) = &style.brand
        && !b.is_empty()
    {
        body.push_str("- brand:\n");
        if let Some(dn) = &b.display_name {
            let _ = writeln!(body, "  * display-name: {dn}");
        }
        if let Some(sn) = &b.short_name {
            let _ = writeln!(body, "  * short-name: {sn}");
        }
        if let Some(sl) = &b.slogan {
            let _ = writeln!(body, "  * slogan: {sl}");
        }
        if !b.character.is_empty() {
            let _ = writeln!(body, "  * character: {}", b.character.join(", "));
        }
        if let Some(sig) = &b.signature {
            let _ = writeln!(body, "  * signature: {sig}");
        }
        if !b.never.is_empty() {
            let _ = writeln!(body, "  * never: {}", b.never.join("; "));
        }
    }
    style.tone.write_instructions(&mut body);
    if !style.words.is_empty() {
        body.push_str("- words.md notes:\n");
        for w in &style.words {
            let _ = writeln!(body, "  * {w}");
        }
    }
    if !style.example_overrides.is_empty() {
        body.push_str("- example overrides (example wins on named fields):\n");
        for (field, why) in &style.example_overrides {
            let _ = writeln!(body, "  * {field}: {why}");
        }
    }
    for ex in &style.examples {
        let _ = writeln!(
            body,
            "<example category=\"{}\" id=\"{}\" level=\"{}\" like=\"{}\" shows=\"{}\" note=\"{}\">",
            ex.category,
            ex.id,
            ex.level,
            ex.like,
            ex.shows.join(","),
            ex.note
        );
        for snippet in &ex.excerpts {
            body.push_str(snippet);
            body.push('\n');
        }
        body.push_str("</example>\n");
    }
    // A description that says nothing, such as the neutral one, gets no block at all.
    if !body.is_empty() {
        let _ = writeln!(out, "<description name=\"{}\">", style.description_name);
        out.push_str(&body);
        out.push_str("</description>\n\n");
    }
}

/// Joins brief, resolved description, verbatim person words, inputs and, on a second try, `Make::again`
/// into one deterministic prompt.
#[allow(clippy::too_many_arguments)]
pub fn compile(
    brief: &NotificationBrief,
    style: &ResolvedNoticeStyle,
    person_words: &[PersonNote],
    order_words: Option<&str>,
    language: Option<&str>,
    inputs: &[ModelInput],
    rough: bool,
    again: Option<&str>,
) -> Result<String> {
    let mut out = String::new();
    append_person_words(&mut out, person_words, order_words);
    append_brief(&mut out, brief, language, rough);
    let _ = writeln!(
        out,
        "<answer_form>\n{}\n</answer_form>\n",
        answer::shape_of::<RawModelMessage>()
    );
    append_inputs(&mut out, inputs);
    append_style(&mut out, style);
    // The root's words for a second try, at the very end and as they are.
    if let Some(again) = again {
        out.push_str(again);
    }
    Ok(out.trim_end().to_owned())
}
