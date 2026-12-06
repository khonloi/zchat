use std::collections::{HashMap, HashSet};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, CursorIcon, FontId, Id, Key, Layout, Margin, Pos2, Rect, RichText,
    Rounding, Sense, Stroke, TextureHandle, Vec2,
};

use super::stickers::AMI_FAT_CAT_CATE_ID;
use super::theme::{
    avatar_color_for, draw_icon_image, draw_icon_phone, draw_icon_play, draw_icon_video,
    draw_lucide_icon, emoji_to_tex_key, lucide, paint_user_avatar, ThemePalette, REACTION_LIST,
};
use super::worker::{WorkerCmd, WORKER_TX};
use super::{context_menu_item, style_context_menu, truncate_chars};
use crate::chat::ChatMessage;

mod bubble;
mod cards;
mod markdown;

pub use bubble::BubbleAction;
pub use cards::{compute_video_thumb_size, cover_uv_for, image_file_preview_size, media_source_size, photo_display_size, render_doc_card, AttachmentKind};
pub use markdown::{parse_inline_md_runs, parse_inline_md_runs_for_message, InlineMdRun};
pub(in crate::gui) use bubble::*;
pub(in crate::gui) use cards::*;
pub(in crate::gui) use markdown::*;


// Chat Bubble & Sticker Widget Rendering

pub(in crate::gui) fn strip_recall_prefix(s: &str) -> &str {
    let trimmed = s.trim();
    trimmed
        .strip_prefix("[Đã thu hồi]")
        .map(str::trim)
        .unwrap_or(trimmed)
}

pub(in crate::gui) fn is_sticker_message(msg: &ChatMessage) -> Option<(u64, u64)> {
    if let Some(sid) = msg.sticker_id {
        if sid > 0 {
            return Some((sid, msg.sticker_cate_id.unwrap_or(0)));
        }
    }
    let check_ami = |s: &str| -> Option<(u64, u64)> {
        let pos = s.find("ami_fat_cat_")?;
        let num_str = s.get(pos + 12..pos + 14)?;
        let idx = num_str.parse::<u64>().ok()?;
        if (1..=15).contains(&idx) {
            Some((999000 + idx, AMI_FAT_CAT_CATE_ID))
        } else {
            None
        }
    };
    if let Some(hit) = check_ami(&msg.text)
        .or_else(|| msg.link_desc.as_deref().and_then(check_ami))
        .or_else(|| msg.link_title.as_deref().and_then(check_ami))
        .or_else(|| msg.link_url.as_deref().and_then(check_ami))
        .or_else(|| msg.link_thumb.as_deref().and_then(check_ami))
    {
        return Some(hit);
    }
    if strip_recall_prefix(&msg.text) == "[Nhãn dán]" {
        return Some((18009, 10130));
    }
    None
}

pub(in crate::gui) fn render_sticker_widget(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
) -> bool {
    let Some((sid, cid)) = is_sticker_message(msg) else {
        return false;
    };

    let key = format!("stk_{cid}_{sid}");
    let url = crate::endpoints::sticker_thumb_url(cid, sid);

    crate::gui::queue_sticker_fetch(sticker_textures, loading_stickers, failed_stickers, key.clone(), url);

    if let Some(tex) = sticker_textures.get(&key) {
        crate::gui::mark_texture_used(&key);
        ui.image((tex.id(), Vec2::new(116.0, 116.0)));
        true
    } else if !failed_stickers.contains_key(&key) {
        ui.allocate_exact_size(Vec2::new(116.0, 116.0), Sense::hover());
        true
    } else {
        false
    }
}

#[derive(Debug, Clone)]
pub(in crate::gui) struct CallCardView {
    pub(in crate::gui) title: String,
    pub(in crate::gui) status_badge: String,
    pub(in crate::gui) reason: Option<String>,
    pub(in crate::gui) is_video: bool,
    pub(in crate::gui) is_missed_or_failed: bool,
}

/// Detect whether `msg` is a voice/video call log entry and parse its structured metadata.
pub(in crate::gui) fn extract_call_card_view(msg: &ChatMessage) -> Option<CallCardView> {
    let raw = strip_recall_prefix(msg.text.trim());
    let is_call_id = msg.id.starts_with("call_");
    let colon_secs = crate::history_sync::parse_colon_duration_secs(raw);
    let is_legacy_call_bubble = msg.link_title.as_deref() == Some("sendBubbleMessage")
        || (msg
            .link_desc
            .as_deref()
            .is_some_and(|d| matches!(d.trim(), "Cuộc gọi" | "Cuộc gọi thoại" | "Cuộc gọi video"))
            && (raw.is_empty() || colon_secs.is_some()));
    let is_call_text = raw == "Cuộc gọi"
        || raw == "Cuộc gọi thoại"
        || raw == "Cuộc gọi video"
        || raw == "Bạn đã hủy"
        || raw == "Bạn bị nhỡ"
        || raw.starts_with("📞")
        || raw.starts_with("📹")
        || raw.starts_with("Cuộc gọi đi")
        || raw.starts_with("Cuộc gọi đến")
        || raw.starts_with("Cuộc gọi thoại")
        || raw.starts_with("Cuộc gọi video");
    if !is_call_id && !is_call_text && !is_legacy_call_bubble {
        return None;
    }

    let lower = raw.to_lowercase();
    let desc_lower = msg
        .link_desc
        .as_deref()
        .unwrap_or_default()
        .to_lowercase();
    let is_video = lower.contains("video") || desc_lower.contains("video") || raw.starts_with("📹");
    let is_incoming = lower.contains("gọi đến")
        || lower.contains("gọi thoại đến")
        || lower.contains("gọi video đến")
        || raw == "Bạn bị nhỡ"
        || (!lower.contains("gọi đi")
            && !lower.contains("gọi thoại đi")
            && !lower.contains("gọi video đi")
            && raw != "Bạn đã hủy"
            && !msg.is_outgoing);

    // Parse optional duration `(Ns)` or Sync V2 bare `mm:ss` / `hh:mm:ss`
    let secs_opt: Option<u64> = raw
        .find('(')
        .and_then(|open| {
            let rest = &raw[open + 1..];
            let close = rest.find("s)")?;
            rest[..close].trim().parse::<u64>().ok()
        })
        .or(colon_secs);

    // Parse optional failure/rejection reason after `—` or `-`
    let raw_reason = raw
        .split_once(" — ")
        .or_else(|| raw.split_once(" - "))
        .map(|(_, r)| r.trim().to_string())
        .filter(|r| !r.is_empty());

    let is_missed_or_failed = match secs_opt {
        Some(0) => true,
        Some(_) => raw_reason.is_some(),
        None => {
            raw_reason.is_some()
                || raw.is_empty()
                || raw == "Bạn đã hủy"
                || raw == "Bạn bị nhỡ"
                || (!msg.is_outgoing && raw == "Cuộc gọi")
        }
    };

    let call_kind_label = if is_video {
        "Cuộc gọi video"
    } else {
        "Cuộc gọi thoại"
    };
    let is_cancelled_by_caller = !is_incoming
        && is_missed_or_failed
        && (raw == "Bạn đã hủy"
            || raw.is_empty()
            || raw_reason.as_deref() == Some("Bạn đã hủy"));
    let is_missed_incoming = is_incoming
        && is_missed_or_failed
        && (raw == "Bạn bị nhỡ"
            || raw.is_empty()
            || matches!(
                raw_reason.as_deref(),
                None | Some("Bạn bị nhỡ") | Some("Bạn đã bỏ lỡ cuộc gọi này")
            ));

    let title = if is_cancelled_by_caller {
        "Bạn đã hủy".to_string()
    } else if is_missed_incoming {
        "Bạn bị nhỡ".to_string()
    } else if is_video {
        if is_incoming {
            if is_missed_or_failed {
                "Cuộc gọi video nhỡ".to_string()
            } else {
                "Cuộc gọi video đến".to_string()
            }
        } else {
            "Cuộc gọi video đi".to_string()
        }
    } else if is_incoming {
        if is_missed_or_failed {
            "Cuộc gọi thoại nhỡ".to_string()
        } else {
            "Cuộc gọi thoại đến".to_string()
        }
    } else {
        "Cuộc gọi thoại đi".to_string()
    };

    let arrow = if is_incoming { "↙" } else { "↗" };
    let status_badge = if is_cancelled_by_caller || is_missed_incoming {
        format!("{arrow} {call_kind_label}")
    } else {
        match (is_missed_or_failed, secs_opt) {
            (true, _) => {
                let reason_txt = raw_reason
                    .as_deref()
                    .filter(|r| !r.is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        if is_incoming {
                            "Bạn đã bỏ lỡ cuộc gọi này".to_string()
                        } else {
                            "Người nhận không nghe máy".to_string()
                        }
                    });
                format!("{arrow} {reason_txt}")
            }
            (false, Some(s)) if s >= 3600 => {
                format!(
                    "{arrow} {} giờ {} phút {} giây",
                    s / 3600,
                    (s % 3600) / 60,
                    s % 60
                )
            }
            (false, Some(s)) => {
                format!("{arrow} {} phút {} giây", s / 60, s % 60)
            }
            (false, None) => format!("{arrow} Đã kết thúc"),
        }
    };

    // When the call is missed/failed the badge already carries the reason, so only surface a
    // separate reason line for calls that otherwise look successful.
    let reason = if is_missed_or_failed {
        None
    } else {
        raw_reason.map(|r| {
            if r.contains("gián đoạn") || r.contains("từ chối") {
                "Người nhận từ chối hoặc kết nối gián đoạn".to_string()
            } else if r.contains("đang bận") {
                "Người nhận đang bận hoặc từ chối".to_string()
            } else {
                r
            }
        })
    };

    Some(CallCardView {
        title,
        status_badge,
        reason,
        is_video,
        is_missed_or_failed,
    })
}

pub(in crate::gui) fn render_call_card_widget(
    ui: &mut egui::Ui,
    card: &CallCardView,
    pal: &ThemePalette,
    card_width: f32,
) -> Option<BubbleAction> {
    let mut action = None;
    let accent = if card.is_missed_or_failed {
        Color32::from_rgb(239, 68, 68)
    } else {
        Color32::from_rgb(34, 197, 94)
    };

    ui.set_width(card_width);
    let text_col_w = (card_width - 52.0).max(110.0);
    ui.vertical(|ui| {
        ui.set_width(card_width);
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
            ui.painter().circle_filled(
                icon_rect.center(),
                20.0,
                accent.linear_multiply(if pal.is_dark { 0.18 } else { 0.14 }),
            );
            ui.painter().circle_stroke(
                icon_rect.center(),
                20.0,
                Stroke::new(1.2_f32, accent.linear_multiply(0.55)),
            );
            if card.is_video {
                draw_icon_video(ui.painter(), icon_rect.center(), 18.0, accent);
            } else {
                draw_icon_phone(ui.painter(), icon_rect.center(), 18.0, accent);
            }

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.set_width(text_col_w);
                ui.add(
                    egui::Label::new(
                        RichText::new(&card.title)
                            .size(13.8)
                            .color(pal.text_primary)
                            .strong(),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(&card.status_badge)
                            .size(11.8)
                            .color(accent)
                            .strong(),
                    )
                    .wrap(),
                );
                if let Some(reason) = &card.reason {
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(reason).size(11.2).color(pal.text_secondary),
                        )
                        .wrap(),
                    );
                }
            });
        });
        ui.add_space(8.0);
        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(card_width, 1.0), Sense::hover());
        ui.painter().line_segment(
            [sep_rect.left_center(), sep_rect.right_center()],
            Stroke::new(1.0_f32, pal.border),
        );
        ui.add_space(6.0);

        let btn_label = if card.is_video {
            format!("{}  Gọi video lại", lucide::VIDEO)
        } else {
            format!("{}  Gọi lại", lucide::PHONE)
        };
        let call_btn = egui::Button::new(
            RichText::new(btn_label)
                .size(12.5)
                .color(Color32::WHITE)
                .strong(),
        )
        .fill(pal.primary)
        .stroke(Stroke::new(1.0_f32, pal.primary_hover))
        .rounding(Rounding::same(7.0))
        .min_size(Vec2::new(card_width, 30.0));

        if ui
            .add(call_btn)
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            action = Some(BubbleAction::CallAgain {
                is_video: card.is_video,
            });
        }
    });
    action
}

pub(crate) use crate::endpoints::validate_external_http_url;

/// Queue an external HTTP/HTTPS URL to open off the UI thread.
pub(in crate::gui) fn open_external_url(url: &str) -> Result<(), String> {
    let safe_url = validate_external_http_url(url)?;
    if let Some(tx) = crate::gui::worker::WORKER_TX.get() {
        let _ = tx.send(crate::gui::WorkerCmd::OpenExternalUrl { url: safe_url });
        Ok(())
    } else {
        Err("Hệ thống nền chưa sẵn sàng để mở liên kết".into())
    }
}

/// Queue opening an app-owned cached media file off the UI thread.
pub(crate) fn open_local_media_file(path: &std::path::Path) -> Result<(), String> {
    if let Some(tx) = crate::gui::worker::WORKER_TX.get() {
        let _ = tx.send(crate::gui::WorkerCmd::OpenLocalMedia {
            path: path.to_path_buf(),
            toast_on_ok: None,
        });
        Ok(())
    } else {
        Err("Hệ thống nền chưa sẵn sàng để mở media".into())
    }
}
/// Deduplication window (seconds) so a single physical `Ctrl+V` / `Shift+Insert` press cannot
/// fire twice across adjacent frames when Windows `GetAsyncKeyState` polling and `egui` keyboard
/// / `Event::Paste` events arrive one frame apart (#220).
const CLIPBOARD_PASTE_DEDUP_SECS: f64 = 0.25;

/// Stateful gate unifying `egui` paste events and Windows `GetAsyncKeyState` edge polling without
/// triggering duplicate pastes for one keypress.
#[doc(hidden)]
#[derive(Default)]
pub struct ClipboardPasteGate {
    was_win32_down: bool,
    last_trigger_secs: Option<f64>,
}

impl ClipboardPasteGate {
    /// Evaluate one frame's paste inputs using `egui`'s monotonic `now_secs` clock.
    #[doc(hidden)]
    pub fn poll(
        &mut self,
        focused: bool,
        now_secs: f64,
        egui_paste: bool,
        win32_down: Option<bool>,
    ) -> bool {
        let edge_triggered = if !focused {
            self.was_win32_down = false;
            false
        } else if let Some(down) = win32_down {
            let prev = self.was_win32_down;
            self.was_win32_down = down;
            down && !prev
        } else {
            false
        };

        if !(egui_paste || edge_triggered) {
            return false;
        }
        if self.last_trigger_secs.is_some_and(|prev| {
            now_secs >= prev && (now_secs - prev) < CLIPBOARD_PASTE_DEDUP_SECS
        }) {
            return false;
        }
        self.last_trigger_secs = Some(now_secs);
        true
    }
}

/// Check whether `egui`'s current frame input contains a non-repeat paste shortcut or `Event::Paste`.
#[doc(hidden)]
pub fn egui_paste_event_triggered(i: &egui::InputState) -> bool {
    i.events.iter().any(|e| match e {
        egui::Event::Key {
            key: Key::V,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => modifiers.ctrl,
        egui::Event::Key {
            key: Key::Insert,
            pressed: true,
            repeat: false,
            modifiers,
            ..
        } => modifiers.shift,
        egui::Event::Paste(_) => true,
        _ => false,
    })
}

/// Detect `Ctrl+V` or `Shift+Insert` reliably on Windows even when `egui-winit` swallows `Key::V`
/// because the system clipboard contains an image instead of UTF-8 text, while deduplicating
/// cross-frame `GetAsyncKeyState` + `egui` paste triggers (#220).
pub(in crate::gui) fn is_clipboard_paste_triggered(ctx: &egui::Context) -> bool {
    let (focused, now_secs, egui_paste) =
        ctx.input(|i| (i.focused, i.time, egui_paste_event_triggered(i)));

    static PASTE_GATE: std::sync::Mutex<ClipboardPasteGate> =
        std::sync::Mutex::new(ClipboardPasteGate {
            was_win32_down: false,
            last_trigger_secs: None,
        });

    #[cfg(target_os = "windows")]
    let win32_down = if !focused {
        None
    } else {
        #[link(name = "user32")]
        extern "system" {
            fn GetAsyncKeyState(v_key: i32) -> i16;
        }
        let (down, modifier_held) = unsafe {
            let ctrl = (GetAsyncKeyState(0x11) as u16 & 0x8000) != 0;
            let v_key = (GetAsyncKeyState(0x56) as u16 & 0x8000) != 0;
            let shift = (GetAsyncKeyState(0x10) as u16 & 0x8000) != 0;
            let ins = (GetAsyncKeyState(0x2D) as u16 & 0x8000) != 0;
            ((ctrl && v_key) || (shift && ins), ctrl || shift)
        };
        if modifier_held {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        Some(down)
    };

    #[cfg(not(target_os = "windows"))]
    let win32_down: Option<bool> = None;

    match PASTE_GATE.lock() {
        Ok(mut gate) => gate.poll(focused, now_secs, egui_paste, win32_down),
        Err(_) => egui_paste,
    }
}

/// Format a URL for clean UI display by stripping tracking query strings (`?_r=1&utm_...`)
/// and truncating to `max_chars`.
pub(in crate::gui) fn clean_display_url(url: &str, max_chars: usize) -> String {
    let trimmed = url.trim();
    let no_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let base = no_scheme
        .split('?')
        .next()
        .unwrap_or(no_scheme)
        .trim_end_matches('/');
    truncate_chars(base, max_chars).into_owned()
}

/// Extract `(user_comment, url, domain)` from a message when `msg.link_url` is set or when
/// `msg.text` contains an embedded `http://` / `https://` URL.
///
/// Note: `user_comment` only contains extra text typed by the sender *outside* the link's own
/// `link_title` / `link_desc` (so `link_desc` is rendered inside the Link Preview Card rather than
/// duplicated as a large paragraph above the card).
pub(in crate::gui) fn extract_clean_domain(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("Liên kết")
        .trim()
        .strip_prefix("www.")
        .unwrap_or_else(|| {
            url.split("://")
                .nth(1)
                .unwrap_or(url)
                .split('/')
                .next()
                .unwrap_or("Liên kết")
                .trim()
        })
        .to_string()
}

pub(in crate::gui) fn extract_message_link_view(msg: &ChatMessage) -> Option<(String, String, String)> {
    if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
        if crate::chat::is_zalo_photo_cdn_url(url) {
            return None;
        }
        let desc_trim = msg.link_desc.as_deref().unwrap_or("").trim();
        let title_trim = msg.link_title.as_deref().unwrap_or("").trim();
        let url_base = url.split('?').next().unwrap_or(url);

        let mut kept_lines = Vec::new();
        for raw_line in msg.text.lines() {
            let mut line = raw_line.trim().to_string();
            if let Some(pos) = line.find("http://").or_else(|| line.find("https://")) {
                let after = &line[pos..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                let found = &after[..end];
                if found == url || found.starts_with(url_base) {
                    line = format!("{}{}", &line[..pos], &after[end..])
                        .trim()
                        .to_string();
                }
            }
            if line.is_empty()
                || line == url
                || line == title_trim
                || line == desc_trim
                || line == "[Chia sẻ]"
                || line == "[Liên kết]"
                || (!desc_trim.is_empty() && desc_trim.contains(&line))
                || (!title_trim.is_empty() && title_trim.contains(&line))
            {
                continue;
            }
            kept_lines.push(line);
        }
        let user_comment = kept_lines.join("\n").trim().to_string();
        let domain = extract_clean_domain(url);
        return Some((user_comment, url.to_string(), domain));
    }
    let text = msg.text.trim();
    let pos = text.find("https://").or_else(|| text.find("http://"))?;
    let after = &text[pos..];
    let end = after.find(char::is_whitespace).unwrap_or(after.len());
    let url = after[..end].trim_end_matches([')', ']', ',', ';', '>']);
    if url.len() < 10 || crate::chat::is_zalo_photo_cdn_url(url) {
        return None;
    }
    let caption = format!("{}{}", &text[..pos], &after[end..])
        .trim()
        .to_string();
    let domain = extract_clean_domain(url);
    Some((caption, url.to_string(), domain))
}

/// Convert days since 1970-01-01 into `(year, month, day)` (Howard Hinnant's algorithm).
pub(in crate::gui) fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m, d)
}

/// Normalize a millisecond or second timestamp to milliseconds (`> 0`).
pub(in crate::gui) fn normalize_ts_ms(ts: i64) -> i64 {
    if ts <= 0 {
        0
    } else if ts < 10_000_000_000 {
        ts * 1000
    } else {
        ts
    }
}

/// Return `true` when a date/time separator pill should be inserted before `curr`.
pub(in crate::gui) fn should_show_time_divider(prev: Option<&ChatMessage>, curr: &ChatMessage) -> bool {
    let Some(prev) = prev else {
        return true;
    };
    let prev_ms = normalize_ts_ms(prev.ts);
    let curr_ms = normalize_ts_ms(curr.ts);
    if prev_ms > 0 && curr_ms > 0 {
        let tz_offset_sec = 7 * 3600; // UTC+7 (Vietnam)
        let prev_day = (prev_ms / 1000 + tz_offset_sec) / 86_400;
        let curr_day = (curr_ms / 1000 + tz_offset_sec) / 86_400;
        if prev_day != curr_day {
            return true;
        }
        return (curr_ms - prev_ms).abs() >= 30 * 60 * 1000;
    }
    false
}

/// Format the label for a centered date/time separator pill.
pub(in crate::gui) fn format_time_divider_label(msg: &ChatMessage) -> String {
    let ts_ms = normalize_ts_ms(msg.ts);
    if ts_ms <= 0 {
        return if msg.time.is_empty() {
            "Cuộc trò chuyện".to_string()
        } else {
            format!("Hôm nay • {}", msg.time)
        };
    }
    let tz_offset_sec = 7 * 3600;
    let local_sec = ts_ms / 1000 + tz_offset_sec;
    let msg_day = local_sec.div_euclid(86_400);
    let sec_of_day = local_sec.rem_euclid(86_400);
    let hh = sec_of_day / 3600;
    let mm = (sec_of_day % 3600) / 60;

    let now_sec = crate::login::unix_now() + tz_offset_sec;
    let today_day = now_sec.div_euclid(86_400);
    let (y, m, d) = civil_from_days(msg_day);

    if msg_day == today_day {
        format!("Hôm nay • {hh:02}:{mm:02}")
    } else if msg_day == today_day - 1 {
        format!("Hôm qua • {hh:02}:{mm:02}")
    } else {
        format!("{d:02}/{m:02}/{y}")
    }
}

/// Render a centered Zalo-style compact date pill (no side hairlines).
pub(in crate::gui) fn render_date_divider(ui: &mut egui::Ui, msg: &ChatMessage, pal: &ThemePalette) {
    let label = format_time_divider_label(msg);
    let avail_w = ui.available_width();
    ui.horizontal(|ui| {
        let text_w = ui.fonts(|f| {
            f.layout_no_wrap(
                label.clone(),
                FontId::proportional(11.5),
                pal.text_secondary,
            )
            .size()
            .x
        });
        let pill_w = text_w + 26.0;
        let left_space = ((avail_w - pill_w) * 0.5).max(0.0);
        if left_space > 0.0 {
            ui.add_space(left_space);
        }
        let pill_bg = if pal.is_dark {
            Color32::from_rgba_unmultiplied(30, 34, 41, 235)
        } else {
            Color32::from_rgba_unmultiplied(219, 228, 240, 215)
        };
        egui::Frame::none()
            .fill(pill_bg)
            .rounding(Rounding::same(10.0))
            .inner_margin(Margin::symmetric(13.0, 3.5))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(label)
                        .size(11.4)
                        .color(if pal.is_dark {
                            Color32::from_rgb(215, 218, 224)
                        } else {
                            pal.text_secondary
                        })
                        .strong(),
                );
            });
    });
}

/// Detect whether `msg` is a system/event notification rather than a user speech bubble.
pub(in crate::gui) fn is_system_notice_message(msg: &ChatMessage) -> bool {
    if msg.id.starts_with("sys_") || msg.kind == crate::message_model::MessageKind::System {
        return true;
    }
    let t = msg.text.trim();
    t.starts_with("[Hệ thống]")
        || t.starts_with("[Thông báo]")
        || (t.starts_with("Bạn và ") && t.contains("đã trở thành bạn bè"))
        || t.contains("đã thêm bạn vào nhóm")
        || t.contains("đã tham gia nhóm")
        || t.contains("đã rời khỏi nhóm")
        || t.contains("đã đổi tên nhóm")
        || t.contains("đã ghim tin nhắn")
        || t.contains("đã bỏ ghim tin nhắn")
}

/// Render a centered system event pill (e.g., friend connected, group event).
pub(in crate::gui) fn render_system_notice_pill(ui: &mut egui::Ui, msg: &ChatMessage, pal: &ThemePalette) {
    let avail_w = ui.available_width();
    let text = msg.text.trim();
    ui.horizontal(|ui| {
        let text_w = ui.fonts(|f| {
            f.layout_no_wrap(
                text.to_string(),
                FontId::proportional(12.0),
                pal.text_secondary,
            )
            .size()
            .x
        });
        let pill_w = (text_w + 28.0).min((avail_w - 24.0).max(40.0));
        let left_pad = ((avail_w - pill_w) * 0.5).max(0.0);
        if left_pad > 0.0 {
            ui.add_space(left_pad);
        }
        egui::Frame::none()
            .fill(pal.bg_elevated)
            .stroke(Stroke::new(1.0_f32, pal.border))
            .rounding(Rounding::same(12.0))
            .inner_margin(Margin::symmetric(12.0, 4.0))
            .show(ui, |ui| {
                ui.set_max_width(pill_w);
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} {text}", lucide::SPARKLES))
                            .size(12.0)
                            .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            });
    });
}

