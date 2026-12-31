use std::collections::BTreeMap;

use cgs::descriptions::EntryView;
use cgs::door::{EntryState, ResolvedField};
use cgs::kit::{Finding, Made, MadeOutput};
use cgs::noun::{By, Rights};
use cgs::reason::Cause;
use cgsn::checks;
use serde_json::{Value, json};

use crate::common::{make_order, rights};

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

fn made_message(bytes: Vec<u8>, by: By) -> Made {
    let mut m = Made::written_outputs(
        vec![MadeOutput {
            role: "message".to_owned(),
            bytes,
            media_type: "application/json".to_owned(),
            pixels: None,
            duration_ms: None,
        }],
        Rights {
            holder: "House".to_owned(),
            license: "CC-BY-4.0".to_owned(),
            territories: vec!["001".to_owned()],
            audience: "owner".to_owned(),
            third_party: Vec::new(),
        },
        Some("en-GB".to_owned()),
    );
    m.by = by;
    m
}

#[test]
fn format_and_length_bounds_checks_measure_output_bytes() {
    let order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "maxTitleChars": 20,
        "maxBodyWords": 10,
        "rights": rights()
    }));

    // Empty model output fails n.format with Cause::Model (via cgs::answer::read) so the next round can fix it
    let empty = made_message(
        b"   \n".to_vec(),
        By::Model {
            request_id: "r1".to_owned(),
            cai_job: "j1".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    match checks::evaluate("n.format", &order, &BTreeMap::new(), &empty) {
        Finding::Faults(fs) => assert_eq!(fs[0].cause, Some(Cause::Model), "{fs:?}"),
        other => panic!("expected Faults(Model), got {other:?}"),
    }

    // Truncated model output also fails n.format with Cause::Model
    let truncated = made_message(
        br#"{"title":"Cut"#.to_vec(),
        By::Model {
            request_id: "r1b".to_owned(),
            cai_job: "j1b".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    match checks::evaluate("n.format", &order, &BTreeMap::new(), &truncated) {
        Finding::Faults(fs) => {
            assert_eq!(fs[0].cause, Some(Cause::Model), "{fs:?}");
            assert!(fs[0].note.to_lowercase().contains("truncated"), "{fs:?}");
        }
        other => panic!("expected Faults(Model) for truncated JSON, got {other:?}"),
    }

    // Over-long title and body fail `n.length_bounds` with all faults reported and Cause::Model when model-made
    let too_long = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "action",
        "title": "This notification title is way too long for the limit",
        "body": "One two three four five six seven eight nine ten eleven twelve thirteen words.",
        "action": "Inspect logs"
    }))
    .unwrap();
    let made_long = made_message(
        too_long,
        By::Model {
            request_id: "r2".to_owned(),
            cai_job: "j2".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    match checks::evaluate("n.length_bounds", &order, &BTreeMap::new(), &made_long) {
        Finding::Faults(fs) => {
            assert_eq!(fs.len(), 2, "{fs:?}");
            assert!(fs.iter().all(|f| f.cause == Some(Cause::Model)), "{fs:?}");
        }
        other => panic!("expected 2 length faults, got {other:?}"),
    }

    // Unknown top-level keys on raw model JSON fail n.format with Cause::Model (not Cause::Stop)
    let unknown_key_raw = br#"{"title":"Ready","body":"Done.","repo":"cgsn"}"#.to_vec();
    let made_unknown = made_message(
        unknown_key_raw,
        By::Model {
            request_id: "r3".to_owned(),
            cai_job: "j3".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    match checks::evaluate("n.format", &order, &BTreeMap::new(), &made_unknown) {
        Finding::Faults(fs) => {
            assert!(fs.iter().all(|f| f.cause == Some(Cause::Model)), "{fs:?}");
        }
        other => panic!("expected Model fault for unknown top-level key, got {other:?}"),
    }

    let made_fenced_unknown = made_message(
        br#"```json
{"title":"Ready","body":"Done.","repo":"cgsn"}
```"#
            .to_vec(),
        By::Model {
            request_id: "r4".to_owned(),
            cai_job: "j4".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    match checks::evaluate("n.format", &order, &BTreeMap::new(), &made_fenced_unknown) {
        Finding::Faults(fs) => {
            assert!(
                fs.iter().all(|f| f.cause == Some(Cause::Model)
                    && f.note.contains("unknown field")
                    && f.note.contains("repo")),
                "{fs:?}"
            );
        }
        other => panic!("expected Model unknown-key fault for fenced JSON, got {other:?}"),
    }

    // Unparsed model answer with contract: 2 must still be read as RawModelMessage with Cause::Model
    let mut unparsed_contract2 = made_message(
        br#"{"contract":2,"recipient":"person","severity":"info","title":"Alert","body":"Done."}"#
            .to_vec(),
        By::Model {
            request_id: "r5".to_owned(),
            cai_job: "j5".to_owned(),
            maker: Some("m".to_owned()),
            model: Some("open/demo".to_owned()),
        },
    );
    unparsed_contract2
        .settings
        .insert("unparsedModelAnswer".to_owned(), json!(true));
    match checks::evaluate("n.format", &order, &BTreeMap::new(), &unparsed_contract2) {
        Finding::Faults(fs) => {
            assert!(fs.iter().all(|f| f.cause == Some(Cause::Model)), "{fs:?}");
            assert!(
                fs.iter().any(|f| f.note.contains("unknown field")),
                "{fs:?}"
            );
        }
        other => panic!("expected Faults(Model), got {other:?}"),
    }

    // Assembled MessageOutput whose wrapper fields disagree with order.brief fails n.format
    let strict_order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "model",
        "severity": "urgent",
        "channel": "ops/alerts",
        "facts": ["job=tiles-4"],
        "tags": ["ops"],
        "actionUrl": "https://forge.example.org/team/project",
        "rights": rights()
    }));
    let mismatched = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "info",
        "title": "Alert",
        "body": "Look here.",
        "actionUrl": "https://evil.example/phish"
    }))
    .unwrap();
    match checks::evaluate(
        "n.format",
        &strict_order,
        &BTreeMap::new(),
        &made_message(
            mismatched,
            By::Model {
                request_id: "r6".to_owned(),
                cai_job: "j6".to_owned(),
                maker: Some("m".to_owned()),
                model: Some("open/demo".to_owned()),
            },
        ),
    ) {
        Finding::Faults(fs) => {
            assert!(fs.iter().all(|f| f.cause == Some(Cause::Model)), "{fs:?}");
            assert!(fs.len() >= 5, "{fs:?}");
        }
        other => panic!("expected wrapper mismatch faults, got {other:?}"),
    }
}

#[test]
fn model_recipient_requires_nonempty_data_when_facts_are_given() {
    let order = make_order(json!({
        "topic": "Lock stalled",
        "recipient": "model",
        "severity": "action",
        "facts": ["lock=build-lock"],
        "action": "Inspect holding PID",
        "rights": rights()
    }));
    let missing_data = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "model",
        "severity": "action",
        "title": "build-lock stalled",
        "body": "The build lock is held.",
        "action": "Inspect holding PID",
        "facts": ["lock=build-lock"]
    }))
    .unwrap();
    assert!(matches!(
        checks::evaluate(
            "n.notification_hygiene",
            &order,
            &BTreeMap::new(),
            &made_message(missing_data, By::CALLER),
        ),
        Finding::Faults(_)
    ));

    let with_data = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "model",
        "severity": "action",
        "title": "build-lock stalled",
        "body": "The build lock is held.",
        "action": "Inspect holding PID",
        "facts": ["lock=build-lock"],
        "data": { "lock": "build-lock" }
    }))
    .unwrap();
    assert_eq!(
        checks::evaluate(
            "n.notification_hygiene",
            &order,
            &BTreeMap::new(),
            &made_message(with_data, By::CALLER),
        ),
        Finding::Pass
    );
}

#[test]
fn never_apostrophes_and_unicode_and_overlapping_boundaries_and_unproven_fields() {
    let brand = EntryView {
        category: "brand".to_owned(),
        piece: "cdsb".to_owned(),
        commit: "0000000000000000000000000000000000000000".to_owned(),
        digest: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
            .to_owned(),
        asked: "über".to_owned(),
        resolved: "über".to_owned(),
        about: "Brand".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("display-name", json!("ÜberCorp")),
            field("slogan", json!("Built for quiet reuse.")),
        ],
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    };
    let mut tone = EntryView {
        category: "tone".to_owned(),
        piece: "cdst".to_owned(),
        commit: "1111111111111111111111111111111111111111".to_owned(),
        digest: "sha256:1111111111111111111111111111111111111111111111111111111111111111"
            .to_owned(),
        asked: "strict".to_owned(),
        resolved: "strict".to_owned(),
        about: "Tone".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("language-tag", json!("en-GB")),
            field("contractions", json!("sometimes")),
            field("never", json!(["don't say 'simply' or 'go-go'"])),
        ],
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    };

    // order.language differs from tone.language-tag -> waiting tone checks still return Unproven
    let mut order = make_order(json!({
        "topic": "Check matching",
        "recipient": "person",
        "severity": "info",
        "rights": rights()
    }));
    order.language = Some("en-US".to_owned());

    // Clean message containing "or" and "don't" must NOT trip apostrophe-split "never",
    // while "übercorp" (Unicode lowercase) and "Built for quiet reuse" (missing period) fail,
    // and "xgo-go-go" catches overlapping "go-go" boundary at 4..9!
    let msg_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "info",
        "title": "übercorp status",
        "body": "Don't retry or wait; Built for quiet reuse without period."
    }))
    .unwrap();
    let entries = BTreeMap::from([
        ("brand".to_owned(), brand.clone()),
        ("tone".to_owned(), tone.clone()),
    ]);
    let made = made_message(msg_bytes, By::CALLER);

    assert_eq!(
        checks::evaluate("n.never_literals", &order, &entries, &made),
        Finding::Pass
    );
    assert!(matches!(
        checks::evaluate("n.brand_display_name", &order, &entries, &made),
        Finding::Faults(_)
    ));
    assert!(matches!(
        checks::evaluate("n.brand_slogan", &order, &entries, &made),
        Finding::Faults(_)
    ));
    let mut tone_uk = tone.clone();
    tone_uk.fields = vec![ResolvedField {
        id: "language-tag".to_owned(),
        value: Some(json!("en-GB")),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "lang".to_owned(),
        value_about: None,
        example: None,
    }];
    let us_color_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "info",
        "title": "Notice",
        "body": "The color is wrong."
    }))
    .unwrap();
    let mut no_lang_order = make_order(json!({
        "topic": "Test",
        "recipient": "person",
        "severity": "info",
        "rights": rights()
    }));
    no_lang_order.language = None;
    assert!(matches!(
        checks::evaluate(
            "n.language_tag",
            &no_lang_order,
            &BTreeMap::from([("tone".to_owned(), tone_uk)]),
            &made_message(us_color_bytes, By::CALLER),
        ),
        Finding::Faults(_)
    ));

    // Overridden language-tag (en-US on order) runs cgs-tone (orthography passes, full verification unproven),
    // while invalid contractions remains Unproven, never Pass!
    match checks::evaluate("n.language_tag", &order, &entries, &made) {
        Finding::Unproven { note } => {
            assert!(
                note.contains("en-US") && note.contains("language detector"),
                "{note}"
            )
        }
        other => panic!("expected Unproven from cgs-tone on clean en-US, got {other:?}"),
    }
    assert!(matches!(
        checks::evaluate("n.contractions", &order, &entries, &made),
        Finding::Unproven { .. }
    ));
    // With unsupported language tag on order, cgs-tone returns Unproven
    let mut fr_order = order.clone();
    fr_order.language = Some("fr-FR".to_owned());
    assert!(matches!(
        checks::evaluate("n.language_tag", &fr_order, &BTreeMap::new(), &made),
        Finding::Unproven { .. }
    ));

    // Overlapping boundary test: "xgo-go-go" has non-alnum '-' before second "go-go"
    let overlap_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "info",
        "title": "Notice",
        "body": "Watch xgo-go-go carefully."
    }))
    .unwrap();
    assert!(matches!(
        checks::evaluate(
            "n.never_literals",
            &order,
            &entries,
            &made_message(overlap_bytes, By::CALLER),
        ),
        Finding::Faults(_)
    ));

    // Example override on brand.display-name / tone.never returns Unproven, not Pass
    let mut ex_brand = brand;
    ex_brand.fields = vec![ResolvedField {
        id: "display-name".to_owned(),
        value: None,
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "name".to_owned(),
        value_about: None,
        example: Some(cgs::door::ExampleOverride {
            id: "ex-name".to_owned(),
            level: "test".to_owned(),
            note: "See logo".to_owned(),
        }),
    }];
    tone.fields = vec![ResolvedField {
        id: "never".to_owned(),
        value: None,
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: "never".to_owned(),
        value_about: None,
        example: Some(cgs::door::ExampleOverride {
            id: "ex-never".to_owned(),
            level: "test".to_owned(),
            note: "Avoid hype".to_owned(),
        }),
    }];
    let ex_entries = BTreeMap::from([("brand".to_owned(), ex_brand), ("tone".to_owned(), tone)]);
    assert!(matches!(
        checks::evaluate("n.brand_display_name", &order, &ex_entries, &made),
        Finding::Unproven { .. }
    ));
    assert!(matches!(
        checks::evaluate("n.never_literals", &order, &ex_entries, &made),
        Finding::Unproven { .. }
    ));
}

#[test]
fn hygiene_brand_and_never_checks_report_faults_and_unproven_correctly() {
    let brand = EntryView {
        category: "brand".to_owned(),
        piece: "cdsb".to_owned(),
        commit: "0000000000000000000000000000000000000000".to_owned(),
        digest: "sha256:0000000000000000000000000000000000000000000000000000000000000000"
            .to_owned(),
        asked: "harbor".to_owned(),
        resolved: "harbor".to_owned(),
        about: "Brand".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("display-name", json!("Harbor")),
            field("never", json!(["banned word \"urgent\""])),
        ],
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    };
    let tone = EntryView {
        category: "tone".to_owned(),
        piece: "cdst".to_owned(),
        commit: "1111111111111111111111111111111111111111".to_owned(),
        digest: "sha256:1111111111111111111111111111111111111111111111111111111111111111"
            .to_owned(),
        asked: "calm".to_owned(),
        resolved: "calm".to_owned(),
        about: "Tone".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("language-tag", json!("en-GB")),
            field("never", json!(["never say \"simply\""])),
        ],
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    };
    let entries = BTreeMap::from([("brand".to_owned(), brand), ("tone".to_owned(), tone)]);

    let order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "rights": rights()
    }));

    let bad_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "action",
        "title": "harbor verify notice",
        "body": "In this notification, simply check the build."
    }))
    .unwrap();
    let bad = made_message(bad_bytes, By::CALLER);

    // Brand casing mismatch
    assert!(matches!(
        checks::evaluate("n.brand_display_name", &order, &entries, &bad),
        Finding::Faults(_)
    ));
    // Hygiene catches announcement opener and missing action on Severity::Action
    match checks::evaluate("n.notification_hygiene", &order, &entries, &bad) {
        Finding::Faults(fs) => assert_eq!(fs.len(), 2, "{fs:?}"),
        other => panic!("expected 2 hygiene faults, got {other:?}"),
    }
    // Literal never ban catches "simply"
    assert!(matches!(
        checks::evaluate("n.never_literals", &order, &entries, &bad),
        Finding::Faults(_)
    ));
    // Tone code check checks orthography and reports Unproven for language verification when clean
    match checks::evaluate("n.language_tag", &order, &entries, &bad) {
        Finding::Unproven { note } => assert!(note.contains("language verification"), "{note}"),
        other => panic!("expected Unproven from cgs-tone, got {other:?}"),
    }
    // Unset tone code check passes
    assert_eq!(
        checks::evaluate("n.emoji", &order, &entries, &bad),
        Finding::Pass
    );
}

#[test]
fn delegated_tone_code_checks_catch_violations_and_accept_conforming_copy() {
    let field = |id: &str, value: serde_json::Value| ResolvedField {
        id: id.to_owned(),
        value: Some(value),
        unit: None,
        category: None,
        level: "test".to_owned(),
        about: id.to_owned(),
        value_about: None,
        example: None,
    };
    let tone = EntryView {
        category: "tone".to_owned(),
        piece: "cdst".to_owned(),
        commit: "3".to_owned(),
        digest: "d3".to_owned(),
        asked: "t".to_owned(),
        resolved: "t".to_owned(),
        about: "tone".to_owned(),
        state: EntryState::Agreed,
        fallbacks: Vec::new(),
        fields: vec![
            field("sentence-rhythm", json!("varied")),
            field("sentence-length", json!(14)),
            field("paragraph-length", json!(2)),
            field("contractions", json!("never")),
            field("prefer-words", json!(["utilize -> use"])),
            field("aside-marks", json!(["parentheses"])),
            field("heading-case", json!("sentence")),
            field("emphasis", json!(["italics"])),
            field("exclamation-marks", json!("never")),
            field("emoji", json!("never")),
        ],
        parts: Vec::new(),
        words: Vec::new(),
        examples: Vec::new(),
        references: BTreeMap::new(),
    };
    let entries = BTreeMap::from([("tone".to_owned(), tone)]);
    let mut order = make_order(json!({
        "topic": "Worker status",
        "recipient": "person",
        "severity": "action",
        "rights": rights()
    }));
    order.language = None;

    let bad_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "action",
        "title": "build job On the host",
        "body": "We can't utilize em-dashes — here.\nSent one!\nSent two.\nSent three.\nSent four.\n\nOk!\n\nAnother!\n\nYet one **more** 🚀",
        "action": "Check logs now."
    }))
    .unwrap();
    let bad = made_message(bad_bytes, By::CALLER);

    for check_id in [
        "n.sentence_rhythm",
        "n.sentence_length",
        "n.paragraph_length",
        "n.contractions",
        "n.prefer_words",
        "n.aside_marks",
        "n.heading_case",
        "n.emphasis",
        "n.exclamation_marks",
        "n.emoji",
    ] {
        assert!(
            matches!(
                checks::evaluate(check_id, &order, &entries, &bad),
                Finding::Faults(_)
            ),
            "expected {check_id} to fail on violating copy"
        );
    }

    let ok_bytes = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "person",
        "severity": "action",
        "title": "Worker job stopped on build host",
        "body": "The worker stopped during archive upload after the storage target refused the incoming checksum frame for the map bundle. Use the *retry* command (after checking free disk space) to finish.",
        "action": "Inspect the host disk now and clear old archive builds from the staging directory."
    }))
    .unwrap();
    let ok = made_message(ok_bytes, By::CALLER);

    for check_id in [
        "n.sentence_rhythm",
        "n.sentence_length",
        "n.paragraph_length",
        "n.contractions",
        "n.prefer_words",
        "n.aside_marks",
        "n.heading_case",
        "n.emphasis",
        "n.exclamation_marks",
        "n.emoji",
    ] {
        assert_eq!(
            checks::evaluate(check_id, &order, &entries, &ok),
            Finding::Pass,
            "expected {check_id} to pass on conforming copy"
        );
    }
}
