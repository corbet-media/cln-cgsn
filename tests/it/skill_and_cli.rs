use std::path::Path;
use std::process::Command;

use cgs::descriptions::Uses;
use cgs::kit::Generator;
use cgs::store::OrderState;
use cgsn::brief::{self, KIND_MESSAGE};
use cgsn::generator::{MISTAKES_MD, NotificationGenerator, USES_TOML};
use serde_json::{Map, Value};

use crate::cai_and_run::run_with;
use crate::common::{TempDir, make_order};

fn extract_json_fences(md: &str) -> Vec<Value> {
    let mut blocks = Vec::new();
    let mut in_json = false;
    let mut buf = String::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if !in_json && trimmed == "```json" {
            in_json = true;
            buf.clear();
            continue;
        }
        if in_json && trimmed == "```" {
            in_json = false;
            let val: Value = serde_json::from_str(&buf)
                .unwrap_or_else(|e| panic!("invalid JSON example in skill/README.md: {e}\n{buf}"));
            blocks.push(val);
            continue;
        }
        if in_json {
            buf.push_str(line);
            buf.push('\n');
        }
    }
    blocks
}

#[test]
fn declaration_uses_and_mistakes_conform_to_layout() {
    let decl = NotificationGenerator.declaration();
    decl.check().unwrap();
    assert_eq!(decl.letter, "n");
    assert_eq!(decl.kinds.len(), 1);
    assert_eq!(decl.kinds[0].kind, KIND_MESSAGE);

    let uses = Uses::from_toml(USES_TOML).unwrap();
    assert_eq!(uses.category["brand"].len(), 6);
    assert_eq!(uses.category["tone"].len(), 31);
    assert!(!uses.category["tone"].contains_key("line-syllables"));
    assert!(!uses.category["tone"].contains_key("rhyme"));
    assert!(!uses.category["brand"].contains_key("accent"));

    let entries: Vec<&str> = MISTAKES_MD.split("\n## ").skip(1).collect();
    assert!(
        entries.len() >= 5,
        "expected notification mistakes catalogue"
    );
    for entry in entries {
        assert!(entry.contains("**what goes wrong**"), "{entry}");
        assert!(entry.contains("**how to spot it**"), "{entry}");
        assert!(entry.contains("**what to do**"), "{entry}");
    }

    let skill_md = include_str!("../../skill/README.md");
    let skill_lines = skill_md.lines().count();
    assert!(
        skill_lines <= 120,
        "skill/README.md should fit <= 2 pages ({skill_lines} lines)"
    );
}

#[test]
fn skill_examples_validate_and_caller_written_examples_run() {
    let skill_md = include_str!("../../skill/README.md");
    let examples = extract_json_fences(skill_md);
    assert_eq!(
        examples.len(),
        2,
        "expected two JSON examples in skill/README.md"
    );

    let tmp = TempDir::new("skill-examples");
    let door = Path::new("tests/it/fixtures/door.json");

    for (idx, val) in examples.into_iter().enumerate() {
        let map: &Map<String, Value> = val
            .as_object()
            .unwrap_or_else(|| panic!("example {idx} is not a JSON object"));
        brief::validate(KIND_MESSAGE, map).unwrap_or_else(|e| panic!("example {idx} invalid: {e}"));

        let schema = brief::schema_for(KIND_MESSAGE).unwrap();
        let validator = jsonschema::validator_for(&schema).unwrap();
        assert!(
            validator.is_valid(&val),
            "schema {KIND_MESSAGE} rejected skill/README.md example {idx}"
        );

        if map.get("written").is_some_and(|w| !w.is_null()) {
            let store = tmp.path().join(format!("store-{idx}"));
            let order = make_order(val);
            let outcome = run_with(&store, door, None, None, None, &order).unwrap();
            assert_eq!(
                outcome.state,
                OrderState::Made,
                "caller-written skill example {idx} failed: {:?}",
                outcome.reasons
            );
        }
    }
}

#[test]
fn cli_declaration_and_schema_check_work() {
    let bin = env!("CARGO_BIN_EXE_cgsn");
    let decl = Command::new(bin).arg("declaration").output().unwrap();
    assert!(
        decl.status.success(),
        "{}",
        String::from_utf8_lossy(&decl.stderr)
    );
    let val: Value = serde_json::from_slice(&decl.stdout).unwrap();
    assert_eq!(val["letter"], "n");

    let schema_chk = Command::new(bin)
        .args(["schema", "--check"])
        .output()
        .unwrap();
    assert!(
        schema_chk.status.success(),
        "{}",
        String::from_utf8_lossy(&schema_chk.stderr)
    );

    // The CI files are the repository's own: a copy without them has no manifest to hold.
    if let Ok(ccid_bytes) = std::fs::read(".ci/ccid.toml") {
        let digest = cgs::noun::Digest::of(&ccid_bytes);
        let expected_sha = digest.hex();
        let jobs: Value = serde_json::from_slice(&std::fs::read(".ci/jobs.json").unwrap()).unwrap();
        assert_eq!(jobs["manifest_sha256"], expected_sha);
    }
}

#[test]
fn cli_version_flags_reach_run_generator() {
    assert!(cgs::cli::is_generator_command("run"));
    assert!(cgs::cli::is_generator_command("declaration"));
    assert!(cgs::cli::is_generator_command("--version"));
    assert!(cgs::cli::is_generator_command("-V"));
    assert!(!cgs::cli::is_generator_command("info"));

    let bin = env!("CARGO_BIN_EXE_cgsn");
    for flag in ["--version", "-V"] {
        let out = Command::new(bin).arg(flag).output().unwrap();
        assert!(
            out.status.success(),
            "cgsn {flag} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.stderr.is_empty(), "unexpected stderr for {flag}");
        let stdout = String::from_utf8(out.stdout).unwrap();
        assert!(
            stdout.starts_with(&format!("cgsn {}", env!("CARGO_PKG_VERSION"))),
            "unexpected {flag} output: {stdout:?}"
        );

        let (mut direct_out, mut direct_err) = (Vec::new(), Vec::new());
        let code = cgs::cli::run_generator(
            &NotificationGenerator,
            &[flag.to_owned()],
            &mut direct_out,
            &mut direct_err,
        );
        assert_eq!(code, 0);
        assert!(direct_err.is_empty());
        assert_eq!(String::from_utf8(direct_out).unwrap(), stdout);
    }

    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    let help_err = String::from_utf8(help.stderr).unwrap();
    assert!(help_err.contains("--version | -V"), "{help_err}");

    let reasons = Command::new(bin).arg("reasons").output().unwrap();
    assert!(
        reasons.status.success(),
        "cgsn reasons failed: {}",
        String::from_utf8_lossy(&reasons.stderr)
    );
    let reasons_val: Value = serde_json::from_slice(&reasons.stdout).unwrap();
    assert!(reasons_val.get("codes").is_some(), "{reasons_val}");

    let extra_ver = Command::new(bin)
        .args(["--version", "extra"])
        .output()
        .unwrap();
    assert_eq!(extra_ver.status.code(), Some(2));
    let extra_err = String::from_utf8(extra_ver.stderr).unwrap();
    assert!(extra_err.contains("declaration"), "{extra_err}");

    let root_unknown = Command::new(bin).arg("convert").output().unwrap();
    assert_eq!(root_unknown.status.code(), Some(2));
    let root_err = String::from_utf8(root_unknown.stderr).unwrap();
    assert!(root_err.contains("cgs propose"), "{root_err}");
}
