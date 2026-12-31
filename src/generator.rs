//! The `cgsn` implementation of `cgs::kit::Generator`.

use std::collections::BTreeMap;

use cgs::descriptions::{MadeNotFollowed, Uses};
use cgs::kit::{Check, Generator, InputBlob, Made, MadeOutput, Make, caller_written_value};
use cgs::models::{Ask, ModelInput, ModelProfile, Want, common_rules};
use cgs::noun::{By, CheckDecl, Declaration, Determinism, KindDecl, Rights, Styles};
use cgs::{CONTRACT, Refusal, Result};
use serde_json::{Map, Value, json};

use crate::brief::{BriefRights, KIND_MESSAGE, NotificationBrief};
use crate::checks;
use crate::message;
use crate::prompt;
use crate::style::ResolvedNoticeStyle;

pub const USES_TOML: &str = include_str!("../uses.toml");
pub const MISTAKES_MD: &str = include_str!("../skill/mistakes.md");

/// Notification generator: structured alerts and notices for people and higher-up models.
pub struct NotificationGenerator;

impl Generator for NotificationGenerator {
    fn declaration(&self) -> Declaration {
        Declaration {
            contract: CONTRACT,
            letter: "n".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
            kinds: vec![KindDecl {
                kind: KIND_MESSAGE.to_owned(),
                brief: crate::brief::schema_for(KIND_MESSAGE).expect("valid schema"),
                styles: Styles::none(),
                presets: BTreeMap::new(),
                determinism: Determinism::Recorded,
                needs: Vec::new(),
                marks: Vec::new(),
                rough: true,
            }],
            checks: checks::CHECKS
                .iter()
                .map(|&(id, code)| CheckDecl {
                    id: id.to_owned(),
                    code,
                    answers: checks::cdsq_answers(id),
                })
                .collect(),
        }
    }

    fn corrects_itself(&self) -> bool {
        false
    }

    /// The rules `prompt::compile` and the call around it follow. `few-shot-consistent-format`
    /// is not among them: the answer form shows one example, not a few varied ones, and the
    /// examples of a description are there for style and not for the format.
    fn prompting_rules(&self) -> &'static [&'static str] {
        &[
            // The prompt never asks for plans or reasoning.
            "skip-visible-cot",
            // No tools are declared; the JSON answer form asks for a reply, not a tool call.
            "no-raw-json-tool-calls",
            // Every block ends with a blank line; no tool calls follow them.
            "separate-pre-tool-instructions",
            // The only word count is the brief's cap on the body of a short notice.
            "no-fixed-length-targets",
            // Brief, description, person's words, text inputs and faults all stand in the prompt.
            "supply-needed-context",
            // One request writes one notification.
            "decompose-complex-tasks",
            // A title and a short body: the kitchen asks for no lengthy text.
            "think-less-for-long-outputs",
        ]
    }

    fn uses(&self) -> Result<Option<Uses>> {
        Uses::from_toml(USES_TOML).map(Some)
    }

    fn mistakes(&self) -> Result<Option<String>> {
        Ok(Some(MISTAKES_MD.to_owned()))
    }

    fn build_commit(&self) -> Option<&'static str> {
        option_env!("CGS_BUILD_COMMIT")
    }

    fn checks(&self) -> Vec<Box<dyn Check>> {
        checks::all()
    }

    fn assemble(&self, make: &Make<'_>) -> Result<Made> {
        if make.order.kind != KIND_MESSAGE {
            return Err(Refusal::invalid(format!(
                "cgsn makes no kind {:?}",
                make.order.kind
            )));
        }
        assemble_message(make)
    }
}

fn extension_for_media(media_type: &str) -> &'static str {
    match media_type {
        "text/markdown" => "md",
        "application/json" => "json",
        "application/toml" => "toml",
        "text/vtt" => "vtt",
        _ => "txt",
    }
}

fn model_inputs(inputs: &BTreeMap<String, Vec<InputBlob>>) -> Vec<ModelInput> {
    let mut out = Vec::new();
    for (role, blobs) in inputs {
        for (idx, blob) in blobs.iter().enumerate() {
            let ext = extension_for_media(&blob.descriptor.media_type);
            out.push(ModelInput {
                path: format!("{role}/{}.{ext}", idx + 1),
                media_type: blob.descriptor.media_type.clone(),
                role: role.clone(),
                bytes: blob.bytes.clone(),
            });
        }
    }
    out
}

fn make_alt(alt: Option<String>, language: Option<&str>) -> BTreeMap<String, String> {
    match alt {
        Some(text) if !text.trim().is_empty() => {
            let lang = language.unwrap_or("und").to_owned();
            BTreeMap::from([(lang, text)])
        }
        _ => BTreeMap::new(),
    }
}

fn to_cgs_rights(r: BriefRights) -> Rights {
    Rights {
        holder: r.holder,
        license: r.license,
        territories: r.territories,
        audience: r.audience,
        third_party: Vec::new(),
    }
}

fn base_settings(
    make: &Make<'_>,
    brief: &NotificationBrief,
    style: &ResolvedNoticeStyle,
) -> Map<String, Value> {
    let mut settings = Map::new();
    settings.insert("description".to_owned(), json!(style.description_name));
    settings.insert("rough".to_owned(), json!(make.order.rough));
    settings.insert("recipient".to_owned(), json!(brief.recipient.as_str()));
    settings.insert("severity".to_owned(), json!(brief.severity.as_str()));
    if let Some(ch) = &brief.channel {
        settings.insert("channel".to_owned(), json!(ch));
    }
    settings
}

struct ResolvedPrompting {
    sheet: Option<ModelProfile>,
}

impl ResolvedPrompting {
    fn selected_model(&self) -> Option<String> {
        self.sheet.as_ref().map(|s| s.model.clone())
    }
}

fn resolve_prompting(
    make: &Make<'_>,
    style: &mut ResolvedNoticeStyle,
) -> Result<ResolvedPrompting> {
    let mut sheets = make.sheets("text-generation")?;
    let (sheet, common) = if let Some(m) = make.order.model.as_deref() {
        if let Some(pos) = sheets.iter().position(|s| s.model == m) {
            let chosen = sheets.remove(pos);
            make.follow_sheet(&chosen);
            (Some(chosen), None)
        } else {
            (None, None)
        }
    } else if sheets.len() == 1 {
        let chosen = sheets.remove(0);
        make.follow_sheet(&chosen);
        (Some(chosen), None)
    } else {
        (None, common_rules(&sheets))
    };

    let unsupported = if let Some(s) = &sheet {
        make.unsupported_for_sheet(s)
    } else if let Some(c) = &common {
        make.unsupported_for_common(c)
    } else {
        Vec::new()
    };

    for item in unsupported {
        style.clear_followed_field(&item.category, &item.field);
        if !style
            .not_followed
            .iter()
            .any(|existing| existing.category == item.category && existing.field == item.field)
        {
            style.not_followed.push(item);
        }
    }

    // `cgs::kit::unsupported_for_*` skips fields with `value: None`/`Null` (example overrides),
    // yet `ModelCall` still refuses if `used_fields` keeps a field forbidden by `cannot`.
    let active_cannot: &[String] = if let Some(s) = &sheet {
        &s.cannot
    } else if let Some(c) = &common {
        &c.cannot
    } else {
        &[]
    };
    if !active_cannot.is_empty() {
        let forbidden: Vec<(String, String)> = style
            .used_fields
            .iter()
            .flat_map(|(cat, fields)| {
                fields.iter().filter_map(move |field| {
                    let qualified = format!("{cat}.{field}");
                    active_cannot
                        .iter()
                        .any(|c| c == field || c == &qualified)
                        .then(|| (cat.clone(), field.clone()))
                })
            })
            .collect();
        for (cat, field) in forbidden {
            style.clear_followed_field(&cat, &field);
            if !style
                .not_followed
                .iter()
                .any(|existing| existing.category == cat && existing.field == field)
            {
                let value = make
                    .entries
                    .get(&cat)
                    .and_then(|e| e.field(&field))
                    .and_then(|f| {
                        f.value
                            .as_ref()
                            .filter(|v| !v.is_null())
                            .cloned()
                            .or_else(|| f.example.as_ref().map(|ex| json!({ "example": ex.id })))
                    })
                    .unwrap_or(Value::Null);
                style.not_followed.push(MadeNotFollowed {
                    category: cat,
                    field: field.clone(),
                    value,
                    reason: format!("model sheet cannot do {field}"),
                });
            }
        }
    }

    Ok(ResolvedPrompting { sheet })
}

fn effective_language(make: &Make<'_>, style: &ResolvedNoticeStyle) -> Option<String> {
    make.order.language.clone().or_else(|| {
        style
            .tone
            .language_tag
            .as_ref()
            .and_then(|s| s.as_value())
            .cloned()
    })
}

fn assemble_message(make: &Make<'_>) -> Result<Made> {
    let brief = NotificationBrief::from_map(&make.order.brief)?;
    let caller_val = caller_written_value(make)?;
    let mut style = ResolvedNoticeStyle::from_entries(make.entries, make.order.language.as_deref());

    if caller_val.is_some() {
        let language = effective_language(make, &style);
        let settings = base_settings(make, &brief, &style);
        let mut msg = message::build_message_from_written(&brief, language.as_deref());
        // How a heading is written is the tone's to say, and code does it.
        msg.title = style.tone.rewrite_heading(&msg.title).text;
        let mut raw = serde_json::to_vec_pretty(&msg)
            .map_err(|e| Refusal::unavailable(format!("cannot serialize message JSON: {e}")))?;
        raw.push(b'\n');
        let mut made = Made::written_outputs(
            vec![MadeOutput {
                role: "message".to_owned(),
                bytes: raw,
                media_type: "application/json".to_owned(),
                pixels: None,
                duration_ms: None,
            }],
            to_cgs_rights(brief.rights),
            language.clone(),
        );
        made.alt = make_alt(brief.alt, language.as_deref());
        made.settings = settings;
        made.used_fields = style.used_fields;
        made.not_followed = style.not_followed;
        return Ok(made);
    }

    let prompting = resolve_prompting(make, &mut style)?;
    let language = effective_language(make, &style);
    let mut settings = base_settings(make, &brief, &style);
    let inputs = model_inputs(make.inputs);
    let compiled = prompt::compile(
        &brief,
        &style,
        make.person_words,
        make.order.words.as_deref(),
        language.as_deref(),
        &inputs,
        make.order.rough,
        make.again().as_deref(),
    )?;
    let models = make.models.ok_or_else(|| {
        Refusal::unavailable("no port to cai: supply --cai <folder> or written message in brief")
    })?;
    let answer = models.call(Ask {
        kind: "text-generation".to_owned(),
        model: prompting.selected_model(),
        brief: compiled.clone(),
        inputs,
        want: Some(Want {
            media_types: vec![
                "application/json".to_owned(),
                "text/markdown".to_owned(),
                "text/plain".to_owned(),
            ],
            count: 1,
            language: language.clone(),
            ..Want::default()
        }),
        seed: brief.seed,
    })?;
    let file = answer.one()?;
    let bytes = match message::parse_message_response(&file.bytes, &brief, language.as_deref()) {
        Ok(mut msg) => {
            // No round of a model is spent on capitals.
            msg.title = style.tone.rewrite_heading(&msg.title).text;
            let mut raw = serde_json::to_vec_pretty(&msg)
                .map_err(|e| Refusal::unavailable(format!("cannot serialize message JSON: {e}")))?;
            raw.push(b'\n');
            raw
        }
        Err(_) => {
            // Mark unparsed bytes so `n.format` never reads them as an assembled `MessageOutput`.
            settings.insert("unparsedModelAnswer".to_owned(), json!(true));
            file.bytes.clone()
        }
    };

    Ok(Made {
        outputs: vec![MadeOutput {
            role: "message".to_owned(),
            bytes,
            media_type: "application/json".to_owned(),
            pixels: None,
            duration_ms: None,
        }],
        alt: make_alt(brief.alt, language.as_deref()),
        captions: Vec::new(),
        language,
        rights: to_cgs_rights(brief.rights),
        people: Vec::new(),
        settings,
        prompt: Some(compiled),
        seed: brief.seed,
        // `cgs::kit` overwrites `by` with `By::Model` whenever `models.call` runs.
        by: By::CODE,
        used_fields: style.used_fields,
        not_followed: style.not_followed,
        adjustments: Vec::new(),
        check_results: Vec::new(),
        marks: Vec::new(),
    })
}
