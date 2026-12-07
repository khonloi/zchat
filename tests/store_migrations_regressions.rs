use rusqlite::{params, Connection};
use std::time::{SystemTime, UNIX_EPOCH};
use zalo_rust::store::{
    open_configured_connection, MessageStore, StoredMessage, StoredThread, CURRENT_SCHEMA_VERSION,
};

fn unique_temp_db(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "ctdozlite_test_{tag}_{}_{}.db",
        std::process::id(),
        nanos
    ))
}

#[test]
fn open_configured_connection_enables_wal_normal_fk_and_busy_timeout() {
    let path = unique_temp_db("pragmas");
    let path_str = path.to_string_lossy().to_string();
    {
        let conn = open_configured_connection(&path_str).unwrap();
        let jm: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(jm.to_ascii_lowercase(), "wal");
        let sync_mode: i64 = conn
            .query_row("PRAGMA synchronous", [], |r| r.get(0))
            .unwrap();
        assert_eq!(sync_mode, 1);
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        let bt: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
            .unwrap();
        assert_eq!(bt, 5000);
    }
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{path_str}-wal"));
    let _ = std::fs::remove_file(format!("{path_str}-shm"));
}

#[test]
fn open_rejects_newer_database_version_as_downgrade_guard() {
    let path = unique_temp_db("downgrade");
    let path_str = path.to_string_lossy().to_string();
    {
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION + 5)
            .unwrap();
    }
    let err = MessageStore::open(&path_str)
        .err()
        .expect("future user_version must fail")
        .to_string();
    assert!(
        err.contains("mới hơn"),
        "expected downgrade error message, got: {err}"
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn open_migrates_legacy_v0_database_atomically_to_current_version() {
    let path = unique_temp_db("migrate_v0");
    let path_str = path.to_string_lossy().to_string();
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE messages (
                msg_id TEXT PRIMARY KEY,
                thread_id TEXT NOT NULL,
                sender_id TEXT,
                sender_name TEXT,
                text TEXT,
                msg_type TEXT,
                ts INTEGER,
                is_outgoing INTEGER,
                raw_json TEXT
            );
            CREATE TABLE threads (
                thread_id TEXT PRIMARY KEY,
                name TEXT,
                is_group INTEGER,
                last_ts INTEGER
            );
            INSERT INTO threads (thread_id, name, is_group, last_ts) VALUES ('t1', 'Alice', 0, 100);
            INSERT INTO messages (msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json)
            VALUES ('m_ghost', 't1', 'u1', 'Alice', 'sendBubbleMessage', 'webchat', 90, 0, '');
            INSERT INTO messages (msg_id, thread_id, sender_id, sender_name, text, msg_type, ts, is_outgoing, raw_json)
            VALUES ('m_real', 't1', 'u1', 'Alice', 'Xin chào trigram search', 'webchat', 100, 0, '');",
        )
        .unwrap();
    }

    let store = MessageStore::open(&path_str).unwrap();
    let ver: i64 = store
        .conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ver, CURRENT_SCHEMA_VERSION);

    let msgs = store.messages_for("t1", 10).unwrap();
    assert_eq!(msgs.len(), 1);
    assert_eq!(msgs[0].msg_id, "m_real");

    let threads = store.all_threads().unwrap();
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].name, "Alice");

    let hits = store.search_messages("trigram", 10).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].msg_id, "m_real");

    let short_hits = store.search_messages("Xi", 10).unwrap();
    assert_eq!(short_hits.len(), 1);

    let idx_exists: i64 = store
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_script_logs_thread_id'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(idx_exists, 1);

    drop(store);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{path_str}-wal"));
    let _ = std::fs::remove_file(format!("{path_str}-shm"));
}

#[test]
fn delete_message_only_removes_matching_msg_id_not_same_timestamp_sibling() {
    let mut store = MessageStore::open(":memory:").unwrap();
    let msg_a = StoredMessage {
        msg_id: "m_a".into(),
        thread_id: "t1".into(),
        sender_id: "u1".into(),
        sender_name: "A".into(),
        text: "first".into(),
        msg_type: "webchat".into(),
        ts: 1700000000000,
        is_outgoing: false,
        raw_json: String::new(),
    };
    let msg_b = StoredMessage {
        msg_id: "m_b".into(),
        ..msg_a.clone()
    };
    store.upsert_message(&msg_a).unwrap();
    store.upsert_message(&msg_b).unwrap();

    assert!(store.delete_message("t1", "", msg_a.ts).is_err());
    store.delete_message("t1", "m_a", msg_a.ts).unwrap();

    let remaining = store.messages_for("t1", 10).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].msg_id, "m_b");
}

#[test]
fn delete_thread_cleans_all_thread_tables_atomically_and_preserves_others() {
    let mut store = MessageStore::open(":memory:").unwrap();
    for tid in ["t_del", "t_keep"] {
        store
            .upsert_thread_with_vanish_intent(
                &StoredThread {
                    thread_id: tid.into(),
                    name: tid.into(),
                    is_group: true,
                    last_ts: 100,
                    vanish_duration_sec: 60,
                    vanish_started_at_sec: 100,
                    last_read_msg_id: "1".into(),
                },
                true,
            )
            .unwrap();
        store
            .upsert_message(&StoredMessage {
                msg_id: format!("msg_{tid}"),
                thread_id: tid.into(),
                sender_id: "u1".into(),
                sender_name: "U".into(),
                text: "hi".into(),
                msg_type: "webchat".into(),
                ts: 100,
                is_outgoing: false,
                raw_json: String::new(),
            })
            .unwrap();
        store.set_group_note(tid, "note", 100).unwrap();
        store.add_group_watch(tid, "kw").unwrap();
        store
            .save_message_item(&format!("msg_{tid}"), tid, 100)
            .unwrap();
        store.set_draft(tid, "draft", "", 100).unwrap();
        let future = zalo_rust::login::unix_now() + 3600;
        store
            .add_reminder(tid, &format!("msg_{tid}"), future, "prev", future - 10)
            .unwrap();
        store
            .save_message_edit(&format!("msg_{tid}"), tid, "old", 100)
            .unwrap();
        store
            .save_thread_script(tid, "s1", "log(\"x\")", "manual", "", true)
            .unwrap();
        store.thread_kv_set(tid, "k", "\"v\"").unwrap();
        store.push_script_log(tid, "s1", "info", "ok").unwrap();
        store
            .conn
            .execute(
                "INSERT INTO bridge_files (msg_id, thread_id) VALUES (?1, ?2)",
                params![format!("bf_{tid}"), tid],
            )
            .unwrap();
    }

    store.delete_thread("t_del").unwrap();

    for table in [
        "messages",
        "threads",
        "thread_vanish",
        "group_notes",
        "group_watch",
        "saved_items",
        "drafts",
        "message_reminders",
        "message_edits",
        "thread_scripts",
        "thread_data",
        "thread_script_logs",
        "bridge_files",
    ] {
        let del_cnt: i64 = store
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE thread_id = 't_del'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(del_cnt, 0, "table {table} still had rows for t_del");

        let keep_cnt: i64 = store
            .conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE thread_id = 't_keep'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(keep_cnt, 1, "table {table} lost rows for t_keep");
    }
}

#[test]
fn chunked_in_queries_and_due_filters_and_bridge_prune() {
    let mut store = MessageStore::open(":memory:").unwrap();
    store
        .save_thread_script("t1100", "big", "log(\"ok\")", "on_interval:60", "", true)
        .unwrap();
    let ids: Vec<String> = (0..1200).map(|i| format!("t{i}")).collect();
    let found = store.list_enabled_scripts_for(&ids);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].thread_id, "t1100");

    let now = 2_000_000_000i64;
    for i in 0..650 {
        store
            .conn
            .execute(
                "INSERT INTO message_reminders (thread_id, msg_id, due_at, text_preview, created_at)
                 VALUES ('t1', ?1, ?2, 'rem', 100)",
                params![format!("m{i}"), now - 10 + (i % 5)],
            )
            .unwrap();
    }
    let first_claim = store.claim_due_reminders(now);
    assert_eq!(first_claim.len(), 500);
    let second_claim = store.claim_due_reminders(now);
    assert_eq!(second_claim.len(), 150);
    assert!(store.claim_due_reminders(now).is_empty());

    store
        .set_saved_note_due("s_none", "t1", "no due", 0)
        .unwrap();
    store
        .set_saved_note_due("s_future", "t1", "later", now + 100)
        .unwrap();
    store
        .set_saved_note_due("s_due", "t1", "due", now - 5)
        .unwrap();
    let due_saved = store.due_saved_items(now);
    assert_eq!(due_saved.len(), 1);
    assert_eq!(due_saved[0].msg_id, "s_due");

    store
        .conn
        .execute(
            "INSERT INTO bridge_sent (tg_key, zalo_msg_id, ts) VALUES ('old_k', 'z1', ?1)",
            params![1000i64],
        )
        .unwrap();
    store.bridge_sent_put("fresh_k", "z2").unwrap();
    assert!(!store.bridge_sent_has("old_k"));
    assert!(store.bridge_sent_has("fresh_k"));
}

#[test]
fn v5_skips_noop_updates_and_preserves_fts_and_indexes() {
    let mut store = MessageStore::open(":memory:").unwrap();
    let idx_threads: i64 = store
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_threads_last_ts'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let idx_msgs: i64 = store
        .conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name='idx_messages_ts'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(idx_threads, 1);
    assert_eq!(idx_msgs, 1);

    let msg = StoredMessage {
        msg_id: "m_v5_1".to_string(),
        thread_id: "t1".to_string(),
        sender_id: "u1".to_string(),
        sender_name: "Minh".to_string(),
        text: "Bao cao hieu nang v5".to_string(),
        msg_type: "webchat".to_string(),
        ts: 1_700_000_000_000,
        is_outgoing: false,
        raw_json: r#"{"reactions":[]}"#.to_string(),
    };
    assert!(store.upsert_message(&msg).unwrap());

    // Identical re-upsert must execute zero row updates.
    let before_noop = store.conn.total_changes();
    assert!(!store.upsert_message(&msg).unwrap());
    assert_eq!(store.conn.total_changes(), before_noop);

    // Changing only raw_json must update the row without firing FTS delete+insert.
    let mut reaction_only = msg.clone();
    reaction_only.raw_json = r#"{"reactions":["❤️"]}"#.to_string();
    let before_react = store.conn.total_changes();
    assert!(!store.upsert_message(&reaction_only).unwrap());
    assert_eq!(store.conn.total_changes() - before_react, 1);

    // Text update (e.g. recall prefix) must re-index FTS5 cleanly.
    let mut recalled = reaction_only.clone();
    recalled.text = "[Đã thu hồi] Bao cao hieu nang v5".to_string();
    assert!(!store.upsert_message(&recalled).unwrap());
    assert_eq!(store.search_messages("hieu nang", 10).unwrap().len(), 1);
}
