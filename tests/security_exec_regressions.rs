use std::sync::atomic::{AtomicU64, Ordering};
use zalo_rust::chat::safe_voice_attachment_filename;
use zalo_rust::endpoints::{
    is_trusted_zalo_https_url, is_trusted_zalo_wss_url, validate_external_http_url,
    validate_public_http_url,
};
use zalo_rust::storage_manager::create_unique_file_atomic;
use zalo_rust::tg_bridge::{run_bridge_loop_full, sanitize_bridge_filename, TgClient};
use zalo_rust::thread_script::{run_script, ScriptEvent, ThreadScript, PRIVACY_KEY};

static TEST_SEQ: AtomicU64 = AtomicU64::new(0);

#[test]
fn voice_attachment_filename_forces_safe_audio_extension_and_sanitizes_id() {
    let f1 = safe_voice_attachment_filename(
        "https://cdn.zaloapp.com/voice.exe",
        "payload.exe",
        "../evil/id",
    );
    assert!(f1.ends_with(".m4a"), "got {f1}");
    assert!(!f1.contains(".."));
    assert!(!f1.contains('/'));
    assert!(!f1.contains('\\'));

    let f2 =
        safe_voice_attachment_filename("https://cdn.zaloapp.com/audio.opus", "note.opus", "msg_42");
    assert_eq!(f2, "voice_msg_42_note.opus");

    let f3 = safe_voice_attachment_filename("https://cdn.zaloapp.com/x.bat", "run.bat", "123");
    assert!(f3.ends_with(".m4a"), "got {f3}");
}

#[test]
fn external_url_validator_blocks_local_files_unc_and_dangerous_schemes() {
    for bad in [
        "",
        "file:///C:/Windows/System32/calc.exe",
        "C:\\Windows\\System32\\cmd.exe",
        "D:/evil/run.bat",
        r"\\attacker\share\payload.exe",
        "/etc/passwd",
        "javascript:alert(1)",
        "ms-msdt:/id PCWDiagnostic",
        "https://evil.com/a\nb",
    ] {
        assert!(
            validate_external_http_url(bad).is_err(),
            "expected rejection for {bad:?}"
        );
    }

    assert_eq!(
        validate_external_http_url("https://chat.zalo.me/path").unwrap(),
        "https://chat.zalo.me/path"
    );
    assert_eq!(
        validate_external_http_url("zalo.me/abc").unwrap(),
        "https://zalo.me/abc"
    );
}

#[test]
fn trusted_zalo_host_checks_require_tls_and_zalo_domain() {
    assert!(is_trusted_zalo_https_url(
        "https://tt-chat3-wpa.chat.zalo.me/api/x"
    ));
    assert!(is_trusted_zalo_https_url("https://wpa.zaloapp.com/api"));
    assert!(!is_trusted_zalo_https_url("http://chat.zalo.me/api"));
    assert!(!is_trusted_zalo_https_url("https://zalo.me.evil.com/api"));
    assert!(!is_trusted_zalo_https_url("https://evil.com/?q=zalo.me"));

    assert!(is_trusted_zalo_wss_url("wss://ws1-msg.chat.zalo.me/ws"));
    assert!(!is_trusted_zalo_wss_url("ws://ws1-msg.chat.zalo.me/ws"));
    assert!(!is_trusted_zalo_wss_url("wss://attacker.example/ws"));
}

#[test]
fn public_http_url_blocks_loopback_and_private_ssrf_targets() {
    for bad in [
        "http://127.0.0.1:8080/secret",
        "http://localhost/admin",
        "http://169.254.169.254/latest/meta-data/",
        "http://10.0.0.1/internal",
        "http://192.168.1.1/",
        "http://[::1]/",
        "file:///etc/passwd",
    ] {
        assert!(
            validate_public_http_url(bad).is_err(),
            "expected SSRF rejection for {bad:?}"
        );
    }
    assert!(validate_public_http_url("https://example.com/page").is_ok());
}

#[test]
fn tg_bridge_sanitizes_filenames_and_redacts_token_debug() {
    assert_eq!(
        sanitize_bridge_filename("../../etc/passwd", "file.bin"),
        "passwd"
    );
    assert_eq!(
        sanitize_bridge_filename(r"..\..\..\Windows\System32\cmd.exe", "file.bin"),
        "cmd.exe"
    );
    assert_eq!(sanitize_bridge_filename("..", "file.bin"), "file.bin");

    let client = TgClient::new("123456:SECRET_BOT_TOKEN").unwrap();
    let dbg = format!("{client:?}");
    assert!(
        !dbg.contains("SECRET_BOT_TOKEN"),
        "token leaked in Debug: {dbg}"
    );
}

#[tokio::test]
async fn tg_bridge_fails_closed_when_owner_id_is_zero() {
    unsafe {
        std::env::set_var("TELEGRAM_BOT_TOKEN", "123456:DUMMY");
    }
    let session = zalo_rust::session::Session::new(false, false, false).unwrap();
    let err = run_bridge_loop_full(
        session,
        String::new(),
        std::env::temp_dir(),
        1024 * 1024,
        Default::default(),
        0,
        false,
        false,
    )
    .await
    .unwrap_err();
    assert!(err.to_string().contains("TELEGRAM_OWNER_ID"));
}

#[test]
fn create_unique_file_atomic_strips_traversal_segments() {
    let dir = std::env::temp_dir().join(format!(
        "ctdo-sec-unique-{}-{}",
        std::process::id(),
        TEST_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let (_f, final_name, dest) = create_unique_file_atomic(&dir, "../../evil.txt").unwrap();
    assert_eq!(final_name, "evil.txt");
    assert_eq!(dest.parent().unwrap(), dir.as_path());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rhai_script_sandbox_blocks_oom_cross_thread_and_reserved_kv() {
    let dir = std::env::temp_dir().join(format!(
        "ctdo-sec-rhai-{}-{}",
        std::process::id(),
        TEST_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("history.db");
    let db_str = db_path.to_str().unwrap();
    {
        let mut st = zalo_rust::store::MessageStore::open(db_str).unwrap();
        st.thread_kv_set("other_thread", "secret_key", "top_secret")
            .unwrap();
    }

    let oom_script = ThreadScript {
        id: 1,
        thread_id: "owned_thread".into(),
        name: "oom".into(),
        code: r#"let s = "aaaaaaaaaa"; for i in 0..30 { s = s + s; } s.len()"#.into(),
        trigger: "manual".into(),
        trigger_arg: String::new(),
        enabled: true,
        created_at: 0,
        updated_at: 0,
    };
    assert!(run_script(
        db_str,
        &[],
        "owned_thread",
        &oom_script,
        &ScriptEvent::manual()
    )
    .is_err());

    let tamper_script = ThreadScript {
        id: 2,
        thread_id: "owned_thread".into(),
        name: "tamper".into(),
        code: format!(
            r#"let a = kv_get("other_thread", "secret_key");
               let b = kv_set("owned_thread", "{PRIVACY_KEY}", "true");
               let c = send_queued("other_thread", "hi");
               a + "|" + b + "|" + c"#
        ),
        trigger: "manual".into(),
        trigger_arg: String::new(),
        enabled: true,
        created_at: 0,
        updated_at: 0,
    };
    let out = run_script(
        db_str,
        &[],
        "owned_thread",
        &tamper_script,
        &ScriptEvent::manual(),
    )
    .unwrap();
    assert_eq!(out.output, "|false|false");
    assert!(out.outbox.is_empty());
    let st = zalo_rust::store::MessageStore::open(db_str).unwrap();
    assert!(!zalo_rust::thread_script::privacy_allowed(
        &st,
        "owned_thread"
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn secrets_are_redacted_in_debug_and_utf8_mask_never_panics() {
    let login = zalo_rust::session::LoginInfo {
        uin: "12345".into(),
        zpw_enk: "SUPER_SECRET_ENK".into(),
        zpw_sek: "SUPER_SECRET_SEK".into(),
        display_name: "Alice".into(),
        send2me_id: "12345".into(),
        avatar: String::new(),
        phone: "0901234567".into(),
    };
    let dbg = format!("{login:?}");
    assert!(!dbg.contains("SUPER_SECRET_ENK"));
    assert!(!dbg.contains("SUPER_SECRET_SEK"));
    assert!(!dbg.contains("0901234567"));

    let ep = zalo_rust::llm::LlmEndpoint {
        base_url: "https://api.example.com/v1".into(),
        api_key: "sk-live-secret-key-9999".into(),
        model: "gpt-4o".into(),
        source: "manual".into(),
    };
    assert!(!format!("{ep:?}").contains("sk-live-secret-key-9999"));
    assert_eq!(
        zalo_rust::session::redact_secret("abcdefgh123456"),
        "[REDACTED]"
    );

    let masked = zalo_rust::auth::mask("khóa-bí-mật-dài-hơn-8");
    assert!(masked.contains('…'));
}

#[test]
fn zproto_host_rejects_unverified_wasm_and_updater_restricts_urls() {
    let err = zalo_rust::zproto_host::ZprotoHost::load_verified_from_bytes(b"\0asm\x01\0\0\0")
        .unwrap_err();
    assert!(err.to_string().contains("SHA-256"));

    assert!(zalo_rust::updater::is_trusted_release_url(
        "https://github.com/ctdoteam1110/ctdozlite/releases/download/v0.1.5/app.exe"
    ));
    assert!(!zalo_rust::updater::is_trusted_release_url(
        "https://evil.example.com/app.exe"
    ));
    assert!(!zalo_rust::updater::is_trusted_release_url(
        "http://github.com/ctdoteam1110/ctdozlite/releases/download/v0.1.5/app.exe"
    ));
}
