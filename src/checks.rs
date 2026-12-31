//! Output-measured quality checks for `cgsn`, delegating `cdsq/checks/tone.toml` measures to
//! `cgs-tone`.

use std::collections::BTreeMap;

use cgs::answer;
use cgs::descriptions::EntryView;
use cgs::door::ResolvedField;
use cgs::kit::{Check, Fault, Finding, Made, Make};
use cgs::noun::{By, CdsqAnswer, Order};
use cgs::reason::{Cause, ReasonCode};
use cgs_tone::{CheckOptions, CheckOutcome, ToneSetting};

use serde_json::Value;

use crate::brief::{NotificationBrief, Recipient, Severity, is_http_url};
use crate::message::{self, MessageOutput, RawModelMessage};
use crate::style::ResolvedNoticeStyle;

pub const CHECKS: [(&str, ReasonCode); 18] = [
    ("n.format", ReasonCode::Format),
    ("n.length_bounds", ReasonCode::Size),
    ("n.notification_hygiene", ReasonCode::OffStyle),
    ("n.never_literals", ReasonCode::OffBrief),
    ("n.brand_display_name", ReasonCode::TextWrong),
    ("n.brand_slogan", ReasonCode::TextWrong),
    ("n.brand_short_name", ReasonCode::TextWrong),
    ("n.language_tag", ReasonCode::Language),
    ("n.sentence_rhythm", ReasonCode::OffStyle),
    ("n.sentence_length", ReasonCode::OffStyle),
    ("n.paragraph_length", ReasonCode::OffStyle),
    ("n.contractions", ReasonCode::OffStyle),
    ("n.prefer_words", ReasonCode::OffStyle),
    ("n.aside_marks", ReasonCode::OffStyle),
    ("n.heading_case", ReasonCode::Type),
    ("n.emphasis", ReasonCode::OffStyle),
    ("n.exclamation_marks", ReasonCode::OffStyle),
    ("n.emoji", ReasonCode::OffStyle),
];

fn ans(cat: &str, field: &str, measure: &str) -> CdsqAnswer {
    CdsqAnswer {
        category: cat.to_owned(),
        field: field.to_owned(),
        measure: Some(measure.to_owned()),
    }
}

fn tone_cdsq_id(id: &str) -> Option<&'static str> {
    match id {
        "n.language_tag" => Some("cdsq.tone.language-tag"),
        "n.sentence_rhythm" => Some("cdsq.tone.sentence-rhythm"),
        "n.sentence_length" => Some("cdsq.tone.sentence-length"),
        "n.paragraph_length" => Some("cdsq.tone.paragraph-length"),
        "n.contractions" => Some("cdsq.tone.contractions"),
        "n.prefer_words" => Some("cdsq.tone.prefer-words"),
        "n.aside_marks" => Some("cdsq.tone.aside-marks"),
        "n.heading_case" => Some("cdsq.tone.heading-case"),
        "n.emphasis" => Some("cdsq.tone.emphasis"),
        "n.exclamation_marks" => Some("cdsq.tone.exclamation-marks"),
        "n.emoji" => Some("cdsq.tone.emoji"),
        _ => None,
    }
}

/// `cdsq` code checks answered by each declared `cgsn` check.
pub fn cdsq_answers(id: &str) -> Vec<CdsqAnswer> {
    if let Some(cdsq_id) = tone_cdsq_id(id)
        && let Some(info) = cgs_tone::CODE_CHECKS.iter().find(|c| c.id == cdsq_id)
    {
        return vec![ans("tone", info.field, info.measure)];
    }
    match id {
        "n.brand_display_name" => vec![ans("brand", "display-name", "text.exact_match")],
        "n.brand_slogan" => vec![ans("brand", "slogan", "text.exact_match")],
        "n.brand_short_name" => vec![ans("brand", "short-name", "text.exact_match")],
        _ => Vec::new(),
    }
}

struct NCheck(&'static str, ReasonCode);

impl Check for NCheck {
    fn id(&self) -> &str {
        self.0
    }
    fn code(&self) -> ReasonCode {
        self.1
    }
    fn commit(&self) -> Option<String> {
        option_env!("CGS_BUILD_COMMIT").map(str::to_owned)
    }
    fn run(&self, made: &Made, make: &Make<'_>) -> Finding {
        evaluate(self.0, make.order, make.entries, made)
    }
}

pub fn all() -> Vec<Box<dyn Check>> {
    CHECKS
        .iter()
        .map(|&(id, code)| Box::new(NCheck(id, code)) as Box<dyn Check>)
        .collect()
}

/// Evaluates any declared `cgsn` check without requiring a `Make` runtime context.
pub fn evaluate(
    id: &str,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    made: &Made,
) -> Finding {
    if let Some(cdsq_id) = tone_cdsq_id(id) {
        return eval_tone_check(cdsq_id, order, entries, made);
    }
    match id {
        "n.format" => check_format(made, order),
        "n.length_bounds" => check_length_bounds(made, order),
        "n.notification_hygiene" => check_notification_hygiene(made, order),
        "n.never_literals" => check_never_literals(made, order, entries),
        "n.brand_display_name" => check_brand_field(made, order, entries, "display-name"),
        "n.brand_slogan" => check_brand_field(made, order, entries, "slogan"),
        "n.brand_short_name" => check_brand_field(made, order, entries, "short-name"),
        other => Finding::fail(format!("unknown check id {other:?}")),
    }
}

fn is_model_made(made: &Made) -> bool {
    made.by != By::CODE && made.by != By::CALLER
}

fn is_field_set(f: &ResolvedField) -> bool {
    f.value.as_ref().is_some_and(|v| !v.is_null()) || f.example.is_some()
}

fn is_field_not_followed(
    made: &Made,
    style: &ResolvedNoticeStyle,
    category: &str,
    field: &str,
) -> bool {
    made.not_followed
        .iter()
        .any(|nf| nf.category == category && nf.field == field)
        || style
            .not_followed
            .iter()
            .any(|nf| nf.category == category && nf.field == field)
}

fn faults_to_finding(faults: Vec<Fault>) -> Finding {
    if faults.is_empty() {
        Finding::Pass
    } else {
        Finding::Faults(faults)
    }
}

fn push_model_fault(faults: &mut Vec<Fault>, model_made: bool, f: Fault) {
    faults.push(if model_made {
        f.with_cause(Cause::Model)
    } else {
        f
    });
}

fn check_message_fields(
    title: &str,
    body: &str,
    action_url: Option<&str>,
    model_made: bool,
) -> Vec<Fault> {
    let mut faults = Vec::new();
    let mut push = |place: &str, note: String, fix: &str| {
        push_model_fault(
            &mut faults,
            model_made,
            Fault::new(note, fix).with_place(place),
        );
    };
    if title.trim().is_empty() {
        push(
            "title",
            "message title is blank".into(),
            "supply a non-empty title",
        );
    }
    if body.trim().is_empty() {
        push(
            "body",
            "message body is blank".into(),
            "supply a non-empty body",
        );
    }
    if let Some(url) = action_url
        && !is_http_url(url)
    {
        push(
            "actionUrl",
            format!("message actionUrl {url:?} is not a valid http:// or https:// URL"),
            "supply a valid http:// or https:// URL or omit actionUrl",
        );
    }
    faults
}

fn check_wrapper_matches_brief(
    parsed: &MessageOutput,
    brief: &NotificationBrief,
    model_made: bool,
    faults: &mut Vec<Fault>,
) {
    let trim_eq = |a: &[String], b: &[String]| {
        a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x == y.trim())
    };
    let brief_url = message::opt_trimmed(brief.action_url.as_deref());
    let expected_url = if model_made {
        brief_url
    } else {
        brief
            .written
            .as_ref()
            .and_then(|w| message::opt_trimmed(w.action_url.as_deref()))
            .or(brief_url)
    };
    for (bad, field) in [
        (parsed.recipient != brief.recipient, "recipient"),
        (parsed.severity != brief.severity, "severity"),
        (
            parsed.channel != message::opt_trimmed(brief.channel.as_deref()),
            "channel",
        ),
        (!trim_eq(&parsed.facts, &brief.facts), "facts"),
        (!trim_eq(&parsed.tags, &brief.tags), "tags"),
        (
            expected_url
                .as_deref()
                .is_some_and(|u| parsed.action_url.as_deref() != Some(u)),
            "actionUrl",
        ),
    ] {
        if bad {
            let f = Fault::new(
                format!("message {field} does not match brief.{field}"),
                format!("preserve {field} on the assembled message"),
            );
            push_model_fault(faults, model_made, f.with_place(field));
        }
    }
}

fn extract_message(made: &Made, order: &Order) -> Result<MessageOutput, Finding> {
    let Some(output) = made.outputs.iter().find(|o| o.role == "message") else {
        return Err(Finding::Faults(vec![Fault::new(
            "missing output with role \"message\"",
            "emit a message output",
        )]));
    };
    let model_made = is_model_made(made);
    let unparsed = made
        .settings
        .get("unparsedModelAnswer")
        .and_then(Value::as_bool)
        == Some(true);
    let brief = NotificationBrief::from_map(&order.brief).ok();

    if !unparsed && let Ok(parsed) = serde_json::from_slice::<MessageOutput>(&output.bytes) {
        let mut faults = check_message_fields(
            &parsed.title,
            &parsed.body,
            parsed.action_url.as_deref(),
            model_made,
        );
        if parsed.contract != cgs::CONTRACT {
            faults.push(Fault::new(
                format!("message contract {} != {}", parsed.contract, cgs::CONTRACT),
                format!("set message contract to {}", cgs::CONTRACT),
            ));
        }
        if let Some(brief) = &brief {
            check_wrapper_matches_brief(&parsed, brief, model_made, &mut faults);
        }
        return if faults.is_empty() {
            Ok(parsed)
        } else {
            Err(Finding::Faults(faults))
        };
    }
    if unparsed || model_made {
        let raw = answer::read::<RawModelMessage>(&output.bytes).map_err(|e| e.reason())?;
        let raw_url = raw.action_url.as_deref().filter(|u| {
            !u.trim().is_empty()
                && brief
                    .as_ref()
                    .and_then(|b| message::opt_trimmed(b.action_url.as_deref()))
                    .is_none()
        });
        let mut faults = check_message_fields(&raw.title, &raw.body, raw_url, true);
        if faults.is_empty() {
            let f = Fault::new(
                "message JSON is missing assembled wrapper fields",
                "ensure notification.message assembly completes normally",
            );
            push_model_fault(&mut faults, true, f);
        }
        return Err(Finding::Faults(faults));
    }
    let err = serde_json::from_slice::<MessageOutput>(&output.bytes).unwrap_err();
    Err(Finding::Faults(vec![Fault::new(
        format!("message output is not valid MessageOutput JSON: {err}"),
        "return valid MessageOutput JSON",
    )]))
}

fn extract_or_unproven(made: &Made, order: &Order) -> Result<MessageOutput, Finding> {
    extract_message(made, order)
        .map_err(|_| Finding::unproven("cannot evaluate check because message format failed"))
}

fn check_format(made: &Made, order: &Order) -> Finding {
    match extract_message(made, order) {
        Ok(_) => Finding::Pass,
        Err(finding) => finding,
    }
}

fn message_as_markdown(msg: &MessageOutput) -> String {
    let mut md = format!("# {}\n\n{}", msg.title.trim(), msg.body.trim());
    if let Some(action) = msg
        .action
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        md.push_str("\n\n");
        md.push_str(action);
    }
    md
}

fn eval_tone_check(
    cdsq_id: &str,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    made: &Made,
) -> Finding {
    let style = ResolvedNoticeStyle::from_entries(entries, order.language.as_deref());
    if let Some(field) = cdsq_id.strip_prefix("cdsq.tone.")
        && is_field_not_followed(made, &style, "tone", field)
        && !(field == "language-tag" && order.language.is_some())
    {
        return Finding::unproven(format!("tone.{field} was not followed"));
    }
    let msg = match extract_or_unproven(made, order) {
        Ok(m) => m,
        Err(u) => return u,
    };
    let known_proper: Vec<&str> = style
        .brand
        .as_ref()
        .into_iter()
        .flat_map(|b| {
            [b.display_name.as_deref(), b.short_name.as_deref()]
                .into_iter()
                .flatten()
        })
        .collect();
    let opts = CheckOptions {
        language_override: order.language.as_deref(),
        bare_title: false,
        is_sung: false,
        known_proper_nouns: &known_proper,
    };
    let raw_md = message_as_markdown(&msg);
    match cgs_tone::check(cdsq_id, &style.tone, &raw_md, &opts) {
        CheckOutcome::Pass => Finding::Pass,
        CheckOutcome::Fail(faults) => Finding::Faults(
            faults
                .into_iter()
                .map(|f| Fault::new(f.note, f.fix).with_place(f.place))
                .collect(),
        ),
        CheckOutcome::Unproven { reason } => Finding::unproven(reason),
    }
}

fn check_length_bounds(made: &Made, order: &Order) -> Finding {
    let Ok(brief) = NotificationBrief::from_map(&order.brief) else {
        return Finding::fail("invalid brief");
    };
    let msg = match extract_or_unproven(made, order) {
        Ok(m) => m,
        Err(u) => return u,
    };
    let mut faults = Vec::new();
    let model_made = is_model_made(made);
    let mut push_bound = |fault: Fault| {
        faults.push(if model_made {
            fault.with_cause(Cause::Model)
        } else {
            fault
        });
    };
    if msg.title.trim().contains('\n') {
        push_bound(
            Fault::new(
                "notification title contains newline characters",
                "keep notification title on a single line",
            )
            .with_place("title"),
        );
    }
    let title_chars = msg.title.chars().count() as u32;
    if let Some(max_tc) = brief.max_title_chars
        && title_chars > max_tc
    {
        push_bound(
            Fault::new(
                format!("title has {title_chars} chars, exceeding maxTitleChars ({max_tc})"),
                format!("trim title to <= {max_tc} characters"),
            )
            .with_place("title"),
        );
    }
    let body_chars = msg.body.chars().count() as u32;
    if let Some(max_bc) = brief.max_body_chars
        && body_chars > max_bc
    {
        push_bound(
            Fault::new(
                format!("body has {body_chars} chars, exceeding maxBodyChars ({max_bc})"),
                format!("trim body to <= {max_bc} characters"),
            )
            .with_place("body"),
        );
    }
    let body_words = message::count_words(&msg.body) as u32;
    if let Some(max_bw) = brief.max_body_words
        && body_words > max_bw
    {
        push_bound(
            Fault::new(
                format!("body has {body_words} words, exceeding maxBodyWords ({max_bw})"),
                format!("trim body to <= {max_bw} words"),
            )
            .with_place("body"),
        );
    }
    faults_to_finding(faults)
}

fn check_notification_hygiene(made: &Made, order: &Order) -> Finding {
    let Ok(brief) = NotificationBrief::from_map(&order.brief) else {
        return Finding::fail("invalid brief");
    };
    let msg = match extract_or_unproven(made, order) {
        Ok(m) => m,
        Err(u) => return u,
    };
    let mut faults = Vec::new();
    let combined = format!("{}\n{}", msg.title, msg.body).to_ascii_lowercase();
    for opener in [
        "in this notification",
        "just letting you know",
        "let's dive in",
        "please be advised",
    ] {
        if combined.contains(opener) {
            faults.push(
                Fault::new(
                    format!("notification contains filler opener {opener:?}"),
                    "lead directly with the state change or blockage",
                )
                .with_place("body"),
            );
        }
    }
    if brief.severity == Severity::Action
        && msg.action.as_deref().is_none_or(|a| a.trim().is_empty())
    {
        faults.push(
            Fault::new(
                "action-severity notification has no concrete action",
                "state what the recipient should do next in action",
            )
            .with_place("action"),
        );
    }
    if brief.recipient == Recipient::Model && !brief.facts.is_empty() && msg.data.is_empty() {
        faults.push(
            Fault::new(
                "model notification omitted structured data for brief facts",
                "preserve structured facts in \"data\" for the receiving model",
            )
            .with_place("data"),
        );
    }
    faults_to_finding(faults)
}

fn combined_text(msg: &MessageOutput) -> String {
    let mut parts = vec![msg.title.as_str(), msg.body.as_str()];
    if let Some(a) = msg.action.as_deref() {
        parts.push(a);
    }
    parts.join("\n")
}

fn fold_char_spans(s: &str) -> Vec<(char, usize, usize)> {
    let mut out = Vec::new();
    for (byte_idx, ch) in s.char_indices() {
        let byte_end = byte_idx + ch.len_utf8();
        for lower in ch.to_lowercase() {
            out.push((lower, byte_idx, byte_end));
        }
    }
    out
}

fn find_case_insensitive_spans(haystack: &str, needle: &str) -> Vec<(usize, usize, String)> {
    let n_trimmed = needle.trim();
    if n_trimmed.is_empty() {
        return Vec::new();
    }
    let n_chars: Vec<char> = n_trimmed.chars().flat_map(char::to_lowercase).collect();
    if n_chars.is_empty() {
        return Vec::new();
    }
    let h_spans = fold_char_spans(haystack);
    if h_spans.len() < n_chars.len() {
        return Vec::new();
    }
    let need_left_alnum = n_trimmed.chars().next().is_some_and(char::is_alphanumeric);
    let need_right_alnum = n_trimmed
        .chars()
        .next_back()
        .is_some_and(char::is_alphanumeric);

    let mut hits = Vec::new();
    let mut i = 0;
    while i + n_chars.len() <= h_spans.len() {
        let matched = h_spans[i..i + n_chars.len()]
            .iter()
            .zip(&n_chars)
            .all(|((hc, _, _), nc)| hc == nc);
        if matched {
            let abs_start = h_spans[i].1;
            let abs_end = h_spans[i + n_chars.len() - 1].2;
            let left_ok = !need_left_alnum
                || abs_start == 0
                || haystack[..abs_start]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
            let right_ok = !need_right_alnum
                || abs_end == haystack.len()
                || haystack[abs_end..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
            if left_ok
                && right_ok
                && let Some(slice) = haystack.get(abs_start..abs_end)
            {
                hits.push((abs_start, abs_end, slice.to_owned()));
                i += n_chars.len();
                continue;
            }
        }
        i += 1;
    }
    hits
}

fn find_case_insensitive_hits(haystack: &str, needle: &str) -> Vec<String> {
    find_case_insensitive_spans(haystack, needle)
        .into_iter()
        .map(|(_, _, s)| s)
        .collect()
}

fn check_brand_field(
    made: &Made,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
    field: &str,
) -> Finding {
    let raw_field = entries.get("brand").and_then(|e| e.field(field));
    if !raw_field.is_some_and(is_field_set) {
        return Finding::Pass;
    }
    let style = ResolvedNoticeStyle::from_entries(entries, order.language.as_deref());
    if is_field_not_followed(made, &style, "brand", field) {
        return Finding::unproven(format!("brand.{field} was not followed"));
    }
    if let Some(ex) = style.example_overrides.get(&format!("brand.{field}")) {
        return Finding::unproven(format!(
            "brand.{field} is overridden by {ex}; requires model/person review"
        ));
    }
    let Some(brand) = &style.brand else {
        return Finding::unproven(format!(
            "brand.{field} was not followed and could not be checked by code"
        ));
    };
    let target = match field {
        "display-name" => brand.display_name.as_deref(),
        "short-name" => brand.short_name.as_deref(),
        "slogan" => brand.slogan.as_deref(),
        _ => None,
    };
    let Some(target) = target else {
        return Finding::unproven(format!(
            "brand.{field} is overridden by example or invalid and requires model/person review"
        ));
    };
    let trimmed = target.trim();
    if trimmed.chars().filter(|c| c.is_alphabetic()).count() < 3 {
        return Finding::unproven(format!(
            "brand.{field} {target:?} has fewer than 3 letters; skipped to avoid common-word false positives"
        ));
    }
    let msg = match extract_or_unproven(made, order) {
        Ok(m) => m,
        Err(u) => return u,
    };
    let text = combined_text(&msg);
    let mut faults = Vec::new();
    let core = trimmed.trim_matches(|c: char| !c.is_alphanumeric());
    if core != trimmed && core.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
        let prefix_len = trimmed.find(core).unwrap_or(0);
        let suffix_len = trimmed.len() - prefix_len - core.len();
        for (abs_start, abs_end, hit) in find_case_insensitive_spans(&text, core) {
            let full_ok = abs_start >= prefix_len
                && abs_end + suffix_len <= text.len()
                && text.get(abs_start - prefix_len..abs_end + suffix_len) == Some(trimmed);
            if !full_ok {
                faults.push(Fault::new(
                    format!("brand.{field} mismatch: found {hit:?}, expected {target:?}"),
                    format!("spell and punctuate {target:?} verbatim"),
                ));
            }
        }
    } else {
        for hit in find_case_insensitive_hits(&text, trimmed) {
            if hit != trimmed {
                faults.push(Fault::new(
                    format!("brand.{field} mismatch: found {hit:?}, expected {target:?}"),
                    format!("spell and capitalize {target:?} verbatim"),
                ));
            }
        }
    }
    faults_to_finding(faults)
}

fn is_single_quote_open(chars: &[(usize, char)], idx: usize) -> bool {
    let prev_is_alnum = idx > 0 && chars[idx - 1].1.is_alphanumeric();
    let next_exists = idx + 1 < chars.len();
    !prev_is_alnum && next_exists
}

fn is_single_quote_close(chars: &[(usize, char)], idx: usize) -> bool {
    let next_is_alnum = idx + 1 < chars.len() && chars[idx + 1].1.is_alphanumeric();
    !next_is_alnum
}

fn extract_quoted_literals(rules: &[String]) -> (Vec<String>, bool) {
    let mut literals = Vec::new();
    let mut has_non_literal = false;
    for rule in rules {
        let mut found_in_rule = false;
        let mut rest = rule.as_str();
        while let Some(open) = rest.find('"') {
            let after = &rest[open + 1..];
            if let Some(close) = after.find('"') {
                let inner = after[..close].trim();
                if !inner.is_empty() {
                    literals.push(inner.to_owned());
                    found_in_rule = true;
                }
                rest = &after[close + 1..];
            } else {
                break;
            }
        }
        let chars: Vec<(usize, char)> = rule.char_indices().collect();
        let mut i = 0;
        while i < chars.len() {
            if chars[i].1 == '\'' && is_single_quote_open(&chars, i) {
                let content_start = chars[i].0 + 1;
                let mut j = i + 1;
                while j < chars.len() {
                    if chars[j].1 == '\'' && is_single_quote_close(&chars, j) {
                        let inner = rule[content_start..chars[j].0].trim();
                        if !inner.is_empty() {
                            literals.push(inner.to_owned());
                            found_in_rule = true;
                        }
                        i = j;
                        break;
                    }
                    j += 1;
                }
            }
            i += 1;
        }
        if !found_in_rule {
            has_non_literal = true;
        }
    }
    (literals, has_non_literal)
}

fn check_never_literals(
    made: &Made,
    order: &Order,
    entries: &BTreeMap<String, EntryView>,
) -> Finding {
    let raw_brand_never = entries
        .get("brand")
        .and_then(|e| e.field("never"))
        .is_some_and(is_field_set);
    let raw_tone_never = entries
        .get("tone")
        .and_then(|e| e.field("never"))
        .is_some_and(is_field_set);
    if !raw_brand_never && !raw_tone_never {
        return Finding::Pass;
    }

    let style = ResolvedNoticeStyle::from_entries(entries, order.language.as_deref());
    let mut all_rules = Vec::new();
    let mut has_unfollowed_or_example = false;
    if raw_tone_never {
        if is_field_not_followed(made, &style, "tone", "never")
            || style.example_overrides.contains_key("tone.never")
        {
            has_unfollowed_or_example = true;
        } else if let Some(ToneSetting::Value(v)) = &style.tone.never {
            all_rules.extend(v.iter().cloned());
        } else {
            has_unfollowed_or_example = true;
        }
    }
    if raw_brand_never {
        if is_field_not_followed(made, &style, "brand", "never")
            || style.example_overrides.contains_key("brand.never")
        {
            has_unfollowed_or_example = true;
        } else if let Some(b) = &style.brand
            && !b.never.is_empty()
        {
            all_rules.extend(b.never.iter().cloned());
        } else {
            has_unfollowed_or_example = true;
        }
    }

    let msg = match extract_or_unproven(made, order) {
        Ok(m) => m,
        Err(u) => return u,
    };
    let text = combined_text(&msg);
    let (literals, has_non_literal) = extract_quoted_literals(&all_rules);
    let mut faults = Vec::new();
    for term in literals {
        for hit in find_case_insensitive_hits(&text, &term) {
            faults.push(Fault::new(
                format!("notification contains banned term {hit:?} from never"),
                format!("remove or replace {hit:?}"),
            ));
        }
    }
    if !faults.is_empty() {
        return Finding::Faults(faults);
    }
    if has_non_literal || has_unfollowed_or_example {
        return Finding::unproven(
            "never contains behavioural, unfollowed, or example-overridden bans requiring model/person review",
        );
    }
    Finding::Pass
}
