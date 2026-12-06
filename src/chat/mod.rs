//! Chat data: friend/conversation list + last messages, all over REST.
//!
//! Notes: `re-notes/02_chat_data.md`.

mod media_payloads;
mod models;

pub use media_payloads::*;
pub use models::*;

use anyhow::Result;
use serde_json::{json, Value};

use crate::session::{obj, Session};

/// Filter thread candidates for forwarding by search keyword matching name or ID case-insensitively.
pub fn filter_forward_candidates<'a>(threads: &'a [Thread], query: &str) -> Vec<&'a Thread> {
    let q = query.trim().to_lowercase();
    threads
        .iter()
        .filter(|t| {
            if q.is_empty() {
                true
            } else {
                t.name.to_lowercase().contains(&q) || t.id.to_lowercase().contains(&q)
            }
        })
        .collect()
}

/// Resolve the forwarded payload text for a message.
///
/// For stickers, sticker ID takes precedence in dispatch.
/// For media messages (image/photo, file, web content/links) where `link_url` is present,
/// this ensures the media URL is preserved and forwarded rather than the placeholder
/// label string (e.g. `"[Hình ảnh]"` or `"[Photo]"` or `"[Tập tin]"`).
pub fn forward_content_for_message(msg: &ChatMessage) -> String {
    let raw_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
        stripped
    } else {
        &msg.text
    };

    if let Some(url) = msg.link_url.as_ref().filter(|u| !u.trim().is_empty()) {
        let trimmed = raw_text.trim();
        if trimmed.is_empty()
            || trimmed == "[Hình ảnh]"
            || trimmed == "[Photo]"
            || trimmed == "[Tập tin]"
            || trimmed == "[File]"
            || trimmed == "[Nhãn dán]"
            || trimmed == "[Chia sẻ]"
            || trimmed == "[Video]"
            || trimmed == "[Tin nhắn]"
        {
            url.clone()
        } else if let Some(caption) = trimmed
            .strip_prefix("[Hình ảnh] ")
            .or_else(|| trimmed.strip_prefix("[Photo] "))
        {
            if caption.trim().is_empty() {
                url.clone()
            } else if caption.contains(url) {
                caption.trim().to_string()
            } else {
                format!("{}\n{}", caption.trim(), url)
            }
        } else if let Some(caption) = trimmed
            .strip_prefix("[Tập tin] ")
            .or_else(|| trimmed.strip_prefix("[File] "))
        {
            if caption.trim().is_empty() {
                url.clone()
            } else if caption.contains(url) {
                caption.trim().to_string()
            } else {
                format!("{}\n{}", caption.trim(), url)
            }
        } else if !trimmed.contains(url) {
            format!("{trimmed}\n{url}")
        } else {
            trimmed.to_string()
        }
    } else {
        raw_text.to_string()
    }
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub async fn forward_message_with_client_id(
    s: &Session,
    target_id: &str,
    target_is_group: bool,
    msg: &ChatMessage,
    now: u64,
) -> Result<Value> {
    if let Some(sid) = msg.sticker_id {
        if sid > 0 {
            let cid = msg.sticker_cate_id.unwrap_or(0);
            let stype = msg.sticker_type.unwrap_or(7);
            return send_sticker_with_client_id(
                s,
                target_id,
                sid,
                cid,
                stype,
                target_is_group,
                now,
            )
            .await;
        }
    }
    // Clean text if message was previously marked as recalled
    let clean_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
        stripped
    } else {
        &msg.text
    };

    // Prioritize rich-link card forwarding before photo CDN downloads
    let is_rich_link = (msg.kind == crate::message_model::MessageKind::Link
        || msg.kind == crate::message_model::MessageKind::WebContent)
        && msg.link_url.is_some()
        && (msg.link_title.is_some() || msg.link_thumb.is_some() || msg.link_desc.is_some());

    if is_rich_link {
        let url = msg.link_url.as_deref().unwrap_or_default();
        let meta = LinkMetadata {
            url: url.to_string(),
            title: msg.link_title.clone().unwrap_or_default(),
            desc: msg.link_desc.clone().unwrap_or_default(),
            thumb: msg.link_thumb.clone().unwrap_or_default(),
            src: msg.link_src.clone().unwrap_or_default(),
        };
        let text = if clean_text.trim().is_empty()
            || clean_text == "[Chia sẻ]"
            || clean_text == "[Tin nhắn]"
        {
            url
        } else {
            clean_text.trim()
        };
        if let Ok(resp) =
            send_link_message_with_client_id(s, target_id, text, &meta, target_is_group, now).await
        {
            return Ok(resp);
        }
    }

    // Forward photo if message contains a photo CDN URL
    if let Some(photo_url) = msg
        .link_url
        .as_deref()
        .filter(|u| is_zalo_photo_cdn_url(u) && is_safe_external_image_url(u))
    {
        if let Ok(resp) = s.http.get(photo_url).send().await {
            if let Ok(bytes) = resp.bytes().await {
                if !bytes.is_empty() {
                    let temp_path = std::env::temp_dir().join(format!("zalo_fwd_{now}.jpg"));
                    if std::fs::write(&temp_path, &bytes).is_ok() {
                        let caption = if clean_text == "[Hình ảnh]" {
                            ""
                        } else {
                            clean_text
                        };
                        let res =
                            send_attachment(s, target_id, target_is_group, &temp_path, caption)
                                .await;
                        let _ = std::fs::remove_file(&temp_path);
                        if let Ok((resp_v, _)) = res {
                            return Ok(resp_v);
                        }
                    }
                }
            }
        }
    }

    let forward_text = forward_content_for_message(msg);
    if target_is_group {
        send_group_message_with_client_id(s, target_id, &forward_text, now).await
    } else {
        send_message_with_client_id(s, target_id, &forward_text, now).await
    }
}

/// Convert Zalo reaction icon code to visual emoji.
pub fn icon_to_emoji(icon: &str) -> &'static str {
    match icon {
        "/-strong" => "👍",
        "/-heart" => "❤️",
        ":>" => "😆",
        ":o" => "😮",
        ":-((" | ":-(( " => "😢",
        ":-h" => "😠",
        _ => "❤️",
    }
}

/// Replace Zalo `/-code` emoticon tokens in message text with emoji for display
/// (e.g. the quick "like" button sends the text `/-strong`). Only whole whitespace-separated
/// tokens with a known code are replaced; unknown codes and all other text stay as typed.
pub fn text_emoticons_to_emoji(text: &str) -> std::borrow::Cow<'_, str> {
    fn emoji_for(token: &str) -> Option<&'static str> {
        Some(match token {
            "/-strong" => "👍",
            "/-weak" => "👎",
            "/-heart" => "❤️",
            "/-break" => "💔",
            "/-ok" => "👌",
            "/-v" => "✌️",
            "/-rose" => "🌹",
            _ => return None,
        })
    }
    if !text.contains("/-") {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    let mut convert_words = |segment: &str, out: &mut String| {
        // `split_inclusive` keeps each separator so spacing and line breaks are preserved.
        for piece in segment.split_inclusive(char::is_whitespace) {
            let token = piece.trim_end_matches(char::is_whitespace);
            match emoji_for(token) {
                Some(emoji) => {
                    out.push_str(emoji);
                    out.push_str(&piece[token.len()..]);
                    changed = true;
                }
                None => out.push_str(piece),
            }
        }
    };
    // Code is left verbatim so a code block's Copy button returns the original text:
    // skip fenced ``` blocks and `inline code` spans.
    let mut in_fence = false;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            out.push_str(line);
            continue;
        }
        if in_fence {
            out.push_str(line);
            continue;
        }
        for (i, segment) in line.split('`').enumerate() {
            if i > 0 {
                out.push('`');
            }
            if i % 2 == 1 {
                out.push_str(segment);
            } else {
                convert_words(segment, &mut out);
            }
        }
    }
    if changed {
        std::borrow::Cow::Owned(out)
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Special reaction code sent to clear all of our own reactions on a message (`rType = -1`, `rIcon = ""`).
pub const CLEAR_REACTION_CODE: &str = "/-remove";

/// Map a visual reaction emoji or Zalo reaction code to `(rIcon, rType)` (`compact-app-pc.js:10848900`).
pub fn reaction_code_and_type(emoji_or_code: &str) -> (&'static str, i32) {
    match emoji_or_code.trim() {
        "" | "/-remove" | "clear" | "none" => ("", -1),
        "👍" | "/-strong" => ("/-strong", 3),
        "❤️" | "❤" | "/-heart" => ("/-heart", 5),
        "😆" | ":>" => (":>", 0),
        "😮" | ":o" => (":o", 32),
        "😢" | ":-(( " | ":-((" => (":-((", 2),
        "😠" | ":-h" => (":-h", 20),
        _ => ("/-heart", 5),
    }
}

/// Returns `true` when `emoji_or_code` requests clearing/removing reactions (`rType == -1`).
pub fn is_clear_reaction(emoji_or_code: &str) -> bool {
    reaction_code_and_type(emoji_or_code).1 == -1
}

/// `rMsg` identity of the reacted message: (`gMsgID` = server msgId, `cMsgID` = the
/// sender's cliMsgId), taken from the wire identity. `ChatMessage::id` may hold either
/// id (re-notes/35) and `ts` is not an id; using them made the server accept the
/// reaction while other devices could not match it to a message (re-notes/39).
/// Without wire identity the fallbacks are best effort.
fn reaction_target_ids(msg: &ChatMessage, now: u64) -> (Value, u64) {
    let is_local_id =
        msg.id.is_empty() || msg.id.starts_with("out_") || msg.id.starts_with("local_");
    // When `id` is the client id (a merged row that kept its bare cliMsgId), use the wire
    // server id even if the wire client id is missing; `server_message_id` would return `id`.
    let wire_server = wire_identity(msg.wire_ref.server_id.as_ref());
    let id_is_client = !msg.client_message_id.is_empty() && msg.id == msg.client_message_id;
    let server = if id_is_client {
        wire_server.or_else(|| server_message_id(msg))
    } else {
        server_message_id(msg)
    }
    .filter(|id| !is_local_id || id != &msg.id);
    let g_msg_id = match server {
        Some(id) => json!(id),
        None if is_local_id => json!(""),
        None => json!(msg.id),
    };
    let c_msg_id = client_message_id(msg)
        .and_then(|id| id.parse::<u64>().ok())
        .or_else(|| (!is_local_id).then(|| msg.id.parse::<u64>().ok()).flatten())
        .or_else(|| (msg.ts > 0).then_some(msg.ts as u64))
        .unwrap_or(now);
    (g_msg_id, c_msg_id)
}

/// Send a message reaction (`sendReactionMessage` in `compact-app-pc.b7bec208c4c8f73e09f8.js:14317097`, cmd `12410` / `12411`).
pub async fn send_reaction(
    s: &Session,
    to_id: &str,
    is_group: bool,
    msg: &ChatMessage,
    reaction: &str,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    let (r_icon, r_type) = reaction_code_and_type(reaction);
    let (g_msg_id_val, c_msg_id) = reaction_target_ids(msg, now);

    let inner_msg = json!({
        "rMsg": [{
            "gMsgID": g_msg_id_val,
            "cMsgID": c_msg_id,
            "msgType": if msg.sticker_id.is_some() { 5 } else { 1 }
        }],
        "rIcon": r_icon,
        "rType": r_type,
        "source": 6
    })
    .to_string();

    let react_list = json!([{
        "message": inner_msg,
        "clientId": now
    }]);

    let (url, body) = if is_group {
        let clean_grid = to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G');
        (
            format!(
                "{}/api/group/reaction?{}",
                crate::endpoints::REACTION_API_ZALOAPP,
                s.common_params()
            ),
            obj(&[
                ("react_list", react_list),
                ("grid", json!(clean_grid)),
                ("imei", json!(s.imei)),
            ]),
        )
    } else {
        (
            format!(
                "{}/api/message/reaction?{}",
                crate::endpoints::REACTION_API_ZALOAPP,
                s.common_params()
            ),
            obj(&[("react_list", react_list), ("toid", json!(to_id))]),
        )
    };

    let params = s.encoded_params(&body)?;
    let resp = s.post_form(&url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Delete a message for me (`deleteOneOneMessageV2` / `deleteGroupMessageV2` @ `compact-app-pc.js:14373319`, cmd `11779` / `11834`).
pub async fn delete_message_for_me(
    s: &Session,
    to_id: &str,
    is_group: bool,
    msg: &ChatMessage,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let my_uid = s
        .login
        .as_ref()
        .map(|l| l.uin.clone())
        .unwrap_or_else(|| "0".into());
    let owner_id = if msg.is_outgoing {
        my_uid.as_str()
    } else if !is_group {
        to_id
    } else {
        &msg.sender
    };
    let cli_id = if msg.ts > 0 {
        msg.ts.to_string()
    } else {
        now.to_string()
    };

    let msgs_arr = json!([{
        "cliMsgId": cli_id,
        "globalMsgId": msg.id,
        "ownerId": owner_id,
        "destId": to_id
    }]);

    if is_group {
        let clean_grid = to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G');
        let body = obj(&[
            ("grid", json!(clean_grid)),
            ("cliMsgId", json!(now)),
            ("msgs", msgs_arr),
            ("onlyMe", json!(1)),
        ]);
        let params = s.encoded_params(&body)?;
        let url = format!(
            "{}/api/group/deletemsg?{}",
            s.domains.group,
            s.common_params()
        );
        let resp = s.post_form(&url, format!("params={params}")).await?;
        Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    } else {
        let host = if s.domains.chat.contains("-msg-chat.")
            || s.domains.chat.contains("tt-chat2-wpa")
            || s.domains.chat.is_empty()
        {
            crate::endpoints::CHAT_API_ZALOAPP
        } else {
            &s.domains.chat
        };
        let body = obj(&[
            ("toid", json!(to_id)),
            ("cliMsgId", json!(now)),
            ("msgs", msgs_arr),
            ("onlyMe", json!(1)),
            ("imei", json!(s.imei)),
        ]);
        let params = s.encoded_params(&body)?;
        let url = format!("{host}/api/message/delete?{}", s.common_params());
        let resp = s.post_form(&url, format!("params={params}")).await?;
        Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    }
}

pub(crate) fn build_recall_payload(
    to_id: &str,
    is_group: bool,
    msg: &ChatMessage,
    client_id: u64,
    imei: &str,
) -> Result<Value> {
    let msg_id = msg.id.trim();
    if msg_id.is_empty() || msg_id.starts_with("out_") || msg_id.starts_with("local_") {
        anyhow::bail!("tin nhắn chưa có mã máy chủ");
    }
    let cli_id = if !msg.client_message_id.trim().is_empty() && msg.client_message_id.trim() != "0"
    {
        msg.client_message_id.trim().to_string()
    } else if let Some(h_cli) = msg
        .history_source
        .as_ref()
        .and_then(|v| pick_str(v, &["cliMsgId", "clientId", "client_message_id"]))
        .filter(|s| !s.trim().is_empty() && s.trim() != "0")
    {
        h_cli
    } else if msg.ts > 0 {
        msg.ts.to_string()
    } else {
        client_id.to_string()
    };

    if is_group {
        let clean_grid = to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G');
        Ok(obj(&[
            ("msgId", json!(msg_id)),
            ("grid", json!(clean_grid)),
            ("clientId", json!(client_id)),
            ("visibility", json!(0)),
            ("cliMsgIdUndo", json!(cli_id)),
            ("imei", json!(imei)),
        ]))
    } else {
        Ok(obj(&[
            ("msgId", json!(msg_id)),
            ("toid", json!(to_id)),
            ("clientId", json!(client_id)),
            ("cliMsgIdUndo", json!(cli_id)),
            ("imei", json!(imei)),
        ]))
    }
}

/// Recall / undo an outgoing message for everyone (`undoMessage` @ `compact-app-pc.js:14376599`, cmd `11281` / `11192`).
pub async fn recall_message(
    s: &Session,
    to_id: &str,
    is_group: bool,
    msg: &ChatMessage,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let body = build_recall_payload(to_id, is_group, msg, now, &s.imei)?;
    let params = s.encoded_params(&body)?;

    let url = if is_group {
        let group_host = if s.domains.group.is_empty() {
            crate::endpoints::GROUP_WPA_CHAT
        } else {
            s.domains.group.trim_end_matches('/')
        };
        format!("{group_host}/api/group/undomsg?{}", s.common_params())
    } else {
        let host = if s.domains.chat.contains("-msg-chat.")
            || s.domains.chat.contains("tt-chat2-wpa")
            || s.domains.chat.is_empty()
        {
            crate::endpoints::CHAT_WPA_DEFAULT
        } else {
            s.domains.chat.trim_end_matches('/')
        };
        format!("{host}/api/message/undo?{}", s.common_params())
    };
    let resp = s.post_form(&url, format!("params={params}")).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let emsg = dec
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            crate::logger::log_error(
                "chat::recall_message",
                &format!("msgId={} group={is_group} code={code} resp={dec}", msg.id),
            );
            return Err(crate::session::SessionError::new(code, emsg).into());
        }
    }
    if let Some(st) = dec
        .get("data")
        .and_then(|d| d.get("status"))
        .and_then(Value::as_i64)
    {
        if st < 0 {
            crate::logger::log_error(
                "chat::recall_message",
                &format!(
                    "rejected msgId={} group={is_group} status={st} resp={dec}",
                    msg.id
                ),
            );
            anyhow::bail!("máy chủ từ chối thu hồi (status={st})");
        }
    }
    Ok(dec)
}

/// `GET /api/preloadconvers/get-last-msgs` (cmd 10053).
///
/// [O] request: GET `{convers_api}/api/preloadconvers/get-last-msgs?{common}&params={encodeAES(json)}`
/// where payload is `{ threadIdLocalMsgId: map_object, imei }`.
pub async fn get_last_msgs(s: &Session, thread_ids: &[String]) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let mut map = serde_json::Map::new();
    // [O] `getLastMessagesForPreview(e)` in `compact-app-pc.js:14385933` passes `{}` on preload
    // to fetch all recent conversation previews without overflowing URL length.
    if thread_ids.len() <= 25 {
        for id in thread_ids {
            let clean = id.trim_start_matches("group_").trim_start_matches('g');
            let key = if id.starts_with("group_") || id.starts_with('g') {
                format!("{clean}_1")
            } else {
                format!("{clean}_0")
            };
            map.insert(key, json!("1"));
        }
    }
    let map_str = serde_json::to_string(&map).unwrap_or_else(|_| "{}".into());
    let body = obj(&[
        ("threadIdLocalMsgId", json!(map_str)),
        ("imei", json!(s.imei)),
    ]);
    let params = match s.encoded_params(&body) {
        Ok(p) => format!("params={p}"),
        Err(e) => {
            crate::logger::log_error("chat::get_last_msgs::encoded_params", &e.to_string());
            eprintln!("! get_last_msgs: no session key for encoded_params ({e}), falling back to plain_params");
            Session::plain_params(&body)
        }
    };

    let url = format!(
        "{}/api/preloadconvers/get-last-msgs?{}&{params}",
        s.domains.convers_api,
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    Ok(resp)
}

/// `GET /api/pinconvers/list` (cmd 12120) — pinned threads.
pub async fn get_pinned(s: &Session) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let path = format!("/api/pinconvers/list?{}", s.common_params());
    let resp = match s.get_endpoint("conversation", &path).await {
        Ok(v) => v,
        Err(_) => {
            let url = format!(
                "{}/api/pinconvers/list?{}",
                s.domains.conversation,
                s.common_params()
            );
            s.get(&url).await?
        }
    };
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

fn extract_pinned_id_from_value(item: &Value) -> Option<String> {
    if let Some(s) = item.as_str() {
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(n) = item.as_i64() {
        if n > 0 {
            return Some(n.to_string());
        }
    }
    if let Some(obj) = item.as_object() {
        for key in [
            "convId",
            "id",
            "conversId",
            "threadId",
            "grid",
            "uid",
            "targetId",
        ] {
            if let Some(v) = obj.get(key) {
                if let Some(s) = v.as_str() {
                    let trimmed = s.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
                if let Some(n) = v.as_i64() {
                    if n > 0 {
                        return Some(n.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Parse list of pinned conversation IDs from `/api/pinconvers/list` response (#87).
pub fn parse_pinned_conversations(resp: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let data_node = if let Some(s) = resp.get("data").and_then(Value::as_str) {
        serde_json::from_str::<Value>(s.trim())
            .unwrap_or_else(|_| resp.get("data").cloned().unwrap_or_else(|| resp.clone()))
    } else {
        resp.get("data").cloned().unwrap_or_else(|| resp.clone())
    };

    let mut check_array = |arr: &[Value]| {
        for item in arr {
            if let Some(id) = extract_pinned_id_from_value(item) {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    };

    if let Some(arr) = data_node.as_array() {
        check_array(arr);
    } else if let Some(obj) = data_node.as_object() {
        for key in [
            "conversations",
            "pins",
            "pinned",
            "convs",
            "data",
            "list",
            "items",
        ] {
            if let Some(arr) = obj.get(key).and_then(Value::as_array) {
                check_array(arr);
            }
        }
        if out.is_empty() {
            for (_, val) in obj {
                if let Some(id) = extract_pinned_id_from_value(val) {
                    if !out.contains(&id) {
                        out.push(id);
                    }
                }
            }
        }
    }
    out
}

/// Determine whether `thread_id` matches any pinned conversation identifier in `pinned_ids`.
///
/// Handles Zalo's prefix conventions:
/// - Group threads (`is_group: true`) match `g{id}`, `group_{id}`, or unadorned `{id}` (when not starting with `u`).
/// - 1-1 User threads (`is_group: false`) match `u{id}` or unadorned `{id}` (when not starting with `g`).
pub fn is_pinned_in_list(thread_id: &str, is_group: bool, pinned_ids: &[String]) -> bool {
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim_start_matches('u')
        .trim_start_matches('U')
        .trim();
    if clean.is_empty() {
        return false;
    }
    pinned_ids.iter().any(|pid| {
        let p_trimmed = pid.trim();
        if p_trimmed == thread_id {
            return true;
        }
        let p_clean = p_trimmed
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
            .trim_start_matches('u')
            .trim_start_matches('U')
            .trim();
        if p_clean == clean {
            if is_group {
                !p_trimmed.starts_with('u') && !p_trimmed.starts_with('U')
            } else {
                !p_trimmed.starts_with('g')
                    && !p_trimmed.starts_with('G')
                    && !p_trimmed.starts_with("group_")
            }
        } else {
            false
        }
    })
}

/// Apply server pinned status to threads.
pub fn apply_pinned_threads(threads: &mut [Thread], pinned_ids: &[String]) {
    for t in threads.iter_mut() {
        if is_pinned_in_list(&t.id, t.is_group, pinned_ids) {
            t.presentation.pinned = true;
        }
    }
}

/// `GET /api/group/history` (cmd 11240) — group message history.
pub async fn get_group_history(s: &Session, group_id: &str, count: u32) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let grid = group_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G');
    let body = obj(&[
        ("grid", json!(grid)),
        ("count", json!(count)),
        ("imei", json!(s.imei)),
    ]);
    let params = match s.encoded_params(&body) {
        Ok(p) => format!("params={p}"),
        Err(e) => {
            crate::logger::log_error("chat::get_group_history::encoded_params", &e.to_string());
            Session::plain_params(&body)
        }
    };
    let url = format!(
        "{}/api/group/history?{}&{params}",
        s.domains.group,
        s.common_params()
    );
    match s.get(&url).await {
        Ok(resp) => Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await),
        Err(_) => get_group_history_raw(s, grid, count).await,
    }
}

/// Byte-exact replica of the shipped bundle's `getHistoryMessage(e, t)`.
///
/// [O] `compact-app-pc:14364564`:
/// `n = {grid: e, count: t}`
/// `getGroupDomain() + "/api/group/history?" + _getCommonParams() + "&params=" + encodeURIComponent(encodeAES(JSON.stringify(n)))`
/// Signing tag: **11240**.
///
/// Note: the bundle sends **only** `grid` and `count` — no `imei`, no `signkey` on this
/// path. Kept as a separate raw probe so the guessed `get_group_history` above can be
/// compared against it without breaking existing callers.
pub async fn get_group_history_raw(s: &Session, grid: &str, count: u32) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    // [O] getGroupIdFromConversationId: strip the group-id prefix if present.
    let grid = grid
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G');
    let body = obj(&[("grid", json!(grid)), ("count", json!(count))]);
    let params = match s.encoded_params(&body) {
        Ok(p) => format!("params={p}"),
        Err(e) => {
            crate::logger::log_error(
                "chat::get_group_history_raw::encoded_params",
                &e.to_string(),
            );
            Session::plain_params(&body)
        }
    };
    let url = format!(
        "{}/api/group/history?{}&{params}",
        s.domains.group,
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    Ok(resp)
}

/// Fetch group metadata (`name`, `avt`/`fullAvt`, `totalMember`, `removedsGroup`) from
/// `POST /api/group/getmg-v2` by sending `gridVerMap: {"<grid>": 0}` so the server always
/// returns `gridInfoMap` instead of putting groups into `unchangedsGroup`.
pub async fn fetch_group_profiles(
    s: &Session,
    group_ids: &[String],
) -> Result<(
    serde_json::Map<String, Value>,
    std::collections::HashSet<String>,
)> {
    if s.login.is_none() || group_ids.is_empty() {
        return Ok((serde_json::Map::new(), std::collections::HashSet::new()));
    }
    let mut gv_zero = serde_json::Map::new();
    for gid in group_ids {
        let clean = gid
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
            .trim();
        if !clean.is_empty() {
            gv_zero.insert(clean.to_string(), json!(0));
        }
    }
    let gv_str = serde_json::to_string(&gv_zero)?;
    let body = obj(&[("gridVerMap", json!(gv_str)), ("imei", json!(s.imei))]);
    let params = s.encoded_params(&body)?;
    let mg_url = format!(
        "{}/api/group/getmg-v2?{}",
        s.domains.group,
        s.common_params()
    );
    let mg_resp = s.post_form(&mg_url, format!("params={params}")).await?;
    let mut mg_dec = s.maybe_decrypt(mg_resp, s.session_key_bytes()).await;
    if let Some(d_str) = mg_dec.get("data").and_then(Value::as_str) {
        if let Ok(parsed) = serde_json::from_str::<Value>(d_str.trim()) {
            mg_dec["data"] = parsed;
        }
    }
    let data_node = mg_dec
        .pointer("/data/data")
        .or_else(|| mg_dec.get("data"))
        .unwrap_or(&mg_dec);
    let info_map = data_node
        .get("gridInfoMap")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let removed: std::collections::HashSet<String> = data_node
        .get("removedsGroup")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok((info_map, removed))
}

/// Extract up to 4 sorted member UIDs (`creatorId` first, then `adminIds`, then `memVerList`)
/// and total member count from a `getmg-v2` group info object.
fn extract_group_member_ids(info: &Value) -> (Vec<String>, usize) {
    let mut raw_ids: Vec<String> = Vec::new();
    if let Some(arr) = info.get("memVerList").and_then(Value::as_array) {
        for item in arr {
            if let Some(s) = item.as_str() {
                let uid = s.split('_').next().unwrap_or("").trim();
                if !uid.is_empty() && !raw_ids.iter().any(|x| x == uid) {
                    raw_ids.push(uid.to_string());
                }
            }
        }
    }
    let mut sorted: Vec<String> = Vec::new();
    if let Some(creator) = pick_str(info, &["creatorId"]) {
        if raw_ids.iter().any(|x| x == &creator) {
            sorted.push(creator);
        }
    }
    if let Some(admins) = info.get("adminIds").and_then(Value::as_array) {
        for a in admins {
            let aid = a
                .as_str()
                .map(str::to_string)
                .or_else(|| a.as_u64().map(|n| n.to_string()))
                .unwrap_or_default();
            if !aid.is_empty()
                && raw_ids.iter().any(|x| x == &aid)
                && !sorted.iter().any(|x| x == &aid)
            {
                sorted.push(aid);
            }
        }
    }
    for uid in &raw_ids {
        if !sorted.iter().any(|x| x == uid) {
            sorted.push(uid.clone());
        }
    }
    let total = info
        .get("totalMember")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or_else(|| sorted.len())
        .max(sorted.len());
    sorted.truncate(4);
    (sorted, total)
}

/// Format a `multi:<total>;<name1>|<url1>;...` composite group avatar string.
fn format_multi_group_avatar(
    group_name: &str,
    mem_ids: &[String],
    total_members: usize,
    profiles: &serde_json::Map<String, Value>,
) -> Option<String> {
    let fallback_names: Vec<&str> = group_name
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut slots: Vec<String> = Vec::new();
    for (idx, uid) in mem_ids.iter().take(4).enumerate() {
        let mut m_name = fallback_names
            .get(idx)
            .copied()
            .unwrap_or("Thành viên")
            .to_string();
        let mut m_ava = String::new();
        if let Some(p) = profiles.get(uid) {
            if let Some(n) = pick_str(p, &["displayName", "zaloName", "name", "display_name"]) {
                if !n.is_empty() {
                    m_name = n;
                }
            }
            if let Some(a) = pick_str(p, &["avatar", "avt", "profile_avatar"]) {
                if !a.is_empty() && !a.ends_with("/default") {
                    m_ava = a;
                }
            }
        }
        let clean_name = m_name.replace([';', '|'], " ");
        let clean_ava = m_ava.replace([';', '|'], "");
        slots.push(format!("{clean_name}|{clean_ava}"));
    }
    if slots.is_empty() {
        return None;
    }
    // If the group name is a comma-separated list of member names (e.g. "Đỗ Thành, Đtc, Hoang"),
    // order the slots to match `fallback_names` so API-resolved and name-derived slots never swap positions.
    if fallback_names.len() >= 2 {
        slots.sort_by_key(|slot| {
            let s_name = slot.split('|').next().unwrap_or("").trim();
            let s_fold = strip_vn_for_sticker_kw(s_name);
            fallback_names
                .iter()
                .position(|cand| {
                    let c_fold = strip_vn_for_sticker_kw(cand);
                    !c_fold.is_empty()
                        && (c_fold == s_fold
                            || s_fold.contains(&c_fold)
                            || c_fold.contains(&s_fold))
                })
                .unwrap_or(99)
        });
    }
    let tot = total_members.max(slots.len());
    Some(format!("multi:{tot};{}", slots.join(";")))
}

fn group_posting_restricted(info: &Value, uid: &str) -> Option<bool> {
    let locked = info.pointer("/setting/lockSendMsg")?.as_i64()? != 0;
    if !locked {
        return Some(false);
    }
    let creator = info.get("creatorId")?.as_str()?;
    let admins = info.get("adminIds")?.as_array()?;
    if uid.is_empty() {
        return None;
    }
    Some(creator != uid && !admins.iter().any(|admin| admin.as_str() == Some(uid)))
}

/// `GET /api/group/getlg/v4` (cmd 12027) — list of all groups user belongs to.
pub async fn get_groups(s: &Session) -> Result<Vec<Thread>> {
    if s.login.is_none() {
        return Ok(Vec::new());
    }
    let url = format!(
        "{}/api/group/getlg/v4?{}",
        s.domains.group,
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let mut resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(d_str) = resp.get("data").and_then(Value::as_str) {
        if let Ok(parsed) = serde_json::from_str::<Value>(d_str.trim()) {
            resp["data"] = parsed;
        }
    }
    let data_node = resp
        .pointer("/data/data")
        .or_else(|| resp.get("data"))
        .unwrap_or(&resp);

    let mut groups = Vec::new();
    if let Some(map) = data_node.get("gridVerMap").and_then(Value::as_object) {
        for (grid, _ver) in map {
            groups.push(Thread {
                presentation: Default::default(),
                unread: Default::default(),
                id: grid.clone(),
                name: format!("Nhóm {}", grid),
                preview: String::new(),
                time: crate::ui::clock(),
                avatar: None,
                is_group: true,
                messages: Vec::new(),
                vanish: None,
            });
        }
        if !groups.is_empty() {
            let gids: Vec<String> = groups.iter().map(|g| g.id.clone()).collect();
            if let Ok((info_map, rem_ids)) = fetch_group_profiles(s, &gids).await {
                let mut need_mem_uids: Vec<String> = Vec::new();
                for g in &mut groups {
                    if let Some(info) = info_map.get(&g.id) {
                        let uid = s
                            .login
                            .as_ref()
                            .map(|login| login.uin.as_str())
                            .unwrap_or("");
                        g.presentation.posting_restricted = group_posting_restricted(info, uid);
                        if let Some(name) = pick_str(info, &["name", "groupName", "displayName"]) {
                            g.name = name;
                        }
                        if let Some(avt) = pick_str(info, &["fullAvt", "avt", "avatar"])
                            .filter(|u| !u.is_empty() && !u.ends_with("/default"))
                        {
                            g.avatar = Some(avt);
                        } else {
                            let (mids, _) = extract_group_member_ids(info);
                            for uid in mids {
                                if !need_mem_uids.iter().any(|x| x == &uid) {
                                    need_mem_uids.push(uid);
                                }
                            }
                        }
                        if g.preview.is_empty() {
                            if let Some(n_mem) = info.get("totalMember").and_then(Value::as_u64) {
                                if n_mem > 0 {
                                    g.preview = format!("Nhóm · {n_mem} thành viên");
                                }
                            }
                        }
                    }
                }
                if !need_mem_uids.is_empty() {
                    let mut all_profiles = serde_json::Map::new();
                    for chunk in need_mem_uids.chunks(50) {
                        if let Ok(mp) = get_mini_profiles(s, chunk).await {
                            for (k, v) in mp {
                                all_profiles.insert(k, v);
                            }
                        }
                    }
                    for g in &mut groups {
                        if g.avatar.is_none() {
                            if let Some(info) = info_map.get(&g.id) {
                                let (mids, tot) = extract_group_member_ids(info);
                                g.avatar =
                                    format_multi_group_avatar(&g.name, &mids, tot, &all_profiles);
                            }
                        }
                    }
                }
                if !rem_ids.is_empty() {
                    groups.retain(|g| !rem_ids.contains(&g.id));
                }
            }
        }
    }
    Ok(groups)
}

/// `POST /api/social/group/members` (cmd 12030) — fetch member display names and avatars for user IDs.
///
/// Zalo's `/api/social/friend/getminiprofiles` returns `error_code = 114` for raw UID lists,
/// whereas `/api/social/group/members` with `friend_pversion_map: ["<uid>_0", ...]` returns
/// `data.profiles.<uid>.{displayName, zaloName, avatar}` with `error_code = 0`.
pub async fn get_mini_profiles(
    s: &Session,
    user_ids: &[String],
) -> Result<serde_json::Map<String, Value>> {
    if s.login.is_none() || user_ids.is_empty() {
        return Ok(serde_json::Map::new());
    }
    let versioned_ids: Vec<String> = user_ids
        .iter()
        .map(|uid| {
            let clean = uid.trim();
            if clean.contains('_') {
                clean.to_string()
            } else {
                format!("{clean}_0")
            }
        })
        .collect();
    let body = obj(&[("friend_pversion_map", json!(versioned_ids))]);
    let params = s.encoded_params(&body)?;
    let url = format!(
        "{}/api/social/group/members?{}",
        s.domains.profile,
        s.common_params()
    );
    let form = format!("params={params}");
    let resp = s.post_form(&url, form).await?;
    let mut resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(d_str) = resp.get("data").and_then(Value::as_str) {
        if let Ok(parsed) = serde_json::from_str::<Value>(d_str.trim()) {
            resp["data"] = parsed;
        }
    }
    if let Some(profiles) = resp
        .pointer("/data/profiles")
        .or_else(|| resp.pointer("/data/data/profiles"))
        .or_else(|| resp.get("data"))
        .and_then(Value::as_object)
    {
        return Ok(profiles.clone());
    }
    Ok(serde_json::Map::new())
}

/// Automatically resolve real display names and avatars for 1-1 and group threads that only have placeholder names.
pub async fn resolve_thread_names(s: &Session, threads: &mut [Thread]) {
    let unknown_ids: Vec<String> = threads
        .iter()
        .filter(|t| {
            !t.is_group
                && !t.name.contains("Cloud của tôi")
                && ((!t.presentation.contact_name
                    && (t.name.is_empty()
                        || is_placeholder_thread_name(&t.name, &t.id)
                        || is_generic_thread_name(&t.name)))
                    || t.avatar.as_deref().unwrap_or("").is_empty()
                    || t.presentation.is_oa.is_none())
        })
        .map(|t| t.id.clone())
        .collect();

    if !unknown_ids.is_empty() {
        for chunk in unknown_ids.chunks(50) {
            if let Ok(profiles) = get_mini_profiles(s, chunk).await {
                for t in threads.iter_mut() {
                    if let Some(p) = profiles.get(&t.id) {
                        if let Some(oa) = profile_is_oa(p) {
                            t.presentation.is_oa = Some(oa);
                        }
                        if !t.presentation.contact_name
                            && (t.name.is_empty()
                                || is_placeholder_thread_name(&t.name, &t.id)
                                || is_generic_thread_name(&t.name))
                        {
                            if let Some(name) =
                                pick_str(p, &["displayName", "zaloName", "name", "display_name"])
                            {
                                if !name.is_empty() {
                                    t.name = name;
                                }
                            }
                        }
                        if let Some(ava) = pick_str(p, &["avatar", "avt", "profile_avatar"]) {
                            if !ava.is_empty() {
                                t.avatar = Some(ava);
                            }
                        }
                    }
                }
            }
        }
    }

    let unknown_group_ids: Vec<String> = threads
        .iter()
        .filter(|t| {
            t.is_group
                && (is_generic_thread_name(&t.name)
                    || t.preview.is_empty()
                    || t.avatar.as_deref().unwrap_or("").is_empty())
        })
        .map(|t| t.id.clone())
        .collect();

    if !unknown_group_ids.is_empty() {
        for chunk in unknown_group_ids.chunks(50) {
            if let Ok((info_map, _)) = fetch_group_profiles(s, chunk).await {
                let mut need_mem_uids: Vec<String> = Vec::new();
                for t in threads.iter_mut() {
                    let clean_id =
                        t.id.trim_start_matches("group_")
                            .trim_start_matches('g')
                            .trim_start_matches('G');
                    if let Some(info) = info_map.get(&t.id).or_else(|| info_map.get(clean_id)) {
                        if let Some(name) = pick_str(info, &["name", "groupName", "displayName"]) {
                            if !name.is_empty() {
                                t.name = name;
                            }
                        }
                        if let Some(avt) = pick_str(info, &["fullAvt", "avt", "avatar"])
                            .filter(|u| !u.is_empty() && !u.ends_with("/default"))
                        {
                            t.avatar = Some(avt);
                        } else {
                            let (mids, _) = extract_group_member_ids(info);
                            for uid in mids {
                                if !need_mem_uids.iter().any(|x| x == &uid) {
                                    need_mem_uids.push(uid);
                                }
                            }
                        }
                        if t.preview.is_empty() {
                            if let Some(n_mem) = info.get("totalMember").and_then(Value::as_u64) {
                                if n_mem > 0 {
                                    t.preview = format!("Nhóm · {n_mem} thành viên");
                                }
                            }
                        }
                    }
                }
                if !need_mem_uids.is_empty() {
                    let mut all_profiles = serde_json::Map::new();
                    for mchunk in need_mem_uids.chunks(50) {
                        if let Ok(mp) = get_mini_profiles(s, mchunk).await {
                            for (k, v) in mp {
                                all_profiles.insert(k, v);
                            }
                        }
                    }
                    for t in threads.iter_mut() {
                        if !t.is_group {
                            continue;
                        }
                        let clean_id =
                            t.id.trim_start_matches("group_")
                                .trim_start_matches('g')
                                .trim_start_matches('G');
                        if let Some(info) = info_map.get(&t.id).or_else(|| info_map.get(clean_id)) {
                            let cur = t.avatar.as_deref().unwrap_or("");
                            if cur.is_empty() || cur.starts_with("multi:") {
                                let (mids, tot) = extract_group_member_ids(info);
                                if let Some(multi_s) =
                                    format_multi_group_avatar(&t.name, &mids, tot, &all_profiles)
                                {
                                    if should_replace_avatar(t.avatar.as_deref(), Some(&multi_s)) {
                                        t.avatar = Some(multi_s);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Offline / local contact fallback for composite group avatars: match comma-separated member names
    // against known 1-1 contact threads so group avatars display real member photos even without network.
    let known_contacts: Vec<(String, String)> = threads
        .iter()
        .filter(|t| {
            !t.is_group
                && !t.name.contains("Cloud của tôi")
                && !t.avatar.as_deref().unwrap_or("").is_empty()
                && !t.avatar.as_deref().unwrap_or("").ends_with("/default")
        })
        .map(|t| (t.name.clone(), t.avatar.clone().unwrap_or_default()))
        .collect();

    for t in threads.iter_mut() {
        if !t.is_group {
            continue;
        }
        let cur_ava = t.avatar.as_deref().unwrap_or("");
        if avatar_http_url_count(Some(cur_ava)) > 0 {
            continue;
        }
        let parts: Vec<&str> = t
            .name
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.len() >= 2 {
            let mut slots: Vec<String> = Vec::new();
            for p in parts.iter().take(4) {
                let p_fold = strip_vn_for_sticker_kw(p);
                let matched_url = known_contacts
                    .iter()
                    .find(|(cname, _)| {
                        let c_fold = strip_vn_for_sticker_kw(cname);
                        !p_fold.is_empty() && c_fold == p_fold
                    })
                    .map(|(_, url)| url.as_str())
                    .unwrap_or("");
                slots.push(format!("{}|{}", p.replace([';', '|'], " "), matched_url));
            }
            let new_multi = format!("multi:{};{}", parts.len(), slots.join(";"));
            if should_replace_avatar(t.avatar.as_deref(), Some(&new_multi)) {
                t.avatar = Some(new_multi);
            }
        }
    }
}

/// Per-queue cursor for `getChatFromPolling` (`MultiQueueId` in module `1iR4`, `sync-v2-sub-worker.js:1620000`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct QueueCursor {
    #[serde(rename = "lastId")]
    pub last_id: String,
    pub ids: Vec<String>,
}

/// State machine for Zalo's native HTTP long-polling message receiver (`getChatFromPolling`, cmd `99100`).
///
/// [O] Observed in `sync-v2-sub-worker.b7bec208c4c8f73e09f8.js` (offsets `1620000`, `3498103`, `14557981`):
/// - `R = new y({ type: "MSG", qosId: 91021, queueIds: [1, 2, 3], ... })`
/// - `getLastActionIds()` builds:
///   `"{lastActionId},{lastActionIdOther}," + encodeURIComponent(btoa(JSON.stringify(queues)) + ",1")`
/// - `getChatFromPolling(params)`:
///   `GET {zpw_chts_new[0]}/?zpw_ver=694&zpw_type=30&params={params}&ts={unix_sec}`
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PollState {
    pub last_action_id: String,
    pub last_action_id_other: String,
    pub queues: std::collections::BTreeMap<String, QueueCursor>,
}

impl Default for PollState {
    fn default() -> Self {
        let mut queues = std::collections::BTreeMap::new();
        for qid in ["1", "2", "3"] {
            queues.insert(
                qid.to_string(),
                QueueCursor {
                    last_id: "1".into(),
                    ids: Vec::new(),
                },
            );
        }
        Self {
            last_action_id: "1".into(),
            last_action_id_other: "1".into(),
            queues,
        }
    }
}

fn max_action_id(a: &str, b: &str) -> String {
    let na = a.parse::<u128>().unwrap_or(0);
    let nb = b.parse::<u128>().unwrap_or(0);
    if nb >= na && nb > 0 {
        b.to_string()
    } else if na > 0 {
        a.to_string()
    } else {
        "1".into()
    }
}

impl PollState {
    pub fn encode_params(&self) -> String {
        use base64::Engine;
        let q_json = serde_json::to_string(&self.queues).unwrap_or_else(|_| "{}".into());
        let b64 = base64::engine::general_purpose::STANDARD.encode(q_json.as_bytes());
        let tail = crate::session::urlencode(&format!("{b64},1"));
        format!(
            "{},{},{}",
            self.last_action_id, self.last_action_id_other, tail
        )
    }

    pub fn update_from_response(&mut self, resp: &Value) {
        let mut data_node = resp.get("data").unwrap_or(resp);
        if let Some(inner) = data_node.get("data").filter(|v| v.is_object()) {
            data_node = inner;
        }
        if let Some(reset_id) = pick_str(data_node, &["resetLastActionId"]) {
            if reset_id != "0" && reset_id.parse::<u128>().unwrap_or(0) > 0 {
                self.last_action_id = reset_id.clone();
                self.last_action_id_other = "1".into();
                for q in self.queues.values_mut() {
                    q.last_id = reset_id.clone();
                    q.ids.clear();
                }
                return;
            }
        }
        if let Some(lai) = pick_str(data_node, &["lastActionId"]) {
            if lai != "0" {
                self.last_action_id = max_action_id(&self.last_action_id, &lai);
            }
        }
        if let Some(laio) = pick_str(data_node, &["lastActionIdOther"]) {
            if laio != "0" {
                self.last_action_id_other = max_action_id(&self.last_action_id_other, &laio);
            }
        }
        if let Some(qs) = data_node.get("queueStatus").and_then(Value::as_object) {
            for (qid, qval) in qs {
                // Only update configured HTTP long-polling MSG queues ("1", "2", "3").
                // Adding socket-only queues ("15", "16", "7", "8") causes lp_chat to reject subsequent requests.
                let Some(entry) = self.queues.get_mut(qid) else {
                    continue;
                };
                if let Some(lid) = pick_str(qval, &["lastId"]) {
                    if lid != "0" {
                        entry.last_id = max_action_id(&entry.last_id, &lid);
                    }
                }
                if let Some(ids_arr) = qval.get("ids").and_then(Value::as_array) {
                    let max_lid = entry.last_id.parse::<u128>().unwrap_or(u128::MAX);
                    let mut new_ids: Vec<String> = ids_arr
                        .iter()
                        .filter_map(|v| match v {
                            Value::String(s) if !s.is_empty() => Some(s.clone()),
                            Value::Number(n) => Some(n.to_string()),
                            _ => None,
                        })
                        .filter(|s| s.parse::<u128>().map(|n| n <= max_lid).unwrap_or(true))
                        .collect();
                    if !new_ids.is_empty() {
                        // [O] `QueueControl.getLastActionIdsArray` (`sync-v2-sub-worker.js:1606950`):
                        // sort descending, take at most 10 <= lastId, then reverse so `ids` is ascending.
                        new_ids.sort_by_key(|s| std::cmp::Reverse(s.parse::<u128>().unwrap_or(0)));
                        new_ids.dedup();
                        new_ids.truncate(10);
                        new_ids.reverse();
                        entry.ids = new_ids;
                    }
                }
            }
        }
    }
}

/// Fetch cloud message history (`getCM` in `sync-v2-sub-worker.b7bec208c4c8f73e09f8.js:14595433`, cmd `12506` / `12507`).
///
/// [O] Observed in module `1EWQ` (`sync-v2-sub-worker.js:1545933`):
/// Cloud message history (`/api/cm/getrecentv2` and `/api/cm/getoldv2` on `group_cloud_message`)
/// is enabled for Group conversations (`g<groupId>`) and My Cloud (`sendToMeId`).
pub async fn get_cloud_messages(
    s: &Session,
    conv_id: &str,
    global_msg_id: &str,
    is_old: bool,
    count: u32,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean_id = conv_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G');
    let is_send2me = s
        .login
        .as_ref()
        .map(|l| !l.send2me_id.is_empty() && l.send2me_id == clean_id)
        .unwrap_or(false);
    let mut map = serde_json::Map::new();
    map.insert("groupId".into(), json!(clean_id));
    map.insert(
        "globalMsgId".into(),
        json!(if global_msg_id.is_empty() || global_msg_id == "0" {
            "9223372036854775808"
        } else {
            global_msg_id
        }),
    );
    map.insert("count".into(), json!(count));
    map.insert("msgIds".into(), json!([]));
    map.insert("imei".into(), json!(s.imei));
    if is_send2me {
        map.insert("isOA".into(), json!(1));
    }
    map.insert("src".into(), json!(if is_old { 3 } else { 1 }));

    let body = Value::Object(map);
    let params = s.encoded_params(&body)?;
    let ep = if is_old {
        "/api/cm/getoldv2"
    } else {
        "/api/cm/getrecentv2"
    };
    let host = if s.domains.cloud_msg.is_empty() {
        crate::endpoints::GROUP_CM_API
    } else {
        &s.domains.cloud_msg
    };
    let url = format!(
        "{}{ep}?{}&params={params}&nretry=0",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let mut dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(d_str) = dec.get("data").and_then(Value::as_str) {
        let trimmed = d_str.trim();
        if (trimmed.starts_with('{') && trimmed.ends_with('}'))
            || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        {
            if let Ok(parsed_data) = serde_json::from_str::<Value>(trimmed) {
                dec["data"] = parsed_data;
            }
        }
    }
    Ok(dec)
}

/// Extract `(has_more, is_old, last_msg_id)` from a `/api/cm/getrecentv2` or `/api/cm/getoldv2` response.
pub fn parse_cloud_page_meta(resp: &Value) -> (bool, bool, Option<String>) {
    let data_node = resp
        .pointer("/data/data")
        .filter(|v| v.is_object())
        .or_else(|| resp.get("data").filter(|v| v.is_object()))
        .unwrap_or(resp);
    let has_more = data_node
        .get("hasMore")
        .and_then(|v| v.as_i64().or_else(|| v.as_bool().map(i64::from)))
        .unwrap_or(0)
        != 0;
    let is_old = data_node
        .get("isOld")
        .and_then(|v| v.as_i64().or_else(|| v.as_bool().map(i64::from)))
        .unwrap_or(0)
        != 0;
    let last_msg_id = data_node
        .get("lastMsgId")
        .and_then(|v| {
            v.as_str()
                .map(str::to_string)
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .filter(|s| !s.is_empty() && s != "0" && s.bytes().all(|b| b.is_ascii_digit()));
    (has_more, is_old, last_msg_id)
}

/// True when Zalo's cloud message endpoint returns `error_code = -69` (`STOP_RETRY`),
/// indicating there are no further older pages to fetch for this conversation.
pub fn is_cloud_stop_retry(err: &anyhow::Error) -> bool {
    err.downcast_ref::<crate::session::SessionError>()
        .map(|se| se.code == -69)
        .unwrap_or(false)
}

/// Call Zalo's native HTTP long-polling message endpoint (`getChatFromPolling`, cmd `99100`).
///
/// Uses a 12-second timeout matching `lp_chat` long-polling windows (`sync-v2-sub-worker.js:3498030`).
pub async fn get_chat_from_polling(s: &Session, state: &mut PollState) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let host = if s.domains.lp_chat.is_empty() {
        crate::endpoints::LP_CHAT_DEFAULT
    } else {
        &s.domains.lp_chat
    };
    let ts = crate::login::unix_now();
    let url = format!(
        "{}/?{}&params={}&ts={ts}",
        host.trim_end_matches('/'),
        s.common_params(),
        state.encode_params()
    );
    let fut = s.get(&url);
    match tokio::time::timeout(std::time::Duration::from_millis(12000), fut).await {
        Ok(Ok(resp)) => {
            let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
                if code != 0 {
                    let msg = dec
                        .get("error_message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown");
                    return Err(crate::session::SessionError::new(code, msg).into());
                }
            }
            state.update_from_response(&dec);
            Ok(dec)
        }
        Ok(Err(e)) => Err(e),
        Err(_) => Ok(json!({"error_code": 0, "data": {}})),
    }
}

/// Poll both `getChatFromPolling` (`lp_chat`) and `get-last-msgs` (`convers_api`),
/// merge all incoming/outgoing/group messages into `threads`, resolve unknown names,
/// and persist to `zalo_history.db` and `threads_cache.json`.
pub async fn poll_new_messages(
    s: &Session,
    state: &mut PollState,
    threads: &mut Vec<Thread>,
) -> Result<()> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    // 1. Poll live/offline message queues via `getChatFromPolling` (follow `more == 1` / `resetLastActionId` up to 3 batches)
    for _ in 0..3 {
        let Ok(lp_resp) = get_chat_from_polling(s, state).await else {
            break;
        };
        merge_previews(threads, &lp_resp);
        let data_node = lp_resp.get("data").unwrap_or(&lp_resp);
        let more = data_node.get("more").and_then(Value::as_i64).unwrap_or(0);
        let has_reset = pick_str(data_node, &["resetLastActionId"])
            .map(|r| r != "0" && !r.is_empty())
            .unwrap_or(false);
        if more == 0 && !has_reset {
            break;
        }
    }
    // 2. Poll conversation previews via `get-last-msgs` (both empty map and populated known thread IDs)
    if let Ok(preview_resp) = get_last_msgs(s, &[]).await {
        merge_previews(threads, &preview_resp);
    }
    let known_ids: Vec<String> = threads
        .iter()
        .filter(|t| !t.id.is_empty())
        .map(|t| {
            if t.is_group && !t.id.starts_with('g') && !t.id.starts_with("group_") {
                format!("g{}", t.id)
            } else {
                t.id.clone()
            }
        })
        .collect();
    for chunk in known_ids.chunks(25) {
        if let Ok(preview_resp) = get_last_msgs(s, chunk).await {
            merge_previews(threads, &preview_resp);
        }
    }
    // 2b. Sync Cloud của tôi (`send2me_id`) and group conversations via `/api/cm/getrecentv2`
    let send2me_id = s
        .login
        .as_ref()
        .map(|l| l.send2me_id.clone())
        .unwrap_or_default();
    if !send2me_id.is_empty() {
        if let Ok(cm_resp) = get_cloud_messages(s, &send2me_id, "0", false, 50).await {
            if let Some(t) = threads.iter_mut().find(|t| t.id == send2me_id) {
                merge_group_history(t, &cm_resp);
            } else {
                merge_previews(threads, &cm_resp);
            }
        }
    }
    let group_ids: Vec<String> = threads
        .iter()
        .filter(|t| t.is_group && !t.id.is_empty())
        .map(|t| t.id.clone())
        .collect();
    for gid in group_ids {
        if let Ok(cm_resp) = get_cloud_messages(s, &gid, "0", false, 50).await {
            if let Some(t) = threads.iter_mut().find(|t| t.id == gid) {
                merge_group_history(t, &cm_resp);
            }
        }
    }
    resolve_thread_names(s, threads).await;
    threads.retain(|t| !t.messages.is_empty() || !t.name.starts_with("Người dùng "));
    deduplicate_threads(threads, None);
    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
    let acc_db = crate::store::db_path_for_account(uin);
    if let Ok(mut store) = crate::store::MessageStore::open(&acc_db) {
        let _ = crate::store::persist_threads(&mut store, threads);
    }
    save_threads_cache_for(uin, threads);
    Ok(())
}

fn extract_content_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed == "sendBubbleMessage" {
                return None;
            }
            if (trimmed.starts_with('{') && trimmed.ends_with('}'))
                || (trimmed.starts_with('[') && trimmed.ends_with(']'))
            {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    if let Some(inner) = extract_content_text(&parsed) {
                        if !inner.is_empty() {
                            return Some(inner);
                        }
                    }
                    return None;
                }
            }
            Some(s.clone())
        }
        Value::Array(arr) => {
            for item in arr {
                let is_header = item
                    .get("type")
                    .and_then(Value::as_str)
                    .is_some_and(|t| t.starts_with("l.a.header."));
                if is_header {
                    if let Some(title) = item
                        .get("title")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        return Some(title.to_string());
                    }
                }
            }
            for item in arr {
                if let Some(inner) = extract_content_text(item) {
                    if !inner.trim().is_empty() {
                        return Some(inner);
                    }
                }
            }
            None
        }
        Value::Object(o) => {
            let href = o
                .get("href")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|h| {
                    !h.is_empty() && (h.starts_with("http://") || h.starts_with("https://"))
                });
            if o.get("action").and_then(Value::as_str) == Some("rtf") {
                if let Some(title) = o.get("title").and_then(Value::as_str) {
                    if let Some(params_s) = o.get("params").and_then(Value::as_str) {
                        return Some(format_incoming_zalo_rtf(title, params_s));
                    }
                    return Some(title.to_string());
                }
            }
            for k in [
                "description",
                "caption",
                "text",
                "msg",
                "title",
                "content",
                "message",
                "body",
            ] {
                if let Some(val) = o.get(k) {
                    match val {
                        Value::String(s) => {
                            let t = s.trim();
                            if !t.is_empty() && t != "sendBubbleMessage" {
                                if t.starts_with('{') && t.ends_with('}') {
                                    if let Some(inner) = extract_content_text(val) {
                                        if !inner.is_empty() {
                                            return Some(inner);
                                        }
                                    }
                                } else {
                                    return Some(s.clone());
                                }
                            }
                        }
                        Value::Object(_) => {
                            if let Some(inner) = extract_content_text(val) {
                                if !inner.is_empty() {
                                    return Some(inner);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            for nested_key in ["data", "params", "zinstant_msg", "customMsg"] {
                if let Some(nested) = o.get(nested_key) {
                    match nested {
                        Value::Object(_) => {
                            if let Some(inner) = extract_content_text(nested) {
                                if !inner.is_empty() {
                                    return Some(inner);
                                }
                            }
                        }
                        Value::String(s)
                            if s.trim().starts_with('{') || s.trim().starts_with('[') =>
                        {
                            if let Some(inner) = extract_content_text(nested) {
                                if !inner.is_empty() {
                                    return Some(inner);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            if let Some(vi_en) = o
                .get("vi")
                .or_else(|| o.get("en"))
                .or_else(|| o.get("previewTxt"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(vi_en.to_string());
            }
            if let Some(Value::String(s)) = o.get("fileName").or_else(|| o.get("name")) {
                if !s.trim().is_empty() {
                    return Some(format!("[Tập tin] {s}"));
                }
            }
            if let Some(link) = href {
                return Some(link.to_string());
            }
            None
        }
        _ => None,
    }
}

fn normalize_msg_type(it: &Value) -> String {
    let raw = it
        .get("msgType")
        .or_else(|| it.get("messageType"))
        .or_else(|| it.get("type"));
    match raw {
        Some(Value::String(s)) => s.to_ascii_lowercase(),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(1) => "chat.text".into(),
            Some(2) | Some(11) => "chat.photo".into(),
            Some(3) => "chat.voice".into(),
            Some(4) | Some(5) | Some(13) => "chat.sticker".into(),
            Some(6) => "chat.contact".into(),
            Some(7) => "chat.gif".into(),
            Some(15) | Some(21) => "chat.list.action".into(),
            Some(17) | Some(24) => "chat.location".into(),
            Some(18) => "chat.video".into(),
            Some(19) => "chat.file".into(),
            Some(20) | Some(31) => "chat.undo".into(),
            Some(25) => "chat.ecard".into(),
            Some(53) => "chat.webcontent.v2".into(),
            _ => n.to_string(),
        },
        _ => String::new(),
    }
}

fn extract_sticker_info(v: &Value) -> Option<(u64, u64, u32)> {
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    return extract_sticker_info(&parsed);
                }
            }
            None
        }
        Value::Object(o) => {
            let parse_u64 = |val: &Value| -> Option<u64> {
                match val {
                    Value::Number(n) => n.as_u64(),
                    Value::String(s) => s.parse::<u64>().ok(),
                    _ => None,
                }
            };
            let cat_id = o
                .get("catId")
                .or_else(|| o.get("cateId"))
                .and_then(parse_u64);
            let stk_id = o
                .get("stickerId")
                .or_else(|| o.get("id"))
                .and_then(parse_u64);
            let stk_type = o
                .get("type")
                .and_then(parse_u64)
                .map(|t| t as u32)
                .unwrap_or(7);
            if let Some(sid) = stk_id {
                if cat_id.is_some()
                    || o.contains_key("stickerId")
                    || o.contains_key("catId")
                    || o.contains_key("cateId")
                {
                    return Some((sid, cat_id.unwrap_or(0), stk_type));
                }
            }
            None
        }
        _ => None,
    }
}

/// Check whether `url` points to an image asset (Zalo photo CDN, local photo, or direct image URL, #72).
pub fn is_zalo_photo_cdn_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    if (!u.starts_with("http://") && !u.starts_with("https://") && !u.starts_with("local://"))
        || u.contains("/renewmedia")
    {
        return false;
    }
    let path_part = u.split('?').next().unwrap_or(&u);
    if [
        ".doc", ".docx", ".pdf", ".xls", ".xlsx", ".ppt", ".pptx", ".zip", ".rar", ".7z", ".tar",
        ".gz", ".txt", ".csv", ".mp4", ".mov", ".mkv", ".avi", ".mp3", ".m4a", ".wav", ".exe",
        ".dmg", ".apk",
    ]
    .iter()
    .any(|ext| path_part.ends_with(ext))
    {
        return false;
    }
    // Direct image file extensions anywhere (kể cả jxl/heic/avif Zalo dùng, #118)
    if [
        ".jpg", ".jpeg", ".png", ".webp", ".gif", ".bmp", ".ico", ".jfif", ".tif", ".tiff", ".tga",
        ".qoi", ".jxl", ".heic", ".heif", ".avif", ".svg",
    ]
    .iter()
    .any(|ext| path_part.ends_with(ext))
    {
        return true;
    }
    u.contains("photo-stal")
        || u.contains("photo-zmp")
        || u.contains("photo-aka")
        || u.contains("photo-link-talk")
        || u.contains("res-zalo")
        || u.contains("zpsocial")
        || ((u.contains("zdn.vn") || u.contains("zadn.vn"))
            && (path_part.contains("/jpg/")
                || path_part.contains("/png/")
                || path_part.contains("/webp/")
                || path_part.contains("/gif/")
                || path_part.contains("/gr/")
                || path_part.contains("/no/")
                || path_part.contains("/jxl/")
                || u.contains("zpcloud")
                || u.contains("zpg-r")
                || u.contains("zfcloud")))
}

/// Check that a remote URL does not target loopback, private RFC1918, or link-local destinations.
pub fn is_safe_external_image_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let without_scheme = if let Some(rest) = lower.strip_prefix("https://") {
        rest
    } else if let Some(rest) = lower.strip_prefix("http://") {
        rest
    } else {
        return false;
    };
    let host = without_scheme
        .split(&['/', '?', ':', '#'][..])
        .next()
        .unwrap_or("")
        .trim();
    !(host.is_empty()
        || host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host == "127.0.0.1"
        || host == "[::1]"
        || host == "::1"
        || host.starts_with("127.")
        || host.starts_with("10.")
        || host.starts_with("192.168.")
        || host.starts_with("169.254.")
        || (host.starts_with("172.") && {
            let parts: Vec<&str> = host.split('.').collect();
            parts
                .get(1)
                .and_then(|p| p.parse::<u8>().ok())
                .map(|b| (16..=31).contains(&b))
                .unwrap_or(false)
        }))
}

/// Sanitize and resolve the original sender filename for a Zalo file attachment (#74),
/// ensuring `/renewMedia` URLs never overwrite the sender's real filename.
pub fn resolve_attachment_file_name(title: Option<&str>, text: &str, url: &str) -> String {
    let is_usable_name = |s: &str| -> bool {
        let t = s.trim();
        !t.is_empty()
            && !t.starts_with("http://")
            && !t.starts_with("https://")
            && !t.eq_ignore_ascii_case("renewmedia")
            && !t.starts_with("renewMedia.")
            && !t.starts_with("renewmedia.")
            && !matches!(
                t,
                "[Tập tin]" | "[Chia sẻ]" | "[Hình ảnh]" | "[Video]" | "[Tin nhắn]"
            )
    };

    fn strip_prefix_tag(s: &str) -> &str {
        let t = s.trim();
        t.strip_prefix("[Tập tin]")
            .or_else(|| t.strip_prefix("[Chia sẻ]"))
            .map(str::trim)
            .unwrap_or(t)
    }

    let raw_candidate = title
        .map(strip_prefix_tag)
        .filter(|s| is_usable_name(s))
        .or_else(|| {
            let cleaned = strip_prefix_tag(text);
            is_usable_name(cleaned).then_some(cleaned)
        })
        .unwrap_or_else(|| {
            let path_seg = url
                .split('?')
                .next()
                .unwrap_or(url)
                .rsplit('/')
                .next()
                .unwrap_or("tap_tin_zalo");
            if path_seg.is_empty() || path_seg.eq_ignore_ascii_case("renewmedia") {
                "tap_tin_zalo"
            } else {
                path_seg
            }
        });

    let sanitized: String = raw_candidate
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim().trim_matches('.');
    if trimmed.is_empty() {
        "tap_tin_zalo".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Allowed audio extensions for direct OS player hand-off of voice attachments.
const ALLOWED_VOICE_EXTS: &[&str] = &["m4a", "mp3", "aac", "ogg", "wav", "opus"];

/// Construct a safe, non-executable local filename for a voice attachment.
pub fn safe_voice_attachment_filename(url: &str, file_name: &str, msg_id: &str) -> String {
    let clean_id: String = msg_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect();
    let safe_id = if clean_id.is_empty() {
        "unknown"
    } else {
        clean_id.as_str()
    };

    let clean_name = resolve_attachment_file_name(Some(file_name), file_name, url);
    let (stem_raw, ext_raw) = match clean_name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, e.to_ascii_lowercase()),
        _ => (clean_name.as_str(), String::new()),
    };
    let ext = if ALLOWED_VOICE_EXTS.contains(&ext_raw.as_str()) {
        ext_raw.as_str()
    } else {
        "m4a"
    };
    let clean_stem: String = stem_raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ' ') {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let trimmed_stem = clean_stem.trim().trim_matches('.');
    if trimmed_stem.is_empty() {
        format!("voice_{safe_id}.{ext}")
    } else {
        format!("voice_{safe_id}_{trimmed_stem}.{ext}")
    }
}

pub(crate) fn is_video_file_extension(ext: &str) -> bool {
    matches!(
        ext.trim()
            .trim_start_matches('.')
            .to_ascii_lowercase()
            .as_str(),
        "mp4" | "mov" | "mkv" | "webm" | "avi"
    )
}

/// Extract rich link/media card metadata (`link_url`, `link_title`, `link_desc`, `link_thumb`, `link_src`)
/// from a Zalo `chat.recommended` (`recommened.link`) or rich-object `content`.
type LinkInfoTuple = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn extract_link_info(v: &Value) -> LinkInfoTuple {
    match v {
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.starts_with('{') && trimmed.ends_with('}') {
                if let Ok(parsed) = serde_json::from_str::<Value>(trimmed) {
                    return extract_link_info(&parsed);
                }
            }
            (None, None, None, None, None)
        }
        Value::Object(o) => {
            // href là chính, nhưng nhiều payload ảnh/video chỉ có normalUrl/hdUrl/oriUrl/url/videoUrl
            // hoặc mỗi thumb (#118) — fallback theo thứ tự để không mất URL.
            let href = [
                "href",
                "normalUrl",
                "hdUrl",
                "oriUrl",
                "url",
                "videoUrl",
                "playUrl",
                "thumb",
                "hd",
            ]
            .iter()
            .filter_map(|k| o.get(*k).and_then(Value::as_str))
            .map(str::trim)
            .find(|h| !h.is_empty() && (h.starts_with("http://") || h.starts_with("https://")))
            .map(str::to_string);
            let Some(url) = href else {
                return (None, None, None, None, None);
            };
            let thumb = o
                .get("thumb")
                .or_else(|| o.get("hd"))
                .or_else(|| o.get("thumbUrl"))
                .or_else(|| o.get("video_thumb"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|t| {
                    !t.is_empty() && (t.starts_with("http://") || t.starts_with("https://"))
                })
                .map(str::to_string);
            let mut title = o
                .get("fileName")
                .or_else(|| o.get("name"))
                .or_else(|| o.get("title"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string);
            let desc = o
                .get("description")
                .or_else(|| o.get("caption"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string);
            let mut src = None;
            let mut file_ext: Option<String> = o
                .get("fileExt")
                .and_then(Value::as_str)
                .map(|s| s.trim().trim_start_matches('.').to_string())
                .filter(|s| !s.is_empty());
            let mut has_file_params =
                o.get("fileName").is_some() || url.to_ascii_lowercase().contains("/renewmedia");
            let mut has_duration = o.get("duration").is_some();

            let mut is_video = o.get("videoUrl").is_some()
                || o.get("video_width").is_some()
                || o.get("video_height").is_some()
                || url.to_ascii_lowercase().contains("video-")
                || url.to_ascii_lowercase().contains(".dlmd.me")
                || url.to_ascii_lowercase().contains("/video/")
                || file_ext.as_deref().is_some_and(is_video_file_extension);

            if let Some(params_str) = o.get("params").and_then(Value::as_str) {
                if let Ok(p_json) = serde_json::from_str::<Value>(params_str.trim()) {
                    if title.is_none() {
                        title = p_json
                            .get("fileName")
                            .or_else(|| p_json.get("mediaTitle"))
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                    }
                    if file_ext.is_none() {
                        file_ext = p_json
                            .get("fileExt")
                            .and_then(Value::as_str)
                            .map(|s| s.trim().trim_start_matches('.').to_string())
                            .filter(|s| !s.is_empty());
                    }
                    if p_json.get("video_width").is_some() || p_json.get("video_height").is_some() {
                        is_video = true;
                    }
                    has_duration |= p_json.get("duration").is_some();
                    if p_json.get("fileExt").is_some()
                        || p_json.get("fileSize").is_some()
                        || p_json.get("checksum").is_some()
                    {
                        has_file_params = true;
                    }
                    src = p_json
                        .get("src")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                }
            }
            let title_ext = title
                .as_deref()
                .filter(|name| !name.starts_with("http://") && !name.starts_with("https://"))
                .and_then(|name| name.rsplit_once('.'))
                .filter(|(base, ext)| {
                    !base.is_empty() && !ext.is_empty() && !ext.chars().any(char::is_whitespace)
                })
                .map(|(_, ext)| ext);
            let has_file_extension = file_ext.is_some() || title_ext.is_some();
            is_video |= file_ext.as_deref().is_some_and(is_video_file_extension)
                || title_ext.is_some_and(is_video_file_extension);
            is_video |= has_duration && !has_file_extension;
            if title.is_none() && file_ext.is_some() {
                title = Some(resolve_attachment_file_name(None, "", &url));
            }
            if let (Some(ref mut t), Some(ref ext)) = (&mut title, &file_ext) {
                let suffix = format!(".{ext}");
                if !t
                    .to_ascii_lowercase()
                    .ends_with(&suffix.to_ascii_lowercase())
                    && !t.starts_with("http://")
                    && !t.starts_with("https://")
                {
                    t.push_str(&suffix);
                }
            }
            if is_video {
                src = Some("Video Zalo".to_string());
                if title.is_none()
                    || title
                        .as_deref()
                        .is_some_and(|t| t.len() > 20 && !t.contains(' ') && !t.contains('.'))
                {
                    title = Some("Video".to_string());
                }
            } else if src.is_none() && has_file_params {
                src = Some("Tập tin Zalo".to_string());
            }
            if src.is_none() && is_zalo_photo_cdn_url(&url) {
                src = Some("Hình ảnh Zalo".to_string());
            }
            if src.is_none() {
                src = url
                    .split("://")
                    .nth(1)
                    .and_then(|rest| rest.split('/').next())
                    .filter(|h| !h.is_empty())
                    .map(str::to_string);
            }
            (Some(url), title, desc, thumb, src)
        }
        _ => (None, None, None, None, None),
    }
}

fn parse_embedded_json(v: &Value) -> Option<Value> {
    match v {
        Value::Object(_) | Value::Array(_) => Some(v.clone()),
        Value::String(s) => {
            let t = s.trim();
            if (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']'))
            {
                serde_json::from_str::<Value>(t).ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn pick_nonempty_str(o: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|s| !s.is_empty() && *s != "sendBubbleMessage")
        .map(str::to_string)
}

fn pick_http_url(o: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_string)
}

fn pick_action_url(o: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|k| o.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|s| s.starts_with("http://") || s.starts_with("https://") || s.starts_with("zalo://"))
        .map(str::to_string)
}

fn extract_oa_card_items(arr: &[Value]) -> Vec<OaCardItem> {
    let mut out = Vec::new();
    for entry in arr {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let item_type = obj.get("type").and_then(Value::as_str).unwrap_or("");
        let is_header = item_type.starts_with("l.a.header.")
            || obj
                .get("header")
                .or_else(|| obj.get("isHeader"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
        let title = pick_nonempty_str(obj, &["title", "name", "text"]).unwrap_or_default();
        let description = pick_nonempty_str(
            obj,
            &["description", "desc", "subTitle", "subtitle", "caption"],
        )
        .unwrap_or_default();
        let thumb = pick_http_url(
            obj,
            &["thumb", "thumbUrl", "image", "cover", "photo", "icon"],
        );
        let mut url = pick_action_url(obj, &["href", "url", "link"]);
        if url.is_none() {
            if let Some(p) = obj.get("params").and_then(parse_embedded_json) {
                if let Some(po) = p.as_object() {
                    url = pick_action_url(po, &["href", "url", "link"]);
                }
            }
        }
        if !title.is_empty() || thumb.is_some() {
            out.push(OaCardItem {
                is_header,
                title,
                description,
                thumb,
                url,
            });
        }
    }
    out
}

fn extract_oa_buttons_from_array(arr: &[Value], out: &mut Vec<OaCardButton>) {
    for entry in arr {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        let Some(label) = pick_nonempty_str(obj, &["title", "name", "label", "text"]) else {
            continue;
        };
        let action = pick_nonempty_str(obj, &["action", "actionId", "type"]);
        let mut url = pick_action_url(obj, &["href", "url", "link"]);
        if url.is_none() {
            if let Some(data_val) = obj.get("data").and_then(parse_embedded_json) {
                if let Some(data_obj) = data_val.as_object() {
                    url = pick_action_url(data_obj, &["href", "url", "link"]);
                }
            }
        }
        if url.is_none() {
            if let Some(p_val) = obj.get("params").and_then(parse_embedded_json) {
                if let Some(p_obj) = p_val.as_object() {
                    url = pick_action_url(p_obj, &["href", "url", "link"]);
                }
            }
        }
        if !out.iter().any(|b| b.label == label && b.url == url) {
            out.push(OaCardButton { label, url, action });
        }
    }
}

fn collect_oa_buttons(v: &Value, out: &mut Vec<OaCardButton>) {
    let Some(obj) = v.as_object() else {
        return;
    };
    for key in ["actions", "buttons"] {
        if let Some(arr) = obj.get(key).and_then(Value::as_array) {
            extract_oa_buttons_from_array(arr, out);
        }
    }
    for nested_key in ["customMsg", "data"] {
        if let Some(nested) = obj.get(nested_key).and_then(parse_embedded_json) {
            collect_oa_buttons(&nested, out);
        }
    }
}

fn collect_oa_nested_items(v: &Value) -> Vec<OaCardItem> {
    let Some(obj) = v.as_object() else {
        return Vec::new();
    };
    for key in ["elements", "list", "items", "articles"] {
        if let Some(arr) = obj.get(key).and_then(Value::as_array) {
            let parsed = extract_oa_card_items(arr);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }
    if let Some(custom) = obj.get("customMsg").and_then(parse_embedded_json) {
        let parsed = collect_oa_nested_items(&custom);
        if !parsed.is_empty() {
            return parsed;
        }
    }
    Vec::new()
}

fn extract_custom_msg_text(v: &Value) -> Option<String> {
    let obj = v.as_object()?;
    let custom = obj.get("customMsg").and_then(parse_embedded_json)?;
    let custom_obj = custom.as_object()?;
    if let Some(msg) = custom_obj.get("msg").and_then(Value::as_object) {
        if let Some(txt) = pick_nonempty_str(msg, &["vi", "en"]) {
            return Some(txt);
        }
    }
    pick_nonempty_str(custom_obj, &["msg", "description", "title", "text"])
}

fn build_oa_list_card(arr: &[Value]) -> Option<OaRichCard> {
    let parsed = extract_oa_card_items(arr);
    if parsed.is_empty() {
        return None;
    }
    let header_idx = parsed.iter().position(|it| it.is_header);
    let mut card = OaRichCard {
        card_type: "oa_list".to_string(),
        ..Default::default()
    };
    if let Some(idx) = header_idx {
        let header = &parsed[idx];
        card.banner_thumb = header.thumb.clone();
        if !header.title.is_empty() {
            card.title = Some(header.title.clone());
        }
        if !header.description.is_empty() {
            card.description = Some(header.description.clone());
        }
        card.url = header.url.clone();
        card.items = parsed
            .into_iter()
            .enumerate()
            .filter_map(|(i, it)| (i != idx).then_some(it))
            .collect();
    } else {
        card.items = parsed;
    }
    (!card.is_empty()).then_some(card)
}

fn decode_zinstant_data_payload(raw: &Value) -> Option<Value> {
    use base64::Engine;
    use std::io::Read;
    let parsed = parse_embedded_json(raw)?;
    let encoded = match &parsed {
        Value::Object(m) => {
            if m.contains_key("item") || m.contains_key("pcItem") || m.contains_key("post") {
                return Some(parsed);
            }
            m.get("data").and_then(Value::as_str)?
        }
        Value::String(s) => s.as_str(),
        _ => return None,
    };
    let clean = encoded.trim().trim_end_matches('=');
    if clean.is_empty() {
        return None;
    }
    let raw_bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(clean)
        .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(clean))
        .ok()?;
    const MAX_ZINSTANT_JSON: u64 = 256 * 1024;
    let mut out = Vec::new();
    if flate2::read::ZlibDecoder::new(&raw_bytes[..])
        .take(MAX_ZINSTANT_JSON)
        .read_to_end(&mut out)
        .is_ok()
        && !out.is_empty()
    {
        if let Ok(v) = serde_json::from_slice::<Value>(&out) {
            return Some(v);
        }
    }
    if raw_bytes.first().is_some_and(|b| *b == b'{' || *b == b'[') {
        if let Ok(v) = serde_json::from_slice::<Value>(&raw_bytes) {
            return Some(v);
        }
    }
    None
}

/// True when `url` is an HTTPS URL hosted directly on Zalo's `zadn.vn` CDN.
pub fn is_allowed_zinstant_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    if rest.chars().any(char::is_whitespace) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "zadn.vn" || host.ends_with(".zadn.vn")
}

/// Extract structured OA / MiniApp / ZInstant / ECard rich card metadata from a Zalo wire payload.
pub fn extract_oa_rich_card(msg_type: &str, raw_content_val: Option<&Value>) -> Option<OaRichCard> {
    let raw = raw_content_val?;
    let parsed = parse_embedded_json(raw)?;

    if let Some(arr) = parsed.as_array() {
        return build_oa_list_card(arr);
    }

    let obj = parsed.as_object()?;
    let action_str = obj
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();

    if action_str.starts_with("recommened.misscall")
        || action_str.starts_with("recommened.calling")
        || action_str.starts_with("recommened.receivecall")
        || action_str.starts_with("recommened.calltime")
        || action_str == "recommened.user"
        || action_str == "recommened.contact"
        || action_str == "recommened.stickerset"
    {
        return None;
    }

    let params_val = obj.get("params").and_then(parse_embedded_json);
    let params_obj_pre = params_val.as_ref().and_then(Value::as_object);
    let zinstant_data_val = obj
        .get("zinstant_data")
        .or_else(|| params_obj_pre.and_then(|p| p.get("zinstant_data")))
        .and_then(decode_zinstant_data_payload);
    let zinstant_val = obj
        .get("zinstant_msg")
        .and_then(parse_embedded_json)
        .or_else(|| {
            params_obj_pre
                .and_then(|p| p.get("zinstant_msg"))
                .and_then(parse_embedded_json)
        });
    let meta_val = zinstant_val
        .as_ref()
        .or(zinstant_data_val.as_ref())
        .or(params_val.as_ref());

    if msg_type == "chat.ecard" {
        let ecard_type = obj.get("type").and_then(Value::as_str).unwrap_or_default();
        if ecard_type == "7" || ecard_type == "client.onboarding" {
            return None;
        }
        let mut buttons = Vec::new();
        collect_oa_buttons(&parsed, &mut buttons);
        if let Some(p) = &params_val {
            collect_oa_buttons(p, &mut buttons);
        }
        let banner_thumb = pick_http_url(obj, &["href", "thumb", "image", "banner", "cover"]);
        let title = pick_nonempty_str(obj, &["title"]);
        let description = pick_nonempty_str(obj, &["description"]).or_else(|| {
            params_val
                .as_ref()
                .and_then(Value::as_object)
                .and_then(|p| pick_nonempty_str(p, &["previewTxt"]))
        });
        let card = OaRichCard {
            card_type: "ecard".to_string(),
            banner_thumb,
            title,
            description,
            url: None,
            source_label: None,
            items: Vec::new(),
            buttons,
            zinstant_html_url: None,
        };
        return (!card.is_empty()).then_some(card);
    }

    let is_webcontent = matches!(msg_type, "chat.webcontent" | "chat.webcontent.v2");
    let is_oa_action_type = msg_type == "chat.list.action"
        || action_str.contains("miniapp")
        || action_str.starts_with("oa.")
        || action_str.contains("zinstant");

    let mut buttons = Vec::new();
    collect_oa_buttons(&parsed, &mut buttons);
    if let Some(p) = &params_val {
        collect_oa_buttons(p, &mut buttons);
    }
    if let Some(z) = &zinstant_val {
        collect_oa_buttons(z, &mut buttons);
    }
    if let Some(zd) = &zinstant_data_val {
        collect_oa_buttons(zd, &mut buttons);
    }

    let mut items = collect_oa_nested_items(&parsed);
    if items.is_empty() {
        if let Some(m) = meta_val {
            items = collect_oa_nested_items(m);
        }
    }

    let zdata_obj = zinstant_data_val.as_ref().and_then(Value::as_object);
    let params_obj = params_obj_pre;
    let item_obj = params_obj
        .and_then(|p| p.get("item"))
        .or_else(|| zdata_obj.and_then(|z| z.get("item")))
        .and_then(Value::as_object);
    let pc_item_obj = params_obj
        .and_then(|p| p.get("pcItem"))
        .or_else(|| zdata_obj.and_then(|z| z.get("pcItem")))
        .and_then(Value::as_object);
    let zinstant_html_url = pc_item_obj
        .and_then(|m| pick_http_url(m, &["data_url"]))
        .filter(|u| is_allowed_zinstant_url(u))
        .or_else(|| {
            item_obj
                .and_then(|m| pick_http_url(m, &["data_url"]))
                .filter(|u| u.contains("data=html") && is_allowed_zinstant_url(u))
        });
    let bundle_val = item_obj
        .and_then(|m| m.get("bundle_data"))
        .and_then(parse_embedded_json)
        .or_else(|| {
            pc_item_obj
                .and_then(|m| m.get("bundle_data"))
                .and_then(parse_embedded_json)
        });
    let post_obj = bundle_val
        .as_ref()
        .and_then(Value::as_object)
        .and_then(|b| b.get("post"))
        .and_then(Value::as_object);

    if items.is_empty() {
        if let Some(arr) = bundle_val
            .as_ref()
            .and_then(Value::as_object)
            .and_then(|b| b.get("items"))
            .and_then(Value::as_array)
        {
            items = extract_oa_card_items(arr);
        }
    }

    let has_http_href =
        pick_http_url(obj, &["href", "normalUrl", "hdUrl", "oriUrl", "url"]).is_some();
    let banner_thumb = pick_http_url(
        obj,
        &["thumb", "thumbUrl", "image", "banner", "cover", "icon"],
    )
    .or_else(|| {
        post_obj.and_then(|p| pick_http_url(p, &["thumbnail", "thumb", "image", "banner", "cover"]))
    })
    .or_else(|| {
        meta_val
            .and_then(Value::as_object)
            .and_then(|m| pick_http_url(m, &["thumb", "thumbUrl", "image", "banner", "cover"]))
    });
    let title = pick_nonempty_str(obj, &["title", "name"])
        .or_else(|| post_obj.and_then(|p| pick_nonempty_str(p, &["title", "name"])))
        .or_else(|| {
            meta_val
                .and_then(Value::as_object)
                .and_then(|m| pick_nonempty_str(m, &["title", "name"]))
        });
    let description = pick_nonempty_str(obj, &["description", "caption", "subTitle"])
        .or_else(|| {
            post_obj.and_then(|p| pick_nonempty_str(p, &["description", "desc", "caption"]))
        })
        .or_else(|| meta_val.and_then(extract_custom_msg_text))
        .or_else(|| {
            meta_val
                .and_then(Value::as_object)
                .and_then(|m| pick_nonempty_str(m, &["description", "previewTxt"]))
        });
    let url = pick_action_url(obj, &["href", "url", "link"])
        .or_else(|| post_obj.and_then(|p| pick_action_url(p, &["url", "href", "link"])))
        .or_else(|| {
            meta_val
                .and_then(Value::as_object)
                .and_then(|m| pick_action_url(m, &["href", "url", "link"]))
        });
    let source_label = pick_nonempty_str(obj, &["src", "appName", "oaName"]).or_else(|| {
        meta_val
            .and_then(Value::as_object)
            .and_then(|m| pick_nonempty_str(m, &["src", "source", "appName", "oaName"]))
    });

    let is_banner_only_notice = !has_http_href
        && banner_thumb.is_some()
        && (title.is_some() || description.is_some())
        && obj.get("catId").is_none()
        && obj.get("stickerId").is_none()
        && obj.get("fileName").is_none();

    if !is_webcontent
        && !is_oa_action_type
        && items.is_empty()
        && buttons.is_empty()
        && zinstant_html_url.is_none()
        && !is_banner_only_notice
    {
        return None;
    }

    let is_miniapp = action_str.contains("miniapp")
        || url
            .as_deref()
            .is_some_and(|u| u.starts_with("zalo://") || u.contains("mini.zalo.me"))
        || meta_val
            .and_then(Value::as_object)
            .is_some_and(|m| m.contains_key("appId") || m.contains_key("miniAppId"));

    let card_type = if !items.is_empty() && msg_type == "chat.list.action" {
        "oa_list"
    } else if is_miniapp {
        "miniapp"
    } else if is_webcontent {
        "webcontent"
    } else if !items.is_empty() {
        "oa_list"
    } else {
        "banner"
    };

    let mut card = OaRichCard {
        card_type: card_type.to_string(),
        banner_thumb,
        title,
        description,
        url,
        source_label,
        items,
        buttons,
        zinstant_html_url,
    };
    if let (Some(t), Some(d)) = (card.title.as_deref(), card.description.as_deref()) {
        if t.trim() == d.trim() {
            card.description = None;
        }
    }
    (!card.is_empty()).then_some(card)
}

fn decode_basic_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
}

fn strip_html_tags_and_normalize(raw: &str) -> String {
    let mut text_only = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => text_only.push(ch),
            _ => {}
        }
    }
    let decoded = decode_basic_html_entities(&text_only);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_html_attr<'a>(tag: &'a str, attr: &str) -> Option<&'a str> {
    let mut offset = 0usize;
    while let Some(pos) = tag[offset..].find(attr) {
        let abs = offset + pos;
        let boundary_ok = abs == 0
            || tag.as_bytes()[abs - 1].is_ascii_whitespace()
            || tag.as_bytes()[abs - 1] == b'<';
        let after = abs + attr.len();
        if boundary_ok && tag[after..].starts_with('=') {
            let val_part = &tag[after + 1..];
            let mut chars = val_part.char_indices();
            if let Some((_, quote @ ('"' | '\''))) = chars.next() {
                if let Some(end) = val_part[1..].find(quote) {
                    return Some(&val_part[1..1 + end]);
                }
            }
        }
        offset = after;
    }
    None
}

fn resolve_zinstant_click_url(raw: &str) -> Option<String> {
    let decoded = decode_basic_html_entities(raw.trim());
    let t = decoded.trim();
    if t.starts_with("http://") || t.starts_with("https://") || t.starts_with("zalo://") {
        return Some(t.to_string());
    }
    if t.starts_with('{') {
        if let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(t) {
            return pick_action_url(&obj, &["url", "href", "link"]);
        }
    }
    None
}

fn parse_zinstant_attr_theme_urls(html: &str) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let Some(start_tag) = html.find("<zinstant-attr-theme>") else {
        return map;
    };
    let json_start = start_tag + "<zinstant-attr-theme>".len();
    let Some(rel_end) = html[json_start..].find("</zinstant-attr-theme>") else {
        return map;
    };
    let Ok(Value::Array(entries)) =
        serde_json::from_str::<Value>(&html[json_start..json_start + rel_end])
    else {
        return map;
    };
    for entry in entries {
        let Some(obj) = entry.as_object() else {
            continue;
        };
        for (class_name, attrs_val) in obj {
            let Some(attrs) = attrs_val.as_object() else {
                continue;
            };
            let url = attrs
                .get("data-click-data")
                .or_else(|| attrs.get("data-href"))
                .and_then(Value::as_str)
                .and_then(resolve_zinstant_click_url);
            if let Some(u) = url {
                let base_class = class_name.split("--").next().unwrap_or(class_name);
                map.entry(base_class.to_string()).or_insert(u);
            }
        }
    }
    map
}

fn find_first_class_url(
    tag: &str,
    url_map: &std::collections::HashMap<String, String>,
) -> Option<String> {
    let classes = extract_html_attr(tag, "class")?;
    for tok in classes.split_whitespace().rev() {
        if let Some(url) = url_map.get(tok) {
            return Some(url.clone());
        }
    }
    None
}

fn extract_zinstant_banner_url(html: &str) -> Option<String> {
    if let Some(img_pos) = html
        .find("id=\"img_banner\"")
        .or_else(|| html.find("id='img_banner'"))
    {
        let tag_start = html[..img_pos].rfind('<').unwrap_or(img_pos);
        if let Some(tag_end_rel) = html[tag_start..].find('>') {
            let img_tag = &html[tag_start..tag_start + tag_end_rel + 1];
            if let Some(src) = extract_html_attr(img_tag, "src").map(str::trim) {
                if src.starts_with("https://") || src.starts_with("http://") {
                    return Some(src.to_string());
                }
            }
            if let Some(classes) = extract_html_attr(img_tag, "class") {
                if let Some(st_s) = html.find("<style>") {
                    if let Some(rel_e) = html[st_s..].find("</style>") {
                        let style = &html[st_s..st_s + rel_e];
                        for cls in classes.split_whitespace().rev() {
                            let selector = format!(".{cls} ");
                            let selector_brace = format!(".{cls}{{");
                            if let Some(rule_pos) = style
                                .find(&selector)
                                .or_else(|| style.find(&selector_brace))
                            {
                                let rule_end = style[rule_pos..]
                                    .find('}')
                                    .map_or(style.len(), |r| rule_pos + r);
                                let rule = &style[rule_pos..rule_end];
                                if let Some(url_idx) = rule.find("url(") {
                                    let after = &rule[url_idx + 4..];
                                    if let Some(close_idx) = after.find(')') {
                                        let candidate = after[..close_idx]
                                            .trim()
                                            .trim_matches(|c| c == '"' || c == '\'');
                                        if candidate.starts_with("https://")
                                            || candidate.starts_with("http://")
                                        {
                                            return Some(candidate.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut search_from = 0usize;
    while let Some(link_rel) = html[search_from..].find("<link") {
        let tag_start = search_from + link_rel;
        let Some(tag_end_rel) = html[tag_start..].find('>') else {
            break;
        };
        let tag = &html[tag_start..tag_start + tag_end_rel + 1];
        search_from = tag_start + tag_end_rel + 1;
        let is_preload = extract_html_attr(tag, "rel") == Some("preload");
        let is_img = extract_html_attr(tag, "type").is_some_and(|t| t.starts_with("image/"));
        if is_preload && is_img {
            if let Some(href) = extract_html_attr(tag, "href").map(str::trim) {
                if (href.starts_with("https://") || href.starts_with("http://"))
                    && !href.contains("zds_ic_")
                    && !href.contains("/icon_")
                {
                    return Some(href.to_string());
                }
            }
        }
    }
    None
}

fn extract_tag_inner_by_id(html: &str, id_attr: &str, close_tag: &str) -> Option<String> {
    let needle_d = format!("id=\"{id_attr}\"");
    let needle_s = format!("id='{id_attr}'");
    let pos = html.find(&needle_d).or_else(|| html.find(&needle_s))?;
    let open_end = html[pos..].find('>')? + pos + 1;
    let close_rel = html[open_end..].find(close_tag)?;
    let cleaned = strip_html_tags_and_normalize(&html[open_end..open_end + close_rel]);
    (!cleaned.is_empty()).then_some(cleaned)
}

fn collect_p_paragraphs(slice: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(p_rel) = slice[pos..].find("<p") {
        let p_start = pos + p_rel;
        let next_ch = slice.as_bytes().get(p_start + 2).copied();
        if !matches!(next_ch, Some(b' ' | b'>' | b'\t' | b'\r' | b'\n')) {
            pos = p_start + 2;
            continue;
        }
        let Some(open_end_rel) = slice[p_start..].find('>') else {
            break;
        };
        let inner_start = p_start + open_end_rel + 1;
        let Some(close_rel) = slice[inner_start..].find("</p>") else {
            break;
        };
        let cleaned = strip_html_tags_and_normalize(&slice[inner_start..inner_start + close_rel]);
        if !cleaned.is_empty() {
            out.push(cleaned);
        }
        pos = inner_start + close_rel + 4;
    }
    out
}

/// Parse a Zalo ZInstant PC HTML document (`pcItem.data_url`) into an enriched [`OaRichCard`].
pub fn parse_zinstant_html(html: &str, base: &OaRichCard) -> Option<OaRichCard> {
    if html.trim().is_empty() {
        return None;
    }
    let url_map = parse_zinstant_attr_theme_urls(html);
    let banner_thumb = extract_zinstant_banner_url(html);
    let title = extract_tag_inner_by_id(html, "title", "</p>")
        .or_else(|| extract_tag_inner_by_id(html, "title", "</div>"))
        .or_else(|| extract_tag_inner_by_id(html, "title", "</span>"))
        .or_else(|| extract_tag_inner_by_id(html, "title", "</h1>"))
        .or_else(|| extract_tag_inner_by_id(html, "title", "</h2>"))
        .or_else(|| extract_tag_inner_by_id(html, "title", "</h3>"));

    let primary_url = html
        .find("id=\"content\"")
        .or_else(|| html.find("id='content'"))
        .and_then(|pos| {
            let start = html[..pos].rfind('<')?;
            let end = html[start..].find('>')? + start + 1;
            find_first_class_url(&html[start..end], &url_map)
        });

    let messages_desc = html
        .find("id=\"messages\"")
        .or_else(|| html.find("id='messages'"))
        .map(|pos| {
            let tail = &html[pos..];
            let end_rel = tail
                .find("id=\"messages_wmen\"")
                .or_else(|| tail.find("id=\"buttons\""))
                .or_else(|| tail.find("id=\"ReactionContainer\""))
                .unwrap_or(tail.len());
            collect_p_paragraphs(&tail[..end_rel]).join("\n")
        })
        .filter(|s| !s.is_empty());

    let mut buttons = Vec::new();
    if let Some(btn_pos) = html
        .find("id=\"buttons\"")
        .or_else(|| html.find("id='buttons'"))
    {
        let tail = &html[btn_pos..];
        let end_rel = tail
            .find("id=\"buttons_wmen\"")
            .or_else(|| tail.find("id=\"ReactionContainer\""))
            .unwrap_or(tail.len());
        let btn_slice = &tail[..end_rel];
        let mut search = 0usize;
        while let Some(b_rel) = btn_slice[search..].find("id=\"button_") {
            let attr_pos = search + b_rel;
            let tag_start = btn_slice[..attr_pos].rfind('<').unwrap_or(attr_pos);
            let Some(tag_end_rel) = btn_slice[tag_start..].find('>') else {
                break;
            };
            let btn_tag = &btn_slice[tag_start..tag_start + tag_end_rel + 1];
            let block_start = tag_start + tag_end_rel + 1;
            let next_btn = btn_slice[block_start..]
                .find("id=\"button_")
                .map_or(btn_slice.len(), |n| block_start + n);
            let block = &btn_slice[block_start..next_btn];
            let label = collect_p_paragraphs(block)
                .into_iter()
                .next()
                .unwrap_or_default();
            let btn_url = find_first_class_url(btn_tag, &url_map);
            if !label.is_empty()
                && !buttons
                    .iter()
                    .any(|b: &OaCardButton| b.label == label && b.url == btn_url)
            {
                buttons.push(OaCardButton {
                    label,
                    url: btn_url,
                    action: None,
                });
            }
            search = next_btn;
        }
    }

    let mut updated = base.clone();
    if banner_thumb.is_some() {
        updated.banner_thumb = banner_thumb;
    }
    if title.is_some() {
        updated.title = title;
    }
    if let Some(desc) = messages_desc {
        updated.description = Some(desc);
    }
    if let Some(u) = primary_url {
        updated.url = Some(u);
    }
    if !buttons.is_empty() {
        if updated.url.is_none() {
            updated.url = buttons.first().and_then(|b| b.url.clone());
        }
        updated.buttons = buttons;
    }
    if let (Some(t), Some(d)) = (updated.title.as_deref(), updated.description.as_deref()) {
        if t.trim() == d.trim() {
            updated.description = None;
        }
    }
    (updated.richness() > base.richness() || updated.description != base.description)
        .then_some(updated)
}

fn parse_chat_message(it: &Value) -> Option<ChatMessage> {
    let msg_type = normalize_msg_type(it);

    let raw_content_val = it
        .get("content")
        .or_else(|| {
            it.get("message")
                .and_then(|m| m.get("content"))
                .or_else(|| it.get("message"))
        })
        .or_else(|| it.get("msg"));

    let mut sticker_meta = raw_content_val.and_then(extract_sticker_info);
    if sticker_meta.is_none()
        && (msg_type == "chat.sticker" || msg_type == "sticker" || msg_type == "5")
    {
        sticker_meta = extract_sticker_info(it);
    }
    let (link_url, mut link_title, link_desc, mut link_thumb, mut link_src) = raw_content_val
        .map(extract_link_info)
        .unwrap_or((None, None, None, None, None));

    let mut content = raw_content_val
        .and_then(extract_content_text)
        .unwrap_or_default();

    // Voice & Video ưu tiên trước file: params voice/video có fileSize khiến extract_link_info
    // gán nhầm "Tập tin Zalo" (tin thoại/video hiện thành [Tập tin] token).
    let is_voice_msg = matches!(msg_type.as_str(), "chat.voice" | "voice" | "3");
    if is_voice_msg {
        link_src = Some("Thoại Zalo".to_string());
    }
    let is_video_msg = !is_voice_msg
        && (matches!(
            msg_type.as_str(),
            "chat.video" | "video" | "18" | "chat.video.msg"
        ) || link_src.as_deref() == Some("Video Zalo")
            || raw_content_val.and_then(|v| v.get("videoUrl")).is_some()
            || link_url.as_deref().is_some_and(|u| {
                let l = u.to_ascii_lowercase();
                l.ends_with(".mp4")
                    || l.ends_with(".mov")
                    || l.ends_with(".webm")
                    || l.contains("/video/")
                    || l.contains("videomedia")
                    || l.contains("video-")
                    || l.contains("video.")
                    || l.contains(".dlmd.me")
            }));
    if is_video_msg {
        link_src = Some("Video Zalo".to_string());
    }
    let is_undo_type = matches!(msg_type.as_str(), "chat.undo" | "undo" | "31");
    let oa_card = if !is_voice_msg && !is_video_msg && !is_undo_type && sticker_meta.is_none() {
        extract_oa_rich_card(&msg_type, raw_content_val)
    } else {
        None
    };
    let is_link_card_msg = !is_voice_msg
        && !is_video_msg
        && oa_card.is_none()
        && (matches!(
            msg_type.as_str(),
            "chat.link" | "link" | "6" | "share.link" | "chat.recommended"
        ) || (link_url.is_some()
            && (link_title.is_some() || link_desc.is_some())
            && link_src.as_deref() != Some("Hình ảnh Zalo")
            && link_src.as_deref() != Some("Tập tin Zalo")
            && link_src.as_deref() != Some("Video Zalo")
            && !matches!(
                msg_type.as_str(),
                "chat.photo" | "photo" | "2" | "11" | "chat.file" | "file" | "19" | "share.file"
            )));

    let is_photo_msg = !is_video_msg
        && !is_link_card_msg
        && oa_card.is_none()
        && (matches!(msg_type.as_str(), "chat.photo" | "photo" | "2" | "11")
            || link_src.as_deref() == Some("Hình ảnh Zalo")
            || link_url.as_deref().is_some_and(is_zalo_photo_cdn_url)
            || link_thumb.as_deref().is_some_and(is_zalo_photo_cdn_url));
    let is_file_msg = !is_voice_msg
        && !is_video_msg
        && oa_card.is_none()
        && (matches!(
            msg_type.as_str(),
            "chat.file" | "file" | "19" | "share.file"
        ) || link_src.as_deref() == Some("Tập tin Zalo")
            || link_url
                .as_deref()
                .is_some_and(|u| u.to_ascii_lowercase().contains("/renewmedia")));

    if is_video_msg && sticker_meta.is_none() {
        link_src = Some("Video Zalo".to_string());
        if link_thumb.is_none() {
            link_thumb = link_url.clone();
        }
        let is_raw_token_title = link_title
            .as_deref()
            .is_some_and(|t| t.len() > 20 && !t.contains(' ') && !t.contains('.'));
        if link_title.is_none() || is_raw_token_title {
            link_title = Some("Video".to_string());
        }
        let trimmed_c = content.trim();
        let is_raw_token_content = trimmed_c.len() > 20 && !trimmed_c.contains(' ');
        let is_raw_url_content =
            trimmed_c.starts_with("http://") || trimmed_c.starts_with("https://");
        if trimmed_c.is_empty()
            || is_raw_url_content
            || is_raw_token_content
            || trimmed_c.starts_with("[Tập tin]")
        {
            content = "[Video]".to_string();
        }
    } else if is_photo_msg && !is_file_msg && sticker_meta.is_none() {
        link_src = Some("Hình ảnh Zalo".to_string());
        if link_thumb.is_none() {
            link_thumb = link_url.clone();
        }
        let trimmed_c = content.trim();
        let is_raw_url_content =
            trimmed_c.starts_with("http://") || trimmed_c.starts_with("https://");
        if trimmed_c.is_empty() || is_raw_url_content {
            if let Some(cap) = link_desc.as_deref().map(str::trim).filter(|d| {
                !d.is_empty() && !d.starts_with("http://") && !d.starts_with("https://")
            }) {
                content = format!("[Hình ảnh] {cap}");
            } else {
                content = "[Hình ảnh]".to_string();
            }
        }
    } else if is_file_msg && sticker_meta.is_none() {
        link_src = Some("Tập tin Zalo".to_string());
        if link_url.is_some() || link_title.is_some() {
            let resolved_name = resolve_attachment_file_name(
                link_title.as_deref(),
                &content,
                link_url.as_deref().unwrap_or_default(),
            );
            if link_title.is_none()
                || link_title
                    .as_deref()
                    .is_some_and(|t| t.eq_ignore_ascii_case("renewmedia"))
            {
                link_title = Some(resolved_name.clone());
            }
            let final_title = link_title.as_deref().unwrap_or(&resolved_name);
            let trimmed_c = content.trim();
            if !trimmed_c.starts_with("[Tập tin]") {
                content = format!("[Tập tin] {final_title}");
            }
        }
    }
    if is_undo_type {
        content = "[Tin nhắn đã thu hồi]".to_string();
        sticker_meta = None;
    } else if sticker_meta.is_some() && (content.is_empty() || content.starts_with('{')) {
        content = "[Nhãn dán]".to_string();
    } else if content.is_empty() {
        if let Some(ref card) = oa_card {
            content = card
                .title
                .clone()
                .or_else(|| card.description.clone())
                .or_else(|| {
                    card.items
                        .iter()
                        .find(|it| !it.title.is_empty())
                        .map(|it| it.title.clone())
                })
                .unwrap_or_else(|| "[Tin nhắn OA]".to_string());
        }
    }
    if sticker_meta.is_none() {
        let parse_ami = |s: &str| -> Option<(u64, u64, u32)> {
            let pos = s.find("ami_fat_cat_")?;
            let num_str = s.get(pos + 12..pos + 14)?;
            let idx = num_str.parse::<u64>().ok()?;
            if (1..=15).contains(&idx) {
                Some((999000 + idx, 99901, 7))
            } else {
                None
            }
        };
        if let Some(m) = parse_ami(&content)
            .or_else(|| link_desc.as_deref().and_then(parse_ami))
            .or_else(|| link_title.as_deref().and_then(parse_ami))
            .or_else(|| link_url.as_deref().and_then(parse_ami))
        {
            sticker_meta = Some(m);
            content = "[Nhãn dán]".to_string();
        }
    }

    // Poll events ("X voted in the poll: …") carry an empty href/thumb and no text, and
    // used to fall through to the "[Hình ảnh]" label below.
    let is_poll_event = msg_type == "group.poll";
    if is_poll_event {
        let actor = it.get("dName").and_then(Value::as_str).unwrap_or_default();
        if let Some(notice) = raw_content_val.and_then(|c| poll_notice_text(c, actor)) {
            content = notice;
        }
    }

    if content.is_empty() {
        content = match msg_type.as_str() {
            "chat.sticker" | "sticker" | "4" | "5" | "13" => "[Nhãn dán]".to_string(),
            "chat.photo" | "photo" | "2" | "11" => "[Hình ảnh]".to_string(),
            "chat.voice" | "voice" | "3" => "[Tin nhắn thoại]".to_string(),
            "chat.video" | "video" | "18" => "[Video]".to_string(),
            "chat.file" | "file" | "19" => "[Tập tin]".to_string(),
            "chat.location" | "location" | "17" | "24" => "[Vị trí]".to_string(),
            "chat.contact" | "contact" | "6" => "[Danh thiếp]".to_string(),
            "chat.undo" | "undo" | "20" | "31" => "[Tin nhắn đã thu hồi]".to_string(),
            "chat.recommended" | "share.file" => "[Chia sẻ]".to_string(),
            _ => {
                let obj = it.get("content").or_else(|| it.get("message"));
                if let Some(o) = obj {
                    if o.get("catId").is_some()
                        || o.get("stickerId").is_some()
                        || o.get("id").is_some()
                    {
                        "[Nhãn dán]".to_string()
                    } else if [o.get("href"), o.get("thumb")]
                        .into_iter()
                        .flatten()
                        .any(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
                    {
                        "[Hình ảnh]".to_string()
                    } else if o.is_object() {
                        "[Tin nhắn]".to_string()
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            }
        };
    }

    let (undo_server_id, undo_client_id) = if is_undo_type {
        let pick_non_zero = |v: &Value, keys: &[&str]| -> Option<String> {
            keys.iter().find_map(|k| wire_identity(v.get(*k)))
        };
        let from_rv = raw_content_val.and_then(|rv| match rv {
            Value::Object(_) => Some((
                pick_non_zero(
                    rv,
                    &["globalMsgId", "msgId", "realMsgId", "undoMsgId", "srcMsgId"],
                ),
                pick_non_zero(rv, &["cliMsgId", "clientId", "client_message_id"]),
            )),
            Value::String(s) if s.trim().starts_with('{') => {
                serde_json::from_str::<Value>(s.trim()).ok().map(|parsed| {
                    (
                        pick_non_zero(
                            &parsed,
                            &["globalMsgId", "msgId", "realMsgId", "undoMsgId", "srcMsgId"],
                        ),
                        pick_non_zero(&parsed, &["cliMsgId", "clientId", "client_message_id"]),
                    )
                })
            }
            _ => None,
        });
        let srv = from_rv
            .as_ref()
            .and_then(|(s, _)| s.clone())
            .or_else(|| pick_non_zero(it, &["globalMsgId", "realMsgId", "undoMsgId", "srcMsgId"]));
        let cli = from_rv
            .and_then(|(_, c)| c)
            .or_else(|| pick_non_zero(it, &["cliMsgId", "clientId", "client_message_id"]));
        (srv, cli)
    } else {
        (None, None)
    };

    // Preserve the persisted canonical ID contract until a schema-aware migration
    // can replace legacy cliMsgId keys without duplicating cached messages.
    let msg_id = if is_undo_type {
        undo_server_id
            .clone()
            .or_else(|| undo_client_id.clone())
            .or_else(|| {
                ["msgId", "cliMsgId", "globalMsgId", "lastMsgId", "id"]
                    .iter()
                    .find_map(|key| wire_identity(it.get(*key)))
            })
            .unwrap_or_default()
    } else {
        ["msgId", "cliMsgId", "globalMsgId", "lastMsgId", "id"]
            .iter()
            .find_map(|key| wire_identity(it.get(*key)))
            .unwrap_or_default()
    };

    if content.is_empty() && msg_id.is_empty() {
        return None;
    }

    let uid_from = it
        .get("uidFrom")
        .or_else(|| it.get("fromUid"))
        .or_else(|| it.get("fromId"))
        .or_else(|| it.get("senderId"))
        .or_else(|| it.get("sender"))
        .and_then(|v| match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .unwrap_or_default();

    let display_sender = it
        .get("dName")
        .or_else(|| it.get("displayName"))
        .or_else(|| it.get("fromName"))
        .or_else(|| it.get("senderName"))
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| uid_from.clone());

    let is_outgoing = uid_from == "0"
        || uid_from.is_empty()
        || it
            .get("isOutgoing")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        || it
            .get("is_outgoing")
            .and_then(Value::as_i64)
            .map(|n| n == 1)
            .unwrap_or(false);

    let ts = it
        .get("ts")
        .or_else(|| it.get("cliMsgId"))
        .or_else(|| it.get("sendTime"))
        .or_else(|| it.get("serverTime"))
        .or_else(|| it.get("time"))
        .and_then(|v| match v {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.parse::<i64>().ok(),
            _ => None,
        })
        .unwrap_or(0);

    let time = if ts > 0 {
        crate::clock::message_time(ts)
    } else {
        crate::ui::clock()
    };

    let quote_val = it
        .get("quote")
        .and_then(parse_embedded_json)
        .filter(Value::is_object);
    let (reply_to_id, reply_to_sender, reply_to_text) = quote_val
        .as_ref()
        .map(extract_quote_reply_fields)
        .unwrap_or((None, None, None));
    let reply_to_thumb = quote_val
        .as_ref()
        .and_then(extract_quote_thumb_url)
        .map(|(u, _)| u);

    let (reactions, reaction_summaries) = {
        let mut summaries = crate::reactions::parse_reactions(it);
        if summaries.is_empty() {
            if let Some(c) = raw_content_val {
                summaries = crate::reactions::parse_reactions(c);
            }
        }
        let reacts = if !summaries.is_empty() {
            crate::reactions::legacy_emojis(&summaries)
        } else {
            let legacy = extract_reactions(it);
            if legacy.is_empty() {
                if let Some(c) = raw_content_val {
                    extract_reactions(c)
                } else {
                    Vec::new()
                }
            } else {
                legacy
            }
        };
        if summaries.is_empty() && !reacts.is_empty() {
            summaries = reacts
                .iter()
                .map(|e| crate::reactions::ReactionSummary {
                    emoji: e.clone(),
                    count: 1,
                    ..Default::default()
                })
                .collect();
        }
        (reacts, summaries)
    };

    // Voice: giữ params (duration/waveform/m4a) vào history_source để bubble
    // thoại hiển thị duration + waveform + nút chuyển thành chữ.
    let history_source = if is_voice_msg {
        raw_content_val.and_then(|rv| {
            let params_str = rv.get("params").and_then(Value::as_str)?;
            let mut params: Value = serde_json::from_str(params_str.trim()).ok()?;
            if let Some(obj) = params.as_object_mut() {
                // Giữ cả href để bubble biết URL gốc.
                if obj.get("href").is_none() {
                    if let Some(h) = rv.get("href").and_then(Value::as_str) {
                        obj.insert("href".into(), Value::String(h.to_string()));
                    }
                }
            }
            Some(params)
        })
    } else {
        None
    };

    let parsed_client_id = if is_undo_type {
        undo_client_id
            .clone()
            .or_else(|| {
                ["cliMsgId", "clientId", "client_message_id"]
                    .iter()
                    .find_map(|key| wire_identity(it.get(*key)))
            })
            .unwrap_or_default()
    } else {
        ["cliMsgId", "clientId", "client_message_id"]
            .iter()
            .find_map(|key| wire_identity(it.get(*key)))
            .unwrap_or_default()
    };

    let mut wire_ref = crate::message_model::WireMessageRef::from_raw(it);
    if is_undo_type && (undo_server_id.is_some() || undo_client_id.is_some()) {
        wire_ref.server_id = undo_server_id.map(Value::String);
        if let Some(cli) = undo_client_id {
            wire_ref.client_id = Some(Value::String(cli));
        }
    }

    let msg_kind = if is_poll_event {
        crate::message_model::MessageKind::System
    } else if sticker_meta.is_some() {
        crate::message_model::MessageKind::Sticker
    } else if is_voice_msg {
        crate::message_model::MessageKind::Voice
    } else if is_video_msg {
        crate::message_model::MessageKind::Video
    } else if is_file_msg {
        crate::message_model::MessageKind::File
    } else if msg_type == "chat.list.action"
        || oa_card.as_ref().is_some_and(|c| c.card_type == "oa_list")
    {
        crate::message_model::MessageKind::Action
    } else if matches!(
        msg_type.as_str(),
        "chat.webcontent" | "chat.webcontent.v2" | "chat.ecard"
    ) || oa_card.is_some()
    {
        crate::message_model::MessageKind::WebContent
    } else if is_link_card_msg {
        crate::message_model::MessageKind::Link
    } else if is_photo_msg {
        crate::message_model::MessageKind::Photo
    } else if link_url.is_some()
        && (link_title.is_some() || link_thumb.is_some() || link_desc.is_some())
    {
        crate::message_model::MessageKind::Link
    } else {
        crate::message_model::MessageKind::Text
    };

    Some(ChatMessage {
        kind: msg_kind,
        id: msg_id,
        client_message_id: parsed_client_id,
        wire_ref,
        sender: display_sender,
        text: content,
        time,
        is_outgoing,
        ts,
        delivery: if is_outgoing {
            crate::message_model::DeliveryState::ServerAccepted
        } else {
            crate::message_model::DeliveryState::Unknown
        },
        sticker_id: sticker_meta.map(|(sid, _, _)| sid),
        sticker_cate_id: sticker_meta.map(|(_, cid, _)| cid),
        sticker_type: sticker_meta.map(|(_, _, st)| st),
        reply_to_id,
        reply_to_sender,
        reply_to_text,
        reply_to_thumb,
        reactions,
        reaction_summaries,
        is_pinned: false,
        is_starred: false,
        link_url,
        link_title,
        link_desc,
        link_thumb,
        link_src,
        oa_card,
        media_group: if is_photo_msg {
            raw_content_val.and_then(MediaGroupLayout::from_content)
        } else {
            None
        },
        media_size: if is_photo_msg {
            raw_content_val.and_then(photo_size_from_content)
        } else if is_video_msg {
            raw_content_val.and_then(video_size_from_content)
        } else {
            None
        },
        history_source,

        ..Default::default()
    })
}

fn extract_reactions(it: &Value) -> Vec<String> {
    let mut res = Vec::new();
    if let Some(r) = it.get("reacts").or_else(|| it.get("reactions")) {
        let arr_opt = r
            .get("reactions")
            .and_then(Value::as_array)
            .or_else(|| r.as_array());
        if let Some(arr) = arr_opt {
            for item in arr {
                let icon = item
                    .as_str()
                    .or_else(|| item.get("rIcon").and_then(Value::as_str));
                if let Some(icon) = icon {
                    let em = icon_to_emoji(icon);
                    if !res.contains(&em.to_string()) {
                        res.push(em.to_string());
                    }
                }
            }
        }
    }
    res
}

fn is_group_flag(v: &Value) -> bool {
    v.get("isGroup")
        .map(|g| g.as_bool() == Some(true) || g.as_i64() == Some(1))
        .unwrap_or(false)
}

fn extract_message_thread_id_ext(
    entry: &Value,
    m_val: &Value,
    in_group_bucket: bool,
    cloud_thread_id: Option<&str>,
) -> Option<(String, bool)> {
    let is_group = in_group_bucket || is_group_flag(m_val) || is_group_flag(entry);

    // 1. Explicit `grid` field or `groupMsgs` bucket (`e.msgKey = GROUPID_PREFIX + e.idTo` in `sync-v2-sub-worker.js:3500340`)
    for obj in [m_val, entry] {
        if let Some(grid) = pick_str(obj, &["grid", "groupId"]) {
            if !grid.is_empty() && grid != "0" {
                let clean = grid.trim_start_matches("group_").to_string();
                return Some((clean, true));
            }
        }
    }
    if is_group {
        if let Some(gid) = pick_str(m_val, &["idTo", "toid", "toId", "threadId", "conversId"])
            .or_else(|| pick_str(entry, &["idTo", "toid", "toId", "threadId", "conversId"]))
        {
            if !gid.is_empty() && gid != "0" {
                let clean = gid.trim_start_matches("group_").to_string();
                return Some((clean, true));
            }
        }
    }

    // [O] `sync-v2-sub-worker.js:3500260`:
    //   `"0" == e.idTo && "0" == e.uidFrom && (e.idTo = "" + this.userId)`
    // [O] `sync-v2-sub-worker.js:829500` (`_filterDuplicatedMessages`):
    //   `e.isGroup ? e.msgKey : "0" == e.idTo ? e.uidFrom : e.idTo`
    let uid_from = pick_str(m_val, &["uidFrom", "fromUid", "fromId", "senderId"])
        .or_else(|| pick_str(entry, &["uidFrom", "fromUid", "fromId", "senderId"]))
        .unwrap_or_default();
    let id_to = pick_str(m_val, &["idTo", "toid", "toId"])
        .or_else(|| pick_str(entry, &["idTo", "toid", "toId"]))
        .unwrap_or_default();

    if let Some(cid) = cloud_thread_id.filter(|c| !c.is_empty()) {
        if ((id_to.is_empty() || id_to == "0") && (uid_from.is_empty() || uid_from == "0"))
            || id_to == cid
            || uid_from == cid
        {
            return Some((cid.to_string(), false));
        }
    }

    if !uid_from.is_empty() && uid_from != "0" && (id_to.is_empty() || id_to == "0") {
        // Incoming 1-1 message: peer sent it to us -> thread ID is `uid_from`
        Some((uid_from, false))
    } else if !id_to.is_empty() && id_to != "0" {
        // Outgoing 1-1 message or conversation wrapper with explicit `idTo` -> thread ID is `id_to`
        Some((id_to, false))
    } else if !uid_from.is_empty() && uid_from != "0" {
        Some((uid_from, false))
    } else {
        pick_str(
            m_val,
            &["threadId", "conversId", "userId", "friendId", "id"],
        )
        .or_else(|| {
            pick_str(
                entry,
                &["threadId", "conversId", "userId", "friendId", "id"],
            )
        })
        .filter(|s| s != "0" && !s.is_empty())
        .map(|s| (s, is_group))
    }
}

/// Fold a `get-last-msgs` or `getChatFromPolling` response into thread previews and conversation messages.
pub fn merge_previews(threads: &mut Vec<Thread>, resp: &Value) {
    let mut entries: Vec<(&Value, bool)> = Vec::new();
    let parsed_str_data: Option<Value> = resp
        .get("data")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str::<Value>(s.trim()).ok());
    let mut data_node = parsed_str_data
        .as_ref()
        .unwrap_or_else(|| resp.get("data").unwrap_or(resp));
    if let Some(inner_data) = data_node
        .get("data")
        .filter(|v| v.is_object() || v.is_array())
    {
        data_node = inner_data;
    }
    let cloud_tid: Option<String> = threads
        .iter()
        .find(|t| t.name.contains("Cloud của tôi"))
        .map(|t| t.id.clone());

    if let Some(arr) = data_node.as_array() {
        for item in arr {
            entries.push((item, is_group_flag(item)));
        }
    } else if let Some(obj) = data_node.as_object() {
        let mut found_list = false;
        for (key, is_grp) in [
            ("msgs", false),
            ("groupMsgs", true),
            ("pageMsgs", false),
            ("conversations", false),
            ("threads", false),
            ("allmsgs", false),
        ] {
            if let Some(arr) = obj.get(key).and_then(Value::as_array) {
                for item in arr {
                    entries.push((item, is_grp || is_group_flag(item)));
                }
                found_list = true;
            }
        }
        if let Some(cu_arr) = obj.get("clearUnreads").and_then(Value::as_array) {
            for cu in cu_arr {
                let Some(tid) = pick_str(cu, &["idTo", "threadId", "userId"]) else {
                    continue;
                };
                if tid.is_empty() || tid == "0" {
                    continue;
                }
                let is_grp = is_group_flag(cu);
                // Only auto-create 1-1 conversation threads from `clearUnreads`; disbanded groups
                // may linger in `clearUnreads` after removal, whereas active groups come from `get_groups`.
                if !is_grp && !threads.iter().any(|t| t.id == tid) {
                    threads.push(Thread {
                        presentation: Default::default(),
                        unread: Default::default(),
                        id: tid.clone(),
                        name: format!("Người dùng {tid}"),
                        preview: String::new(),
                        time: String::new(),
                        avatar: None,
                        is_group: false,
                        messages: Vec::new(),
                        vanish: None,
                    });
                }
            }
            found_list = true;
        }
        if !found_list {
            for (_, val) in obj {
                if val.is_object() {
                    entries.push((val, is_group_flag(val)));
                }
            }
        }
    }

    let mut message_indices: Vec<MessageIdentityIndex> = threads
        .iter()
        .map(|thread| {
            let mut index = MessageIdentityIndex::default();
            for (row, message) in thread.messages.iter().enumerate() {
                index.insert(message, row);
            }
            index
        })
        .collect();

    for (entry, is_grp_bucket) in entries {
        let mut raw_msgs: Vec<(&Value, bool)> = Vec::new();
        if let Some(arr) = entry.get("messages").and_then(Value::as_array) {
            for m in arr {
                raw_msgs.push((m, is_grp_bucket || is_group_flag(m)));
            }
        }
        if let Some(arr) = entry.get("msgs").and_then(Value::as_array) {
            for m in arr {
                raw_msgs.push((m, is_grp_bucket || is_group_flag(m)));
            }
        }
        if let Some(arr) = entry.get("groupMsgs").and_then(Value::as_array) {
            for m in arr {
                raw_msgs.push((m, true));
            }
        }
        if let Some(obj) = entry.get("lastMsg").filter(|v| v.is_object()) {
            raw_msgs.push((obj, is_grp_bucket || is_group_flag(obj)));
        }
        if let Some(obj) = entry.get("message").filter(|v| v.is_object()) {
            raw_msgs.push((obj, is_grp_bucket || is_group_flag(obj)));
        }
        if raw_msgs.is_empty()
            && (entry.get("content").is_some()
                || entry.get("msg").is_some()
                || entry.get("msgId").is_some())
        {
            raw_msgs.push((entry, is_grp_bucket));
        }

        for (m_val, is_grp) in raw_msgs {
            if m_val.get("msgType").and_then(Value::as_str) == Some("chat.reaction") {
                let events = crate::reactions::parse_reaction_events(m_val);
                for ev in events {
                    for t in threads.iter_mut() {
                        for m in t.messages.iter_mut() {
                            if (!ev.message_id.is_empty() && m.id == ev.message_id)
                                || (!ev.client_message_id.is_empty()
                                    && m.client_message_id == ev.client_message_id)
                            {
                                m.apply_reaction(&ev);
                            }
                        }
                    }
                }
                continue;
            }

            let Some(parsed) = parse_chat_message(m_val) else {
                continue;
            };

            let Some((tid, thread_is_group)) =
                extract_message_thread_id_ext(entry, m_val, is_grp, cloud_tid.as_deref())
            else {
                continue;
            };
            if parsed.oa_card.is_none() {
                let raw_mt = m_val.get("msgType").and_then(Value::as_str).unwrap_or("");
                let cval = m_val.get("content");
                let has_structured_content = cval.is_some_and(|v| {
                    v.is_object()
                        || v.is_array()
                        || v.as_str().is_some_and(|s| {
                            let t = s.trim_start();
                            t.starts_with('{') || t.starts_with('[')
                        })
                });
                if raw_mt.contains("webcontent")
                    || raw_mt.contains("list")
                    || raw_mt.contains("oa")
                    || raw_mt.contains("ecard")
                    || has_structured_content
                {
                    let c_keys: String = match cval {
                        Some(Value::Object(map)) => {
                            let mut ks: Vec<&str> = map.keys().map(String::as_str).collect();
                            ks.sort_unstable();
                            format!("obj[{}]", ks.join(","))
                        }
                        Some(Value::Array(arr)) => format!("arr({})", arr.len()),
                        Some(Value::String(s)) => {
                            if let Ok(pv) = serde_json::from_str::<Value>(s.trim()) {
                                match pv {
                                    Value::Object(map) => {
                                        let mut ks: Vec<&str> =
                                            map.keys().map(String::as_str).collect();
                                        ks.sort_unstable();
                                        format!("json_str_obj[{}]", ks.join(","))
                                    }
                                    Value::Array(arr) => format!("json_str_arr({})", arr.len()),
                                    _ => format!("str({})", s.len()),
                                }
                            } else {
                                format!("str({})", s.len())
                            }
                        }
                        Some(_) => "other".into(),
                        None => "none".into(),
                    };
                    let has_params = m_val.get("params").is_some();
                    crate::logger::log_sync(&format!(
                        "preview_diag tid={} mid={} mt={} content={} has_params={}",
                        tid, parsed.id, raw_mt, c_keys, has_params
                    ));
                }
            }

            if let Some(thread_index) = threads.iter().position(|thread| thread.id == tid) {
                let t = &mut threads[thread_index];
                let identities = &mut message_indices[thread_index];
                if thread_is_group {
                    t.is_group = true;
                }
                let is_incoming = !parsed.is_outgoing;
                let parsed_ts = parsed.ts;
                if let Some(row) = identities.find(&t.messages, &parsed) {
                    let existing = &mut t.messages[row];
                    identities.remove(existing, row);
                    existing.merge_reaction_metadata(&parsed);
                    merge_delivery_state(&mut existing.delivery, parsed.delivery);
                    merge_reply_metadata(existing, &parsed);
                    if existing.id.starts_with("out_")
                        && !parsed.id.is_empty()
                        && !parsed.id.starts_with("out_")
                    {
                        existing.id = parsed.id;
                    }
                    let is_undo_msg = parsed.text.trim() == "[Tin nhắn đã thu hồi]";
                    if parsed.ts > 0
                        && existing.ts != parsed.ts
                        && (!is_undo_msg || existing.ts == 0)
                    {
                        existing.ts = parsed.ts;
                        existing.time = parsed.time;
                    }
                    apply_recall_merge(existing, &parsed.text);
                    if existing.sticker_id.is_none() && parsed.sticker_id.is_some() {
                        existing.sticker_id = parsed.sticker_id;
                        existing.sticker_cate_id = parsed.sticker_cate_id;
                        existing.sticker_type = parsed.sticker_type;
                    }
                    if existing.link_url.is_none() && parsed.link_url.is_some() {
                        existing.link_url = parsed.link_url;
                        existing.link_title = parsed.link_title;
                        existing.link_desc = parsed.link_desc;
                        existing.link_thumb = parsed.link_thumb;
                        existing.link_src = parsed.link_src;
                        if !parsed.text.is_empty()
                            && !existing.text.starts_with("[Đã thu hồi]")
                            && existing.text.trim() != "[Tin nhắn đã thu hồi]"
                        {
                            existing.text = parsed.text;
                        }
                    }
                    if existing.oa_card.is_none() && parsed.oa_card.is_some() {
                        existing.oa_card = parsed.oa_card;
                        if existing.kind == crate::message_model::MessageKind::Text
                            && parsed.kind != crate::message_model::MessageKind::Text
                        {
                            existing.kind = parsed.kind;
                        }
                    }
                    if !parsed.reactions.is_empty() {
                        existing.reactions = parsed.reactions;
                    }
                    if !parsed.reaction_summaries.is_empty() {
                        crate::reactions::trace_count_change(
                            "merge_previews:overwrite_summaries",
                            &existing.id,
                            crate::reactions::total_count(&existing.reaction_summaries),
                            crate::reactions::total_count(&parsed.reaction_summaries),
                        );
                        existing.reaction_summaries = parsed.reaction_summaries;
                    }
                    existing.is_pinned = existing.is_pinned || parsed.is_pinned;
                    existing.is_starred = existing.is_starred || parsed.is_starred;
                    identities.insert(existing, row);
                } else {
                    identities.insert(&parsed, t.messages.len());
                    t.messages.push(parsed);
                }
                if is_incoming {
                    for em in t.messages.iter_mut() {
                        if em.is_outgoing && em.ts > 0 && (em.ts <= parsed_ts || parsed_ts == 0) {
                            em.delivery = crate::message_model::DeliveryState::Read;
                        }
                    }
                }
            } else {
                // New thread detected from incoming message!
                let default_name = if thread_is_group {
                    format!("Nhóm {}", tid)
                } else {
                    format!("Người dùng {}", tid)
                };
                let mut identities = MessageIdentityIndex::default();
                identities.insert(&parsed, 0);
                message_indices.push(identities);
                threads.push(Thread {
                    presentation: Default::default(),
                    unread: Default::default(),
                    id: tid,
                    name: default_name,
                    preview: parsed.text.clone(),
                    time: parsed.time.clone(),
                    avatar: None,
                    is_group: thread_is_group,
                    messages: vec![parsed],
                    vanish: None,
                });
            }
        }
    }

    for t in threads.iter_mut() {
        if !t.messages.is_empty() {
            t.messages.sort_by_key(|m| m.ts);
            repair_thread_quote_replies(&mut t.messages);
            if let Some(newest) = t.messages.last() {
                if !newest.text.is_empty() {
                    t.preview = newest.text.replace('\n', " ");
                    t.time = newest.time.clone();
                }
            }
        }
    }
}

/// Merge group history response into a thread's messages, sorted by timestamp and deduplicated by msg_id.
pub fn merge_group_history(thread: &mut Thread, resp: &Value) {
    let mut raw_msgs: Vec<&Value> = Vec::new();
    let parsed_str_data: Option<Value> = resp
        .get("data")
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str::<Value>(s.trim()).ok());
    let mut data_node = parsed_str_data
        .as_ref()
        .unwrap_or_else(|| resp.get("data").unwrap_or(resp));
    if let Some(inner_data) = data_node
        .get("data")
        .filter(|v| v.is_object() || v.is_array())
    {
        data_node = inner_data;
    }

    if let Some(arr) = data_node.as_array() {
        raw_msgs.extend(arr);
    } else if let Some(obj) = data_node.as_object() {
        for key in ["msgs", "groupMsgs", "messages"] {
            if let Some(arr) = obj.get(key).and_then(Value::as_array) {
                raw_msgs.extend(arr);
            }
        }
    }

    let clean_thread_id = thread
        .id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .to_string();

    let mut identities = MessageIdentityIndex::default();
    for (row, message) in thread.messages.iter().enumerate() {
        identities.insert(message, row);
    }

    for it in raw_msgs {
        if !clean_thread_id.is_empty() {
            if let Some(id_to) = pick_str(it, &["idTo", "toId", "grid", "groupId"]) {
                let clean_to = id_to
                    .trim_start_matches("group_")
                    .trim_start_matches('g')
                    .trim_start_matches('G');
                if !clean_to.is_empty() && clean_to != "0" && clean_to != clean_thread_id {
                    continue;
                }
            }
        }
        if let Some(m) = parse_chat_message(it) {
            if let Some(row) = identities.find(&thread.messages, &m) {
                let existing = &mut thread.messages[row];
                identities.remove(existing, row);
                existing.merge_reaction_metadata(&m);
                merge_delivery_state(&mut existing.delivery, m.delivery);
                merge_reply_metadata(existing, &m);
                if existing.id.starts_with("out_") && !m.id.is_empty() && !m.id.starts_with("out_")
                {
                    existing.id = m.id.clone();
                }
                let is_undo_msg = m.text.trim() == "[Tin nhắn đã thu hồi]";
                if m.ts > 0 && existing.ts != m.ts && (!is_undo_msg || existing.ts == 0) {
                    existing.ts = m.ts;
                    existing.time = m.time;
                }
                apply_recall_merge(existing, &m.text);
                if existing.sticker_id.is_none() && m.sticker_id.is_some() {
                    existing.sticker_id = m.sticker_id;
                    existing.sticker_cate_id = m.sticker_cate_id;
                    existing.sticker_type = m.sticker_type;
                }
                if existing.link_url.is_none() && m.link_url.is_some() {
                    existing.link_url = m.link_url;
                    existing.link_title = m.link_title;
                    existing.link_desc = m.link_desc;
                    existing.link_thumb = m.link_thumb;
                    existing.link_src = m.link_src;
                    if !m.text.is_empty()
                        && !existing.text.starts_with("[Đã thu hồi]")
                        && existing.text.trim() != "[Tin nhắn đã thu hồi]"
                    {
                        existing.text = m.text;
                    }
                }
                if existing.oa_card.is_none() && m.oa_card.is_some() {
                    existing.oa_card = m.oa_card;
                    if existing.kind == crate::message_model::MessageKind::Text
                        && m.kind != crate::message_model::MessageKind::Text
                    {
                        existing.kind = m.kind;
                    }
                }
                identities.insert(existing, row);
            } else {
                identities.insert(&m, thread.messages.len());
                thread.messages.push(m);
            }
        }
    }

    thread.messages.sort_by_key(|m| m.ts);
    repair_thread_quote_replies(&mut thread.messages);

    if let Some(newest) = thread.messages.last() {
        if !newest.text.is_empty() {
            thread.preview = newest.text.replace('\n', " ");
            thread.time = newest.time.clone();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FriendshipStatus {
    #[default]
    Unknown,
    Friend,
    OutgoingPending,
    IncomingPending,
    Stranger,
}

/// Parse `/api/friend/reqstatus` (`cmd 11430`) JSON into `FriendshipStatus`
/// (`compact-app-pc.js:8351970`: `is_friend`, `is_requested` = I requested you, `is_requesting` = you requested me).
pub fn parse_friendship_status_response(resp: &Value) -> FriendshipStatus {
    let d = resp
        .get("data")
        .and_then(|x| x.get("data").or(Some(x)))
        .unwrap_or(resp);
    let is_friend = d
        .get("is_friend")
        .or_else(|| d.get("isFriend"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
        })
        .unwrap_or(0);
    if is_friend == 1 {
        return FriendshipStatus::Friend;
    }
    let is_requesting = d
        .get("is_requesting")
        .or_else(|| d.get("isRequesting"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
        })
        .unwrap_or(0);
    if is_requesting == 1 {
        return FriendshipStatus::IncomingPending;
    }
    let is_requested = d
        .get("is_requested")
        .or_else(|| d.get("isRequested"))
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
        })
        .unwrap_or(0);
    if is_requested == 1 {
        return FriendshipStatus::OutgoingPending;
    }
    FriendshipStatus::Stranger
}

/// Returns `true` when a 1-1 thread is a Zalo system account or Official Account (OA)
/// that cannot be friended and must not display "Người lạ" / "Kết bạn" UI.
pub fn is_system_or_oa_thread(thread_id: &str, thread_name: &str) -> bool {
    let tid = thread_id.trim();
    if tid.starts_with("oa_") || tid.starts_with("OA_") {
        return true;
    }
    let norm = thread_name.trim().to_lowercase();
    if norm.is_empty() {
        return false;
    }
    const EXACT_NAMES: &[&str] = &[
        "zalo",
        "trợ lý kiki",
        "kiki",
        "thời tiết",
        "cloudotp",
        "zalopay",
        "zalo cloud",
        "zalo security",
        "zalo bảo mật",
        "zalo official",
        "zalo oa",
        "zalo video",
        "zalo mini app",
        "zalo stickers",
        "zing mp3",
        "zing news",
        "báo mới",
        "baomoi",
        "truyền thông số",
        "nạp điện thoại",
    ];
    if EXACT_NAMES.contains(&norm.as_str()) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "zalo ",
        "zalo-",
        "zalo –",
        "zstyle",
        "zalopay",
        "trợ lý ",
        "cloudotp",
        "tổng đài ",
        "cskh ",
        "thông báo ",
    ];
    PREFIXES.iter().any(|p| norm.starts_with(p))
}

/// Query `/api/friend/reqstatus` (`cmd 11430`) and return the typed `FriendshipStatus`.
pub async fn check_friendship_status(s: &Session, fid: &str) -> Result<FriendshipStatus> {
    let resp = get_friend_request_status(s, fid).await?;
    Ok(parse_friendship_status_response(&resp))
}

/// Check friendship status and clarify whether a `Stranger` result actually belongs to an OA (`type >= 1`).
pub async fn check_friendship_or_oa(s: &Session, fid: &str) -> Result<(FriendshipStatus, bool)> {
    let st = check_friendship_status(s, fid).await?;
    if st == FriendshipStatus::Stranger {
        if let Ok(profiles) = get_mini_profiles(s, &[fid.to_string()]).await {
            if let Some(p) = profiles.get(fid) {
                if profile_is_oa(p) == Some(true) {
                    return Ok((FriendshipStatus::Unknown, true));
                }
            }
        }
    }
    Ok((st, false))
}
/// Check friend request status with a target user (`/api/friend/reqstatus`, cmd `11430`).
pub async fn get_friend_request_status(s: &Session, fid: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[("fid", json!(fid)), ("imei", json!(s.imei))]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        &s.domains.friend
    };
    let url = format!(
        "{}/api/friend/reqstatus?{}&params={enc}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.get(&url).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Query `/api/social/profile/lastOnline` (`cmd 12090`) and return `(is_online, label)`
/// matching Zalo PC's `getLastActiveText` (`user_active_time = 5 minutes`).
pub async fn get_user_online_status(s: &Session, uid: &str) -> Result<(bool, String)> {
    if s.login.is_none() || uid.trim().is_empty() {
        return Ok((false, String::new()));
    }
    let body = obj(&[
        ("uid", json!(uid.trim())),
        ("conv_type", json!(1)),
        ("imei", json!(s.imei)),
    ]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.profile.is_empty() {
        crate::endpoints::PROFILE_WPA_CHAT
    } else {
        &s.domains.profile
    };
    let url = format!(
        "{}/api/social/profile/lastOnline?{}&params={enc}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let mut dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(d_str) = dec.get("data").and_then(Value::as_str) {
        if let Ok(parsed) = serde_json::from_str::<Value>(d_str.trim()) {
            dec["data"] = parsed;
        }
    }
    let d = dec
        .pointer("/data/data")
        .or_else(|| dec.get("data"))
        .unwrap_or(&dec);
    let show_online = d
        .pointer("/settings/show_online_status")
        .and_then(|v| v.as_bool().or_else(|| v.as_i64().map(|n| n != 0)))
        .unwrap_or(true);
    if !show_online {
        return Ok((false, String::new()));
    }
    let last_onl_raw = d
        .get("lastOnline")
        .and_then(|v| {
            v.as_i64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<i64>().ok()))
        })
        .unwrap_or(0);
    if last_onl_raw <= 0 {
        return Ok((false, String::new()));
    }
    let last_sec = if last_onl_raw > 10_000_000_000 {
        last_onl_raw / 1000
    } else {
        last_onl_raw
    };
    let now_sec = crate::login::unix_now();
    let diff_sec = (now_sec - last_sec).max(0);
    if diff_sec <= 300 {
        return Ok((true, "Vừa mới truy cập".into()));
    }
    let mins = diff_sec / 60;
    if mins < 60 {
        return Ok((false, format!("Truy cập {mins} phút trước")));
    }
    let hours = diff_sec / 3600;
    if hours < 24 {
        return Ok((false, format!("Truy cập {hours} giờ trước")));
    }
    let days = (diff_sec / 86400).min(7);
    Ok((false, format!("Truy cập {days} ngày trước")))
}

/// Send a friend request to a target user (`/api/friend/sendreq`, cmd `11424`).
pub async fn send_friend_request(s: &Session, to_id: &str, msg: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[
        ("toid", json!(to_id)),
        ("msg", json!(msg)),
        ("reqsrc", json!(30)),
        ("imei", json!(s.imei)),
        ("language", json!("vi")),
    ]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        &s.domains.friend
    };
    let url = format!(
        "{}/api/friend/sendreq?{}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={enc}")).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let err_msg = dec
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            anyhow::bail!("sendreq error {code}: {err_msg}");
        }
    }
    Ok(dec)
}

/// Accept a pending incoming friend request (`/api/friend/accept`, cmd `11427`).
pub async fn accept_friend_request(s: &Session, fid: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[("fid", json!(fid)), ("language", json!("vi"))]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        &s.domains.friend
    };
    let url = format!(
        "{}/api/friend/accept?{}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={enc}")).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let err_msg = dec
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            anyhow::bail!("accept error {code}: {err_msg}");
        }
    }
    Ok(dec)
}

/// Cancel / undo a pending outgoing friend request (`/api/friend/undo`, cmd `11441`).
pub async fn undo_friend_request(s: &Session, fid: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[("fid", json!(fid)), ("imei", json!(s.imei))]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        &s.domains.friend
    };
    let url = format!(
        "{}/api/friend/undo?{}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={enc}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Reject a pending incoming friend request (`/api/friend/reject`, cmd `11428`).
pub async fn reject_friend_request(s: &Session, fid: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[("fid", json!(fid)), ("imei", json!(s.imei))]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        &s.domains.friend
    };
    let url = format!(
        "{}/api/friend/reject?{}",
        host.trim_end_matches('/'),
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={enc}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PhoneLookupResult {
    pub user_id: String,
    pub display_name: String,
    pub zalo_name: String,
    pub phone: String,
    pub avatar: String,
    pub status: String,
    #[serde(default)]
    pub friendship: FriendshipStatus,
}

/// Normalize a Vietnamese or international phone string for Zalo's `/api/friend/profile/get`.
///
/// Converts leading `0` to `84` (e.g. `0912345678` -> `84912345678`), strips `+`, spaces, dots, and dashes.
pub fn normalize_phone_for_lookup(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(rest) = digits.strip_prefix('0') {
        format!("84{rest}")
    } else {
        digits
    }
}

/// Look up a Zalo user profile by phone number (`getUserByPhone` in `compact-app-pc.js:14306443`, cmd `11420`).
///
/// Endpoint: `GET {domains.friend}/api/friend/profile/get?{common}&params={encodeAES({ phone, avatar_size: 240, language: "vi", imei, reqSrc: 40 })}`
pub async fn find_user_by_phone(s: &Session, raw_phone: &str) -> Result<PhoneLookupResult> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let normalized = normalize_phone_for_lookup(raw_phone);
    if normalized.len() < 8 {
        anyhow::bail!("Số điện thoại không hợp lệ (cần ít nhất 9 chữ số)");
    }
    let body = obj(&[
        ("phone", json!(normalized)),
        ("avatar_size", json!(240)),
        ("language", json!("vi")),
        ("imei", json!(s.imei)),
        ("reqSrc", json!(40)),
    ]);
    let enc = s.encoded_params(&body)?;
    let host = if s.domains.friend.is_empty() {
        crate::endpoints::FRIEND_WPA_CHAT
    } else {
        s.domains.friend.trim_end_matches('/')
    };
    let url = format!(
        "{host}/api/friend/profile/get?{}&params={enc}",
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            if code == 216 {
                anyhow::bail!(
                    "Số điện thoại chưa đăng ký Zalo hoặc người dùng đã chặn tìm kiếm qua SĐT (mã 216)"
                );
            }
            let err_msg = dec
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("Không tìm thấy tài khoản");
            anyhow::bail!("{err_msg} (mã {code})");
        }
    }

    let data = dec.get("data").unwrap_or(&dec);
    let Some(uid) = pick_str(data, &["uid", "userId", "id", "globalId"]) else {
        anyhow::bail!("Không tìm thấy tài khoản Zalo ứng với số điện thoại này");
    };
    let display_name = pick_str(
        data,
        &["display_name", "displayName", "zalo_name", "zaloName"],
    )
    .unwrap_or_else(|| raw_phone.trim().to_string());
    let zalo_name = pick_str(
        data,
        &["zalo_name", "zaloName", "display_name", "displayName"],
    )
    .unwrap_or_else(|| display_name.clone());
    let avatar = pick_str(data, &["avatar", "avt"]).unwrap_or_default();
    let status = pick_str(data, &["status"]).unwrap_or_default();

    let friendship = check_friendship_status(s, &uid)
        .await
        .unwrap_or(FriendshipStatus::Unknown);

    Ok(PhoneLookupResult {
        user_id: uid,
        display_name,
        zalo_name,
        phone: raw_phone.trim().to_string(),
        avatar,
        status,
        friendship,
    })
}
/// Fetch a group poll (`GET group_poll /api/poll/detail`, cmd `12081`).
///
/// # Errors
/// Fails when logged out, on transport errors, or when the server rejects the poll
/// (see [`crate::poll::parse_poll_detail`]).
pub async fn get_poll_detail(s: &Session, poll_id: &str) -> Result<crate::poll::PollDetail> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let params = s.encoded_params(&crate::poll::detail_params(poll_id, &s.imei))?;
    let path = format!("/api/poll/detail?{}&params={params}", s.common_params());
    let resp = s.get_endpoint("group_poll", &path).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    crate::poll::parse_poll_detail(&resp)
}

/// Vote, change or clear a vote in a group poll (`GET group_poll /api/poll/vote`, cmd `12084`).
/// `option_ids` is the full new selection. Returns the options from the reply.
///
/// # Errors
/// Fails when logged out, on transport errors, or when the server rejects the vote
/// (code `166`: poll closed or locked).
pub async fn vote_poll(
    s: &Session,
    poll_id: &str,
    option_ids: &[i64],
) -> Result<Vec<crate::poll::PollOption>> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let params = s.encoded_params(&crate::poll::vote_params(poll_id, option_ids, &s.imei))?;
    let path = format!("/api/poll/vote?{}&params={params}", s.common_params());
    let resp = s.get_endpoint("group_poll", &path).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    let data = crate::poll::poll_response_data(&resp)?;
    Ok(crate::poll::parse_options(&data).unwrap_or_default())
}

/// Board topic type for a pinned chat message (`MSG_TOPIC` = 2 in Zalo's topic enum:
/// `TEXT_TOPIC=0`, `LINK_TOPIC=1`, `MSG_TOPIC=2`, `POLL_TOPIC=3`, `REMINDER_TOPIC=4`).
pub const MSG_TOPIC: i32 = 2;

/// Group id as the board API expects it: no `g`/`group_` prefix.
fn board_grid(thread_id: &str) -> String {
    thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim()
        .to_string()
}

/// Zalo answers HTTP 200 with `error_code` in the body; non-zero means the board call was refused
/// (permissions, stale grid, unsupported thread) and nothing changed server-side.
fn board_reject_nonzero(resp: Value) -> Result<Value> {
    let code = resp.get("error_code").and_then(Value::as_i64).unwrap_or(0);
    if code != 0 {
        let msg = resp
            .get("error_message")
            .and_then(Value::as_str)
            .filter(|m| !m.is_empty())
            .unwrap_or("board request rejected");
        anyhow::bail!("mã lỗi {code}: {msg}");
    }
    Ok(resp)
}

/// Topic `params` object for a pinned message, using the field names Zalo reads back
/// (`params.global_msg_id`, `params.client_msg_id`, `params.senderUid`, `params.msg_type`,
/// `params.title` — `getTopicDataFromMessage` in `compact-app-pc.js`).
fn message_topic_params(msg: &ChatMessage, thread_id: &str) -> Value {
    let title = if msg.sticker_id.is_some() {
        "[Nhãn dán]".to_string()
    } else {
        let trimmed = msg.text.trim();
        let mut s: String = trimmed.chars().take(120).collect();
        if trimmed.chars().count() > 120 {
            s.push('…');
        }
        if s.is_empty() {
            "[Tin nhắn]".to_string()
        } else {
            s
        }
    };
    let sender = if msg.is_outgoing {
        "0".to_string()
    } else {
        sidebar_sender_id(msg).unwrap_or_else(|| thread_id.to_string())
    };
    json!({
        "global_msg_id": msg.id,
        "client_msg_id": msg.client_message_id,
        "senderUid": sender,
        "title": title,
        "createTime": msg.ts,
    })
}

fn board_topic_body(grid: &str, thread_id: &str, msg: &ChatMessage, imei: &str) -> Value {
    json!({
        "grid": grid,
        "type": MSG_TOPIC,
        "color": -16777216,
        "emoji": "",
        "startTime": -1,
        "duration": -1,
        "params": message_topic_params(msg, thread_id).to_string(),
        "needPin": true,
        "pinAct": 1,
        "repeat": 0,
        "src": 0,
        "imei": imei,
    })
}

/// Pin one chat message.
///
/// Zalo stores a pinned message as a *board topic* of type `MSG_TOPIC` and pins it in the same
/// call. Groups: POST `groupboard-wpa` `/api/board/topic/createv2` (cmd `12007`). 1-1 chats:
/// GET `friendboard-wpa` `/api/friendboard/create` (cmd `12067`, confirmed by a live web capture).
pub async fn pin_message(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    msg: &ChatMessage,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let grid = board_grid(thread_id);
    let body = if is_group {
        board_topic_body(&grid, thread_id, msg, &s.imei)
    } else {
        // 1-1 uses the friend board: same topic fields, keyed by the peer uid.
        let mut v = board_topic_body(&grid, thread_id, msg, &s.imei);
        if let Some(obj) = v.as_object_mut() {
            obj.remove("grid");
            obj.insert("uid".into(), json!(grid));
        }
        v
    };
    let params = s.encoded_params(&body)?;
    if is_group {
        let url = format!(
            "{}/api/board/topic/createv2?{}",
            crate::endpoints::GROUP_BOARD,
            s.common_params()
        );
        let resp = s.post_form(&url, format!("params={params}")).await?;
        board_reject_nonzero(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    } else {
        let url = format!(
            "{}/api/friendboard/create?{}&params={params}",
            crate::endpoints::FRIEND_BOARD,
            s.common_params()
        );
        let resp = s.get(&url).await?;
        board_reject_nonzero(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    }
}

/// Unpin a chat message previously pinned with [`pin_message`].
pub async fn unpin_message(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    topic_id: &str,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    if topic_id.trim().is_empty() {
        // Without the board topic id the server has nothing to address; say so instead of letting
        // it answer with the opaque 114 "invalid parameter".
        anyhow::bail!("chưa có mã bảng tin (topic id) của tin nhắn này");
    }
    let grid = board_grid(thread_id);
    // Zalo unpins topics through the multi_unpin GET endpoint. Its `topics` array carries
    // `{topicId, topicType}` objects (module `L()` in `compact-app-pc.js`), not bare id strings —
    // sending strings is rejected with error 114 "invalid parameter".
    let topic_entry = json!({ "topicId": topic_id, "topicType": MSG_TOPIC });
    let body = if is_group {
        json!({ "grid": grid, "topics": [topic_entry], "boardVersion": 0 })
    } else {
        json!({ "uid": grid, "topics": [topic_entry], "boardVersion": 0 })
    };
    let params = s.encoded_params(&body)?;
    let url = if is_group {
        format!(
            "{}/api/board/multi_unpin?{}&params={params}",
            crate::endpoints::GROUP_BOARD,
            s.common_params()
        )
    } else {
        format!(
            "{}/api/friendboard/multi_unpin?{}&params={params}",
            crate::endpoints::FRIEND_BOARD,
            s.common_params()
        )
    };
    let resp = s.get(&url).await?;
    board_reject_nonzero(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// One pinned board item as the server reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardTopic {
    pub id: String,
    /// Message ids from `topic.params` (`global_msg_id` / `client_msg_id`), used to match the
    /// pinned message back to a loaded bubble.
    pub msg_ids: Vec<String>,
}

fn collect_msg_ids(params: &Value, out: &mut Vec<String>) {
    for key in ["global_msg_id", "client_msg_id", "msgId", "cliMsgId"] {
        if let Some(v) = params.get(key) {
            let s = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            if !s.is_empty() && s != "0" && !out.contains(&s) {
                out.push(s);
            }
        }
    }
}

/// Parse a board list response into topics. `data` is normally a JSON object, but some endpoints
/// hand it back as a JSON string.
pub fn parse_board_topics(resp: &Value) -> Vec<BoardTopic> {
    let mut data = resp.get("data").cloned().unwrap_or(Value::Null);
    if let Value::String(txt) = &data {
        data = serde_json::from_str::<Value>(txt).unwrap_or(Value::Null);
    }
    let mut raw: Vec<Value> = Vec::new();
    match &data {
        Value::Array(items) => raw.extend(items.iter().cloned()),
        Value::Object(map) => {
            for key in ["topics", "topic", "items", "data", "boards"] {
                match map.get(key) {
                    Some(Value::Array(items)) => raw.extend(items.iter().cloned()),
                    Some(v @ Value::Object(_)) => raw.push(v.clone()),
                    _ => {}
                }
            }
        }
        _ => {}
    }

    let mut out: Vec<BoardTopic> = Vec::new();
    for item in raw {
        let id = ["id", "topicId"]
            .iter()
            .find_map(|k| item.get(*k))
            .map(|v| match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                _ => String::new(),
            })
            .unwrap_or_default();
        if id.is_empty() {
            continue;
        }
        let mut msg_ids: Vec<String> = Vec::new();
        if let Some(params) = item.get("params") {
            let params = match params {
                Value::String(txt) => serde_json::from_str::<Value>(txt).unwrap_or(Value::Null),
                other => other.clone(),
            };
            collect_msg_ids(&params, &mut msg_ids);
        }
        out.push(BoardTopic { id, msg_ids });
    }
    out
}

fn board_trace(label: &str, detail: &str) {
    // Opt-in diagnostics: `CTDOZLITE_BOARD_TRACE=1` appends the board calls to `board_trace.log`
    // (gitignored). Off by default: payloads carry conversation content.
    if std::env::var("CTDOZLITE_BOARD_TRACE").ok().as_deref() != Some("1") {
        return;
    }
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("board_trace.log")
    {
        let _ = writeln!(f, "{label} | {detail}");
    }
}

async fn board_get_json(s: &Session, url: &str) -> Result<Value> {
    let resp = s.get(url).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    board_reject_nonzero(dec)
}

#[allow(dead_code)]
async fn board_post_json(s: &Session, url: &str, body: &Value) -> Result<Value> {
    let params = s.encoded_params(body)?;
    let resp = s.post_form(url, format!("params={params}")).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    board_reject_nonzero(dec)
}

/// Fetch the pinned board items of a conversation, so pins made elsewhere show up here too.
///
/// Zalo has two generations of this API and which one answers depends on the account/session, so
/// both are tried in order and the first accepted reply wins:
/// - 1-1: `GET /api/friendboard/list` (cmd `12065`), then `POST /api/board/oneone/list` (cmd `12432`).
/// - group: `GET /api/board/pin/list` (cmd `12001`), then `GET /api/board/list` (cmd `12140`).
pub async fn list_board_topics(
    s: &Session,
    thread_id: &str,
    is_group: bool,
) -> Result<Vec<BoardTopic>> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let grid = board_grid(thread_id);
    let mut errors: Vec<String> = Vec::new();

    if is_group {
        let body = json!({ "groupId": grid, "boardVersion": 0, "imei": s.imei });
        if let Ok(params) = s.encoded_params(&body) {
            let url = format!(
                "{}/api/board/pin/list?{}&params={params}",
                crate::endpoints::GROUP_BOARD,
                s.common_params()
            );
            match board_get_json(s, &url).await {
                Ok(v) => {
                    let topics = parse_board_topics(&v);
                    board_trace("pin/list", &format!("ok topics={}", topics.len()));
                    return Ok(topics);
                }
                Err(e) => {
                    board_trace("pin/list", &format!("err {e}"));
                    errors.push(format!("pin/list: {e}"));
                }
            }
        }
        let body = json!({
            "group_id": grid, "board_type": 0, "page": 0, "count": 50,
            "last_id": 0, "last_type": 0, "imei": s.imei,
        });
        if let Ok(params) = s.encoded_params(&body) {
            let url = format!(
                "{}/api/board/list?{}&params={params}",
                crate::endpoints::GROUP_BOARD,
                s.common_params()
            );
            match board_get_json(s, &url).await {
                Ok(v) => {
                    let topics = parse_board_topics(&v);
                    board_trace("board/list", &format!("ok topics={}", topics.len()));
                    return Ok(topics);
                }
                Err(e) => {
                    board_trace("board/list", &format!("err {e}"));
                    errors.push(format!("board/list: {e}"));
                }
            }
        }
    } else {
        let body = json!({
            "uid": grid, "page": 0, "count": 50, "boardVersion": 0, "imei": s.imei,
        });
        if let Ok(params) = s.encoded_params(&body) {
            let url = format!(
                "{}/api/friendboard/list?{}&params={params}",
                crate::endpoints::FRIEND_BOARD,
                s.common_params()
            );
            match board_get_json(s, &url).await {
                Ok(v) => {
                    let topics = parse_board_topics(&v);
                    board_trace("friendboard/list", &format!("ok topics={}", topics.len()));
                    return Ok(topics);
                }
                Err(e) => {
                    board_trace("friendboard/list", &format!("err {e}"));
                    errors.push(format!("friendboard/list: {e}"));
                }
            }
        }
        // `getListBoardOneOne`: GET, and everything except `objectData` sits inside that JSON
        // string — sending it as a POST body is what returned a generic -1.
        let object = json!({
            "uid": grid, "board_type": 0, "page": 0, "count": 50,
            "last_id": 0, "last_type": 0,
        });
        let body = json!({ "objectData": object.to_string() });
        if let Ok(params) = s.encoded_params(&body) {
            let url = format!(
                "{}/api/board/oneone/list?{}&params={params}",
                crate::endpoints::GROUP_BOARD,
                s.common_params()
            );
            match board_get_json(s, &url).await {
                Ok(v) => {
                    let topics = parse_board_topics(&v);
                    board_trace("oneone/list", &format!("ok topics={}", topics.len()));
                    return Ok(topics);
                }
                Err(e) => {
                    board_trace("oneone/list", &format!("err {e}"));
                    errors.push(format!("oneone/list: {e}"));
                }
            }
        }
    }

    anyhow::bail!("{}", errors.join(" · "))
}

/// Pin or unpin a conversation (`updatePinnedConversationsV2` @ `compact-app-pc.js:14354215`, cmd `12122`).
pub async fn update_pinned_conversation(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    pin: bool,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim_start_matches('u')
        .trim();
    let prefixed = if is_group {
        format!("g{clean}")
    } else {
        format!("u{clean}")
    };
    let body = json!({
        "actionType": if pin { 1 } else { 2 },
        "conversations": [prefixed],
        "tab": 0
    });
    let params = s.encoded_params(&body)?;
    let url = format!(
        "{}/api/pinconvers/updatev2?{}",
        s.domains.conversation,
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Mark a conversation as unread or read (`addMarkAsUnread` / `removeMarkAsUnread` @ `compact-app-pc.js:14299958`, cmd `12013` / `12014`).
pub async fn set_unread_mark(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    unread: bool,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim();
    let (convs_group, convs_user) = if is_group {
        (vec![clean], Vec::<&str>::new())
    } else {
        (Vec::<&str>::new(), vec![clean])
    };
    let (path, inner) = if unread {
        (
            "/api/conv/addUnreadMark",
            json!({
                "convsGroup": convs_group,
                "convsUser": convs_user,
                "imei": s.imei
            }),
        )
    } else {
        (
            "/api/conv/removeUnreadMark",
            json!({
                "convsGroup": convs_group,
                "convsUser": convs_user,
                "convsGroupData": [],
                "convsUserData": []
            }),
        )
    };
    let outer = json!({ "param": inner.to_string() });
    let params = s.encoded_params(&outer)?;
    let url = format!("{}{path}?{}", s.domains.conversation, s.common_params());
    let resp = s.post_form(&url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Wire action code for muting a conversation (`SET_MUTE` in Official Zalo PC JS).
pub const MUTE_ACTION_SET: u8 = 1;
/// Wire action code for unmuting a conversation (`UNSET_MUTE` in Official Zalo PC JS).
pub const MUTE_ACTION_UNSET: u8 = 3;

/// Build the decrypted JSON payload for `/api/social/profile/setmute`.
pub fn build_set_mute_payload(
    thread_id: &str,
    is_group: bool,
    duration_sec: i64,
    mute: bool,
    start_time: i64,
    imei: &str,
) -> Value {
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim();
    json!({
        "toid": clean,
        "duration": if mute { duration_sec } else { -1 },
        "action": if mute { MUTE_ACTION_SET } else { MUTE_ACTION_UNSET },
        "startTime": start_time,
        "muteType": if is_group { 2 } else { 1 },
        "imei": imei
    })
}

/// Mute or unmute notifications for a conversation (`setMuteConversation` @ `compact-app-pc.js`, cmd `11288`).
/// `duration_sec`: `3600` (1h), `14400` (4h), seconds until 8:00 AM, or `-1` (until reopened).
/// `mute`: `true` -> `action = 1` (`MUTE_ACTION_SET`), `false` -> `action = 3` (`MUTE_ACTION_UNSET`).
pub async fn set_mute_conversation(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    duration_sec: i64,
    mute: bool,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = build_set_mute_payload(
        thread_id,
        is_group,
        duration_sec,
        mute,
        crate::login::unix_now(),
        &s.imei,
    );
    let params = s.encoded_params(&body)?;
    let path = format!("/api/social/profile/setmute?{}", s.common_params());
    let resp = s
        .post_endpoint_form("profile", &path, format!("params={params}"))
        .await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Fetch the full mute snapshot (`chatEntries` + `groupChatEntries`) from Official Zalo PC
/// (`getMuteConversations` @ `default-login-main-startup-shared-worker.js`, cmd `11280`, #67).
pub async fn get_mute_conversations(s: &Session) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = json!({
        "imei": s.imei
    });
    let params = s.encoded_params(&body)?;
    let path = format!(
        "/api/social/profile/getmute?{}&params={params}",
        s.common_params()
    );
    let resp = s.get_endpoint("profile", &path).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Real-time mute/unmute control notification (`act_type: "mute"`, `act: "set" | "unset"`, #67).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MuteControlEvent {
    /// Canonical thread ID (`g<id>` for groups, `<id>` for 1-1 peers).
    pub thread_id: String,
    pub is_group: bool,
    pub muted: bool,
    /// Expiry Unix timestamp (`Some(ts)`), or `None` when indefinite (`duration == -1`) or unmuted.
    pub muted_until: Option<i64>,
    /// Value for `AppSettings::muted_threads` (`Some(-1)` for indefinite, `Some(until)` for timed, `None` when unmuted).
    pub settings_until: Option<i64>,
}

/// Parse `act_type: "mute"` items inside WebSocket `cmd 601`/`602`/`603` or `lp_control`
/// payloads (`_processMuteConversations` in Zalo PC `app.asar`, #67).
pub fn extract_mute_controls(data_node: &Value, now_unix: i64) -> Vec<MuteControlEvent> {
    let mut out = Vec::new();
    let mut candidates: Vec<&Value> = Vec::new();
    if let Some(arr) = data_node.get("controls").and_then(Value::as_array) {
        candidates.extend(arr.iter());
    } else if let Some(arr) = data_node.as_array() {
        for item in arr {
            if let Some(sub) = item.get("controls").and_then(Value::as_array) {
                candidates.extend(sub.iter());
            } else {
                candidates.push(item);
            }
        }
    } else {
        candidates.push(data_node);
    }

    for item in candidates {
        let c = item.get("content").unwrap_or(item);
        let act_type = c
            .get("act_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if act_type != "mute" {
            continue;
        }
        let act = c.get("act").and_then(Value::as_str).unwrap_or_default();
        let raw_data = c.get("data").unwrap_or(c);
        let parsed_data: Value;
        let d = if let Some(s) = raw_data.as_str() {
            if let Ok(v) = serde_json::from_str::<Value>(s) {
                parsed_data = v;
                &parsed_data
            } else {
                continue;
            }
        } else {
            raw_data
        };

        let raw_id = d
            .get("toId")
            .or_else(|| d.get("toid"))
            .or_else(|| d.get("id"))
            .and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_u64().map(|n| n.to_string()))
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            })
            .unwrap_or_default();
        let clean = raw_id
            .trim()
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G');
        if clean.is_empty() || clean == "0" {
            continue;
        }

        let mute_type = d
            .get("muteType")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(1);
        let is_group = mute_type == 2 || raw_id.starts_with('g') || raw_id.starts_with("group_");
        let thread_id = if is_group {
            format!("g{clean}")
        } else {
            clean.to_string()
        };

        let duration = d
            .get("duration")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(-1);
        let mute_mode = d
            .get("muteMode")
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(1);
        let start_time = d
            .get("startTime")
            .or_else(|| d.get("systemTime"))
            .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
            .unwrap_or(now_unix);

        let is_set = match act {
            "set" => mute_mode == 1 && duration != 0,
            "unset" => false,
            _ => {
                let action_code = d.get("action").and_then(Value::as_i64).unwrap_or(1);
                action_code == 1 && mute_mode == 1 && duration != 0
            }
        };

        if !is_set {
            out.push(MuteControlEvent {
                thread_id,
                is_group,
                muted: false,
                muted_until: None,
                settings_until: None,
            });
            continue;
        }

        if duration < 0 {
            out.push(MuteControlEvent {
                thread_id,
                is_group,
                muted: true,
                muted_until: None,
                settings_until: Some(-1),
            });
        } else {
            let until = start_time.saturating_add(duration);
            if until > now_unix {
                out.push(MuteControlEvent {
                    thread_id,
                    is_group,
                    muted: true,
                    muted_until: Some(until),
                    settings_until: Some(until),
                });
            } else {
                out.push(MuteControlEvent {
                    thread_id,
                    is_group,
                    muted: false,
                    muted_until: None,
                    settings_until: None,
                });
            }
        }
    }
    out
}

/// Real-time typing notification event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypingEvent {
    pub thread_id: String,
    pub uid: String,
    pub is_typing: bool,
}

/// Real-time message read receipt / seen event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenEvent {
    pub thread_id: String,
    pub uid: String,
    pub seen_ts: i64,
}

/// Parse `act_type: "typing"` and `act_type: "seen"` controls from WebSocket `ev.payload` or `lp_control`.
pub fn extract_typing_and_seen_controls(data_node: &Value) -> (Vec<TypingEvent>, Vec<SeenEvent>) {
    let mut typing_events = Vec::new();
    let mut seen_events = Vec::new();
    let mut candidates: Vec<&Value> = Vec::new();

    if let Some(arr) = data_node.get("controls").and_then(Value::as_array) {
        candidates.extend(arr.iter());
    } else if let Some(arr) = data_node.as_array() {
        for item in arr {
            if let Some(sub) = item.get("controls").and_then(Value::as_array) {
                candidates.extend(sub.iter());
            } else {
                candidates.push(item);
            }
        }
    } else {
        candidates.push(data_node);
    }

    for item in candidates {
        let c = item.get("content").unwrap_or(item);
        let act_type = c
            .get("act_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let act = c.get("act").and_then(Value::as_str).unwrap_or_default();

        let raw_data = c.get("data").unwrap_or(c);
        let parsed_data: Value;
        let d = if let Some(s) = raw_data.as_str() {
            if let Ok(v) = serde_json::from_str::<Value>(s) {
                parsed_data = v;
                &parsed_data
            } else {
                continue;
            }
        } else {
            raw_data
        };

        if act_type == "typing" || act == "typing" {
            let from_uid = d
                .get("fromUid")
                .or_else(|| d.get("uid"))
                .or_else(|| d.get("from"))
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                })
                .unwrap_or_default();

            let grid = d.get("grid").and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            });

            let to_id = d.get("toid").or_else(|| d.get("toId")).and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            });

            let thread_id = if let Some(g) = grid {
                if g.starts_with('g') || g.starts_with('G') {
                    g
                } else {
                    format!("g{g}")
                }
            } else if !from_uid.is_empty() {
                from_uid.clone()
            } else if let Some(t) = to_id {
                t
            } else {
                continue;
            };

            let is_typing = d
                .get("status")
                .and_then(Value::as_i64)
                .map(|s| s != 0)
                .unwrap_or(true);

            typing_events.push(TypingEvent {
                thread_id,
                uid: from_uid,
                is_typing,
            });
        } else if act_type == "seen" || act_type == "read" || act == "seen" {
            let from_uid = d
                .get("fromUid")
                .or_else(|| d.get("uid"))
                .or_else(|| d.get("from"))
                .and_then(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .or_else(|| v.as_i64().map(|n| n.to_string()))
                })
                .unwrap_or_default();

            let grid = d.get("grid").and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            });

            let to_id = d.get("toid").or_else(|| d.get("toId")).and_then(|v| {
                v.as_str()
                    .map(str::to_owned)
                    .or_else(|| v.as_i64().map(|n| n.to_string()))
            });

            let thread_id = if let Some(g) = grid {
                if g.starts_with('g') || g.starts_with('G') {
                    g
                } else {
                    format!("g{g}")
                }
            } else if !from_uid.is_empty() {
                from_uid.clone()
            } else if let Some(t) = to_id {
                t
            } else {
                continue;
            };

            let seen_ts = d
                .get("seenTime")
                .or_else(|| d.get("ts"))
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                .unwrap_or(0);

            seen_events.push(SeenEvent {
                thread_id,
                uid: from_uid,
                seen_ts,
            });
        }
    }

    (typing_events, seen_events)
}

/// Send typing indicator signal to recipient or group (`/api/message/typing` or `/api/group/typing`).
pub async fn send_typing(s: &Session, to_id: &str, is_group: bool) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let host = if s.domains.conversation.is_empty() {
        crate::endpoints::CONVERSATION_ZALOAPP
    } else {
        s.domains.conversation.trim_end_matches('/')
    };
    let clean_target = if is_group {
        to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
    } else {
        to_id
    };
    let ep = if is_group {
        "/api/group/typing"
    } else {
        "/api/message/typing"
    };
    let mut m = serde_json::Map::new();
    m.insert("status".into(), json!(1));
    m.insert("imei".into(), json!(s.imei));
    if is_group {
        m.insert("grid".into(), json!(clean_target));
    } else {
        m.insert("toid".into(), json!(clean_target));
    }
    let params = s.encoded_params(&Value::Object(m))?;
    let url = format!("{host}{ep}?{}", s.common_params());
    let r = s.post_form(&url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(r, s.session_key_bytes()).await)
}

/// Send a real-time "is typing" indicator to a 1-1 contact (`cmd 11144`, `/api/message/typing`)
/// or a group (`cmd 11196`, `/api/group/typing`), unless blocked by `block_typing`.
pub async fn send_typing_indicator(s: &Session, thread_id: &str, is_group: bool) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    if crate::session::privacy_blocker_state().0 {
        return Ok(json!({"error_code": 0, "data": {}}));
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim_start_matches('u')
        .trim();
    if clean.is_empty() {
        return Ok(json!({"error_code": 0, "data": {}}));
    }
    let (endpoint, path_and_q, body) = if is_group {
        (
            "group",
            format!("/api/group/typing?{}", s.common_params()),
            json!({
                "grid": clean,
                "imei": s.imei,
            }),
        )
    } else {
        (
            "chat",
            format!("/api/message/typing?{}", s.common_params()),
            json!({
                "toid": clean,
                "destType": 0,
                "imei": s.imei,
            }),
        )
    };
    let params = s.encoded_params(&body)?;
    let resp = s
        .post_endpoint_form(endpoint, &path_and_q, format!("params={params}"))
        .await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Send a "seen" receipt (`cmd 12118` `/api/message/seenv2` or `cmd 12124` `/api/group/seenv2`),
/// unless blocked by `block_seen`.
pub async fn send_seen_v2(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    last_msg_id: &str,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    if crate::session::privacy_blocker_state().2 {
        return Ok(json!({"error_code": 0, "data": {}}));
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim_start_matches('u')
        .trim();
    if clean.is_empty() || last_msg_id.trim().is_empty() {
        return Ok(json!({"error_code": 0, "data": {}}));
    }
    let (endpoint, path_and_q, body) = if is_group {
        (
            "group",
            format!("/api/group/seenv2?{}", s.common_params()),
            json!({
                "msgInfos": json!({
                    "data": [{ "gmi": last_msg_id, "cmi": last_msg_id }],
                    "grid": clean,
                }).to_string(),
                "imei": s.imei,
            }),
        )
    } else {
        (
            "chat",
            format!("/api/message/seenv2?{}", s.common_params()),
            json!({
                "msgInfos": json!({
                    "data": [{ "gmi": last_msg_id, "cmi": last_msg_id }],
                    "senderId": clean,
                }).to_string(),
                "imei": s.imei,
            }),
        )
    };
    let params = s.encoded_params(&body)?;
    let resp = s
        .post_endpoint_form(endpoint, &path_and_q, format!("params={params}"))
        .await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Request mobile message sync (`pullMobileMsg` @ `app.asar`, cmd `12000`, `file` endpoint, #68, #73).
/// Sends a wake-up/sync signal with a 2048-bit RSA SPKI DER public key to the user's phone Zalo client.
pub async fn request_phone_sync(s: &Session, public_key: &str) -> Result<Value> {
    let temp_key = crate::history_sync::latest_mobile_temp_key();
    request_phone_sync_with_temp_key(s, public_key, &temp_key).await
}

/// Request mobile message sync (`pullMobileMsg`, cmd `12000`) with an explicit `temp_key`
/// (received from `transfer_after_login` control event or empty for manual request).
pub async fn request_phone_sync_with_temp_key(
    s: &Session,
    public_key: &str,
    temp_key: &str,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = json!({
        "pc_name": s.computer_name,
        "public_key": public_key,
        "from_seq_id": 0,
        "is_retry": 0,
        "min_seq_id": 0,
        "temp_key": temp_key,
        "imei": s.imei
    });
    let params = s.encoded_params(&body)?;
    let path = format!(
        "/api/message/pull_mobile_msg?{}&params={params}",
        s.common_params()
    );
    if let Ok(resp) = s.get_endpoint("file", &path).await {
        let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
        if dec.get("error_code").and_then(Value::as_i64) == Some(0) {
            return Ok(dec);
        }
    }
    let post_url = format!(
        "{}/api/message/pull_mobile_msg?{}",
        s.domains.file,
        s.common_params()
    );
    let resp = s.post_form(&post_url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Wake-up điện thoại cho Sync V2 (`cmd 592`). Zalo PC gửi wake-up TRƯỚC, chờ
/// user xác nhận trên điện thoại, RỒI mới gửi `cmd 590` (xem sync state machine
/// `waiting_for_mobile_open` → `USER_CONFIRM` → sync trong sync-v2-sub-worker.js).
/// Gửi 590 quá sớm khiến phone bỏ qua, chỉ hiện "đang đồng bộ" mà không nén.
/// Trả về `sync_id` để dùng cho [`send_sync_v2_request`].
pub async fn wake_phone_sync_v2(s: &Session) -> Result<String> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    // Đúng Zalo `generateRandomString(32)`: 32 ký tự base62 (A-Za-z0-9),
    // KHÔNG phải hex. Phone/server validate format, hex bị bỏ qua.
    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
    let sync_id = crate::param_cipher::random_base62(32);
    crate::history_sync::set_active_v2_sync_id(Some(sync_id.clone()));
    // Sync V2 BẮT BUỘC có keypair thật từ WASM libzproto (host bằng wasmtime,
    // không cần Node.js). Fail rõ ở đây thay vì gửi request rác.
    // The loader's error already says how to fix a missing Zalo PC / WASM.
    crate::history_sync::generate_sync_v2_keys_for(uin)
        .map_err(|e| anyhow::anyhow!("Không sinh được khóa Sync V2: {e}"))?;
    crate::logger::log_sync(&format!(
        "V2 session mở: sync={}",
        sync_id.chars().take(8).collect::<String>()
    ));
    // KHÔNG gửi 592 ở đây: Zalo chỉ dùng 592 wake-up cho session ĐÃ tồn tại
    // (shared-worker.js `session.wakeup()`). Lệnh mở màn là 590.
    Ok(sync_id)
}

/// Tạo payload cho SyncFull v2 request theo đúng Zalo PC (`shared-worker.js:282247` & `314736`).
/// Khi `partitions` rỗng: gửi `type: "conversation"` với partition `"conversations"`.
/// Khi `partitions` có phần tử: gửi `type: "message"` với queries tương ứng.
pub fn build_sync_v2_payload(
    s: &Session,
    sync_id: &str,
    partitions: &[String],
) -> Result<serde_json::Value> {
    let temp_key = crate::history_sync::latest_mobile_temp_key();
    let keys = crate::history_sync::current_v2_keys()
        .map_err(|_| anyhow::anyhow!("chưa có khóa Sync V2 — gọi wake_phone_sync_v2 trước"))?;
    let (ik_pub, ek_pub) = (keys.ik_pub.clone(), keys.ek_pub.clone());

    // Zalo PC 26.11.12 `shared-worker.js` uses 1_000 for conversations and 100_000 for messages;
    // keeping limits within i32 prevents mobile JSON/protobuf decoders from rejecting the request.
    let (req_type, queries) = if partitions.is_empty() {
        (
            "conversation",
            vec![json!({
                "partition": "",
                "from": 0,
                "to": 9_007_199_254_740_991_i64,
                "limit": 1_000_i64
            })],
        )
    } else {
        let q: Vec<serde_json::Value> = partitions
            .iter()
            .map(|p| {
                let partition_str = if p.starts_with("oneone/") || p.starts_with("group/") {
                    p.clone()
                } else {
                    format!("oneone/{p}")
                };
                json!({
                    "partition": partition_str,
                    "from": 0,
                    "to": 9_007_199_254_740_991_i64,
                    "limit": 100_000_i64
                })
            })
            .collect();
        ("message", q)
    };

    Ok(json!({
        "syncId": sync_id,
        "syncType": 0, // No.d.SyncFull = 0
        "ek": ek_pub,
        "ik": ik_pub,
        "toDevice": 0, // No.c.Mobile = 0
        "tempKey": temp_key,
        "deviceName": s.computer_name,
        "req": {
            "type": req_type,
            "priority": 1,
            "queries": queries,
            "batchSize": 2000
        },
        "ver": 1,
        "ussidx": 0
    }))
}

/// Gửi yêu cầu đồng bộ tin nhắn qua HTTP endpoint `/api/transfer-sync-v2/request-sync` (cmd `12888`, file domain).
/// Zalo PC gọi hàm này (`ge.requestSyncMessage`) song song hoặc trước WebSocket để đăng ký phiên sync với server.
pub async fn request_phone_sync_v2_http(
    s: &Session,
    req_id: &str,
    sync_data: &Value,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = json!({
        "reqId": req_id,
        "data": sync_data.to_string()
    });
    let params = s.encoded_params(&body)?;
    let path = format!(
        "/api/transfer-sync-v2/request-sync?{}&params={params}",
        s.common_params()
    );
    if let Ok(resp) = s.get_endpoint("file", &path).await {
        let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
        if dec.get("error_code").and_then(Value::as_i64) == Some(0) {
            return Ok(dec);
        }
    }
    let get_url = format!(
        "{}/api/transfer-sync-v2/request-sync?{}&params={params}",
        s.domains.file,
        s.common_params()
    );
    let resp = match s.get(&get_url).await {
        Ok(v) => v,
        Err(_) => s.post_form(&get_url, format!("params={params}")).await?,
    };
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Tra cứu danh sách partition (`oneone/<globalId>` và `group/<globalId>`) đúng chuẩn Zalo PC
/// (`GetGlobalNoisedIdsHandler` @ `app.asar`: `getprofiles/v2` → `profile.globalId` cho 1-1,
/// `getmg-v2` → `groupInfo.globalId` cho nhóm; KHÔNG dùng `/api/znoise` vì `znoise` trả ID khác
/// khiến iPhone báo `transfer_error` `err=999` cho mọi partition).
pub async fn resolve_thread_partitions(s: &Session, threads: &[Thread]) -> Vec<String> {
    let own_uin = s
        .login
        .as_ref()
        .map(|l| l.uin.trim().to_string())
        .unwrap_or_default();
    let send2me_id = s
        .login
        .as_ref()
        .map(|l| l.send2me_id.trim().to_string())
        .unwrap_or_default();

    let mut fids: Vec<String> = Vec::new();
    // (clean_numeric_gid, original_thread_id)
    let mut gids: Vec<(String, String)> = Vec::new();

    for t in threads {
        let tid = t.id.trim();
        if tid.is_empty() || (!send2me_id.is_empty() && tid == send2me_id) {
            continue;
        }
        if t.is_group || tid.starts_with('g') || tid.starts_with("group_") {
            let clean = tid
                .trim_start_matches("group_")
                .trim_start_matches('g')
                .trim_start_matches('G')
                .trim();
            if !clean.is_empty()
                && clean.bytes().all(|b| b.is_ascii_digit())
                && !gids.iter().any(|(c, _)| c == clean)
            {
                gids.push((clean.to_string(), tid.to_string()));
            }
        } else if tid.bytes().all(|b| b.is_ascii_digit()) && !fids.iter().any(|u| u == tid) {
            fids.push(tid.to_string());
        }
    }

    let extract_gid = |v: &Value| -> Option<String> {
        v.get("globalId")
            .and_then(|g| {
                g.as_str()
                    .map(str::trim)
                    .map(str::to_string)
                    .or_else(|| g.as_i64().map(|n| n.to_string()))
                    .or_else(|| g.as_u64().map(|n| n.to_string()))
            })
            .filter(|id| !id.is_empty() && id != "0" && id != "-1")
    };

    let mut lookup_uids = fids.clone();
    if !own_uin.is_empty() && !lookup_uids.iter().any(|u| u == &own_uin) {
        lookup_uids.push(own_uin.clone());
    }

    let mut resolved_users: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    for chunk in lookup_uids.chunks(40) {
        let pversion_map: Vec<String> = chunk.iter().map(|u| format!("{u}_0")).collect();
        let body = json!({
            "phonebook_version": 0,
            "friend_pversion_map": pversion_map,
            "avatar_size": 240,
            "language": "vi",
            "show_online_status": 1,
            "imei": s.imei,
        });
        let Ok(enc) = s.encoded_params(&body) else {
            continue;
        };
        let url = format!(
            "{}/api/social/friend/getprofiles/v2?{}",
            s.domains.profile,
            s.common_params()
        );
        let Ok(resp) = s.post_form(&url, format!("params={enc}")).await else {
            continue;
        };
        let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
        if let Some(changed) = dec
            .get("data")
            .and_then(|d| d.get("changed_profiles").or(Some(d)))
            .and_then(Value::as_object)
        {
            for (uid, pval) in changed {
                let clean_uid = uid.split('_').next().unwrap_or(uid).trim();
                if let Some(gid) = extract_gid(pval) {
                    resolved_users.insert(clean_uid.to_string(), gid);
                }
            }
        }
    }

    // Fallback cho hội thoại 1-1 người lạ chưa nằm trong `changed_profiles` (tối đa 12 hội thoại).
    let missing_uids: Vec<String> = fids
        .iter()
        .filter(|u| !resolved_users.contains_key(*u))
        .take(12)
        .cloned()
        .collect();
    for uid in &missing_uids {
        let body = json!({
            "phonebook_version": 0,
            "friend_pversion_map": [format!("{uid}_0")],
            "avatar_size": 240,
            "language": "vi",
            "show_online_status": 1,
            "imei": s.imei,
        });
        let Ok(enc) = s.encoded_params(&body) else {
            continue;
        };
        let url = format!(
            "{}/api/social/friend/getprofiles?{}&params={enc}&os=8",
            s.domains.profile,
            s.common_params()
        );
        if let Ok(resp) = s.get(&url).await {
            let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(prof_obj) = dec.get("data").and_then(|d| d.get(uid).or(Some(d))) {
                if let Some(gid) = extract_gid(prof_obj) {
                    resolved_users.insert(uid.clone(), gid);
                }
            }
        }
    }

    let mut partitions = Vec::new();
    let mut noised_to_real: Vec<(String, String, bool)> = Vec::new();

    if !own_uin.is_empty() {
        if let Some(my_gid) = resolved_users.get(&own_uin) {
            noised_to_real.push((my_gid.clone(), own_uin.clone(), false));
        }
    }

    for fid in &fids {
        if !own_uin.is_empty() && fid == &own_uin {
            continue;
        }
        if let Some(gid) = resolved_users.get(fid) {
            partitions.push(format!("oneone/{gid}"));
            noised_to_real.push((gid.clone(), fid.clone(), false));
        }
    }

    if !gids.is_empty() {
        let raw_gids: Vec<String> = gids.iter().map(|(c, _)| c.clone()).collect();
        if let Ok((info_map, _)) = fetch_group_profiles(s, &raw_gids).await {
            for (clean_gid, orig_tid) in &gids {
                if let Some(gval) = info_map
                    .get(clean_gid)
                    .or_else(|| info_map.get(&format!("g{clean_gid}")))
                {
                    if let Some(gid) = extract_gid(gval) {
                        partitions.push(format!("group/{gid}"));
                        noised_to_real.push((gid, orig_tid.clone(), true));
                    }
                }
            }
        }
    }

    if !noised_to_real.is_empty() {
        crate::history_sync::record_sync_v2_partition_map(&noised_to_real);
    }
    partitions
}

/// Gửi `cmd 590` (SYNC_MESSAGE.REQUEST) SAU KHI user đã xác nhận trên điện
/// thoại. Keys phải đã sinh bởi [`wake_phone_sync_v2`] (giữ trong RAM).
pub fn send_sync_v2_request(s: &Session, sync_id: &str) -> Result<bool> {
    send_sync_v2_request_with_queries(s, sync_id, &[])
}

/// Gửi `cmd 590` với queries partition thật (`oneone/<globalNoisedId>` hoặc `group/<globalNoisedId>`).
/// Chỉ gửi đúng `cmd 590` để mở phiên Sync V2 (không kèm `cmd 592` hay HTTP `/request-sync`).
pub fn send_sync_v2_request_with_queries(
    s: &Session,
    sync_id: &str,
    noised_ids: &[String],
) -> Result<bool> {
    let sync_data = build_sync_v2_payload(s, sync_id, noised_ids)?;
    crate::logger::log_sync(&format!(
        "590 payload: {}",
        sync_data.to_string().chars().take(600).collect::<String>()
    ));
    let sent_ws = crate::socket::send_sync_message_ws_request(&sync_data);
    crate::logger::log_sync(&format!(
        "590 gửi: sync={} ws_590={}",
        sync_id.chars().take(8).collect::<String>(),
        sent_ws
    ));
    Ok(sent_ws)
}

/// Cancel an active mobile message sync request (`cancelTransferMessage` @ `app.asar:14372356`, cmd `12700`, #68).
pub async fn cancel_phone_sync(s: &Session, public_key: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = json!({
        "pc_name": s.computer_name,
        "public_key": public_key,
        "imei": s.imei
    });
    let params = s.encoded_params(&body)?;
    let path = format!(
        "/api/message/cancel_pull_mobile_msg?{}&params={params}",
        s.common_params()
    );
    let resp = s.get_endpoint("file", &path).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Notify Zalo server and mobile device that sync snapshot download is completed
/// (`cleanSync` @ `app.asar`, cmd `12003`), dismissing the mobile sync spinner.
pub async fn clean_sync(s: &Session, public_key: &str) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = json!({
        "public_key": public_key,
        "imei": s.imei
    });
    let params = s.encoded_params(&body)?;
    let path = format!(
        "/api/message/delete_snapshot_mobile_msg?{}&params={params}",
        s.common_params()
    );
    let resp = s.get_endpoint("file", &path).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Mobile sync control event received via WebSocket (`cmd 601`/`602`/`603`) or `lp_control`
/// (`act_type: "transfer_msg" | "syncmsgmb" | "transfer_sync2"`, `main-startup.js:647494`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileSyncV1Status {
    Active,
    Idle,
    Failed(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MobileSyncControlEvent {
    /// `act == "transfer_after_login"` — carries `temp_key` issued right after QR scan.
    TransferAfterLogin { temp_key: String },
    /// `act == "transfer_status"` (`status == 3`) — phone displayed confirmation prompt and is waiting for user tap!
    WaitingConfirmOnPhone { sync_id: String },
    /// `act == "user_confirm"` (`user_action == 1 | 3`) or `transfer_status` (`status == 4 | 5`) — user tapped "Đồng bộ" on their phone!
    UserConfirmed,
    /// `act == "user_confirm"` (`user_action == 0`) or `transfer_status` (`status == 6 | 7`) — user declined sync on their phone.
    UserRejected,
    /// `act == "user_confirm"` (`user_action == 2`) or `transfer_status` (`status == 8`) — phone is busy backing up/restoring (`BUSY_RESTORING`).
    MobileBusyRestoring,
    /// `act == "syncmsg_info"` or `act == "upload_batch"` — phone finished uploading backup package (`url`, `file_name`, `encrypted_key`).
    BackupReady {
        url: String,
        file_name: String,
        encrypted_key: String,
        checksum: String,
    },
    /// `act == "upload_batch"` (`act_type == "transfer_sync2"`) — Sync v2 chunk (used by iOS).
    SyncV2Batch {
        url: String,
        sync_id: String,
        batch_type: u8,
        is_last: bool,
    },
    /// `act == "upload_batch"` with `err == 0`, empty `msgUrl`, and `isLast == 1`.
    SyncV2EmptyDone { sync_id: String },
    /// `act == "transfer_status"` (`status == 2`) — phone went idle/backgrounded.
    SyncV2MobileIdle { sync_id: String },
    SyncV1Status {
        pc_name: String,
        public_key: String,
        status: MobileSyncV1Status,
    },
    /// `act == "transfer_error"`, `upload_batch` with `err != 0`, or fatal mobile status (9/10).
    SyncV2Error {
        sync_id: String,
        err: i64,
        message: String,
        is_last: bool,
    },
}

/// Extract `transfer_msg` / `syncmsgmb` / `transfer_sync2` events from a control payload.
pub fn extract_mobile_sync_controls(data_node: &Value) -> Vec<MobileSyncControlEvent> {
    let mut out = Vec::new();
    let mut candidates: Vec<&Value> = Vec::new();
    if let Some(arr) = data_node.get("controls").and_then(Value::as_array) {
        candidates.extend(arr.iter());
    } else if let Some(arr) = data_node.as_array() {
        for item in arr {
            if let Some(sub) = item.get("controls").and_then(Value::as_array) {
                candidates.extend(sub.iter());
            } else {
                candidates.push(item);
            }
        }
    } else {
        candidates.push(data_node);
    }

    for item in candidates {
        let c = item.get("content").unwrap_or(item);
        let act_type = c
            .get("act_type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !matches!(act_type, "transfer_msg" | "syncmsgmb" | "transfer_sync2") {
            continue;
        }
        let act = c.get("act").and_then(Value::as_str).unwrap_or_default();
        let parsed_data: Value = match c.get("data") {
            Some(Value::String(s)) => serde_json::from_str(s).unwrap_or(Value::Null),
            Some(v) => v.clone(),
            None => Value::Null,
        };
        if act_type == "transfer_sync2" && act != "transfer_after_login" {
            let sid_log = parsed_data
                .get("syncId")
                .and_then(Value::as_str)
                .unwrap_or("-");
            let st_log = parsed_data
                .get("status")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
            let bt_log = parsed_data
                .get("batchType")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
            let err_log = parsed_data
                .get("err")
                .or_else(|| parsed_data.get("errorCode"))
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
            let last_log = parsed_data.get("isLast").and_then(|v| {
                v.as_i64()
                    .or_else(|| v.as_str()?.parse().ok())
                    .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
            });
            let has_url = parsed_data
                .get("msgUrl")
                .or_else(|| parsed_data.get("url"))
                .and_then(Value::as_str)
                .is_some_and(|u| !u.is_empty());
            crate::logger::log_sync(&format!(
                "ctrl transfer_sync2: act={act} sync={sid_log} status={st_log:?} batchType={bt_log:?} err={err_log:?} isLast={last_log:?} has_url={has_url}"
            ));
        } else if matches!(act_type, "transfer_msg" | "syncmsgmb")
            && !matches!(act, "transfer_after_login" | "transfer_error")
        {
            let ua_log = parsed_data
                .get("user_action")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
            let has_url = parsed_data
                .get("url")
                .and_then(Value::as_str)
                .is_some_and(|u| !u.is_empty());
            crate::logger::log_sync(&format!(
                "ctrl {act_type}: act={act} user_action={ua_log:?} has_url={has_url}"
            ));
        }
        match act {
            "transfer_after_login" => {
                if let Some(tk) = parsed_data
                    .get("temp_key")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    out.push(MobileSyncControlEvent::TransferAfterLogin {
                        temp_key: tk.to_string(),
                    });
                }
            }
            "user_confirm" => {
                let ua = parsed_data
                    .get("user_action")
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(-1);
                if ua == 1 || ua == 3 {
                    out.push(MobileSyncControlEvent::UserConfirmed);
                } else if ua == 2 {
                    out.push(MobileSyncControlEvent::MobileBusyRestoring);
                } else if ua == 0 {
                    out.push(MobileSyncControlEvent::UserRejected);
                }
            }
            "transfer_status" => {
                let st = parsed_data
                    .get("status")
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(-1);
                let sid = parsed_data
                    .get("syncId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                match st {
                    2 => out.push(MobileSyncControlEvent::SyncV2MobileIdle { sync_id: sid }),
                    3 => out.push(MobileSyncControlEvent::WaitingConfirmOnPhone { sync_id: sid }),
                    4 | 5 => out.push(MobileSyncControlEvent::UserConfirmed),
                    6 | 7 => out.push(MobileSyncControlEvent::UserRejected),
                    8 => out.push(MobileSyncControlEvent::MobileBusyRestoring),
                    9 => out.push(MobileSyncControlEvent::SyncV2Error {
                        sync_id: sid,
                        err: 1105,
                        message: "Điện thoại hết dung lượng trống".to_string(),
                        is_last: true,
                    }),
                    10 => out.push(MobileSyncControlEvent::SyncV2Error {
                        sync_id: sid,
                        err: 1107,
                        message: "Zalo trên điện thoại đã đăng xuất".to_string(),
                        is_last: true,
                    }),
                    _ => {}
                }
            }
            "upload_batch" => {
                let err = parsed_data
                    .get("err")
                    .or_else(|| parsed_data.get("errorCode"))
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0);
                let sid = parsed_data
                    .get("syncId")
                    .and_then(Value::as_str)
                    .unwrap_or("sync_v2_batch")
                    .to_string();
                let batch_type = parsed_data
                    .get("batchType")
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0) as u8;
                let is_last = parsed_data
                    .get("isLast")
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str()?.parse().ok())
                            .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
                    })
                    .unwrap_or(0)
                    == 1;
                if err != 0 {
                    let message = parsed_data
                        .get("errorMessage")
                        .or_else(|| parsed_data.get("message"))
                        .and_then(Value::as_str)
                        .unwrap_or("Điện thoại báo lỗi upload batch")
                        .to_string();
                    out.push(MobileSyncControlEvent::SyncV2Error {
                        sync_id: sid,
                        err,
                        message,
                        is_last: is_last || batch_type == 2,
                    });
                    continue;
                }
                let url = parsed_data
                    .get("msgUrl")
                    .or_else(|| parsed_data.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if !url.is_empty() {
                    out.push(MobileSyncControlEvent::SyncV2Batch {
                        url,
                        sync_id: sid,
                        batch_type,
                        is_last,
                    });
                } else if is_last && act_type == "transfer_sync2" {
                    out.push(MobileSyncControlEvent::SyncV2EmptyDone { sync_id: sid });
                } else {
                    out.push(MobileSyncControlEvent::MobileBusyRestoring);
                }
            }
            "transfer_error" if act_type != "transfer_sync2" => {
                let number = |field| {
                    parsed_data
                        .get(field)
                        .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                };
                let status = match (number("error_code"), number("status")) {
                    (Some(code), _) if code != 0 => MobileSyncV1Status::Failed(code),
                    (_, Some(1)) => MobileSyncV1Status::Active,
                    (_, Some(2)) => MobileSyncV1Status::Idle,
                    _ => continue,
                };
                let Some(pc_name) = parsed_data.get("pc_name").and_then(Value::as_str) else {
                    continue;
                };
                let Some(public_key) = parsed_data.get("public_key").and_then(Value::as_str) else {
                    continue;
                };
                if !pc_name.is_empty() && !public_key.is_empty() {
                    out.push(MobileSyncControlEvent::SyncV1Status {
                        pc_name: pc_name.to_owned(),
                        public_key: public_key.to_owned(),
                        status,
                    });
                }
            }
            "transfer_error" => {
                let sid = parsed_data
                    .get("syncId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let err = parsed_data
                    .get("errorCode")
                    .or_else(|| parsed_data.get("err"))
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(-1);
                let batch_type = parsed_data
                    .get("batchType")
                    .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()))
                    .unwrap_or(0) as u8;
                let is_last = parsed_data
                    .get("isLast")
                    .and_then(|v| {
                        v.as_i64()
                            .or_else(|| v.as_str()?.parse().ok())
                            .or_else(|| v.as_bool().map(|b| if b { 1 } else { 0 }))
                    })
                    .unwrap_or(0)
                    == 1;
                let message = parsed_data
                    .get("errorMessage")
                    .or_else(|| parsed_data.get("message"))
                    .and_then(Value::as_str)
                    .unwrap_or("Điện thoại báo lỗi đồng bộ")
                    .to_string();
                out.push(MobileSyncControlEvent::SyncV2Error {
                    sync_id: sid,
                    err,
                    message,
                    is_last: is_last || batch_type == 2,
                });
            }
            "syncmsg_info" => {
                let url = parsed_data
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let file_name = parsed_data
                    .get("file_name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let encrypted_key = parsed_data
                    .get("encrypted_key")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let checksum = parsed_data
                    .get("checksum_code")
                    .or_else(|| parsed_data.get("checksum"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if !url.is_empty() {
                    out.push(MobileSyncControlEvent::BackupReady {
                        url,
                        file_name,
                        encrypted_key,
                        checksum,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// Hide or unhide a conversation (`updateItemHiddenChat` @ `compact-app-pc.js:14384423`, cmd `10049`).
pub async fn set_hidden_conversation(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    hide: bool,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim();
    let entry = json!([{
        "thread_id": clean,
        "is_group": if is_group { 1 } else { 0 }
    }]);
    let (add_str, del_str) = if hide {
        (entry.to_string(), "[]".to_string())
    } else {
        ("[]".to_string(), entry.to_string())
    };
    let body = json!({
        "del_threads": del_str,
        "add_threads": add_str,
        "imei": s.imei
    });
    let params = s.encoded_params(&body)?;
    let url = format!(
        "{}/api/hiddenconvers/add-remove?{}",
        s.domains.conversation,
        s.common_params()
    );
    let resp = s.post_form(&url, format!("params={params}")).await?;
    Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
}

/// Delete conversation history for me (`deleteOneOneConversationV2` / `deleteGroupConversationV2` @ `compact-app-pc.js:14374881`, cmd `11778` / `11835`).
pub async fn delete_conversation(
    s: &Session,
    thread_id: &str,
    is_group: bool,
    last_cli_msg_id: &str,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean = thread_id
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G')
        .trim();
    let cli_id = if last_cli_msg_id.is_empty() {
        format!("{}", crate::login::unix_now() * 1000)
    } else {
        last_cli_msg_id.to_string()
    };
    if is_group {
        let body = json!({
            "grid": clean,
            "cliMsgId": cli_id,
            "conver": {},
            "onlyMe": 1,
            "imei": s.imei
        });
        let params = s.encoded_params(&body)?;
        let url = format!(
            "{}/api/group/deleteconver?{}",
            s.domains.group,
            s.common_params()
        );
        let resp = s.post_form(&url, format!("params={params}")).await?;
        Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    } else {
        let body = json!({
            "toid": clean,
            "cliMsgId": cli_id,
            "conver": {},
            "onlyMe": 1,
            "imei": s.imei
        });
        let params = s.encoded_params(&body)?;
        let url = format!(
            "{}/api/message/deleteconver?{}",
            s.domains.chat,
            s.common_params()
        );
        let resp = s.post_form(&url, format!("params={params}")).await?;
        Ok(s.maybe_decrypt(resp, s.session_key_bytes()).await)
    }
}

/// Leave a Zalo group: `POST {domains.group}/api/group/leave?{common}` (commandId 11189).
/// Payload (AES encrypted): `{ "grids": [clean_grid], "imei": s.imei, "silent": 0|1, "language": "vi" }`
pub async fn leave_group(s: &Session, grid: &str, silent: bool) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean = grid
        .trim()
        .trim_start_matches("g_")
        .trim_start_matches("group_")
        .trim();
    if clean.is_empty() {
        anyhow::bail!("group ID không hợp lệ");
    }
    let body = json!({
        "grids": [clean],
        "imei": s.imei,
        "silent": if silent { 1 } else { 0 },
        "language": "vi"
    });
    let params = s.encoded_params(&body)?;
    let url = format!("{}/api/group/leave?{}", s.domains.group, s.common_params());
    let resp = s.post_form(&url, format!("params={params}")).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("Không thể rời nhóm");
            anyhow::bail!("{msg} (mã {code})");
        }
    }
    Ok(resp)
}
