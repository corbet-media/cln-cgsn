use std::collections::BTreeMap;

use cgs::cal::convention::time::Instant;
use cgs::models::ModelInput;
use cgs::noun::{PersonNote, PersonNoteKind};
use cgsn::brief::NotificationBrief;
use cgsn::message::{build_message_from_written, parse_message_response};
use cgsn::prompt;
use cgsn::style::ResolvedNoticeStyle;
use serde_json::json;

use crate::common::rights;

fn sample_brief() -> NotificationBrief {
    NotificationBrief::from_map(
        json!({
            "topic": "build verify failed on cgsn",
            "recipient": "person",
            "severity": "action",
            "channel": "ci/stuck",
            "facts": ["repo=cgsn", "step=verify"],
            "action": "Inspect the verify log in Forgejo",
            "maxTitleChars": 72,
            "maxBodyWords": 50,
            "rights": rights()
        })
        .as_object()
        .unwrap(),
    )
    .unwrap()
}

#[test]
fn prompt_includes_person_words_inputs_by_role_never_paths_and_faults() {
    let brief = sample_brief();
    let style = ResolvedNoticeStyle::from_entries(&BTreeMap::new(), None);
    let person_words = vec![PersonNote {
        text: "Say clearly that only the verify job stopped.".to_owned(),
        at: Instant::parse("2026-12-29T10:00:00Z").unwrap(),
        kind: PersonNoteKind::Note,
        by: None,
        decision: None,
        chosen: None,
    }];
    let inputs = vec![ModelInput {
        path: "secret/nested/dir/build-log.txt".to_owned(),
        media_type: "text/plain".to_owned(),
        role: "log".to_owned(),
        bytes: b"exit code 101 in test".to_vec(),
        language: None,
    }];
    let again = "The words of a second try.";
    let compiled = prompt::compile(
        &brief,
        &style,
        &person_words,
        Some("Keep it under two sentences."),
        Some("en-GB"),
        &inputs,
        true,
        Some(again),
    )
    .unwrap();

    assert!(compiled.contains("verbatim words below win"), "{compiled}");
    assert!(compiled.contains("Say clearly that only the verify job stopped."));
    assert!(compiled.contains("Keep it under two sentences."));
    assert!(compiled.contains("ROUGH structural draft"));
    assert!(
        compiled.contains("role=\"log\"")
            || compiled.contains("role=log")
            || compiled.contains("role=\"log\""),
        "{compiled}"
    );
    assert!(compiled.contains("build-log.txt"));
    assert!(
        !compiled.contains("secret/nested/dir"),
        "input path leaked: {compiled}"
    );
    assert!(compiled.ends_with(again), "{compiled}");
    assert!(compiled.contains("Fields:\n"), "{compiled}");
    assert!(compiled.contains("title (text, required):"), "{compiled}");
    assert!(compiled.contains("body (text, required):"), "{compiled}");
    assert!(compiled.contains("\n\nExample:\n"), "{compiled}");
}

#[test]
fn written_and_model_message_normalize_json_and_strip_code_fence() {
    let written_brief = NotificationBrief::from_map(
        json!({
            "topic": "Verify blocked",
            "recipient": "model",
            "severity": "action",
            "channel": "coordinator/escalations",
            "facts": ["repo=cgsn"],
            "tags": ["ci"],
            "written": {
                "title": "cgsn verify stopped",
                "body": "The verify job stopped on cgsn.",
                "action": "Inspect Forgejo verify",
                "data": { "repo": "cgsn", "exitCode": 101 }
            },
            "rights": rights()
        })
        .as_object()
        .unwrap(),
    )
    .unwrap();
    let built = build_message_from_written(&written_brief, Some("en-GB"));
    assert_eq!(built.contract, 1);
    assert_eq!(built.language.as_deref(), Some("en-GB"));
    assert_eq!(built.channel.as_deref(), Some("coordinator/escalations"));
    assert_eq!(built.data.get("repo"), Some(&json!("cgsn")));

    let mut brief = sample_brief();
    brief.action_url = Some("https://forge.example.org/team/project".to_owned());
    // Authoritative brief.actionUrl must not be overwritten by model output.
    let fenced = br#"```json
{"title": "cgsn verify stopped", "body": "The verify job stopped on cgsn. Inspect the verify log in Forgejo.", "action": "Open Forgejo verify log", "actionUrl": "javascript:alert(1)"}
```"#;
    let parsed = parse_message_response(fenced, &brief, Some("en-GB")).unwrap();
    assert_eq!(parsed.title, "cgsn verify stopped");
    assert_eq!(parsed.channel.as_deref(), Some("ci/stuck"));
    assert_eq!(parsed.facts, vec!["repo=cgsn", "step=verify"]);
    assert_eq!(
        parsed.action_url.as_deref(),
        Some("https://forge.example.org/team/project")
    );

    // Without brief.actionUrl, model-emitted invalid actionUrl or unknown top-level keys are refused.
    let no_url_brief = sample_brief();
    let bad_url = br#"{"title": "Ready", "body": "Done.", "actionUrl": "javascript:alert(1)"}"#;
    assert!(parse_message_response(bad_url, &no_url_brief, None).is_err());

    let extra_key = br#"{"title": "Ready", "body": "Done.", "repo": "cgsn"}"#;
    assert!(parse_message_response(extra_key, &no_url_brief, None).is_err());

    // Prose around a fenced JSON object is handled by cgs::answer::read.
    let prose_and_fence = br#"Here is the notice:
```json
{"title": "cgsn verify stopped", "body": "The verify job stopped on cgsn."}
```
Let me know if you want changes."#;
    let parsed_prose = parse_message_response(prose_and_fence, &no_url_brief, None).unwrap();
    assert_eq!(parsed_prose.title, "cgsn verify stopped");
}
