use cgsn::brief::{self, KIND_MESSAGE, NotificationBrief, Recipient, Severity};
use serde_json::{Map, Value, json};

fn rights() -> Value {
    json!({
        "holder": "House",
        "license": "CC-BY-4.0",
        "territories": ["001"],
        "audience": "owner"
    })
}

#[test]
fn brief_validates_person_and_model_orders_and_matches_schema() {
    let person_val = json!({
        "topic": "build pipeline blocked on cgsn signing check",
        "recipient": "person",
        "severity": "action",
        "channel": "ci/stuck",
        "facts": ["repo=cgsn", "step=verify"],
        "action": "Inspect the failing verify job in Forgejo",
        "maxTitleChars": 80,
        "maxBodyWords": 60,
        "written": {
            "title": "cgsn verify blocked",
            "body": "The verify job stopped on cgsn. Inspect the build log in Forgejo to unblock it.",
            "action": "Open the failing verify log"
        },
        "rights": rights()
    });
    let map = person_val.as_object().unwrap();
    let parsed = NotificationBrief::from_map(map).unwrap();
    assert_eq!(parsed.recipient, Recipient::Person);
    assert_eq!(parsed.severity, Severity::Action);
    assert_eq!(parsed.channel.as_deref(), Some("ci/stuck"));

    let schema = brief::schema_for(KIND_MESSAGE).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(validator.is_valid(&person_val));

    let model_val = json!({
        "topic": "Daily check summary for the coordinator",
        "recipient": "model",
        "severity": "info",
        "channel": "coordinator/status",
        "facts": ["hosts=3", "pending=0"],
        "seed": 17,
        "rights": rights()
    });
    let parsed_model = NotificationBrief::from_map(model_val.as_object().unwrap()).unwrap();
    assert_eq!(parsed_model.recipient, Recipient::Model);
    assert_eq!(parsed_model.severity, Severity::Info);
    assert_eq!(parsed_model.seed, Some(17));
    assert!(validator.is_valid(&model_val));
}

#[test]
fn brief_collects_all_faults_at_once() {
    let bad: Map<String, Value> = serde_json::from_value(json!({
        "topic": "   ",
        "recipient": "bot",
        "severity": "critical",
        "channel": "",
        "maxTitleChars": 0,
        "seed": 5,
        "written": {
            "title": "line one\nline two",
            "body": "",
            "actionUrl": "ftp://invalid"
        },
        "extraKey": true,
        "rights": {
            "holder": "",
            "license": "",
            "territories": [],
            "audience": ""
        }
    }))
    .unwrap();

    let err = brief::validate(KIND_MESSAGE, &bad).unwrap_err();
    let msg = err.reason;
    assert!(msg.contains("extraKey"), "{msg}");
    assert!(msg.contains("topic"), "{msg}");
    assert!(msg.contains("recipient"), "{msg}");
    assert!(msg.contains("severity"), "{msg}");
    assert!(msg.contains("channel"), "{msg}");
    assert!(msg.contains("maxTitleChars"), "{msg}");
    assert!(msg.contains("seed"), "{msg}");
    assert!(msg.contains("written.title"), "{msg}");
    assert!(msg.contains("written.body"), "{msg}");
    assert!(msg.contains("actionUrl"), "{msg}");
    assert!(msg.contains("rights.holder"), "{msg}");
    assert!(msg.contains("rights.license"), "{msg}");
    assert!(msg.contains("rights.territories"), "{msg}");
    assert!(msg.contains("rights.audience"), "{msg}");
}

#[test]
fn brief_rejects_unknown_kind() {
    let err = brief::schema_for("notification.other").unwrap_err();
    assert!(err.reason.contains("cgsn makes no kind"), "{}", err.reason);
}

#[test]
fn brief_validates_http_urls_strictly() {
    let ok_val = json!({
        "topic": "Short host check",
        "recipient": "person",
        "severity": "info",
        "actionUrl": "http://a",
        "rights": rights()
    });
    NotificationBrief::from_map(ok_val.as_object().unwrap()).unwrap();

    for bad_url in ["https:///", "http://", "https:// example.com"] {
        let bad_val = json!({
            "topic": "Bad URL check",
            "recipient": "person",
            "severity": "info",
            "actionUrl": bad_url,
            "rights": rights()
        });
        let err = NotificationBrief::from_map(bad_val.as_object().unwrap()).unwrap_err();
        assert!(
            err.reason.contains("actionUrl"),
            "{bad_url}: {}",
            err.reason
        );
    }
}
