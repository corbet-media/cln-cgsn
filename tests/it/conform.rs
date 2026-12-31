use std::path::Path;
use std::process::Command;

use cgs::middle::conform::{GeneratorRun, conform_generator};

#[test]
fn conform_generator_passes_eight_to_twelve_ordinary_orders() {
    let bin = env!("CARGO_BIN_EXE_cgsn");
    let orders_dir = Path::new("orders");
    let door_path = Path::new("tests/it/fixtures/door.json");

    let count = std::fs::read_dir(orders_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .count();
    assert!(
        (8..=12).contains(&count),
        "expected 8..=12 ordinary orders in orders/, found {count}"
    );

    let findings = conform_generator(&GeneratorRun {
        program: Path::new(bin),
        orders: orders_dir,
        door: door_path,
        pieces: None,
        clients: None,
        campaigns: None,
        routes: None,
        cai: None,
        tools: None,
    })
    .unwrap();
    assert!(
        findings.is_empty(),
        "cgs conform --generator findings: {findings:#?}"
    );

    let out = Command::new(bin)
        .args([
            "conform",
            "--generator",
            bin,
            "--door",
            door_path.to_str().unwrap(),
            orders_dir.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cgsn conform failed:\n{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
