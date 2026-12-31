use std::collections::BTreeMap;

use cgs::descriptions::EntryView;
use cgs::door::{EntryState, ExampleOverride, ResolvedField, ShowWords};
use cgs::store::OrderState;
use cgsn::brief::NotificationBrief;
use cgsn::prompt;
use cgsn::style::{NEUTRAL_NOTICE_NAME, ResolvedNoticeStyle};
use serde_json::{Value, json};

use crate::cai_and_run::run_with;
use crate::common::{TempDir, make_order, rights, write_door};

fn field(id: &str, value: Value) -> ResolvedField {
    ResolvedField {
        id: id.to_owned(),
        value: Some(value),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: id.to_owned(),
        value_about: None,
        example: None,
    }
}

fn full_brand_entry() -> EntryView {
    EntryView {
        category: "brand".to_owned(),
        piece: "cdsb".to_owned(),
        commit: "0000000000000000000000000000000000000000".to_owned(),
        digest: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
            .to_owned(),
        asked: "harbor".to_owned(),
        resolved: "harbor".to_owned(),
        about: "Full brand entry".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("character", json!(["precise", "candid"])),
            field("signature", json!("Starts with the concrete state.")),
            field("never", json!(["generic hype"])),
            field("display-name", json!("Harbor")),
            field("slogan", json!("Built for quiet reuse.")),
            field("short-name", json!("CRB")),
        ],
        parts: Vec::new(),
        words: vec![ShowWords {
            level: "harbor".to_owned(),
            path: "entries/harbor/words.md".to_owned(),
            text: "Keep operational notices quiet unless blocked.".to_owned(),
        }],
        examples: Vec::new(),
        references: BTreeMap::new(),
    }
}

fn full_tone_entry() -> EntryView {
    EntryView {
        category: "tone".to_owned(),
        piece: "cdst".to_owned(),
        commit: "1111111111111111111111111111111111111111".to_owned(),
        digest: "sha256:1111111111111111111111111111111111111111111111111111111111111111"
            .to_owned(),
        asked: "editorial".to_owned(),
        resolved: "editorial".to_owned(),
        about: "Full tone entry".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("character", json!(["clear", "candid"])),
            field("signature", json!("Lead with what changed.")),
            field("never", json!(["never say simply"])),
            field("formality", json!("conversational")),
            field("warmth", json!("warm")),
            field("enthusiasm", json!("matter-of-fact")),
            field("respect", json!("candid")),
            field("directness", json!("direct")),
            field("certainty", json!("assertive")),
            field("speaker", json!("first-plural")),
            field("reader", json!("second-person")),
            field("address-form", json!("polite")),
            field("language-tag", json!("en-GB")),
            field("written-for", json!("ui")),
            field("sentence-structure", json!("paratactic")),
            field("sentence-rhythm", json!("varied")),
            field("sentence-length", json!(14)),
            field("paragraph-length", json!(3)),
            field("grammatical-voice", json!("active")),
            field("tense", json!("present")),
            field("vocabulary", json!("technical")),
            field("concreteness", json!("concrete")),
            field("figurative-language", json!("literal")),
            field("contractions", json!("allowed")),
            field("prefer-words", json!(["utilize -> use"])),
            field("aside-marks", json!(["parentheses"])),
            field("heading-case", json!("sentence")),
            field("list-use", json!("selective")),
            field("emphasis", json!(["italics"])),
            field("exclamation-marks", json!("never")),
            field("emoji", json!("never")),
        ],
        parts: Vec::new(),
        words: vec![ShowWords {
            level: "editorial".to_owned(),
            path: "entries/editorial/words.md".to_owned(),
            text: "Write dates as YYYY-MM-DD.".to_owned(),
        }],
        examples: Vec::new(),
        references: BTreeMap::new(),
    }
}

#[test]
fn neutral_default_used_when_no_entries() {
    let entries = BTreeMap::new();
    let style = ResolvedNoticeStyle::from_entries(&entries, None);
    assert_eq!(style.description_name, NEUTRAL_NOTICE_NAME);
    assert!(style.used_fields.is_empty());
    assert!(style.not_followed.is_empty());
}

#[test]
fn every_followed_brand_and_tone_field_changes_resolved_style() {
    let sample_brief = NotificationBrief::from_map(
        json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "action",
            "rights": {
                "holder": "House",
                "license": "CC-BY-4.0",
                "territories": ["001"],
                "audience": "owner"
            }
        })
        .as_object()
        .unwrap(),
    )
    .unwrap();
    let base_entries = BTreeMap::from([
        ("brand".to_owned(), full_brand_entry()),
        ("tone".to_owned(), full_tone_entry()),
    ]);
    let base = ResolvedNoticeStyle::from_entries(&base_entries, None);
    let base_prompt =
        prompt::compile(&sample_brief, &base, &[], None, None, &[], false, None).unwrap();
    assert_eq!(base.used_fields["brand"].len(), 6);
    assert_eq!(base.used_fields["tone"].len(), 31);
    assert!(base.not_followed.is_empty(), "{:?}", base.not_followed);

    let brand_mutations: [(&str, Value); 6] = [
        ("character", json!(["blunt", "dry"])),
        ("signature", json!("Open with the failing node.")),
        ("never", json!(["exclamation hype"])),
        ("display-name", json!("Harbor Media")),
        ("slogan", json!("Quiet automation.")),
        ("short-name", json!("CM")),
    ];
    for (id, alt) in brand_mutations {
        let mut brand = full_brand_entry();
        brand.fields.iter_mut().find(|f| f.id == id).unwrap().value = Some(alt);
        let changed = ResolvedNoticeStyle::from_entries(
            &BTreeMap::from([
                ("brand".to_owned(), brand),
                ("tone".to_owned(), full_tone_entry()),
            ]),
            None,
        );
        assert_ne!(changed, base, "brand.{id} did not change resolved style");
        let changed_prompt =
            prompt::compile(&sample_brief, &changed, &[], None, None, &[], false, None).unwrap();
        assert_ne!(
            changed_prompt, base_prompt,
            "brand.{id} did not change prompt"
        );
    }

    let tone_mutations: [(&str, Value); 31] = [
        ("character", json!(["dry", "brisk"])),
        ("signature", json!("Short factual sentences.")),
        ("never", json!(["never apologize"])),
        ("formality", json!("formal")),
        ("warmth", json!("detached")),
        ("enthusiasm", json!("measured")),
        ("respect", json!("respectful")),
        ("directness", json!("terse")),
        ("certainty", json!("balanced")),
        ("speaker", json!("impersonal")),
        ("reader", json!("third-person")),
        ("address-form", json!("familiar")),
        ("language-tag", json!("en-US")),
        ("written-for", json!("prose")),
        ("sentence-structure", json!("mixed")),
        ("sentence-rhythm", json!("steady")),
        ("sentence-length", json!(14.5)),
        ("paragraph-length", json!(2)),
        ("grammatical-voice", json!("mixed")),
        ("tense", json!("past")),
        ("vocabulary", json!("everyday")),
        ("concreteness", json!("balanced")),
        ("figurative-language", json!("light")),
        ("contractions", json!("never")),
        ("prefer-words", json!(["execute -> run"])),
        ("aside-marks", json!(["none"])),
        ("heading-case", json!("title-ap")),
        ("list-use", json!("prose-only")),
        ("emphasis", json!(["none"])),
        ("exclamation-marks", json!("rare")),
        ("emoji", json!("rare")),
    ];
    for (id, alt) in tone_mutations {
        let mut tone = full_tone_entry();
        tone.fields.iter_mut().find(|f| f.id == id).unwrap().value = Some(alt);
        let changed = ResolvedNoticeStyle::from_entries(
            &BTreeMap::from([
                ("brand".to_owned(), full_brand_entry()),
                ("tone".to_owned(), tone),
            ]),
            None,
        );
        assert_ne!(changed, base, "tone.{id} did not change resolved style");
        let changed_prompt =
            prompt::compile(&sample_brief, &changed, &[], None, None, &[], false, None).unwrap();
        assert_ne!(
            changed_prompt, base_prompt,
            "tone.{id} did not change prompt"
        );
    }
}

#[test]
fn undeclared_visual_brand_and_lyric_tone_fields_are_left_to_root() {
    let mut brand = full_brand_entry();
    brand.fields.push(field("accent", json!("#1D4ED8")));
    let mut tone = full_tone_entry();
    tone.fields.push(field("line-syllables", json!([6, 10])));
    tone.fields.push(field("rhyme", json!("end")));

    let style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([("brand".to_owned(), brand), ("tone".to_owned(), tone)]),
        None,
    );
    assert!(
        !style
            .used_fields
            .get("brand")
            .is_some_and(|fs| fs.contains(&"accent".to_owned()))
    );
    assert!(!style.used_fields.get("tone").is_some_and(|fs| {
        fs.contains(&"line-syllables".to_owned()) || fs.contains(&"rhyme".to_owned())
    }));
    assert!(
        !style
            .not_followed
            .iter()
            .any(|nf| { matches!(nf.field.as_str(), "accent" | "line-syllables" | "rhyme") })
    );

    // End-to-end kit::run reports both undeclared fields (from root compare_entry_uses) and
    // generator-rejected fields (written-for = "sung").
    let tmp = TempDir::new("not-followed-e2e");
    let door = write_door(
        tmp.path(),
        json!({
            "brand": {
                "piece": "cdsb",
                "commit": "2222222222222222222222222222222222222222",
                "digest": "sha256:2222222222222222222222222222222222222222222222222222222222222222",
                "asked": "harbor",
                "resolved": "harbor",
                "about": "Brand",
                "state": "agreed",
                "fields": [
                    { "id": "display-name", "value": "Harbor", "level": "harbor", "about": "name" },
                    { "id": "accent", "value": "#1D4ED8", "level": "harbor", "about": "accent" }
                ],
                "words": [],
                "examples": []
            },
            "tone": {
                "piece": "cdst",
                "commit": "3333333333333333333333333333333333333333",
                "digest": "sha256:3333333333333333333333333333333333333333333333333333333333333333",
                "asked": "song-like",
                "resolved": "song-like",
                "about": "Tone",
                "state": "agreed",
                "fields": [
                    { "id": "written-for", "value": "sung", "level": "song-like", "about": "wf" },
                    { "id": "line-syllables", "value": [6, 10], "level": "song-like", "about": "syl" },
                    { "id": "rhyme", "value": "end", "level": "song-like", "about": "rhyme" }
                ],
                "words": [],
                "examples": []
            }
        }),
    );
    let mut order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "written": {
            "title": "Harbor verify stopped",
            "body": "The verify job stopped.",
            "action": "Inspect log"
        },
        "rights": rights()
    }));
    order.entries = BTreeMap::from([
        ("brand".to_owned(), "harbor".to_owned()),
        ("tone".to_owned(), "song-like".to_owned()),
    ]);
    let outcome = run_with(&tmp.path().join("store"), &door, None, None, None, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Made);
    let nf_keys: Vec<(&str, &str)> = outcome
        .not_followed
        .iter()
        .map(|f| (f.category.as_str(), f.field.as_str()))
        .collect();
    assert!(nf_keys.contains(&("brand", "accent")), "{nf_keys:?}");
    assert!(nf_keys.contains(&("tone", "line-syllables")), "{nf_keys:?}");
    assert!(nf_keys.contains(&("tone", "rhyme")), "{nf_keys:?}");
    assert!(nf_keys.contains(&("tone", "written-for")), "{nf_keys:?}");
}

#[test]
fn inapplicable_invalid_and_overridden_fields_record_not_followed() {
    let mut tone = full_tone_entry();
    tone.fields
        .iter_mut()
        .find(|f| f.id == "written-for")
        .unwrap()
        .value = Some(json!("sung"));
    tone.fields
        .iter_mut()
        .find(|f| f.id == "contractions")
        .unwrap()
        .value = Some(json!("sometimes"));
    tone.fields
        .iter_mut()
        .find(|f| f.id == "character")
        .unwrap()
        .value = Some(json!([]));

    let style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([("tone".to_owned(), tone)]),
        Some("en-US"),
    );
    let nf: BTreeMap<&str, &str> = style
        .not_followed
        .iter()
        .map(|f| (f.field.as_str(), f.reason.as_str()))
        .collect();
    assert!(nf.contains_key("written-for"), "{nf:?}");
    assert!(nf.contains_key("contractions"), "{nf:?}");
    assert!(nf.contains_key("language-tag"), "{nf:?}");
    assert!(nf.contains_key("character"), "{nf:?}");

    // Primary subtag "english" (> 3 chars) must be rejected as invalid BCP 47 into not_followed.
    let mut bad_lang_tone = full_tone_entry();
    bad_lang_tone
        .fields
        .iter_mut()
        .find(|f| f.id == "language-tag")
        .unwrap()
        .value = Some(json!("english"));
    let bad_lang_style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([("tone".to_owned(), bad_lang_tone)]),
        None,
    );
    assert!(bad_lang_style.tone.language_tag.is_none());
    assert!(
        bad_lang_style
            .not_followed
            .iter()
            .any(|f| f.field == "language-tag"),
        "{:?}",
        bad_lang_style.not_followed
    );

    // Example overrides win even when `field.value` is `Some(Value::Null)` or `Some("detached")`.
    let ex_null = ResolvedField {
        id: "formality".to_owned(),
        value: Some(Value::Null),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "formality".to_owned(),
        value_about: None,
        example: Some(ExampleOverride {
            id: "ex-formality".to_owned(),
            level: "test".to_owned(),
            note: "Keep it crisp".to_owned(),
        }),
    };
    let ex_over_value = ResolvedField {
        id: "warmth".to_owned(),
        value: Some(json!("detached")),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "warmth".to_owned(),
        value_about: None,
        example: Some(ExampleOverride {
            id: "ex-warmth".to_owned(),
            level: "test".to_owned(),
            note: "Follow warm example".to_owned(),
        }),
    };
    let ex_brand = ResolvedField {
        id: "display-name".to_owned(),
        value: Some(json!("WrongName")),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "display-name".to_owned(),
        value_about: None,
        example: Some(ExampleOverride {
            id: "ex-brand".to_owned(),
            level: "test".to_owned(),
            note: "See mark specimen".to_owned(),
        }),
    };
    let mut ex_tone = full_tone_entry();
    ex_tone.fields = vec![ex_null, ex_over_value];
    let mut ex_brand_entry = full_brand_entry();
    ex_brand_entry.fields = vec![ex_brand];
    let ex_style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([
            ("brand".to_owned(), ex_brand_entry),
            ("tone".to_owned(), ex_tone),
        ]),
        None,
    );
    assert!(
        ex_style.not_followed.is_empty(),
        "{:?}",
        ex_style.not_followed
    );
    assert!(ex_style.used_fields["tone"].contains(&"formality".to_owned()));
    assert!(ex_style.used_fields["tone"].contains(&"warmth".to_owned()));
    assert!(ex_style.used_fields["brand"].contains(&"display-name".to_owned()));
    assert!(ex_style.brand.as_ref().unwrap().display_name.is_none());
    assert!(
        ex_style
            .tone
            .warmth
            .as_ref()
            .is_some_and(|s| s.as_value().is_none())
    );
    assert!(ex_style.example_overrides.contains_key("tone.formality"));
    assert!(
        ex_style
            .example_overrides
            .contains_key("brand.display-name")
    );

    // Example-overridden tone.language-tag is also dropped when order.language is set
    let ex_lang_field = ResolvedField {
        id: "language-tag".to_owned(),
        value: None,
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "language-tag".to_owned(),
        value_about: None,
        example: Some(ExampleOverride {
            id: "ex-lang".to_owned(),
            level: "test".to_owned(),
            note: "Match regional example".to_owned(),
        }),
    };
    let mut ex_lang_tone = full_tone_entry();
    ex_lang_tone.fields = vec![ex_lang_field];
    let mut overridden_style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([("tone".to_owned(), ex_lang_tone)]),
        Some("en-US"),
    );
    assert!(overridden_style.tone.language_tag.is_none());
    assert!(
        !overridden_style
            .example_overrides
            .contains_key("tone.language-tag")
    );
    assert!(
        overridden_style
            .not_followed
            .iter()
            .any(|f| f.category == "tone" && f.field == "language-tag")
    );
    assert!(
        overridden_style
            .used_fields
            .get("tone")
            .is_none_or(|v| !v.contains(&"language-tag".to_owned()))
    );

    // clear_followed_field clears both brand and tone values and example overrides
    let mut full_style = ResolvedNoticeStyle::from_entries(
        &BTreeMap::from([
            ("brand".to_owned(), full_brand_entry()),
            ("tone".to_owned(), full_tone_entry()),
        ]),
        None,
    );
    full_style.clear_followed_field("brand", "slogan");
    full_style.clear_followed_field("tone", "emoji");
    assert!(full_style.brand.as_ref().unwrap().slogan.is_none());
    assert!(full_style.tone.emoji.is_none());
    assert!(!full_style.used_fields["brand"].contains(&"slogan".to_owned()));
    assert!(!full_style.used_fields["tone"].contains(&"emoji".to_owned()));
    let _ = &mut overridden_style;
}

#[test]
fn a_description_or_example_that_says_nothing_is_not_printed() {
    let compile = |style: &ResolvedNoticeStyle| {
        let brief = NotificationBrief::from_map(
            json!({
                "topic": "build verify failed on cgsn",
                "recipient": "person",
                "severity": "action",
                "channel": "ci/stuck",
                "facts": ["repo=cgsn"],
                "action": "Inspect the verify log",
                "maxTitleChars": 72,
                "maxBodyWords": 50,
                "rights": rights()
            })
            .as_object()
            .unwrap(),
        )
        .unwrap();
        prompt::compile(&brief, style, &[], None, None, &[], false, None).unwrap()
    };
    let neutral = compile(&ResolvedNoticeStyle::from_entries(&BTreeMap::new(), None));
    assert!(!neutral.contains("description name="), "{neutral}");
    assert!(!neutral.contains("</description>"), "{neutral}");

    let mut brand = full_brand_entry();
    brand.examples = [("silent-one", "  "), ("said-one", "Dry and short.")]
        .map(|(id, note)| cgs::descriptions::EntryExample {
            level: "harbor".to_owned(),
            id: id.to_owned(),
            shows: vec!["signature".to_owned()],
            like: true,
            note: note.to_owned(),
            files: Vec::new(),
        })
        .into();
    let entries = BTreeMap::from([("brand".to_owned(), brand)]);
    let described = compile(&ResolvedNoticeStyle::from_entries(&entries, None));
    assert!(described.contains("<description name="), "{described}");
    assert!(described.contains("said-one"), "{described}");
    assert!(!described.contains("silent-one"), "{described}");
}
