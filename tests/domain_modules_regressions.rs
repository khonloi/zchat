//! Integration regressions for `poll`, `reactions`, `unread`, `socket`, and `call` helpers.

mod common;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use flate2::{write::ZlibEncoder, Compression};
use serde_json::json;
use std::cmp::Ordering;
use std::io::Write;
use zalo_rust::call::{
    call_target_allowed, decrypt_pipe_frame, drain_pipe_frames, encrypt_pipe_frame,
    ensure_call_target_allowed,
};
use zalo_rust::message_model::MessageKind;
use zalo_rust::poll::{
    detail_params, parse_poll_detail, poll_ref, poll_ref_from_content, selection_changed,
    toggle_choice, vote_params, ERR_POLL_BLOCKED,
};
use zalo_rust::reactions::{
    apply_reaction_event, parse_reaction_events, payload_mentions_reaction, total_count,
};
use zalo_rust::socket::{
    decode_frame, decrypt_payload, encode_frame, CMD_CTRL_ACTION, CMD_PUSH_MSG_1_1,
};
use zalo_rust::unread::{compare_ids, UnreadState};

#[test]
fn poll_detail_and_vote_params_roundtrip_from_fixture() {
    let fixture = common::load_json_fixture("poll_detail.json");
    let detail = parse_poll_detail(&fixture).expect("parse poll detail fixture");
    assert_eq!(detail.poll_id, "90042");
    assert_eq!(detail.question, "Quán trưa nay ở đâu?");
    assert!(detail.allow_multi_choices);
    assert_eq!(detail.options.len(), 2);
    assert_eq!(detail.options[0].votes, 2);
    assert!(detail.options[0].voted);

    let locked = json!({"error_code": ERR_POLL_BLOCKED, "error_message": "blocked"});
    assert!(parse_poll_detail(&locked).is_err());

    let dp = detail_params("90042", "imei-1");
    assert_eq!(dp["poll_id"], json!(90042));
    assert_eq!(dp["imei"], json!("imei-1"));

    let vp = vote_params("90042", &[1, 2], "imei-1");
    assert_eq!(vp["option_ids"], json!([1, 2]));

    let mut sel = vec![1];
    toggle_choice(&mut sel, 2, true);
    assert_eq!(sel, vec![1, 2]);
    assert!(selection_changed(&sel, &[1]));
    toggle_choice(&mut sel, 2, false);
    assert_eq!(sel, vec![1]);
    toggle_choice(&mut sel, 3, false);
    assert_eq!(sel, vec![3]);
}

#[test]
fn poll_ref_extracts_group_poll_from_wire_content() {
    let content = json!({
        "action": "create",
        "params": "{\"pollId\":778899,\"question\":\" Họp lúc mấy giờ? \"}"
    });
    let pref = poll_ref_from_content(&content).expect("poll ref");
    assert_eq!(pref.poll_id, "778899");
    assert_eq!(pref.question, "Họp lúc mấy giờ?");

    let msg = common::sample_wire_message("m1", "group.poll", content);
    assert_eq!(poll_ref(&msg), Some(pref));

    let non_poll = common::sample_wire_message("m2", "chat.text", json!({}));
    assert_eq!(poll_ref(&non_poll), None);
}

#[test]
fn reactions_parse_and_apply_add_and_remove_events() {
    let fixture = common::load_json_fixture("reaction_events.json");
    assert!(payload_mentions_reaction(&fixture));

    let events = parse_reaction_events(&fixture);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].message_id, "500100200300");
    assert_eq!(events[0].r_type, 5);
    assert_eq!(events[1].thread_id, "g990011");
    assert_eq!(events[1].r_type, -1);

    let mut summaries = Vec::new();
    apply_reaction_event(&mut summaries, &events[0]);
    assert_eq!(total_count(&summaries), 1);

    let mut remove_same_sender = events[1].clone();
    remove_same_sender.sender_id = events[0].sender_id.clone();
    apply_reaction_event(&mut summaries, &remove_same_sender);
    assert_eq!(total_count(&summaries), 0);
}

#[test]
fn unread_state_orders_numeric_ids_and_respects_mute_window() {
    assert_eq!(compare_ids("99", "100"), Some(Ordering::Less));
    assert_eq!(compare_ids("00100", "100"), Some(Ordering::Equal));
    assert_eq!(compare_ids("abc", "100"), None);

    let mut state = UnreadState::default();
    state.advance_seen("100");
    let mut incoming = common::sample_message("101", "Alice", "Hi", 1000, false);
    incoming.kind = MessageKind::Text;
    let mut sys = common::sample_message("102", "System", "joined", 1001, false);
    sys.kind = MessageKind::System;
    state.observe(&[incoming, sys]);
    assert_eq!(state.count(), 1);
    assert!(state.unread_ids.contains("101"));
    assert!(!state.unread_ids.contains("102"));

    state.muted = true;
    state.muted_until = Some(2000);
    assert!(state.is_muted_at(1999));
    assert!(!state.is_muted_at(2001));
}

#[test]
fn socket_frame_encode_decode_and_decrypt_payload_roundtrip() {
    let payload = json!({"data": "hello", "encrypt": 0});
    let encoded = encode_frame(CMD_PUSH_MSG_1_1, 3, 1, Some(&payload));
    let (ver, cmd, sub, decoded) = decode_frame(&encoded).expect("decode_frame");
    assert_eq!((ver, cmd, sub, decoded), (1, CMD_PUSH_MSG_1_1, 3, payload));

    assert!(decode_frame(&[1, 2, 3]).is_none());
    let empty = encode_frame(CMD_CTRL_ACTION, 0, 1, None);
    assert_eq!(
        decode_frame(&empty),
        Some((1, CMD_CTRL_ACTION, 0, serde_json::Value::Null))
    );

    let plain = br#"{"ok":true}"#;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(plain).unwrap();
    let compressed = encoder.finish().unwrap();
    let b64 = B64.encode(compressed);
    assert_eq!(decrypt_payload(None, 1, &b64).unwrap(), plain);
    assert!(decrypt_payload(None, 99, &b64).is_err());
}

#[test]
fn call_pipe_frames_encrypt_decrypt_and_drain_partial_buffers() {
    assert!(call_target_allowed("12345", "", false));
    assert!(!call_target_allowed("  ", "", false));
    assert!(ensure_call_target_allowed("  ", " ", false).is_err());

    let msg1 = r#"{"cmd":"init","callId":101}"#;
    let msg2 = r#"{"cmd":"hangup","callId":101}"#;
    let f1 = encrypt_pipe_frame(msg1).unwrap();
    let f2 = encrypt_pipe_frame(msg2).unwrap();
    assert!(f1.ends_with('$'));

    let split_point = f2.len() / 2;
    let mut accum = format!("{f1}{}", &f2[..split_point]);
    let batch1 = drain_pipe_frames(&mut accum);
    assert_eq!(batch1.len(), 1);
    assert_eq!(decrypt_pipe_frame(&batch1[0]).unwrap(), msg1);

    accum.push_str(&f2[split_point..]);
    let batch2 = drain_pipe_frames(&mut accum);
    assert_eq!(batch2.len(), 1);
    assert_eq!(decrypt_pipe_frame(&batch2[0]).unwrap(), msg2);
    assert!(accum.is_empty());
}
