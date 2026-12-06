//! Integration regressions migrated from inline `src/gui*.rs` unit tests.

mod common;

use eframe::egui::{self, Color32, Key, Pos2, Rect, Vec2};
use std::collections::{HashMap, HashSet};
use tokio::io::AsyncWriteExt;
use zalo_rust::chat::ChatMessage;
use zalo_rust::gui::messages::{
    egui_paste_event_triggered, render_doc_card, AttachmentKind, BubbleAction, ClipboardPasteGate,
};
use zalo_rust::gui::modals::shell::{show_modal, ModalConfig};
use zalo_rust::gui::theme::{contrast_ratio, ThemePalette};
use zalo_rust::gui::worker::stream_response_to_unique_file;
use zalo_rust::gui::{
    format_simple_tray_notification, push_thread_chat_notification, AppSettings, TrayBubbleMode,
};

#[test]
fn tray_bubble_mode_serde_roundtrip() {
    for (mode, expected) in [
        (TrayBubbleMode::Full, "\"full\""),
        (TrayBubbleMode::Simple, "\"simple\""),
        (TrayBubbleMode::Off, "\"off\""),
    ] {
        let json = serde_json::to_string(&mode).unwrap();
        assert_eq!(json, expected);
        let parsed: TrayBubbleMode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, mode);
    }
}

#[test]
fn simple_tray_notification_formats_unread_count() {
    assert_eq!(format_simple_tray_notification(0), "Có 1 tin nhắn mới");
    assert_eq!(format_simple_tray_notification(1), "Có 1 tin nhắn mới");
    assert_eq!(format_simple_tray_notification(5), "Có 5 tin nhắn mới");
}

#[test]
fn app_settings_tray_defaults_and_roundtrip() {
    let legacy: AppSettings = serde_json::from_str("{}").unwrap();
    assert!(legacy.close_to_tray);
    assert_eq!(legacy.tray_bubble_mode, TrayBubbleMode::Full);

    let mut custom = AppSettings::default();
    custom.close_to_tray = false;
    custom.tray_bubble_mode = TrayBubbleMode::Simple;
    let raw = serde_json::to_string(&custom).unwrap();
    let parsed: AppSettings = serde_json::from_str(&raw).unwrap();
    assert!(!parsed.close_to_tray);
    assert_eq!(parsed.tray_bubble_mode, TrayBubbleMode::Simple);
}

#[test]
fn push_thread_chat_notification_respects_tray_bubble_mode() {
    let thread = common::sample_thread("thread-1", "Alice", false, vec![]);
    let textures = HashMap::new();
    let mut loading = HashSet::new();
    let failed = HashMap::new();

    let mut popup = None;
    let mut banners = Vec::new();
    push_thread_chat_notification(
        &thread,
        "Alice",
        "Secret text",
        3,
        false,
        TrayBubbleMode::Off,
        &textures,
        &mut loading,
        &failed,
        &mut popup,
        &mut banners,
    );
    assert!(popup.is_none());
    assert!(banners.is_empty());

    let mut popup = None;
    let mut banners = Vec::new();
    push_thread_chat_notification(
        &thread,
        "Alice",
        "Secret text",
        3,
        false,
        TrayBubbleMode::Simple,
        &textures,
        &mut loading,
        &failed,
        &mut popup,
        &mut banners,
    );
    let p = popup.expect("simple mode should populate popup");
    assert_eq!(p.sender_name, "ctdozlite");
    assert_eq!(p.preview_text, "Có 3 tin nhắn mới");
    assert_eq!(
        banners,
        vec![("ctdozlite".to_string(), "Có 3 tin nhắn mới".to_string())]
    );

    let mut popup = None;
    let mut banners = Vec::new();
    push_thread_chat_notification(
        &thread,
        "Alice",
        "Xin chào",
        2,
        false,
        TrayBubbleMode::Full,
        &textures,
        &mut loading,
        &failed,
        &mut popup,
        &mut banners,
    );
    let p = popup.expect("full mode should populate popup");
    assert_eq!(p.sender_name, "Alice");
    assert!(p.preview_text.contains("Xin chào"));
    assert_eq!(banners.len(), 1);
}

#[test]
fn doc_preview_card_shows_limit_error_and_opens_next_document() {
    let ctx = egui::Context::default();
    let palette = ThemePalette::dark();
    let msg = ChatMessage {
        id: "preview-message".to_string(),
        ..Default::default()
    };

    let render = |events, preview, error| {
        let mut action = None;
        let output = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    action = render_doc_card(
                        ui,
                        &msg,
                        AttachmentKind::Word,
                        "example.docx",
                        Color32::WHITE,
                        &palette,
                        preview,
                        false,
                        error,
                    );
                });
            },
        );
        (output, action)
    };
    let find_text = |output: &egui::FullOutput, text: &str| {
        output.shapes.iter().find_map(|clip| match &clip.shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                Some(shape.pos + shape.galley.rect.center().to_vec2())
            }
            _ => None,
        })
    };

    let (failed, _) = render(vec![], None, Some("File quá lớn để xem trước"));
    assert!(find_text(&failed, "Lỗi: File quá lớn để xem trước").is_some());

    let (ready, _) = render(vec![], Some("Hello"), None);
    assert!(find_text(&ready, "Hello").is_some());
    let button = find_text(&ready, "Xem đầy đủ").unwrap();
    let click = |pressed| egui::Event::PointerButton {
        pos: button,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let (_, action) = render(
        vec![egui::Event::PointerMoved(button), click(true), click(false)],
        Some("Hello"),
        None,
    );
    assert!(matches!(
        action,
        Some(BubbleAction::OpenDocViewer { msg_id, file_name })
            if msg_id == "preview-message" && file_name == "example.docx"
    ));
}

#[test]
fn clipboard_paste_gate_deduplicates_win32_edge_then_egui_paste() {
    let mut gate = ClipboardPasteGate::default();
    assert!(gate.poll(true, 10.000, false, Some(true)));
    assert!(!gate.poll(true, 10.016, true, Some(true)));
    assert!(!gate.poll(true, 10.032, true, Some(false)));
}

#[test]
fn clipboard_paste_gate_deduplicates_egui_paste_then_win32_edge() {
    let mut gate = ClipboardPasteGate::default();
    assert!(gate.poll(true, 20.000, true, Some(false)));
    assert!(!gate.poll(true, 20.016, false, Some(true)));
    assert!(!gate.poll(true, 20.050, false, Some(true)));
}

#[test]
fn clipboard_paste_gate_allows_second_deliberate_paste_after_window() {
    let mut gate = ClipboardPasteGate::default();
    assert!(gate.poll(true, 30.000, false, Some(true)));
    assert!(!gate.poll(true, 30.016, true, Some(true)));
    assert!(!gate.poll(true, 30.100, false, Some(false)));
    assert!(gate.poll(true, 30.300, false, Some(true)));
}

#[test]
fn clipboard_paste_gate_resets_win32_edge_when_unfocused() {
    let mut gate = ClipboardPasteGate::default();
    assert!(gate.poll(true, 40.000, false, Some(true)));
    assert!(!gate.poll(false, 40.100, false, None));
    assert!(gate.poll(true, 40.400, false, Some(true)));
}

#[test]
fn clipboard_paste_ignores_key_repeat_events() {
    let ctx = egui::Context::default();
    let ctrl_v = |repeat| egui::Event::Key {
        key: Key::V,
        physical_key: Some(Key::V),
        pressed: true,
        repeat,
        modifiers: egui::Modifiers {
            ctrl: true,
            ..Default::default()
        },
    };
    let mut first = false;
    let _ = ctx.run(
        egui::RawInput {
            focused: true,
            time: Some(50.0),
            events: vec![ctrl_v(false)],
            ..Default::default()
        },
        |ctx| {
            first = ctx.input(egui_paste_event_triggered);
        },
    );
    assert!(first, "initial Ctrl+V press must trigger");

    let mut repeated = true;
    let _ = ctx.run(
        egui::RawInput {
            focused: true,
            time: Some(50.4),
            events: vec![ctrl_v(true)],
            ..Default::default()
        },
        |ctx| {
            repeated = ctx.input(egui_paste_event_triggered);
        },
    );
    assert!(!repeated, "OS key-repeat Ctrl+V must not re-trigger paste");
}

#[tokio::test]
async fn stream_response_to_unique_file_writes_multi_chunk_and_deduplicates_name() {
    let payload: Vec<u8> = (0..(256 * 1024)).map(|i| (i % 251) as u8).collect();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server_payload = payload.clone();
    let server = tokio::spawn(async move {
        for _ in 0..2 {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut req_buf = [0u8; 1024];
            let _ = tokio::io::AsyncReadExt::read(&mut sock, &mut req_buf).await;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                server_payload.len()
            );
            sock.write_all(header.as_bytes()).await.unwrap();
            for part in server_payload.chunks(16 * 1024) {
                sock.write_all(part).await.unwrap();
            }
            sock.shutdown().await.unwrap();
        }
    });

    let dir = common::unique_temp_dir("stream_ok");
    let client = reqwest::Client::new();
    let url = format!("http://{addr}/file.bin");

    let mut resp1 = client.get(&url).send().await.unwrap();
    let (name1, path1) =
        stream_response_to_unique_file(&mut resp1, dir.clone(), "report.pdf".into())
            .await
            .unwrap();
    assert_eq!(name1, "report.pdf");
    assert_eq!(std::fs::read(&path1).unwrap(), payload);

    let mut resp2 = client.get(&url).send().await.unwrap();
    let (name2, path2) =
        stream_response_to_unique_file(&mut resp2, dir.clone(), "report.pdf".into())
            .await
            .unwrap();
    assert_eq!(name2, "report (1).pdf");
    assert_eq!(std::fs::read(&path2).unwrap(), payload);

    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn stream_response_to_unique_file_removes_partial_file_on_truncated_stream() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut sock, _) = listener.accept().await.unwrap();
        let mut req_buf = [0u8; 1024];
        let _ = tokio::io::AsyncReadExt::read(&mut sock, &mut req_buf).await;
        let header = "HTTP/1.1 200 OK\r\nContent-Length: 500000\r\nConnection: close\r\n\r\n";
        sock.write_all(header.as_bytes()).await.unwrap();
        sock.write_all(&vec![b'A'; 4096]).await.unwrap();
        let _ = sock.shutdown().await;
    });

    let dir = common::unique_temp_dir("stream_truncated");
    let client = reqwest::Client::new();
    let mut resp = client
        .get(format!("http://{addr}/broken.bin"))
        .send()
        .await
        .unwrap();
    let res = stream_response_to_unique_file(&mut resp, dir.clone(), "broken.bin".into()).await;
    assert!(res.is_err(), "truncated HTTP body must return error");

    let leftover: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert!(
        leftover.is_empty(),
        "partial download file must be cleaned up on stream error, found: {leftover:?}"
    );

    server.await.unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn theme_palettes_meet_wcag_aa_contrast() {
    for (name, pal) in [
        ("dark", ThemePalette::dark()),
        ("light", ThemePalette::light()),
    ] {
        for (pair_name, fg, bg, min_ratio) in pal.wcag_aa_contrast_pairs() {
            let ratio = contrast_ratio(fg, bg);
            assert!(
                ratio >= min_ratio,
                "{name} palette failed WCAG AA for {pair_name}: {ratio:.2} < {min_ratio:.2}"
            );
        }
    }
}

#[test]
fn modal_shell_clamps_within_480x360_viewport() {
    let ctx = egui::Context::default();
    let pal = ThemePalette::light();
    let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(480.0, 360.0));
    let mut outcome_opt = None;
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        },
        |ctx| {
            let outcome = show_modal(
                ctx,
                &pal,
                ModalConfig::standard("test_compact_modal", "Cài đặt thử nghiệm", 900.0),
                |ui, inner_w| {
                    assert!(
                        (120.0..=480.0).contains(&inner_w),
                        "inner width {inner_w} out of safe range on 480x360 viewport"
                    );
                    ui.label("Nội dung dài trong hộp thoại kiểm tra responsive.");
                },
            );
            outcome_opt = Some(outcome);
        },
    );
    let outcome = outcome_opt.expect("modal outcome recorded");
    assert!(!outcome.closed);
    assert!(
        outcome.card_rect.width() <= 480.0,
        "modal width {:.1} exceeded 480.0",
        outcome.card_rect.width()
    );
    assert!(
        outcome.card_rect.height() <= 360.0,
        "modal height {:.1} exceeded 360.0",
        outcome.card_rect.height()
    );
    assert!(
        outcome.card_rect.left() >= 0.0 && outcome.card_rect.right() <= 480.0,
        "modal horizontally escaped viewport: {:?}",
        outcome.card_rect
    );
    assert!(
        outcome.card_rect.top() >= 0.0 && outcome.card_rect.bottom() <= 360.0,
        "modal vertically escaped viewport: {:?}",
        outcome.card_rect
    );
}

#[test]
fn doc_preview_card_renders_cleanly_in_light_and_dark_themes() {
    let ctx = egui::Context::default();
    let msg = ChatMessage {
        id: "preview-theme-smoke".to_string(),
        ..Default::default()
    };
    for pal in [ThemePalette::light(), ThemePalette::dark()] {
        let out = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let _ = render_doc_card(
                    ui,
                    &msg,
                    AttachmentKind::Pdf,
                    "bao-cao-tai-chinh.pdf",
                    pal.text_primary_color(),
                    &pal,
                    Some("Dòng xem trước tài liệu"),
                    false,
                    None,
                );
            });
        });
        assert!(!out.shapes.is_empty());
    }
}
