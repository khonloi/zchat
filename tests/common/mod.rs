//! Shared sanitized fixture loaders and builder helpers for integration tests.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;
use zalo_rust::chat::{ChatMessage, Thread};
use zalo_rust::message_model::WireMessageRef;
use zalo_rust::session::Session;
use zalo_rust::store::{MessageStore, StoredMessage, StoredThread};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Create an isolated temporary directory path under the OS temp dir (and create it).
pub fn unique_temp_dir(prefix: &str) -> PathBuf {
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "ctdozlite_test_{prefix}_{}_{}_{}",
        std::process::id(),
        seq,
        nanos
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create test temp dir");
    dir
}

/// Open an isolated in-memory [`MessageStore`] with full migrations applied.
pub fn memory_store() -> MessageStore {
    MessageStore::open(":memory:").expect("open in-memory store")
}

/// Read and parse a JSON fixture from `tests/fixtures/<name>`.
pub fn load_json_fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name);
    let raw = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()));
    serde_json::from_str(&raw)
        .unwrap_or_else(|e| panic!("failed to parse JSON fixture {}: {e}", path.display()))
}

/// Build a sanitized fake [`Session`] for pure unit/protocol tests (no real secrets).
pub fn dummy_session() -> Session {
    let mut s = Session::new(false, false, false).expect("new session");
    s.imei = "00000000-0000-4000-8000-000000000000".to_string();
    s.zpw_sek = Some("MDEyMzQ1Njc4OWFiY2RlZjAxMjM0NTY3ODlhYmNkZWY=".to_string());
    s
}

/// Build a synthetic [`ChatMessage`] with sensible defaults.
pub fn sample_message(id: &str, sender: &str, text: &str, ts: i64, is_self: bool) -> ChatMessage {
    ChatMessage {
        id: id.to_string(),
        client_message_id: format!("cli-{id}"),
        sender: sender.to_string(),
        text: text.to_string(),
        time: "12:00".to_string(),
        ts,
        is_outgoing: is_self,
        ..Default::default()
    }
}

/// Build a synthetic [`Thread`] containing `messages`.
pub fn sample_thread(id: &str, name: &str, is_group: bool, messages: Vec<ChatMessage>) -> Thread {
    let preview = messages.last().map(|m| m.text.clone()).unwrap_or_default();
    Thread {
        id: id.to_string(),
        name: name.to_string(),
        preview,
        is_group,
        messages,
        ..Default::default()
    }
}

/// Build a [`ChatMessage`] wrapping a wire `original_type` and JSON `content` payload.
pub fn sample_wire_message(id: &str, original_type: &str, content: Value) -> ChatMessage {
    let mut fields = BTreeMap::new();
    fields.insert("content".to_string(), content);
    ChatMessage {
        id: id.to_string(),
        wire_ref: WireMessageRef {
            original_type: Some(Value::String(original_type.to_string())),
            fields,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Build a synthetic [`StoredThread`].
pub fn stored_thread(id: &str, name: &str, is_group: bool) -> StoredThread {
    StoredThread {
        thread_id: id.to_string(),
        name: name.to_string(),
        is_group,
        ..Default::default()
    }
}

/// Build a synthetic [`StoredMessage`].
pub fn stored_message(
    id: &str,
    thread_id: &str,
    sender: &str,
    text: &str,
    ts: i64,
) -> StoredMessage {
    StoredMessage {
        msg_id: id.to_string(),
        thread_id: thread_id.to_string(),
        sender_id: "user-2002".to_string(),
        sender_name: sender.to_string(),
        text: text.to_string(),
        msg_type: "webchat".to_string(),
        ts,
        is_outgoing: false,
        raw_json: String::new(),
    }
}
