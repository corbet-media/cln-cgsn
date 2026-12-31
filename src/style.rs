//! Resolved `cdsb` (brand) and `cdst` (tone via `cgs-tone`) descriptions plus
//! `cgsn-neutral-notice`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use cgs::descriptions::{EntryExample, EntryView, MadeNotFollowed, Uses};
use cgs::door::ResolvedField;
pub use cgs_tone::{
    AsideMark, Concreteness, ContractionsPolicy, EmphasisKind, FigurativeLanguage,
    GrammaticalVoice, HeadingCase, ListUse, SentenceRhythm, TONE_FIELDS, Tone, ToneSetting,
    WordSwap, WrittenFor,
};
use serde_json::{Value, json};

const FOLLOWED_BRAND_FIELDS: [&str; 6] = [
    "character",
    "signature",
    "never",
    "display-name",
    "slogan",
    "short-name",
];

/// Name of the built-in neutral description used when no `cds` entry is passed.
pub const NEUTRAL_NOTICE_NAME: &str = "cgsn-neutral-notice";

/// Verbal and essence fields from `[category.brand]` (`cdsb`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResolvedBrandStyle {
    pub character: Vec<String>,
    pub signature: Option<String>,
    pub never: Vec<String>,
    pub display_name: Option<String>,
    pub slogan: Option<String>,
    pub short_name: Option<String>,
}

impl ResolvedBrandStyle {
    pub fn is_empty(&self) -> bool {
        self.character.is_empty()
            && self.signature.is_none()
            && self.never.is_empty()
            && self.display_name.is_none()
            && self.slogan.is_none()
            && self.short_name.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedExample {
    pub category: String,
    pub level: String,
    pub id: String,
    pub shows: Vec<String>,
    pub like: bool,
    pub note: String,
    pub excerpts: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedNoticeStyle {
    pub description_name: String,
    pub used_fields: BTreeMap<String, Vec<String>>,
    pub not_followed: Vec<MadeNotFollowed>,
    pub brand: Option<ResolvedBrandStyle>,
    pub tone: Tone,
    pub words: Vec<String>,
    pub examples: Vec<ResolvedExample>,
    pub example_overrides: BTreeMap<String, String>,
}

impl Default for ResolvedNoticeStyle {
    fn default() -> Self {
        Self {
            description_name: NEUTRAL_NOTICE_NAME.to_owned(),
            used_fields: BTreeMap::new(),
            not_followed: Vec::new(),
            brand: None,
            tone: Tone::default(),
            words: Vec::new(),
            examples: Vec::new(),
            example_overrides: BTreeMap::new(),
        }
    }
}

fn is_set(f: &ResolvedField) -> bool {
    f.value.as_ref().is_some_and(|v| !v.is_null()) || f.example.is_some()
}

fn as_nonempty_str(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn as_string_list(v: &Value) -> Option<Vec<String>> {
    let arr = v.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        out.push(as_nonempty_str(item)?);
    }
    Some(out)
}

fn record_used(used: &mut BTreeMap<String, Vec<String>>, cat: &str, field: &str) {
    let list = used.entry(cat.to_owned()).or_default();
    if !list.iter().any(|x| x == field) {
        list.push(field.to_owned());
    }
}

fn record_not_followed(
    nf: &mut Vec<MadeNotFollowed>,
    cat: &str,
    field: &ResolvedField,
    reason: impl Into<String>,
) {
    nf.push(MadeNotFollowed {
        category: cat.to_owned(),
        field: field.id.clone(),
        value: field.value.clone().unwrap_or(Value::Null),
        reason: reason.into(),
    });
}

fn load_example_excerpts(ex: &EntryExample) -> Vec<String> {
    let mut out = Vec::new();
    for f in &ex.files {
        let is_text = f.descriptor.media_type.starts_with("text/")
            || f.path.ends_with(".md")
            || f.path.ends_with(".txt");
        if !is_text {
            continue;
        }
        if let Ok(bytes) = f.read()
            && let Ok(text) = String::from_utf8(bytes)
        {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                out.push(trimmed.to_owned());
            }
        }
    }
    out
}

fn followed_tone_fields() -> &'static BTreeSet<String> {
    static FIELDS: OnceLock<BTreeSet<String>> = OnceLock::new();
    FIELDS.get_or_init(|| {
        Uses::from_toml(crate::generator::USES_TOML)
            .expect("valid USES_TOML")
            .category
            .get("tone")
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default()
    })
}

fn push_entry_context<F>(
    cat: &str,
    entry: &EntryView,
    is_followed: F,
    words: &mut Vec<String>,
    examples: &mut Vec<ResolvedExample>,
    overrides: &mut BTreeMap<String, String>,
) where
    F: Fn(&str) -> bool,
{
    for w in &entry.words {
        let t = w.text.trim();
        if !t.is_empty() {
            words.push(format!("[{cat}:{}] {t}", w.level));
        }
    }
    for ex in &entry.examples {
        let excerpts = load_example_excerpts(ex);
        // Without a note or an excerpt only the id would be printed, which the model cannot
        // look up.
        if ex.note.trim().is_empty() && excerpts.is_empty() {
            continue;
        }
        examples.push(ResolvedExample {
            category: cat.to_owned(),
            level: ex.level.clone(),
            id: ex.id.clone(),
            shows: ex.shows.clone(),
            like: ex.like,
            note: ex.note.clone(),
            excerpts,
        });
    }
    for f in &entry.fields {
        if is_followed(&f.id)
            && let Some(ex) = &f.example
        {
            overrides.insert(
                format!("{cat}.{}", f.id),
                format!("example {:?} ({}): {}", ex.id, ex.level, ex.note),
            );
        }
    }
}

fn apply_tone_context_filters(
    tone_entry: &EntryView,
    tone: &mut Tone,
    used_list: &mut Vec<String>,
    not_followed: &mut Vec<MadeNotFollowed>,
    example_overrides: &mut BTreeMap<String, String>,
    order_language: Option<&str>,
) {
    let active: BTreeSet<String> = used_list.iter().cloned().collect();
    let mut drop_field = |id: &str, reason: String| {
        used_list.retain(|u| u != id);
        example_overrides.remove(&format!("tone.{id}"));
        let value = tone_entry
            .field(id)
            .and_then(|f| {
                f.value
                    .clone()
                    .or_else(|| f.example.as_ref().map(|ex| json!({ "example": ex.id })))
            })
            .unwrap_or(Value::Null);
        not_followed.push(MadeNotFollowed {
            category: "tone".to_owned(),
            field: id.to_owned(),
            value,
            reason,
        });
    };

    if active.contains("written-for")
        && matches!(
            tone.written_for.as_ref().and_then(ToneSetting::as_value),
            Some(WrittenFor::Sung)
        )
    {
        tone.written_for = None;
        drop_field(
            "written-for",
            "notification.message emits notifications (prose, ui, or spoken), not sung lyrics"
                .to_owned(),
        );
    }

    if active.contains("language-tag")
        && let Some(ord) = order_language
    {
        let mismatch = match &tone.language_tag {
            Some(ToneSetting::Value(tag)) => !ord.eq_ignore_ascii_case(tag),
            Some(ToneSetting::Example(_)) => true,
            None => false,
        };
        if mismatch {
            tone.language_tag = None;
            drop_field(
                "language-tag",
                format!("overridden by order.language ({ord})"),
            );
        }
    }
}

fn apply_brand(
    brand: &EntryView,
    bstyle: &mut ResolvedBrandStyle,
    used_fields: &mut BTreeMap<String, Vec<String>>,
    not_followed: &mut Vec<MadeNotFollowed>,
) {
    for f in &brand.fields {
        if !is_set(f) || !FOLLOWED_BRAND_FIELDS.contains(&f.id.as_str()) {
            continue;
        }
        if f.example.is_some() {
            record_used(used_fields, "brand", &f.id);
            continue;
        }
        let Some(val) = f.value.as_ref().filter(|v| !v.is_null()) else {
            continue;
        };
        match f.id.as_str() {
            "character" | "never" => {
                if let Some(v) = as_string_list(val) {
                    if f.id == "character" {
                        bstyle.character = v;
                    } else {
                        bstyle.never = v;
                    }
                    record_used(used_fields, "brand", &f.id);
                } else {
                    record_not_followed(
                        not_followed,
                        "brand",
                        f,
                        format!("brand.{} must be a list of non-empty strings", f.id),
                    );
                }
            }
            "signature" | "display-name" | "slogan" | "short-name" => {
                if let Some(s) = as_nonempty_str(val) {
                    match f.id.as_str() {
                        "signature" => bstyle.signature = Some(s),
                        "display-name" => bstyle.display_name = Some(s),
                        "slogan" => bstyle.slogan = Some(s),
                        "short-name" => bstyle.short_name = Some(s),
                        _ => unreachable!(),
                    }
                    record_used(used_fields, "brand", &f.id);
                } else {
                    record_not_followed(
                        not_followed,
                        "brand",
                        f,
                        format!("brand.{} must be a non-empty string", f.id),
                    );
                }
            }
            _ => unreachable!("checked FOLLOWED_BRAND_FIELDS"),
        }
    }
}

impl ResolvedNoticeStyle {
    /// Clears a followed field (for example, when excluded by `ModelProfile::cannot`) from
    /// `used_fields`, `example_overrides`, and the resolved category style.
    pub fn clear_followed_field(&mut self, category: &str, field: &str) {
        if let Some(fields) = self.used_fields.get_mut(category) {
            fields.retain(|f| f != field);
            if fields.is_empty() {
                self.used_fields.remove(category);
            }
        }
        self.example_overrides
            .remove(&format!("{category}.{field}"));
        match category {
            "tone" => match field {
                "character" => self.tone.character = None,
                "signature" => self.tone.signature = None,
                "never" => self.tone.never = None,
                "formality" => self.tone.formality = None,
                "warmth" => self.tone.warmth = None,
                "enthusiasm" => self.tone.enthusiasm = None,
                "respect" => self.tone.respect = None,
                "directness" => self.tone.directness = None,
                "certainty" => self.tone.certainty = None,
                "speaker" => self.tone.speaker = None,
                "reader" => self.tone.reader = None,
                "address-form" => self.tone.address_form = None,
                "language-tag" => self.tone.language_tag = None,
                "written-for" => self.tone.written_for = None,
                "sentence-structure" => self.tone.sentence_structure = None,
                "sentence-rhythm" => self.tone.sentence_rhythm = None,
                "sentence-length" => self.tone.sentence_length = None,
                "paragraph-length" => self.tone.paragraph_length = None,
                "grammatical-voice" => self.tone.grammatical_voice = None,
                "tense" => self.tone.tense = None,
                "vocabulary" => self.tone.vocabulary = None,
                "concreteness" => self.tone.concreteness = None,
                "figurative-language" => self.tone.figurative_language = None,
                "contractions" => self.tone.contractions = None,
                "prefer-words" => self.tone.prefer_words = None,
                "aside-marks" => self.tone.aside_marks = None,
                "heading-case" => self.tone.heading_case = None,
                "list-use" => self.tone.list_use = None,
                "emphasis" => self.tone.emphasis = None,
                "exclamation-marks" => self.tone.exclamation_marks = None,
                "emoji" => self.tone.emoji = None,
                _ => {}
            },
            "brand" => {
                if let Some(b) = &mut self.brand {
                    match field {
                        "character" => b.character.clear(),
                        "signature" => b.signature = None,
                        "never" => b.never.clear(),
                        "display-name" => b.display_name = None,
                        "slogan" => b.slogan = None,
                        "short-name" => b.short_name = None,
                        _ => {}
                    }
                    if b.is_empty() && !self.used_fields.contains_key("brand") {
                        self.brand = None;
                    }
                }
            }
            _ => {}
        }
    }

    /// Maps resolved `cds` entries (`brand`, `tone`) into notification parameters, recording
    /// `used_fields` and reporting invalid or context-inapplicable fields in `not_followed`.
    pub fn from_entries(
        entries: &BTreeMap<String, EntryView>,
        order_language: Option<&str>,
    ) -> Self {
        let mut style = Self::default();
        let mut names = Vec::new();
        let tone_uses = followed_tone_fields();

        if let Some(brand) = entries.get("brand") {
            names.push(format!("brand:{}", brand.resolved));
            push_entry_context(
                "brand",
                brand,
                |id| FOLLOWED_BRAND_FIELDS.contains(&id),
                &mut style.words,
                &mut style.examples,
                &mut style.example_overrides,
            );
            let mut bstyle = ResolvedBrandStyle::default();
            apply_brand(
                brand,
                &mut bstyle,
                &mut style.used_fields,
                &mut style.not_followed,
            );
            if !bstyle.is_empty()
                || style
                    .used_fields
                    .get("brand")
                    .is_some_and(|v| !v.is_empty())
            {
                style.brand = Some(bstyle);
            }
        }

        if let Some(tone_entry) = entries.get("tone") {
            names.push(format!("tone:{}", tone_entry.resolved));
            push_entry_context(
                "tone",
                tone_entry,
                |id| tone_uses.contains(id),
                &mut style.words,
                &mut style.examples,
                &mut style.example_overrides,
            );
            let inputs = tone_entry
                .fields
                .iter()
                .filter(|f| tone_uses.contains(&f.id))
                .map(|f| cgs_tone::FieldInput {
                    id: &f.id,
                    value: f.value.as_ref(),
                    example: f.example.as_ref().map(|ex| cgs_tone::ExampleWordsRef {
                        id: &ex.id,
                        level: &ex.level,
                        note: &ex.note,
                    }),
                });
            let mut read = Tone::read(inputs);
            for nf in read.not_followed {
                style.not_followed.push(MadeNotFollowed {
                    category: "tone".to_owned(),
                    field: nf.field,
                    value: nf.value,
                    reason: nf.reason,
                });
            }
            apply_tone_context_filters(
                tone_entry,
                &mut read.tone,
                &mut read.used_fields,
                &mut style.not_followed,
                &mut style.example_overrides,
                order_language,
            );
            style.tone = read.tone;
            if !read.used_fields.is_empty() {
                style
                    .used_fields
                    .insert("tone".to_owned(), read.used_fields);
            }
        }

        if !names.is_empty() {
            style.description_name = names.join("+");
        }
        style
    }
}
