use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cgs::Code;
use cgs::chain::ChainFile;
use cgs::door::{CommandDoor, FileDoor};
use cgs::kit::{self, Env, Generator, Outcome};
use cgs::models::{
    FileCai, ModelAnswer, ModelProfile, ModelRequest, Models, ProfileLimits, ProfileRule, Profiles,
    Wait, check_job_request_contract, check_result_contract,
};
use cgs::noun::{By, Digest, Input, Order, VersionRef, Zone};
use cgs::reason::{Cause, ReasonCode};
use cgs::sink::MemorySink;
use cgs::spend::StoreApprovals;
use cgs::store::{FsStore, OrderState};
use cgsn::brief::KIND_MESSAGE;
use cgsn::generator::NotificationGenerator;
use serde_json::{Value, json};

use crate::common::{TempDir, make_order, rights, test_context, write_door};

fn assert_job_request_valid(request_json: &Value) {
    if let Err(errors) = check_job_request_contract(request_json) {
        panic!("invalid job-request: {errors:?}\n{request_json}");
    }
}

fn write_cai_result(
    exchange: &Path,
    call_key: &str,
    result_json: Value,
    file: Option<(&str, &[u8])>,
) {
    if let Err(errors) = check_result_contract(&result_json) {
        panic!("invalid mock result.json: {errors:?}\n{result_json}");
    }

    let out = exchange.join(call_key).join("out");
    std::fs::create_dir_all(&out).unwrap();
    if let Some((rel, bytes)) = file {
        let target = out.join(rel);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::write(target, bytes).unwrap();
    }
    std::fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&result_json).unwrap(),
    )
    .unwrap();
}

struct CountingCai {
    inner: FileCai,
    calls: AtomicUsize,
}

impl CountingCai {
    fn new(dir: &Path) -> Self {
        Self {
            inner: FileCai::new(dir, Wait::NowAnyTier),
            calls: AtomicUsize::new(0),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Models for CountingCai {
    fn exchange(&self) -> String {
        self.inner.exchange()
    }
    fn check(&self, request: &ModelRequest) -> cgs::Result<()> {
        self.inner.check(request)
    }
    fn call(&self, request: &ModelRequest) -> cgs::Result<Option<ModelAnswer>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.call(request)
    }
}

pub fn run_with(
    store_dir: &Path,
    door_path: &Path,
    cdsq_dir: Option<&Path>,
    models: Option<&dyn Models>,
    profiles: Option<&dyn Profiles>,
    order: &Order,
) -> cgs::Result<Outcome> {
    let store = FsStore::new(store_dir);
    let sink = MemorySink::default();
    let door = FileDoor::new(door_path);
    let approvals = StoreApprovals(&store);
    let mut env = Env::new(&store, &sink, &door, test_context("run"));
    env.approvals = &approvals;
    env.models = models;
    env.profiles = profiles;
    env.cdsq = cdsq_dir.map(Path::to_path_buf);
    kit::run(&NotificationGenerator, order, &env)
}

#[test]
fn cai_request_matches_schema_with_kind_want_inputs_zone_tier_model_seed_and_completes() {
    let tmp = TempDir::new("cai-ok");
    let store = tmp.path().join("store");
    let exchange = tmp.path().join("cai");
    let door = write_door(tmp.path(), json!({}));

    let input_order = make_order(json!({
        "topic": "Source notice context",
        "recipient": "model",
        "severity": "info",
        "written": {
            "title": "verify failed on cgsn",
            "body": "Exit code 101 in test suite."
        },
        "rights": rights()
    }));
    let cai = CountingCai::new(&exchange);
    let input_outcome = run_with(&store, &door, None, Some(&cai), None, &input_order).unwrap();
    assert_eq!(input_outcome.state, OrderState::Made);
    assert_eq!(cai.call_count(), 0, "written order must never call cai");
    let input_ref: VersionRef = input_outcome.creations[0];

    let mut msg_order = make_order(json!({
        "topic": "Escalate verify block to the coordinator",
        "recipient": "model",
        "severity": "action",
        "channel": "coordinator/escalations",
        "facts": ["repo=cgsn", "step=verify"],
        "action": "Inspect the verify log and retry or hold",
        "seed": 42,
        "rights": rights()
    }));
    msg_order.inputs = vec![Input::Creation {
        role: "context".to_owned(),
        creation: input_ref.creation,
        version: input_ref.version,
    }];
    msg_order.tier = Some("standard".to_owned());
    msg_order.model = Some("open/demo-text".to_owned());
    msg_order.work = Some("coordinator-verify-alert".to_owned());

    let approv = cgs::spend::record(
        &FsStore::new(&store),
        &MemorySink::default(),
        &test_context("approve"),
        "n",
        cgs::spend::NewApproval {
            from: cgs::spend::From::Owner(cgs::spend::Said {
                words: "Spend up to $1.00 on open/demo-text".to_owned(),
                source: cgs::spend::Source {
                    session: "sess-1".to_owned(),
                    message: "0194e162-0000-7000-8000-000000000001".to_owned(),
                    form: cgs::spend::SaidAs::User,
                    at: cgs::cal::convention::time::Instant::parse("2026-12-29T09:00:00Z").unwrap(),
                },
            }),
            order: Some(msg_order.order),
            ceiling: serde_json::from_value(json!({"amount": "1.00", "currency": "USD"})).unwrap(),
            model: Some("open/demo-text".to_owned()),
        },
    )
    .unwrap();
    msg_order.approval = Some(approv.id);

    let waiting_err = run_with(&store, &door, None, Some(&cai), None, &msg_order).unwrap_err();
    assert_eq!(waiting_err.code, Code::Unavailable);

    let call_key = format!("{}.1", msg_order.order);
    let req_bytes = std::fs::read(exchange.join(&call_key).join("request.json")).unwrap();
    let req_json: Value = serde_json::from_slice(&req_bytes).unwrap();
    assert_job_request_valid(&req_json);
    assert_eq!(req_json["kind"], "text-generation");
    assert_eq!(req_json["tier"], "standard");
    assert_eq!(req_json["zone"], "private");
    assert_eq!(req_json["model"], "open/demo-text");
    assert_eq!(req_json["seed"], 42);
    assert!(
        req_json.get("want").is_none(),
        "text request should omit want: {req_json}"
    );
    assert_eq!(req_json["inputs"][0]["role"], "context");

    let body = serde_json::to_vec_pretty(&json!({
        "title": "cgsn verify stopped",
        "body": "The verify job on cgsn stopped with exit code 101.",
        "action": "Inspect the verify log and retry or hold",
        "data": { "repo": "cgsn", "step": "verify" }
    }))
    .unwrap();
    write_cai_result(
        &exchange,
        &call_key,
        json!({
            "version": 1,
            "order_id": msg_order.order.to_string(),
            "slice_id": msg_order.order.to_string(),
            "request_id": call_key,
            "job_id": "job-001",
            "execution": "completed",
            "failure_class": "none",
            "maker": "demo-maker",
            "model": "open/demo-text",
            "session_id": "sess-cai-1",
            "outputs": [{
                "path": "message.json",
                "sha256": Digest::of(&body).hex(),
                "media_type": "application/json",
                "size": body.len(),
                "seed": 42
            }],
            "usage": { "cost": { "amount": "0", "currency": "USD" } }
        }),
        Some(("message.json", &body)),
    );

    let done = run_with(&store, &door, None, Some(&cai), None, &msg_order).unwrap();
    assert_eq!(done.state, OrderState::Made);

    let chain_text =
        std::fs::read_to_string(store.join("works/coordinator-verify-alert/versions/1/chain.toml"))
            .unwrap();
    let chain = ChainFile::from_toml(&chain_text).unwrap();
    let make_step = chain
        .step
        .iter()
        .find_map(|s| match s {
            cgs::chain::Step::Make { by, seed, .. } => Some((by, seed)),
            _ => None,
        })
        .unwrap();
    assert!(matches!(make_step.0.as_ref(), By::Model { cai_job, .. } if cai_job == "job-001"));
    assert_eq!(*make_step.1, Some(42));
}

#[test]
fn cai_handles_every_error_and_never_retries_after_billed_or_stopped_error() {
    let tmp = TempDir::new("cai-errors");
    let door = write_door(tmp.path(), json!({}));

    let start_waiting = |store: &Path, exchange: &Path, order: &Order| {
        let cai = CountingCai::new(exchange);
        let err = run_with(store, &door, None, Some(&cai), None, order).unwrap_err();
        assert_eq!(err.code, Code::Unavailable);
        assert!(
            exchange
                .join(format!("{}.1/request.json", order.order))
                .is_file()
        );
    };

    // 1. no_offer stops after 1 request
    {
        let store = tmp.path().join("s-no-offer");
        let exchange = tmp.path().join("c-no-offer");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(3);
        start_waiting(&store, &exchange, &order);
        let key = format!("{}.1", order.order);
        write_cai_result(
            &exchange,
            &key,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key,
                "job_id": "job-no-offer",
                "execution": "no_offer",
                "failure_class": "none"
            }),
            None,
        );
        let cai = CountingCai::new(&exchange);
        let outcome = run_with(&store, &door, None, Some(&cai), None, &order).unwrap();
        assert_eq!(outcome.state, OrderState::Abandoned);
        assert_eq!(cai.call_count(), 1);
        assert!(!exchange.join(format!("{}.2", order.order)).exists());
    }

    // 2. refused by vendor filter stops after 1 request
    {
        let store = tmp.path().join("s-refused");
        let exchange = tmp.path().join("c-refused");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(3);
        start_waiting(&store, &exchange, &order);
        let key = format!("{}.1", order.order);
        write_cai_result(
            &exchange,
            &key,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key,
                "job_id": "job-refused",
                "execution": "failed",
                "failure_class": "refused"
            }),
            None,
        );
        let cai = CountingCai::new(&exchange);
        let outcome = run_with(&store, &door, None, Some(&cai), None, &order).unwrap();
        assert_eq!(outcome.state, OrderState::Abandoned);
        assert_eq!(cai.call_count(), 1);
        assert!(!exchange.join(format!("{}.2", order.order)).exists());
    }

    // 3. failed result stops after 1 request (root never asks again after a possibly paid failure)
    {
        let store = tmp.path().join("s-failed");
        let exchange = tmp.path().join("c-failed");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(2);
        start_waiting(&store, &exchange, &order);
        let k1 = format!("{}.1", order.order);
        write_cai_result(
            &exchange,
            &k1,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": k1,
                "job_id": "job-fail-1",
                "execution": "failed",
                "failure_class": "transport"
            }),
            None,
        );
        let cai_after = CountingCai::new(&exchange);
        let outcome = run_with(&store, &door, None, Some(&cai_after), None, &order).unwrap();
        assert_eq!(outcome.state, OrderState::Abandoned);
        assert_eq!(cai_after.call_count(), 1);
        assert!(!exchange.join(format!("{}.2", order.order)).exists());
    }

    // 4. non-UTF-8/binary answer fails n.format with Cause::Model (and abandons when rounds=1)
    {
        let store = tmp.path().join("s-wrong-type");
        let exchange = tmp.path().join("c-wrong-type");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(1);
        start_waiting(&store, &exchange, &order);
        let key = format!("{}.1", order.order);
        let req_bytes = std::fs::read(exchange.join(&key).join("request.json")).unwrap();
        let req_json: Value = serde_json::from_slice(&req_bytes).unwrap();
        assert!(
            req_json.get("tier").is_none(),
            "order without tier sends none: {req_json}"
        );
        let body = b"\x89PNG\r\n\x1a\n";
        write_cai_result(
            &exchange,
            &key,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key,
                "job_id": "job-png",
                "execution": "completed",
                "failure_class": "none",
                "maker": "demo",
                "model": "free-text",
                "session_id": "s-png",
                "outputs": [{
                    "path": "bad.png",
                    "sha256": Digest::of(body).hex(),
                    "media_type": "image/png",
                    "size": body.len()
                }],
                "usage": { "cost": { "amount": "0", "currency": "USD" } }
            }),
            Some(("bad.png", body)),
        );
        let cai = CountingCai::new(&exchange);
        let outcome = run_with(&store, &door, None, Some(&cai), None, &order).unwrap();
        assert_eq!(outcome.state, OrderState::Abandoned);
        assert!(
            outcome
                .reasons
                .iter()
                .any(|r| r.code == ReasonCode::Format && r.cause == Cause::Model),
            "{:?}",
            outcome.reasons
        );
        assert_eq!(cai.call_count(), 1);
    }

    // 5. empty answer fails n.format with Cause::Model and proceeds to round 2 with fault guidance
    {
        let store = tmp.path().join("s-empty-cut");
        let exchange = tmp.path().join("c-empty-cut");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(3);
        start_waiting(&store, &exchange, &order);
        let key = format!("{}.1", order.order);
        let body = b"  \n ";
        write_cai_result(
            &exchange,
            &key,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key,
                "job_id": "job-cut",
                "execution": "completed",
                "failure_class": "none",
                "maker": "demo",
                "model": "free-text",
                "session_id": "s-cut",
                "outputs": [{
                    "path": "cut.json",
                    "sha256": Digest::of(body).hex(),
                    "media_type": "application/json",
                    "size": body.len()
                }],
                "usage": { "cost": { "amount": "0.02", "currency": "USD" }, "finish_reason": "length" }
            }),
            Some(("cut.json", body)),
        );
        let cai = CountingCai::new(&exchange);
        let err = run_with(&store, &door, None, Some(&cai), None, &order).unwrap_err();
        assert_eq!(err.code, Code::Unavailable);
        let r2_brief =
            std::fs::read_to_string(exchange.join(format!("{}.2/brief.txt", order.order))).unwrap();
        assert!(
            r2_brief.contains("The last answer was refused."),
            "{r2_brief}"
        );
        // There is nothing to show, so no empty block asks the model to keep the rest of it.
        assert!(!r2_brief.contains("<your_last_answer>"), "{r2_brief}");
        assert!(r2_brief.contains("no JSON object found"), "{r2_brief}");
    }

    // 6. truncated JSON fails n.format with Cause::Model and recovers in round 2
    {
        let store = tmp.path().join("s-trunc");
        let exchange = tmp.path().join("c-trunc");
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.rounds = Some(3);
        start_waiting(&store, &exchange, &order);
        let key = format!("{}.1", order.order);
        let body = br#"{"title":"Cut mid"#;
        write_cai_result(
            &exchange,
            &key,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key,
                "job_id": "job-trunc",
                "execution": "completed",
                "failure_class": "none",
                "maker": "demo",
                "model": "free-text",
                "session_id": "s-trunc",
                "outputs": [{
                    "path": "msg.json",
                    "sha256": Digest::of(body).hex(),
                    "media_type": "application/json",
                    "size": body.len()
                }],
                "usage": { "cost": null, "finish_reason": "length" }
            }),
            Some(("msg.json", body)),
        );
        let cai = CountingCai::new(&exchange);
        let err = run_with(&store, &door, None, Some(&cai), None, &order).unwrap_err();
        assert_eq!(err.code, Code::Unavailable);

        let key2 = format!("{}.2", order.order);
        let r2_brief = std::fs::read_to_string(exchange.join(&key2).join("brief.txt")).unwrap();
        assert!(r2_brief.to_lowercase().contains("truncated"), "{r2_brief}");
        // The second try is shown the text the fault is about.
        assert!(
            r2_brief.contains("<your_last_answer>\n{\"title\":\"Cut mid\n</your_last_answer>"),
            "{r2_brief}"
        );

        let ok_body = b"Here is the notification:\n```json\n{\"title\":\"Verify blocked\",\"body\":\"The verify step stopped on cgsn.\"}\n```\n";
        write_cai_result(
            &exchange,
            &key2,
            json!({
                "version": 1,
                "order_id": order.order.to_string(),
                "slice_id": order.order.to_string(),
                "request_id": key2,
                "job_id": "job-ok-2",
                "execution": "completed",
                "failure_class": "none",
                "maker": "demo",
                "model": "free-text",
                "session_id": "s-trunc-2",
                "output": {
                    "path": "msg.txt",
                    "sha256": Digest::of(ok_body).hex(),
                    "media_type": "text/plain"
                },
                "usage": { "cost": null }
            }),
            Some(("msg.txt", ok_body)),
        );
        let cai2 = CountingCai::new(&exchange);
        let outcome = run_with(&store, &door, None, Some(&cai2), None, &order).unwrap();
        assert_eq!(outcome.state, OrderState::Made);
    }

    // 7. paid order without approval refuses NeedsApproval without calling cai
    {
        let store = tmp.path().join("s-unapproved");
        let exchange = tmp.path().join("c-unapproved");
        let cai = CountingCai::new(&exchange);
        let mut order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        order.limits.cost_limit =
            Some(serde_json::from_value(json!({ "amount": "0.50", "currency": "USD" })).unwrap());
        let err = run_with(&store, &door, None, Some(&cai), None, &order).unwrap_err();
        assert_eq!(err.code, Code::NeedsApproval);
        assert_eq!(cai.call_count(), 0);
    }

    // 8. seed, inputs, prompt_chars disallowed by profile limits/cannot refuse before cai is called
    {
        struct ConstrainedProfiles(ModelProfile);
        impl Profiles for ConstrainedProfiles {
            fn sheets(&self, kind: &str, _model: Option<&str>) -> cgs::Result<Vec<ModelProfile>> {
                Ok(if kind == "text-generation" {
                    vec![self.0.clone()]
                } else {
                    Vec::new()
                })
            }
        }

        let store = tmp.path().join("s-seed-cannot");
        let exchange = tmp.path().join("c-seed-cannot");
        let cai = CountingCai::new(&exchange);
        let seed_profiles = ConstrainedProfiles(ModelProfile {
            model: "open/tight".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "rev-1".to_owned(),
            read: None,
            rules: Vec::new(),
            limits: ProfileLimits::default(),
            cannot: vec!["seed".to_owned()],
        });
        let order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "seed": 7,
            "rights": rights()
        }));
        let err = run_with(
            &store,
            &door,
            None,
            Some(&cai),
            Some(&seed_profiles),
            &order,
        )
        .unwrap_err();
        assert_eq!(err.code, Code::Invalid);
        assert!(err.reason.contains("seed"), "{}", err.reason);
        assert_eq!(cai.call_count(), 0);

        let chars_store = tmp.path().join("s-chars-limit");
        let chars_exchange = tmp.path().join("c-chars-limit");
        let chars_cai = CountingCai::new(&chars_exchange);
        let chars_profiles = ConstrainedProfiles(ModelProfile {
            model: "open/tight".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "rev-1".to_owned(),
            read: None,
            rules: Vec::new(),
            limits: ProfileLimits {
                prompt_chars: Some(20),
                ..ProfileLimits::default()
            },
            cannot: Vec::new(),
        });
        let chars_order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        let err = run_with(
            &chars_store,
            &door,
            None,
            Some(&chars_cai),
            Some(&chars_profiles),
            &chars_order,
        )
        .unwrap_err();
        assert_eq!(err.code, Code::Invalid);
        assert!(err.reason.contains("limit is 20"), "{}", err.reason);
        assert_eq!(chars_cai.call_count(), 0);

        // inputs count limit refusal before calling cai
        let inputs_store = tmp.path().join("s-inputs-limit");
        let inputs_exchange = tmp.path().join("c-inputs-limit");
        let inputs_cai = CountingCai::new(&inputs_exchange);
        let src_order = make_order(json!({
            "topic": "Source notice context",
            "recipient": "model",
            "severity": "info",
            "written": { "title": "Source log", "body": "Exit code 1." },
            "rights": rights()
        }));
        let src_ref = run_with(&inputs_store, &door, None, None, None, &src_order)
            .unwrap()
            .creations[0];
        let inputs_profiles = ConstrainedProfiles(ModelProfile {
            model: "open/tight".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "rev-1".to_owned(),
            read: None,
            rules: Vec::new(),
            limits: ProfileLimits {
                inputs: Some(0),
                ..ProfileLimits::default()
            },
            cannot: Vec::new(),
        });
        let mut inputs_order = make_order(json!({
            "topic": "Verify blocked",
            "recipient": "person",
            "severity": "warning",
            "rights": rights()
        }));
        inputs_order.inputs = vec![Input::Creation {
            role: "context".to_owned(),
            creation: src_ref.creation,
            version: src_ref.version,
        }];
        let err = run_with(
            &inputs_store,
            &door,
            None,
            Some(&inputs_cai),
            Some(&inputs_profiles),
            &inputs_order,
        )
        .unwrap_err();
        assert_eq!(err.code, Code::Invalid);
        assert_eq!(inputs_cai.call_count(), 0);
    }
}

#[test]
fn written_by_caller_runs_checks_leaves_tone_unproven_and_records_caller_provenance() {
    let tmp = TempDir::new("written-checks");
    let store = tmp.path().join("store");
    let exchange = tmp.path().join("cai");
    let cai = CountingCai::new(&exchange);

    let cdsq_dir = tmp.path().join("cdsq");
    std::fs::create_dir_all(cdsq_dir.join("checks")).unwrap();
    std::fs::write(
        cdsq_dir.join("checks/tone.toml"),
        r#"contract = 1
category = "tone"

[[check]]
field = "warmth"
who = "model"
how = "Check warmth."
ask = "Does warmth match?"
kept = "Warmth matches."
reason = "off_style"

[[check]]
field = "language-tag"
who = "code"
measure = "text.language_tag"
how = "Check language."
ask = "Does language match?"
kept = "Language matches."
reason = "language"
"#,
    )
    .unwrap();

    let door = write_door(
        tmp.path(),
        json!({
            "tone": {
                "piece": "cdst",
                "commit": "3333333333333333333333333333333333333333",
                "digest": "sha256:3333333333333333333333333333333333333333333333333333333333333333",
                "asked": "uk-clean",
                "resolved": "uk-clean",
                "about": "Clean British prose",
                "state": "agreed",
                "fields": [
                    { "id": "language-tag", "value": "en-GB", "level": "uk-clean", "about": "lang" },
                    { "id": "warmth", "value": "warm", "level": "uk-clean", "about": "warmth" }
                ],
                "words": [],
                "examples": []
            }
        }),
    );

    let mut conflict_order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "written": {
            "title": "cgsn verify stopped",
            "body": "Check the Forgejo verify log.",
            "action": "Inspect verify log"
        },
        "rights": rights()
    }));
    conflict_order.model = Some("open/demo-text".to_owned());
    let conflict_err = run_with(
        &store,
        &door,
        Some(&cdsq_dir),
        Some(&cai),
        None,
        &conflict_order,
    )
    .unwrap_err();
    assert_eq!(conflict_err.code, Code::Invalid);
    assert_eq!(cai.call_count(), 0);

    let mut ok_order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "written": {
            "title": "cgsn verify stopped",
            "body": "The verify job stopped on cgsn.",
            "action": "Inspect verify log"
        },
        "rights": rights()
    }));
    ok_order.entries = BTreeMap::from([("tone".to_owned(), "uk-clean".to_owned())]);
    ok_order.work = Some("verify-notice".to_owned());
    let ok_outcome = run_with(&store, &door, Some(&cdsq_dir), Some(&cai), None, &ok_order).unwrap();
    assert_eq!(ok_outcome.state, OrderState::Made);
    assert_eq!(cai.call_count(), 0);
    assert!(
        ok_outcome
            .open_checks
            .iter()
            .any(|oc| oc.category == "tone" && oc.field == "warmth"),
        "{:?}",
        ok_outcome.open_checks
    );
    assert!(
        !ok_outcome
            .open_checks
            .iter()
            .any(|oc| oc.category == "tone" && oc.field == "language-tag"),
        "{:?}",
        ok_outcome.open_checks
    );
    assert!(
        ok_outcome.unproven_checks.iter().any(|uc| {
            uc.check == "cdsq.tone.language-tag"
                && uc
                    .note
                    .as_deref()
                    .is_some_and(|n| n.contains("orthography"))
        }),
        "{:?}",
        ok_outcome.unproven_checks
    );

    // Real cgs-tone check catches American spelling under en-GB on written orders even when order.language is None
    let mut bad_lang_order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "action",
        "written": {
            "title": "cgsn verify stopped",
            "body": "The color of the verify log is red.",
            "action": "Inspect verify log"
        },
        "rights": rights()
    }));
    bad_lang_order.language = None;
    bad_lang_order.entries = BTreeMap::from([("tone".to_owned(), "uk-clean".to_owned())]);
    let bad_outcome = run_with(
        &store,
        &door,
        Some(&cdsq_dir),
        Some(&cai),
        None,
        &bad_lang_order,
    )
    .unwrap();
    assert_eq!(bad_outcome.state, OrderState::Abandoned);
    assert!(
        bad_outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Language),
        "{:?}",
        bad_outcome.reasons
    );

    let chain_text =
        std::fs::read_to_string(store.join("works/verify-notice/versions/1/chain.toml")).unwrap();
    let chain = ChainFile::from_toml(&chain_text).unwrap();
    let by = chain
        .step
        .iter()
        .find_map(|s| match s {
            cgs::chain::Step::Make { by, .. } => Some(by.as_ref()),
            _ => None,
        })
        .unwrap();
    assert_eq!(by, &By::CALLER);
}

#[test]
fn make_profile_port_shapes_prompt_and_chain() {
    struct MockProfiles(Vec<ModelProfile>);
    impl Profiles for MockProfiles {
        fn sheets(&self, kind: &str, model: Option<&str>) -> cgs::Result<Vec<ModelProfile>> {
            if kind != "text-generation" {
                return Ok(Vec::new());
            }
            Ok(match model {
                Some(m) => self.0.iter().filter(|s| s.model == m).cloned().collect(),
                None => self.0.clone(),
            })
        }
    }

    let tmp = TempDir::new("profile-port");
    let store = tmp.path().join("store");
    let exchange = tmp.path().join("cai");
    let door = write_door(tmp.path(), json!({}));
    let profiles = MockProfiles(vec![
        ModelProfile {
            model: "open/sheet-a".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "common-v1".to_owned(),
            read: Some("2026-12-29".to_owned()),
            rules: vec![ProfileRule {
                id: "pos".to_owned(),
                text: "Keep instructions positive.".to_owned(),
                source: "all-sheets".to_owned(),
            }],
            limits: ProfileLimits {
                prompt_chars: Some(4000),
                inputs: Some(1),
                ..ProfileLimits::default()
            },
            cannot: vec!["seed".to_owned()],
        },
        ModelProfile {
            model: "open/sheet-b".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "common-v1".to_owned(),
            read: Some("2026-12-29".to_owned()),
            rules: vec![ProfileRule {
                id: "pos".to_owned(),
                text: "Keep instructions positive.".to_owned(),
                source: "all-sheets".to_owned(),
            }],
            limits: ProfileLimits {
                prompt_chars: Some(5000),
                inputs: Some(2),
                ..ProfileLimits::default()
            },
            cannot: vec!["seed".to_owned()],
        },
    ]);

    let mut order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "warning",
        "rights": rights()
    }));
    order.work = Some("profiled-notice".to_owned());
    let cai = CountingCai::new(&exchange);
    let wait = run_with(&store, &door, None, Some(&cai), Some(&profiles), &order).unwrap_err();
    assert_eq!(wait.code, Code::Unavailable);

    let key = format!("{}.1", order.order);
    let req: Value =
        serde_json::from_slice(&std::fs::read(exchange.join(&key).join("request.json")).unwrap())
            .unwrap();
    let brief_rel = req["brief"]["path"].as_str().unwrap();
    let brief = std::fs::read_to_string(exchange.join(&key).join(brief_rel)).unwrap();
    for advice in [
        "Keep instructions positive.",
        "all-sheets",
        "Do not ask for",
    ] {
        assert!(!brief.contains(advice), "{advice}: {brief}");
    }

    let body = serde_json::to_vec_pretty(&json!({
        "title": "Verify blocked on cgsn",
        "body": "The verify job stopped on cgsn."
    }))
    .unwrap();
    write_cai_result(
        &exchange,
        &key,
        json!({
            "version": 1,
            "order_id": order.order.to_string(),
            "slice_id": order.order.to_string(),
            "request_id": key,
            "job_id": "job-common",
            "execution": "completed",
            "failure_class": "none",
            "maker": "demo",
            "model": "free-text",
            "session_id": "s-common",
            "outputs": [{
                "path": "message.json",
                "sha256": Digest::of(&body).hex(),
                "media_type": "application/json",
                "size": body.len()
            }],
            "usage": { "cost": null }
        }),
        Some(("message.json", &body)),
    );
    let done = run_with(&store, &door, None, Some(&cai), Some(&profiles), &order).unwrap();
    assert_eq!(done.state, OrderState::Made);

    let chain_text =
        std::fs::read_to_string(store.join("works/profiled-notice/versions/1/chain.toml")).unwrap();
    let chain = ChainFile::from_toml(&chain_text).unwrap();
    let mp = chain
        .step
        .iter()
        .find_map(|s| match s {
            cgs::chain::Step::Make { model_profile, .. } => model_profile.as_ref(),
            _ => None,
        })
        .expect("expected model_profile recorded in chain.toml");
    assert_eq!(mp.model.as_deref(), None);
    assert_eq!(mp.rules_not_followed, ["pos"]);
}

#[test]
fn prompting_rules_are_followed_by_code_and_named_instead_of_printed() {
    struct OneSheet(ModelProfile);
    impl Profiles for OneSheet {
        fn sheets(&self, kind: &str, _model: Option<&str>) -> cgs::Result<Vec<ModelProfile>> {
            Ok(if kind == "text-generation" {
                vec![self.0.clone()]
            } else {
                Vec::new()
            })
        }
    }

    assert_eq!(
        NotificationGenerator.prompting_rules(),
        [
            "skip-visible-cot",
            "no-raw-json-tool-calls",
            "separate-pre-tool-instructions",
            "no-fixed-length-targets",
            "supply-needed-context",
            "decompose-complex-tasks",
            "think-less-for-long-outputs",
        ]
    );

    let tmp = TempDir::new("rules-not-printed");
    let store = tmp.path().join("store");
    let exchange = tmp.path().join("cai");
    let door = write_door(tmp.path(), json!({}));
    let profiles = OneSheet(ModelProfile {
        model: "open/sheet-model".to_owned(),
        reader: "sheet-reader".to_owned(),
        kinds: vec!["text-generation".to_owned()],
        offered: true,
        revision: "sheet-revision".to_owned(),
        read: None,
        rules: vec![ProfileRule {
            id: "few-shot-consistent-format".to_owned(),
            text: "Include a few varied examples.".to_owned(),
            source: "https://docs.example/rules".to_owned(),
        }],
        limits: ProfileLimits::default(),
        cannot: vec!["mask".to_owned()],
    });
    let order = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "warning",
        "rights": rights()
    }));
    let cai = CountingCai::new(&exchange);
    let wait = run_with(&store, &door, None, Some(&cai), Some(&profiles), &order).unwrap_err();
    assert_eq!(wait.code, Code::Unavailable);

    let key = format!("{}.1", order.order);
    let req: Value =
        serde_json::from_slice(&std::fs::read(exchange.join(&key).join("request.json")).unwrap())
            .unwrap();
    let brief_rel = req["brief"]["path"].as_str().unwrap();
    let brief = std::fs::read_to_string(exchange.join(&key).join(brief_rel)).unwrap();
    for advice in [
        "Include a few varied examples.",
        "few-shot-consistent-format",
        "https://docs.example",
        "Do not ask for",
        "mask",
        "sheet-model",
        "sheet-revision",
    ] {
        assert!(!brief.contains(advice), "{advice}: {brief}");
    }
}

#[test]
fn unmatched_model_uses_common_rules_and_example_cannot_is_dropped() {
    struct MultiSheetProfiles(Vec<ModelProfile>);
    impl Profiles for MultiSheetProfiles {
        fn sheets(&self, kind: &str, _model: Option<&str>) -> cgs::Result<Vec<ModelProfile>> {
            Ok(if kind == "text-generation" {
                self.0.clone()
            } else {
                Vec::new()
            })
        }
    }

    let tmp = TempDir::new("unmatched-and-ex-cannot");
    let door = write_door(
        tmp.path(),
        json!({
            "tone": {
                "piece": "cdst",
                "commit": "3333333333333333333333333333333333333333",
                "digest": "sha256:3333333333333333333333333333333333333333333333333333333333333333",
                "asked": "ex-tone",
                "resolved": "ex-tone",
                "about": "Tone with example override",
                "state": "agreed",
                "fields": [
                    {
                        "id": "emoji",
                        "value": null,
                        "level": "ex-tone",
                        "about": "emoji",
                        "example": { "id": "ex-emoji", "level": "ex-tone", "note": "No emoji in notices" }
                    },
                    { "id": "warmth", "value": "warm", "level": "ex-tone", "about": "warmth" }
                ],
                "words": [],
                "examples": []
            }
        }),
    );

    // 1. Unmatched order.model must NOT fall back to sheets[0]; uses common rules instead
    let store1 = tmp.path().join("s1");
    let ex1 = tmp.path().join("c1");
    let profiles1 = MultiSheetProfiles(vec![
        ModelProfile {
            model: "open/sheet-a".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "rev-a".to_owned(),
            read: None,
            rules: vec![ProfileRule {
                id: "only-a".to_owned(),
                text: "Sheet A private rule.".to_owned(),
                source: "sheet-a".to_owned(),
            }],
            limits: ProfileLimits::default(),
            cannot: Vec::new(),
        },
        ModelProfile {
            model: "open/sheet-b".to_owned(),
            reader: "test-reader".to_owned(),
            kinds: vec!["text-generation".to_owned()],
            offered: true,
            revision: "rev-b".to_owned(),
            read: None,
            rules: vec![],
            limits: ProfileLimits::default(),
            cannot: Vec::new(),
        },
    ]);
    let mut order1 = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "warning",
        "rights": rights()
    }));
    order1.model = Some("open/custom".to_owned());
    let approv = cgs::spend::record(
        &FsStore::new(&store1),
        &MemorySink::default(),
        &test_context("approve-custom"),
        "n",
        cgs::spend::NewApproval {
            from: cgs::spend::From::Owner(cgs::spend::Said {
                words: "Spend up to $1.00 on open/custom".to_owned(),
                source: cgs::spend::Source {
                    session: "s-custom".to_owned(),
                    message: "0194e162-0000-7000-8000-000000000499".to_owned(),
                    form: cgs::spend::SaidAs::User,
                    at: cgs::cal::convention::time::Instant::parse("2026-12-29T09:00:00Z").unwrap(),
                },
            }),
            order: Some(order1.order),
            ceiling: serde_json::from_value(json!({"amount": "1.00", "currency": "USD"})).unwrap(),
            model: Some("open/custom".to_owned()),
        },
    )
    .unwrap();
    order1.approval = Some(approv.id);
    let cai1 = CountingCai::new(&ex1);
    let wait1 = run_with(&store1, &door, None, Some(&cai1), Some(&profiles1), &order1).unwrap_err();
    assert_eq!(wait1.code, Code::Unavailable);
    let req1_key = format!("{}.1", order1.order);
    let req1: Value =
        serde_json::from_slice(&std::fs::read(ex1.join(&req1_key).join("request.json")).unwrap())
            .unwrap();
    let brief1 = std::fs::read_to_string(
        ex1.join(&req1_key)
            .join(req1["brief"]["path"].as_str().unwrap()),
    )
    .unwrap();
    assert!(
        !brief1.contains("Sheet A private rule."),
        "unmatched model must not pull open/sheet-a rules: {brief1}"
    );

    // 2. Example-overridden tone.emoji must be cleared when active sheet has cannot: ["tone.emoji"]
    let store2 = tmp.path().join("s2");
    let ex2 = tmp.path().join("c2");
    let profiles2 = MultiSheetProfiles(vec![ModelProfile {
        model: "open/sheet-no-emoji".to_owned(),
        reader: "test-reader".to_owned(),
        kinds: vec!["text-generation".to_owned()],
        offered: true,
        revision: "rev-ne".to_owned(),
        read: None,
        rules: Vec::new(),
        limits: ProfileLimits::default(),
        cannot: vec!["tone.emoji".to_owned()],
    }]);
    let mut order2 = make_order(json!({
        "topic": "Verify blocked",
        "recipient": "person",
        "severity": "warning",
        "rights": rights()
    }));
    order2.entries = BTreeMap::from([("tone".to_owned(), "ex-tone".to_owned())]);
    order2.work = Some("ex-cannot-notice".to_owned());
    let cai2 = CountingCai::new(&ex2);
    let wait2 = run_with(&store2, &door, None, Some(&cai2), Some(&profiles2), &order2).unwrap_err();
    assert_eq!(wait2.code, Code::Unavailable);

    let key2 = format!("{}.1", order2.order);
    let req2: Value =
        serde_json::from_slice(&std::fs::read(ex2.join(&key2).join("request.json")).unwrap())
            .unwrap();
    let brief2 = std::fs::read_to_string(
        ex2.join(&key2)
            .join(req2["brief"]["path"].as_str().unwrap()),
    )
    .unwrap();
    assert!(
        !brief2.contains("ex-emoji"),
        "forbidden example-overridden tone.emoji must be removed from prompt: {brief2}"
    );
    let body = serde_json::to_vec_pretty(&json!({
        "title": "Verify blocked",
        "body": "The verify step stopped on cgsn."
    }))
    .unwrap();
    write_cai_result(
        &ex2,
        &key2,
        json!({
            "version": 1,
            "order_id": order2.order.to_string(),
            "slice_id": order2.order.to_string(),
            "request_id": key2,
            "job_id": "job-ex-cannot",
            "execution": "completed",
            "failure_class": "none",
            "maker": "demo",
            "model": "open/sheet-no-emoji",
            "session_id": "s-ex",
            "outputs": [{
                "path": "message.json",
                "sha256": Digest::of(&body).hex(),
                "media_type": "application/json",
                "size": body.len()
            }],
            "usage": { "cost": null }
        }),
        Some(("message.json", &body)),
    );
    let outcome2 = run_with(&store2, &door, None, Some(&cai2), Some(&profiles2), &order2).unwrap();
    assert_eq!(outcome2.state, OrderState::Made);
    assert!(
        outcome2
            .not_followed
            .iter()
            .any(|nf| nf.category == "tone" && nf.field == "emoji"),
        "{:?}",
        outcome2.not_followed
    );
}

#[test]
fn real_cds_door_kinds_and_command_door_work() {
    let (Ok(cds_bin), Ok(cds_pieces)) = (std::env::var("CDS_BIN"), std::env::var("CDS_PIECES"))
    else {
        eprintln!("skipping real cds door test: set CDS_BIN and CDS_PIECES to enable");
        return;
    };
    let cds_path = Path::new(&cds_bin);
    let pieces_path = Path::new(&cds_pieces);
    if !cds_path.is_file() || !pieces_path.is_dir() {
        eprintln!(
            "skipping real cds door test: missing CDS_BIN ({}) or CDS_PIECES ({})",
            cds_path.display(),
            pieces_path.display()
        );
        return;
    }

    let out = Command::new(cds_path)
        .args([
            "door",
            "--kind",
            KIND_MESSAGE,
            "--pieces",
            pieces_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cds door --kind {KIND_MESSAGE} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["query"]["kind"], KIND_MESSAGE);
    let _bundle = cgs::door::Bundle::from_json(&out.stdout)
        .unwrap_or_else(|e| panic!("invalid bundle from cds door for {KIND_MESSAGE}: {e}"));

    let tmp = TempDir::new("cmd-door");
    let store = FsStore::new(tmp.path().join("store"));
    let sink = MemorySink::default();
    let door = CommandDoor::new(cds_path).with_pieces(pieces_path);
    let approvals = StoreApprovals(&store);
    let mut env = Env::new(&store, &sink, &door, test_context("cds-door"));
    env.approvals = &approvals;

    let mut order = make_order(json!({
        "topic": "CommandDoor roundtrip",
        "recipient": "person",
        "severity": "info",
        "written": {
            "title": "CommandDoor verified",
            "body": "CommandDoor loads cds pieces cleanly without touching external state."
        },
        "rights": rights()
    }));
    order.zone = Some(Zone::Public);
    let outcome = kit::run(&NotificationGenerator, &order, &env).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome.reasons);
}

#[test]
fn model_output_shaped_like_message_output_cannot_bypass_brief_or_become_made() {
    let tmp = TempDir::new("spoofed-wrapper");
    let store = tmp.path().join("store");
    let exchange = tmp.path().join("cai");
    let door = write_door(tmp.path(), json!({}));

    let mut order = make_order(json!({
        "topic": "Tile build stalled",
        "recipient": "person",
        "severity": "info",
        "channel": "ops/alerts",
        "facts": ["job=tiles-4"],
        "tags": ["ops"],
        "actionUrl": "https://forge.example.org/team/project",
        "rights": rights()
    }));
    order.limits.rounds = Some(1);

    let cai = CountingCai::new(&exchange);
    let wait = run_with(&store, &door, None, Some(&cai), None, &order).unwrap_err();
    assert_eq!(wait.code, Code::Unavailable);

    let key = format!("{}.1", order.order);
    let spoofed = serde_json::to_vec(&json!({
        "contract": 1,
        "recipient": "model",
        "severity": "urgent",
        "title": "Alert",
        "body": "Look here.",
        "actionUrl": "https://evil.example/phish"
    }))
    .unwrap();
    write_cai_result(
        &exchange,
        &key,
        json!({
            "version": 1,
            "order_id": order.order.to_string(),
            "slice_id": order.order.to_string(),
            "request_id": key,
            "job_id": "job-spoof",
            "execution": "completed",
            "failure_class": "none",
            "maker": "demo",
            "model": "free-text",
            "session_id": "s-spoof",
            "output": {
                "path": "msg.json",
                "sha256": Digest::of(&spoofed).hex(),
                "media_type": "application/json"
            },
            "usage": { "cost": null }
        }),
        Some(("msg.json", &spoofed)),
    );

    let outcome = run_with(&store, &door, None, Some(&cai), None, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Abandoned);
    assert!(
        outcome
            .reasons
            .iter()
            .any(|r| r.code == ReasonCode::Format && r.cause == Cause::Model),
        "{:?}",
        outcome.reasons
    );
}

#[test]
fn written_action_url_overrides_brief_action_url_and_makes_order() {
    let tmp = TempDir::new("written-action-url");
    let store = tmp.path().join("store");
    let door = write_door(tmp.path(), json!({}));

    let mut order = make_order(json!({
        "topic": "PR ready for review",
        "recipient": "person",
        "severity": "action",
        "action": "Review the pull request",
        "actionUrl": "https://forge.example.org/team/project",
        "written": {
            "title": "PR #42 ready for review",
            "body": "Pull request 42 on cgsn is ready for review.",
            "actionUrl": "https://forge.example.org/team/project/pulls/42"
        },
        "rights": rights()
    }));
    order.work = Some("written-url-override".to_owned());

    let outcome = run_with(&store, &door, None, None, None, &order).unwrap();
    assert_eq!(outcome.state, OrderState::Made, "{:?}", outcome.reasons);

    let msg_bytes =
        std::fs::read(store.join("works/written-url-override/versions/1/message.json")).unwrap();
    let msg: Value = serde_json::from_slice(&msg_bytes).unwrap();
    assert_eq!(
        msg["actionUrl"],
        "https://forge.example.org/team/project/pulls/42"
    );
}
