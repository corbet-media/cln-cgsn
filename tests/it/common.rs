#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cgs::cal::convention::agent::{Context, IdempotencyKey};
use cgs::cal::convention::envelope::{Actor, Cause, EnvelopeId};
use cgs::cal::convention::external::External;
use cgs::noun::{Order, OrderId, Zone};
use serde_json::{Value, json};

static SEQ: AtomicU64 = AtomicU64::new(0);

pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Self {
        loop {
            let n = SEQ.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("cgsn-it-{prefix}-{}-{n}", std::process::id()));
            if std::fs::create_dir(&path).is_ok() {
                return Self { path };
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

pub fn test_context(tag: &str) -> Context {
    let nonce = EnvelopeId::mint().unwrap();
    Context {
        actor: Actor::rule("cgs.n.test"),
        cause: Cause::Outside(External::new("test", tag, &nonce.to_string()).unwrap()),
        run: None,
        key: IdempotencyKey::new(&format!("test/{tag}/{nonce}")).unwrap(),
    }
}

pub fn write_door(dir: &Path, entries: Value) -> PathBuf {
    let path = dir.join("door.json");
    let bundle = json!({
        "contract": 1,
        "query": { "kind": "notification.message" },
        "loading": { "piece": "cdsa", "commit": "1111111111111111111111111111111111111111" },
        "layers": [
            { "kind": "own", "source": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "kind": "own", "source": "cdst", "commit": "3333333333333333333333333333333333333333" }
        ],
        "pieces": [
            { "piece": "cdsb", "commit": "2222222222222222222222222222222222222222" },
            { "piece": "cdst", "commit": "3333333333333333333333333333333333333333" }
        ],
        "rules": {},
        "provenance": {},
        "entries": entries
    });
    std::fs::write(&path, serde_json::to_vec_pretty(&bundle).unwrap()).unwrap();
    path
}

pub fn make_order(brief: Value) -> Order {
    let order_id = OrderId::mint().unwrap();
    serde_json::from_value(json!({
        "contract": 1,
        "order": order_id,
        "kind": "notification.message",
        "language": "en-GB",
        "brief": brief,
        "zone": Zone::Private,
        "requestedAt": "2026-12-29T10:00:00Z[UTC]"
    }))
    .unwrap()
}

pub fn rights() -> Value {
    json!({
        "holder": "House",
        "license": "CC-BY-4.0",
        "territories": ["001"],
        "audience": "owner"
    })
}
