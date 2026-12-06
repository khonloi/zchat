use super::*;

/// Convert inline Markdown (`**bold**`, `__underline__`, `~~strikethrough~~`, `*italic*`) and
/// line-prefix styles (`## `, `- `, `1. `) into Zalo PC's native `(clean_text, Option<textProperties>)`
/// format (`{"styles":[{"start":N,"len":M,"st":"b,i,u,s,f_18,lst_1,lst_2"}],"ver":0}` in `compact-app-pc.js`).
pub fn extract_zalo_rtf_text_properties(raw: &str) -> (String, Option<String>) {
    let mut out_text = String::with_capacity(raw.len());
    let mut styles: Vec<Value> = Vec::new();

    let lines: Vec<&str> = raw.split('\n').collect();
    for (line_idx, raw_line) in lines.iter().enumerate() {
        if line_idx > 0 {
            out_text.push('\n');
        }
        let mut line = *raw_line;
        let mut line_tags: Vec<&'static str> = Vec::new();
        if let Some(rest) = line.strip_prefix("### ") {
            line = rest;
            line_tags.push("b");
            line_tags.push("f_16");
        } else if let Some(rest) = line.strip_prefix("## ") {
            line = rest;
            line_tags.push("b");
            line_tags.push("f_18");
        } else if let Some(rest) = line.strip_prefix("# ") {
            line = rest;
            line_tags.push("b");
            line_tags.push("f_18");
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            line = rest;
            line_tags.push("lst_1");
        } else if let Some(rest) = line.strip_prefix("1. ") {
            line = rest;
            line_tags.push("lst_2");
        }

        let line_start_u16 = out_text.encode_utf16().count();
        let mut rest = line;
        while !rest.is_empty() {
            let mut matched_span = false;
            for (delim, st_tag) in [("`", ""), ("**", "b"), ("__", "u"), ("~~", "s"), ("*", "i")] {
                if rest.starts_with(delim) {
                    let dlen = delim.len();
                    let after = &rest[dlen..];
                    if let Some(end_pos) = after.find(delim) {
                        let inner = &after[..end_pos];
                        if !inner.is_empty() && !inner.contains('\n') {
                            let span_start = out_text.encode_utf16().count();
                            let span_len = inner.encode_utf16().count();
                            out_text.push_str(inner);
                            if !st_tag.is_empty() && span_len > 0 {
                                styles.push(json!({
                                    "start": span_start,
                                    "len": span_len,
                                    "st": st_tag,
                                }));
                            }
                            rest = &after[end_pos + dlen..];
                            matched_span = true;
                            break;
                        }
                    }
                }
            }
            if matched_span {
                continue;
            }
            let mut chars = rest.chars();
            if let Some(ch) = chars.next() {
                out_text.push(ch);
                rest = chars.as_str();
            } else {
                break;
            }
        }
        let line_len_u16 = out_text
            .encode_utf16()
            .count()
            .saturating_sub(line_start_u16);
        if !line_tags.is_empty() && line_len_u16 > 0 {
            styles.push(json!({
                "start": line_start_u16,
                "len": line_len_u16,
                "st": line_tags.join(","),
            }));
        }
    }

    if styles.is_empty() {
        (raw.to_string(), None)
    } else {
        let prop_str = json!({
            "styles": styles,
            "ver": 0,
        })
        .to_string();
        (out_text, Some(prop_str))
    }
}

/// Reconstruct Markdown markers from Zalo's incoming `rtf` object (`{"action":"rtf","title":...,"params":"{\"styles\":[...]}"}`)
/// so incoming rich-text messages sent from official Zalo PC / Mobile render with bold, underline, strikethrough, and lists.
pub(super) fn format_incoming_zalo_rtf(title: &str, params_str: &str) -> String {
    let Ok(p_val) = serde_json::from_str::<Value>(params_str.trim()) else {
        return title.to_string();
    };
    let Some(styles) = p_val.get("styles").and_then(Value::as_array) else {
        return title.to_string();
    };
    if styles.is_empty() {
        return title.to_string();
    }
    let u16_units: Vec<u16> = title.encode_utf16().collect();
    let mut spans: Vec<(usize, usize, String)> = styles
        .iter()
        .filter_map(|s| {
            let start = s.get("start")?.as_u64()? as usize;
            let len = s.get("len")?.as_u64()? as usize;
            let st = s.get("st")?.as_str()?.to_string();
            if len > 0 && start + len <= u16_units.len() {
                Some((start, start + len, st))
            } else {
                None
            }
        })
        .collect();
    if spans.is_empty() {
        return title.to_string();
    }
    spans.sort_by_key(|x| x.0);
    let mut out = String::with_capacity(title.len() + spans.len() * 4);
    let mut cursor = 0usize;
    for (s, e, st) in spans {
        if s < cursor {
            continue;
        }
        if s > cursor {
            out.push_str(&String::from_utf16_lossy(&u16_units[cursor..s]));
        }
        let seg = String::from_utf16_lossy(&u16_units[s..e]);
        let tags: Vec<&str> = st.split(',').collect();
        let is_bold = tags.contains(&"b") || tags.iter().any(|t| t.starts_with("f_"));
        let is_italic = tags.contains(&"i");
        let is_under = tags.contains(&"u");
        let is_strike = tags.contains(&"s");
        let mut wrapped = seg;
        if is_italic && !is_bold {
            wrapped = format!("*{wrapped}*");
        }
        if is_bold {
            wrapped = format!("**{wrapped}**");
        }
        if is_under {
            wrapped = format!("__{wrapped}__");
        }
        if is_strike {
            wrapped = format!("~~{wrapped}~~");
        }
        out.push_str(&wrapped);
        cursor = e;
    }
    if cursor < u16_units.len() {
        out.push_str(&String::from_utf16_lossy(&u16_units[cursor..]));
    }
    out
}

/// Send a 1-1 text message: `POST {domains.chat}/api/message/sms?{common}`
pub async fn send_message(s: &Session, to_id: &str, text: &str) -> Result<Value> {
    send_message_with_client_id(s, to_id, text, next_client_message_id()).await
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub(crate) async fn send_message_with_client_id(
    s: &Session,
    to_id: &str,
    text: &str,
    now: u64,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let (clean_text, text_props_opt) = extract_zalo_rtf_text_properties(text);
    let mut body = obj(&[
        ("toid", json!(to_id)),
        ("message", json!(clean_text)),
        ("clientId", json!(now)),
        ("imei", json!(s.imei)),
    ]);
    if let (Some(tp), Some(map)) = (text_props_opt, body.as_object_mut()) {
        map.insert("textProperties".into(), json!(tp));
    }
    let params = s.encoded_params(&body)?;

    let host = if s.domains.chat.contains("-msg-chat.")
        || s.domains.chat.contains("tt-chat2-wpa")
        || s.domains.chat.is_empty()
    {
        crate::endpoints::CHAT_API_ZALOAPP
    } else {
        &s.domains.chat
    };

    let url = format!("{host}/api/message/sms?{}", s.common_params());
    let form = format!("params={params}");
    let resp = s.post_form(&url, form).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(crate::session::SessionError::new(code, msg).into());
        }
    }
    Ok(resp)
}

/// Send a group text message: `POST {domains.group}/api/group/sendmsg?{common}`
pub async fn send_group_message(s: &Session, grid: &str, text: &str) -> Result<Value> {
    send_group_message_with_client_id(s, grid, text, next_client_message_id()).await
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub(crate) async fn send_group_message_with_client_id(
    s: &Session,
    grid: &str,
    text: &str,
    now: u64,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let clean_grid = grid
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G');
    let (clean_text, text_props_opt) = extract_zalo_rtf_text_properties(text);
    let mut body = obj(&[
        ("grid", json!(clean_grid)),
        ("message", json!(clean_text)),
        ("clientId", json!(now)),
        ("imei", json!(s.imei)),
        ("visibility", json!(0)),
    ]);
    if let (Some(tp), Some(map)) = (text_props_opt, body.as_object_mut()) {
        map.insert("textProperties".into(), json!(tp));
    }
    let params = s.encoded_params(&body)?;
    let url = format!(
        "{}/api/group/sendmsg?{}",
        s.domains.group,
        s.common_params()
    );
    let form = format!("params={params}");
    let resp = s.post_form(&url, form).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(crate::session::SessionError::new(code, msg).into());
        }
    }
    Ok(resp)
}

/// Format a byte count into a human-readable size string (e.g. `"1.4 MB"`, `"320 KB"`).
pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Compute the lowercase hex MD5 checksum of a file on disk by streaming in 64 KiB chunks.
pub fn md5_hex_file(path: &std::path::Path) -> std::io::Result<String> {
    use md5::{Digest, Md5};
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut h = Md5::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let out = h.finalize();
    Ok(out.iter().fold(String::with_capacity(32), |mut acc, b| {
        use std::fmt::Write;
        let _ = write!(acc, "{b:02x}");
        acc
    }))
}

/// Read up to `max_len` bytes from `file` into `buf`, looping across short reads until
/// either `max_len` bytes are collected or EOF is reached.
pub fn read_file_chunk(
    file: &mut std::fs::File,
    buf: &mut Vec<u8>,
    max_len: usize,
) -> std::io::Result<usize> {
    use std::io::Read;

    buf.clear();
    if buf.capacity() < max_len {
        buf.reserve(max_len - buf.capacity());
    }
    buf.resize(max_len, 0);
    let mut total = 0usize;
    while total < max_len {
        let n = file.read(&mut buf[total..])?;
        if n == 0 {
            break;
        }
        total += n;
    }
    buf.truncate(total);
    Ok(total)
}

/// How long `send_attachment` waits for the `file_done` control event of an async file upload.
pub(super) const FILE_DONE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(90);
/// How long an unclaimed `file_done` event is kept for a waiter that registers late.
pub(super) const FILE_DONE_EARLY_TTL: std::time::Duration = std::time::Duration::from_secs(120);

/// Async file uploads waiting for their `act_type: "file_done"` control event, keyed by `fileId`.
///
/// `asyncfile/upload` only returns a `fileId`; Zalo pushes the final `fileUrl` later over the
/// WebSocket (`cmd 601`) or `lp_control`, and `asyncfile/msg` is rejected without it.
#[derive(Default)]
pub(super) struct FileDoneRegistry {
    waiters: std::collections::HashMap<String, tokio::sync::oneshot::Sender<String>>,
    /// Events that arrived before their waiter registered (`fileId` -> (`fileUrl`, received at)).
    early: std::collections::HashMap<String, (String, std::time::Instant)>,
}

pub(super) static FILE_DONE_REGISTRY: std::sync::LazyLock<std::sync::Mutex<FileDoneRegistry>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(FileDoneRegistry::default()));

/// Set once any control-event consumer (WebSocket or `lp_control` poll) feeds `file_done` events,
/// so front-ends without one (TUI) skip the wait instead of stalling for `FILE_DONE_TIMEOUT`.
pub(super) static FILE_DONE_LISTENER_ACTIVE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

pub(super) fn file_id_key(v: &Value) -> Option<String> {
    match v {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Parse `act_type: "file_done"` items (`{fileId, data: {url}}`) into `(fileId, fileUrl)` pairs.
pub fn extract_file_done_controls(data_node: &Value) -> Vec<(String, String)> {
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

    let mut out = Vec::new();
    for item in candidates {
        let c = item.get("content").unwrap_or(item);
        if c.get("act_type").and_then(Value::as_str) != Some("file_done") {
            continue;
        }
        let raw_data = c.get("data").unwrap_or(&Value::Null);
        let parsed_data: Value;
        let d = if let Some(s) = raw_data.as_str() {
            parsed_data = serde_json::from_str::<Value>(s).unwrap_or(Value::Null);
            &parsed_data
        } else {
            raw_data
        };
        let Some(file_id) = c
            .get("fileId")
            .or_else(|| d.get("fileId"))
            .and_then(file_id_key)
        else {
            continue;
        };
        let Some(url) = pick_str(d, &["url", "fileUrl"]) else {
            continue;
        };
        out.push((file_id, url));
    }
    out
}

/// Resolve pending async file uploads from a decrypted control payload (WebSocket `cmd 601` or
/// `lp_control`). Unclaimed events are kept briefly for uploads whose waiter registers late.
pub fn dispatch_file_done_controls(data_node: &Value) {
    FILE_DONE_LISTENER_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
    let events = extract_file_done_controls(data_node);
    if events.is_empty() {
        return;
    }
    let Ok(mut reg) = FILE_DONE_REGISTRY.lock() else {
        crate::logger::log_error("chat::file_done", "registry mutex poisoned");
        return;
    };
    reg.early
        .retain(|_, (_, at)| at.elapsed() < FILE_DONE_EARLY_TTL);
    for (file_id, url) in events {
        match reg.waiters.remove(&file_id) {
            Some(tx) => {
                let _ = tx.send(url);
            }
            None => {
                reg.early.insert(file_id, (url, std::time::Instant::now()));
            }
        }
    }
}

pub(super) fn register_file_done_waiter(file_id: &str) -> tokio::sync::oneshot::Receiver<String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    match FILE_DONE_REGISTRY.lock() {
        Ok(mut reg) => match reg.early.remove(file_id) {
            Some((url, _)) => {
                let _ = tx.send(url);
            }
            None => {
                reg.waiters.insert(file_id.to_string(), tx);
            }
        },
        // Dropping `tx` makes the receiver resolve immediately with an error.
        Err(_) => crate::logger::log_error("chat::file_done", "registry mutex poisoned"),
    }
    rx
}

/// Wait up to `timeout` for the `file_done` event of `file_id`; `None` on timeout.
pub(super) async fn wait_for_file_done(
    file_id: &str,
    timeout: std::time::Duration,
) -> Option<String> {
    let rx = register_file_done_waiter(file_id);
    let res = tokio::time::timeout(timeout, rx).await;
    if let Ok(mut reg) = FILE_DONE_REGISTRY.lock() {
        reg.waiters.remove(file_id);
    }
    res.ok().and_then(Result::ok)
}

/// Upload and send a photo, video, or general file attachment to a 1-1 or group conversation.
///
/// Implements Zalo PC 26.10.11's two-stage chunked upload (`photo_original/upload` -> `photo_original/send`
/// for images; `asyncfile/upload` -> `asyncfile/msg` for videos/files) with automatic fallback to
/// single-shot `message/photo` (`11152`) and `message/sharefile_full` (`11146`).
pub async fn send_attachment(
    s: &Session,
    to_id: &str,
    is_group: bool,
    file_path: &std::path::Path,
    caption: &str,
) -> Result<(Value, ChatMessage)> {
    send_attachment_ext(s, to_id, is_group, file_path, caption, true).await
}

/// Album ("group layout") membership for one photo in a multi-photo send.
///
/// Field names follow zca-js `sendMessage.ts` (Zalo Web); see
/// `re-notes/38_photo_album_group_layout.md`. Every photo of one album shares `id`.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MediaGroupLayout {
    /// Shared album identifier; zca-js uses the send-time Unix milliseconds.
    pub id: String,
    /// Zero-based position of this photo inside the album.
    pub index: u32,
    /// Number of photos in the album.
    pub total: u32,
}

/// Parse `params` from a message `content`; both may arrive as an object or a JSON string.
pub(super) fn content_params(content: &Value) -> Option<Value> {
    let parse_json = |v: &Value| -> Option<Value> {
        match v {
            Value::String(s) if s.trim_start().starts_with('{') => serde_json::from_str(s).ok(),
            Value::Object(_) => Some(v.clone()),
            _ => None,
        }
    };
    let content = parse_json(content)?;
    content.get("params").and_then(parse_json)
}

/// Read a photo's declared pixel size from `content.params` (`width`, `height`), as numbers
/// or numeric strings. Returns `None` unless both are positive.
pub fn photo_size_from_content(content: &Value) -> Option<[u32; 2]> {
    params_size(content, "width", "height")
}

/// Read a video's declared pixel size from `content.params` (`video_width`, `video_height`,
/// the fields Zalo's web client reads for `MSG_VIDEO`).
pub fn video_size_from_content(content: &Value) -> Option<[u32; 2]> {
    params_size(content, "video_width", "video_height")
}

pub(super) fn params_size(content: &Value, width_key: &str, height_key: &str) -> Option<[u32; 2]> {
    let params = content_params(content)?;
    let dim = |key: &str| -> Option<u32> {
        let v = params.get(key)?;
        let n = v
            .as_u64()
            .or_else(|| v.as_f64().map(|f| f.round() as u64))
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))?;
        u32::try_from(n).ok().filter(|&n| n > 0)
    };
    Some([dim(width_key)?, dim(height_key)?])
}

impl MediaGroupLayout {
    /// Build the layout for photo `index` of `total`, all sharing `id`.
    pub fn new(id: impl Into<String>, index: u32, total: u32) -> Self {
        Self {
            id: id.into(),
            index,
            total,
        }
    }

    /// Read album membership from an incoming photo's `content` (object or JSON string), whose
    /// `params` carries `group_layout_id`, `is_group_layout` and `id_in_group`. Returns `None`
    /// for photos sent on their own.
    pub fn from_content(content: &Value) -> Option<Self> {
        let params = content_params(content)?;
        let as_u64 = |key_snake: &str, key_camel: &str| -> Option<u64> {
            let v = params.get(key_snake).or_else(|| params.get(key_camel))?;
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))
                .or_else(|| v.as_bool().map(u64::from))
        };
        if as_u64("is_group_layout", "isGroupLayout").unwrap_or(0) == 0 {
            return None;
        }
        let id = pick_str(&params, &["group_layout_id", "groupLayoutId"])
            .or_else(|| as_u64("group_layout_id", "groupLayoutId").map(|n| n.to_string()))
            .filter(|s| !s.is_empty() && s != "0")?;
        let index = as_u64("id_in_group", "idInGroup").unwrap_or(0) as u32;
        let total = as_u64("total_item_in_group", "totalItemInGroup").unwrap_or(0) as u32;
        Some(Self { id, index, total })
    }

    /// Insert the album fields into a `photo_original/send` params object.
    pub fn apply_to(&self, params: &mut serde_json::Map<String, Value>) {
        params.insert("groupLayoutId".into(), json!(self.id));
        params.insert("isGroupLayout".into(), json!(1));
        params.insert("idInGroup".into(), json!(self.index));
        params.insert("totalItemInGroup".into(), json!(self.total));
        params.insert(
            "extMsgProp".into(),
            json!(json!({ "groupMediaMsg": { "groupLayoutId": self.id } }).to_string()),
        );
    }
}

pub(crate) fn probe_mp4_metadata(bytes: &[u8]) -> Option<(u64, u32, u32)> {
    fn read_be_u32(b: &[u8], off: usize) -> Option<u32> {
        let s = b.get(off..off + 4)?;
        Some(u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn read_be_u64(b: &[u8], off: usize) -> Option<u64> {
        let s = b.get(off..off + 8)?;
        Some(u64::from_be_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }
    fn iter_boxes(buf: &[u8], mut f: impl FnMut([u8; 4], &[u8])) {
        let mut pos = 0usize;
        while pos + 8 <= buf.len() {
            let Some(size32) = read_be_u32(buf, pos) else {
                break;
            };
            let fourcc = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
            let (hdr, total) = if size32 == 1 {
                let Some(ext) = read_be_u64(buf, pos + 8) else {
                    break;
                };
                (16usize, usize::try_from(ext).unwrap_or(buf.len() - pos))
            } else if size32 == 0 {
                (8usize, buf.len() - pos)
            } else {
                (8usize, size32 as usize)
            };
            if total < hdr {
                break;
            }
            let end = pos.saturating_add(total).min(buf.len());
            if let Some(payload) = buf.get(pos + hdr..end) {
                f(fourcc, payload);
            }
            if end <= pos {
                break;
            }
            pos = end;
        }
    }

    let mut duration_ms = 0u64;
    let mut width = 0u32;
    let mut height = 0u32;
    iter_boxes(bytes, |fourcc, payload| {
        if &fourcc == b"moov" {
            iter_boxes(payload, |sub_id, sub_payload| {
                if &sub_id == b"mvhd" && !sub_payload.is_empty() {
                    let ver = sub_payload[0];
                    if ver == 0 {
                        if let (Some(ts), Some(dur)) =
                            (read_be_u32(sub_payload, 12), read_be_u32(sub_payload, 16))
                        {
                            if ts > 0 {
                                duration_ms = (dur as u64).saturating_mul(1000) / ts as u64;
                            }
                        }
                    } else if ver == 1 {
                        if let (Some(ts), Some(dur)) =
                            (read_be_u32(sub_payload, 20), read_be_u64(sub_payload, 24))
                        {
                            if ts > 0 {
                                duration_ms = dur.saturating_mul(1000) / ts as u64;
                            }
                        }
                    }
                } else if &sub_id == b"trak" && width == 0 && height == 0 {
                    iter_boxes(sub_payload, |trak_id, trak_payload| {
                        if &trak_id == b"tkhd" && !trak_payload.is_empty() && width == 0 {
                            let ver = trak_payload[0];
                            let off = if ver == 0 { 76 } else { 88 };
                            if let (Some(w_fx), Some(h_fx)) = (
                                read_be_u32(trak_payload, off),
                                read_be_u32(trak_payload, off + 4),
                            ) {
                                let w = w_fx >> 16;
                                let h = h_fx >> 16;
                                if w > 0 && h > 0 {
                                    width = w;
                                    height = h;
                                }
                            }
                        }
                    });
                }
            });
        }
    });

    if width > 0 && height > 0 || duration_ms > 0 {
        Some((duration_ms, width, height))
    } else {
        None
    }
}

/// Scan top-level MP4 boxes on disk without reading huge `mdat` payloads into RAM,
/// loading only the `moov` box (bounded at 8 MiB) for metadata parsing.
pub(super) fn probe_mp4_metadata_from_file(path: &std::path::Path) -> Option<(u64, u32, u32)> {
    use std::io::{Read, Seek, SeekFrom};

    const MAX_MOOV_BYTES: u64 = 8 * 1024 * 1024;
    let mut file = std::fs::File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let mut pos = 0u64;
    let mut header = [0u8; 8];
    let mut ext_hdr = [0u8; 8];

    while pos.saturating_add(8) <= file_len {
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut header).ok()?;
        let size32 = u32::from_be_bytes([header[0], header[1], header[2], header[3]]);
        let fourcc = [header[4], header[5], header[6], header[7]];
        let (hdr_len, total_len) = if size32 == 1 {
            if pos.saturating_add(16) > file_len {
                break;
            }
            file.read_exact(&mut ext_hdr).ok()?;
            (16u64, u64::from_be_bytes(ext_hdr))
        } else if size32 == 0 {
            (8u64, file_len.saturating_sub(pos))
        } else {
            (8u64, size32 as u64)
        };
        if total_len < hdr_len {
            break;
        }
        let end = pos.saturating_add(total_len).min(file_len);
        let box_len = end.saturating_sub(pos);
        if &fourcc == b"moov" && box_len <= MAX_MOOV_BYTES {
            file.seek(SeekFrom::Start(pos)).ok()?;
            let mut moov_buf = vec![0u8; box_len as usize];
            file.read_exact(&mut moov_buf).ok()?;
            return probe_mp4_metadata(&moov_buf);
        }
        if end <= pos {
            break;
        }
        pos = end;
    }
    None
}

pub(super) fn probe_video_metadata(path: &std::path::Path) -> (u64, u32, u32) {
    if let Some((dur, w, h)) = probe_mp4_metadata_from_file(path) {
        return (
            dur,
            if w > 0 { w } else { 1280 },
            if h > 0 { h } else { 720 },
        );
    }
    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ])
    .arg(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            let mut nums = txt.lines().filter_map(|l| l.trim().parse::<f64>().ok());
            let w = nums.next().map(|v| v as u32).unwrap_or(0);
            let h = nums.next().map(|v| v as u32).unwrap_or(0);
            let dur = nums
                .next()
                .map(|v| (v * 1000.0).max(0.0) as u64)
                .unwrap_or(0);
            if w > 0 || h > 0 || dur > 0 {
                return (
                    dur,
                    if w > 0 { w } else { 1280 },
                    if h > 0 { h } else { 720 },
                );
            }
        }
    }
    (0, 1280, 720)
}

pub(super) fn generate_video_thumbnail_jpeg(
    video_path: &std::path::Path,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    for ss in ["00:00:00.5", "0"] {
        let mut cmd = std::process::Command::new("ffmpeg");
        cmd.args(["-y", "-ss", ss, "-i"]).arg(video_path).args([
            "-vframes",
            "1",
            "-vf",
            "scale=640:-2",
            "-f",
            "image2",
            "-vcodec",
            "mjpeg",
            "-q:v",
            "4",
            "pipe:1",
        ]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        if let Ok(out) = cmd.output() {
            if out.status.success() && !out.stdout.is_empty() {
                return Some(out.stdout);
            }
        }
    }

    let (tw, th) = if height > width {
        (270u32, 480u32)
    } else {
        (480u32, 270u32)
    };
    let mut img = image::RgbImage::from_pixel(tw, th, image::Rgb([24, 30, 42]));
    let cx = (tw / 2) as i32;
    let cy = (th / 2) as i32;
    let half_h = 26i32;
    for dy in -half_h..=half_h {
        let span = ((half_h - dy.abs()) * 42) / half_h.max(1);
        for dx in -12..=(-12 + span) {
            let px = cx + dx;
            let py = cy + dy;
            if px >= 0 && px < tw as i32 && py >= 0 && py < th as i32 {
                img.put_pixel(px as u32, py as u32, image::Rgb([238, 242, 248]));
            }
        }
    }
    let mut buf = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(
            &mut std::io::Cursor::new(&mut buf),
            image::ImageFormat::Jpeg,
        )
        .ok()?;
    Some(buf)
}

pub(super) async fn upload_video_thumbnail(
    s: &Session,
    file_host: &str,
    clean_target: &str,
    is_group: bool,
    target_type: u8,
    client_id: u64,
    jpeg_bytes: &[u8],
) -> Option<String> {
    let upload_ep = if is_group {
        "/api/group/photo_original/upload"
    } else {
        "/api/message/photo_original/upload"
    };
    let mut m = serde_json::Map::new();
    m.insert("totalChunk".into(), json!(1));
    m.insert("fileName".into(), json!("video_thumb.jpg"));
    m.insert("clientId".into(), json!(client_id.saturating_add(1)));
    m.insert("totalSize".into(), json!(jpeg_bytes.len() as u64));
    m.insert("imei".into(), json!(s.imei));
    m.insert("isE2EE".into(), json!(0));
    m.insert("jxl".into(), json!(0));
    m.insert("chunkId".into(), json!(1));
    if is_group {
        m.insert("grid".into(), json!(clean_target));
    } else {
        m.insert("toid".into(), json!(clean_target));
    }
    let params = s.encoded_params(&Value::Object(m)).ok()?;
    let url = format!(
        "{file_host}{upload_ep}?{}&params={params}&type={target_type}",
        s.common_params()
    );
    let up_raw = s
        .post_multipart(
            &url,
            "chunkContent",
            "video_thumb.jpg",
            "image/jpeg",
            jpeg_bytes,
        )
        .await
        .ok()?;
    let dec = s.maybe_decrypt(up_raw, s.session_key_bytes()).await;
    let data_node = dec.get("data").unwrap_or(&dec);
    pick_str(
        data_node,
        &["normalUrl", "thumbUrl", "hdUrl", "oriUrl", "url"],
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_native_video_forward_params(
    clean_target: &str,
    is_group: bool,
    client_id: u64,
    imei: &str,
    video_url: &str,
    thumb_url: &str,
    duration_ms: u64,
    width: u32,
    height: u32,
    file_size: u64,
    caption: &str,
) -> Value {
    let msg_info = json!({
        "videoUrl": video_url,
        "thumbUrl": thumb_url,
        "duration": duration_ms,
        "width": width,
        "height": height,
        "fileSize": file_size,
        "properties": {
            "color": -1,
            "size": -1,
            "type": 1003,
            "subType": 0,
            "ext": {
                "sSrcType": -1,
                "sSrcStr": "",
                "msg_warning_type": 0
            }
        },
        "title": caption.trim(),
    });
    let mut params = serde_json::Map::new();
    if is_group {
        params.insert("grid".into(), json!(clean_target));
        params.insert("visibility".into(), json!(0));
    } else {
        params.insert("toId".into(), json!(clean_target));
    }
    params.insert("clientId".into(), json!(client_id.to_string()));
    params.insert("ttl".into(), json!(0));
    params.insert("zsource".into(), json!(704));
    params.insert("msgType".into(), json!(5));
    params.insert("msgInfo".into(), json!(msg_info.to_string()));
    params.insert("imei".into(), json!(imei));
    Value::Object(params)
}

/// [`send_attachment`] with an explicit HD flag and no album membership.
pub async fn send_attachment_ext(
    s: &Session,
    to_id: &str,
    is_group: bool,
    file_path: &std::path::Path,
    caption: &str,
    is_original_hd: bool,
) -> Result<(Value, ChatMessage)> {
    send_attachment_in_layout(s, to_id, is_group, file_path, caption, is_original_hd, None).await
}

/// Upload and send one attachment; when `layout` is set and the file is a photo sent via
/// `photo_original/send`, it joins that album. Videos, files and the single-shot photo
/// fallback ignore `layout`.
///
/// # Errors
/// Returns an error when not logged in, the file is unreadable or empty, or every upload
/// and send path fails.
pub async fn send_attachment_in_layout(
    s: &Session,
    to_id: &str,
    is_group: bool,
    file_path: &std::path::Path,
    caption: &str,
    is_original_hd: bool,
    layout: Option<&MediaGroupLayout>,
) -> Result<(Value, ChatMessage)> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let mut upload_file = std::fs::File::open(file_path)?;
    let total_size = upload_file.metadata()?.len();
    if total_size == 0 {
        anyhow::bail!("Tập tin rỗng (0 byte)");
    }
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("attachment.bin")
        .to_string();
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let is_image = matches!(
        ext.as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
    );
    let is_video = matches!(ext.as_str(), "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v");

    let file_host = if s.domains.file.is_empty() {
        crate::endpoints::FILE_WPA_ZALOAPP
    } else {
        s.domains.file.trim_end_matches('/')
    };
    let clean_target = if is_group {
        to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
    } else {
        to_id
    };
    let client_id = next_client_message_id();
    let chunk_size: usize = 1_048_576;
    let total_chunks = total_size.div_ceil(chunk_size as u64).max(1);
    let target_type = if is_group { 11 } else { 2 };

    if is_image {
        let (width, height) = image::image_dimensions(file_path).unwrap_or((800, 600));
        let mime = match ext.as_str() {
            "png" => "image/png",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            _ => "image/jpeg",
        };
        let upload_ep = if is_group {
            "/api/group/photo_original/upload"
        } else {
            "/api/message/photo_original/upload"
        };

        let mut last_up_dec = Value::Null;
        let mut chunk_buf = Vec::new();
        for chunk_id in 1..=total_chunks {
            let read_len = read_file_chunk(&mut upload_file, &mut chunk_buf, chunk_size)?;
            if read_len == 0 {
                break;
            }
            let mut m = serde_json::Map::new();
            m.insert("totalChunk".into(), json!(total_chunks));
            m.insert("fileName".into(), json!(file_name));
            m.insert("clientId".into(), json!(client_id));
            m.insert("totalSize".into(), json!(total_size));
            m.insert("imei".into(), json!(s.imei));
            m.insert("isE2EE".into(), json!(0));
            m.insert("jxl".into(), json!(0));
            m.insert("chunkId".into(), json!(chunk_id));
            if is_group {
                m.insert("grid".into(), json!(clean_target));
            } else {
                m.insert("toid".into(), json!(clean_target));
            }
            let params = s.encoded_params(&Value::Object(m))?;
            let url = format!(
                "{file_host}{upload_ep}?{}&params={params}&type={target_type}",
                s.common_params()
            );
            let up_raw = s
                .post_multipart(&url, "chunkContent", &file_name, mime, &chunk_buf)
                .await?;
            last_up_dec = s.maybe_decrypt(up_raw, s.session_key_bytes()).await;
        }

        let data_node = last_up_dec.get("data").unwrap_or(&last_up_dec);
        let photo_id = pick_str(data_node, &["photoId", "clientFileId"]);
        let normal_url =
            pick_str(data_node, &["normalUrl", "hdUrl", "oriUrl", "url"]).unwrap_or_default();
        let hd_url = pick_str(data_node, &["hdUrl", "normalUrl", "oriUrl"])
            .unwrap_or_else(|| normal_url.clone());
        let ori_url = pick_str(data_node, &["oriUrl", "hdUrl", "normalUrl"])
            .unwrap_or_else(|| normal_url.clone());
        let thumb_url = pick_str(data_node, &["thumbUrl", "normalUrl", "hdUrl"])
            .unwrap_or_else(|| normal_url.clone());

        // Only `photo_original/send` carries album fields; the single-shot fallback does not.
        let mut joined_album = false;
        let send_resp = if let Some(pid) = photo_id.filter(|_| !normal_url.is_empty()) {
            let send_ep = if is_group {
                "/api/group/photo_original/send"
            } else {
                "/api/message/photo_original/send"
            };
            let pid_val = pid
                .parse::<u64>()
                .map(|n| json!(n))
                .unwrap_or_else(|_| json!(pid));
            let mut send_obj = serde_json::Map::new();
            send_obj.insert("photoId".into(), pid_val);
            send_obj.insert("clientId".into(), json!(client_id));
            send_obj.insert("desc".into(), json!(caption));
            send_obj.insert("width".into(), json!(width));
            send_obj.insert("height".into(), json!(height));
            send_obj.insert("rawUrl".into(), json!(normal_url));
            send_obj.insert("hdUrl".into(), json!(hd_url));
            send_obj.insert("thumbUrl".into(), json!(thumb_url));
            send_obj.insert(
                "oriUrl".into(),
                json!(if is_original_hd {
                    &ori_url
                } else {
                    &normal_url
                }),
            );
            send_obj.insert("normalUrl".into(), json!(normal_url));
            send_obj.insert(
                "hdSize".into(),
                json!(if is_original_hd { total_size } else { 0 }),
            );
            send_obj.insert("isHD".into(), json!(if is_original_hd { 1 } else { 0 }));
            send_obj.insert("hd".into(), json!(if is_original_hd { 1 } else { 0 }));
            send_obj.insert(
                "isOriginal".into(),
                json!(if is_original_hd { 1 } else { 0 }),
            );
            send_obj.insert("zsource".into(), json!(-1));
            send_obj.insert("jcp".into(), json!("{\"convertible\":true}"));
            send_obj.insert("imei".into(), json!(s.imei));
            if let Some(layout) = layout {
                layout.apply_to(&mut send_obj);
                joined_album = true;
            }
            if is_group {
                send_obj.insert("grid".into(), json!(clean_target));
                send_obj.insert("visibility".into(), json!(0));
            } else {
                send_obj.insert("toid".into(), json!(clean_target));
            }
            let params = s.encoded_params(&Value::Object(send_obj))?;
            let url = format!("{file_host}{send_ep}?{}", s.common_params());
            let r = s.post_form(&url, format!("params={params}")).await?;
            s.maybe_decrypt(r, s.session_key_bytes()).await
        } else {
            // Fallback: single-shot `/api/message/photo` or `/api/group/sendpt`
            let single_ep = if is_group {
                "/api/group/sendpt"
            } else {
                "/api/message/photo"
            };
            let mut body_obj = serde_json::Map::new();
            body_obj.insert("clientId".into(), json!(client_id));
            body_obj.insert("desc".into(), json!(caption));
            body_obj.insert("width".into(), json!(width));
            body_obj.insert("height".into(), json!(height));
            body_obj.insert("imei".into(), json!(s.imei));
            if is_group {
                body_obj.insert("grid".into(), json!(clean_target));
                body_obj.insert("visibility".into(), json!(0));
            } else {
                body_obj.insert("toid".into(), json!(clean_target));
            }
            let params = s.encoded_params(&Value::Object(body_obj))?;
            let url = format!(
                "{file_host}{single_ep}?{}&params={params}&type={target_type}",
                s.common_params()
            );
            let fallback_bytes = std::fs::read(file_path)?;
            let r = s
                .post_multipart(&url, "fileContent", &file_name, mime, &fallback_bytes)
                .await?;
            s.maybe_decrypt(r, s.session_key_bytes()).await
        };

        if let Some(code) = send_resp.get("error_code").and_then(Value::as_i64) {
            if code != 0 {
                let msg = send_resp
                    .get("error_message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                return Err(crate::session::SessionError::new(code, msg).into());
            }
        }

        let final_thumb = if !thumb_url.is_empty() {
            thumb_url
        } else {
            format!("local://{}", file_path.display())
        };
        let final_url = if is_original_hd && !ori_url.is_empty() {
            ori_url
        } else if !hd_url.is_empty() {
            hd_url
        } else if !normal_url.is_empty() {
            normal_url
        } else {
            file_path.display().to_string()
        };
        // Pre-populate `<media cache>/thumb_<md5>.png` with the local image bytes so the GUI
        // renders the sent photo immediately without an extra network round-trip.
        let cache_key = format!("thumb_{}", crate::crypto::md5_hex(&final_thumb));
        // Best effort: a failed cache write only costs one thumbnail re-download.
        let _ = std::fs::copy(
            file_path,
            crate::account_manager::ensure_media_cache_dir().join(format!("{cache_key}.png")),
        );

        let msg_id = send_resp
            .get("data")
            .and_then(|d| pick_str(d, &["msgId"]))
            .unwrap_or_else(|| format!("out_{client_id}"));
        let now_str = crate::ui::clock();
        let display_text = if !caption.trim().is_empty() {
            caption.trim().to_string()
        } else {
            "[Hình ảnh]".to_string()
        };
        let clean_title = if file_name.starts_with("clipboard_")
            || file_name.starts_with("msedge_")
            || file_name.starts_with("ctdozlite_")
        {
            format!(
                "Hình ảnh ({width}×{height} · {})",
                format_file_size(total_size)
            )
        } else {
            format!(
                "{file_name} ({width}×{height} · {})",
                format_file_size(total_size)
            )
        };
        let cm = ChatMessage {
            id: msg_id,
            client_message_id: client_id.to_string(),
            sender: "Tôi".into(),
            text: display_text.clone(),
            time: now_str,
            is_outgoing: true,
            ts: client_id as i64,
            delivery: crate::message_model::DeliveryState::ServerAccepted,
            link_url: Some(final_url),
            link_title: Some(clean_title),
            link_desc: if caption.trim().is_empty() {
                None
            } else {
                Some(caption.trim().to_string())
            },
            link_thumb: Some(final_thumb),
            link_src: Some("Hình ảnh Zalo".into()),
            media_group: layout.filter(|_| joined_album).cloned(),
            media_size: Some([width, height]).filter(|&[w, h]| w > 0 && h > 0),
            ..Default::default()
        };
        return Ok((send_resp, cm));
    }

    // Video / Audio / Document / Archive upload (`asyncfile/upload` -> `asyncfile/msg`)
    // Zalo server processes the uploaded file asynchronously and emits a WebSocket notification
    // (`cmd = 601`, `subCmd = 0`, `act_type = "file_done"`) containing the CDN fileUrl.
    // That fileUrl is mandatory for `/api/message/asyncfile/msg` (or `/api/group/asyncfile/msg`).
    let mime = match ext.as_str() {
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mkv" => "video/x-matroska",
        "webm" => "video/webm",
        "avi" => "video/x-msvideo",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "txt" | "md" | "log" => "text/plain",
        _ => "application/octet-stream",
    };
    let checksum = md5_hex_file(file_path)?;
    let upload_ep = if is_group {
        "/api/group/asyncfile/upload"
    } else {
        "/api/message/asyncfile/upload"
    };

    let mut last_up_dec = Value::Null;
    let mut chunk_buf = Vec::new();
    for chunk_id in 1..=total_chunks {
        let read_len = read_file_chunk(&mut upload_file, &mut chunk_buf, chunk_size)?;
        if read_len == 0 {
            break;
        }
        let mut m = serde_json::Map::new();
        m.insert("totalChunk".into(), json!(total_chunks));
        m.insert("fileName".into(), json!(file_name));
        m.insert("clientId".into(), json!(client_id));
        m.insert("totalSize".into(), json!(total_size));
        m.insert("imei".into(), json!(s.imei));
        m.insert("isE2EE".into(), json!(0));
        m.insert("chunkId".into(), json!(chunk_id));
        if is_group {
            m.insert("grid".into(), json!(clean_target));
        } else {
            m.insert("toid".into(), json!(clean_target));
        }
        let params = s.encoded_params(&Value::Object(m))?;
        let url = format!(
            "{file_host}{upload_ep}?{}&params={params}&type={target_type}",
            s.common_params()
        );
        let up_raw = s
            .post_multipart(&url, "chunkContent", &file_name, mime, &chunk_buf)
            .await
            .map_err(|e| anyhow::anyhow!("tải lên phần {chunk_id}/{total_chunks} thất bại: {e}"))?;
        last_up_dec = s.maybe_decrypt(up_raw, s.session_key_bytes()).await;
        if let Some(code) = last_up_dec.get("error_code").and_then(Value::as_i64) {
            if code != 0 {
                let msg = last_up_dec
                    .get("error_message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                return Err(crate::session::SessionError::new(code, msg).into());
            }
        }
    }

    let data_node = last_up_dec.get("data").unwrap_or(&last_up_dec);
    let file_id = pick_str(data_node, &["fileId", "clientFileId"]).filter(|id| id != "-1");
    let client_file_id = data_node
        .get("clientFileId")
        .cloned()
        .unwrap_or_else(|| json!(client_id));
    let mut file_url = pick_str(data_node, &["fileUrl", "url", "normalUrl"]).unwrap_or_default();
    if file_url.is_empty() && FILE_DONE_LISTENER_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(fid) = file_id.as_deref() {
            match wait_for_file_done(fid, FILE_DONE_TIMEOUT).await {
                Some(url) => file_url = url,
                None => crate::logger::log_error(
                    "chat::send_attachment",
                    &format!("no file_done event for fileId {fid} within {FILE_DONE_TIMEOUT:?}"),
                ),
            }
        }
    }

    if is_video && !file_url.is_empty() {
        let (duration_ms, vid_w, vid_h) = probe_video_metadata(file_path);
        let thumb_url = match generate_video_thumbnail_jpeg(file_path, vid_w, vid_h) {
            Some(jpeg) => upload_video_thumbnail(
                s,
                file_host,
                clean_target,
                is_group,
                target_type,
                client_id,
                &jpeg,
            )
            .await
            .unwrap_or_default(),
            None => String::new(),
        };
        let fwd_ep = if is_group {
            "/api/group/forward"
        } else {
            "/api/message/forward"
        };
        let fwd_params = build_native_video_forward_params(
            clean_target,
            is_group,
            client_id,
            &s.imei,
            &file_url,
            &thumb_url,
            duration_ms,
            vid_w,
            vid_h,
            total_size,
            caption,
        );
        if let Ok(enc) = s.encoded_params(&fwd_params) {
            let fwd_url = format!("{file_host}{fwd_ep}?{}", s.common_params());
            match s.post_form(&fwd_url, format!("params={enc}")).await {
                Ok(raw) => {
                    let fwd_resp = s.maybe_decrypt(raw, s.session_key_bytes()).await;
                    let code = fwd_resp
                        .get("error_code")
                        .and_then(Value::as_i64)
                        .unwrap_or(-1);
                    if code == 0 {
                        let msg_id = fwd_resp
                            .get("data")
                            .and_then(|d| pick_str(d, &["msgId"]))
                            .unwrap_or_else(|| format!("out_{client_id}"));
                        let display_text = if !caption.trim().is_empty() {
                            caption.trim().to_string()
                        } else {
                            format!("[Video] {file_name}")
                        };
                        let cm = ChatMessage {
                            id: msg_id,
                            client_message_id: client_id.to_string(),
                            sender: "Tôi".into(),
                            text: display_text,
                            time: crate::ui::clock(),
                            is_outgoing: true,
                            ts: client_id as i64,
                            delivery: crate::message_model::DeliveryState::ServerAccepted,
                            kind: crate::message_model::MessageKind::Video,
                            link_url: Some(file_url),
                            link_thumb: (!thumb_url.is_empty()).then_some(thumb_url),
                            link_title: Some(format!(
                                "{file_name} ({})",
                                format_file_size(total_size)
                            )),
                            link_desc: (!caption.trim().is_empty())
                                .then(|| caption.trim().to_string()),
                            link_src: Some("Video Zalo".into()),
                            media_size: Some([vid_w, vid_h]).filter(|&[w, h]| w > 0 && h > 0),
                            ..Default::default()
                        };
                        return Ok((fwd_resp, cm));
                    }
                    crate::logger::log_error(
                        "chat::send_video_forward",
                        &format!("forward returned error_code={code}: {fwd_resp:?}"),
                    );
                }
                Err(e) => {
                    crate::logger::log_error(
                        "chat::send_video_forward",
                        &format!("forward request failed: {e}"),
                    );
                }
            }
        }
    }

    let send_resp = if let Some(fid) = file_id {
        let msg_ep = if is_group {
            "/api/group/asyncfile/msg"
        } else {
            "/api/message/asyncfile/msg"
        };
        let mut msg_obj = serde_json::Map::new();
        msg_obj.insert("fileId".into(), json!(fid));
        msg_obj.insert("checksum".into(), json!(checksum));
        msg_obj.insert("checksumSha".into(), json!(""));
        msg_obj.insert("extention".into(), json!(ext));
        msg_obj.insert("extension".into(), json!(ext));
        msg_obj.insert("totalSize".into(), json!(total_size));
        msg_obj.insert("fileName".into(), json!(file_name));
        msg_obj.insert("clientId".into(), client_file_id);
        msg_obj.insert("fType".into(), json!(if is_video { 2 } else { 1 }));
        msg_obj.insert("fileCount".into(), json!(0));
        msg_obj.insert("fdata".into(), json!("{}"));
        if is_group {
            msg_obj.insert("grid".into(), json!(clean_target));
        } else {
            msg_obj.insert("toid".into(), json!(clean_target));
        }
        msg_obj.insert("fileUrl".into(), json!(file_url));
        msg_obj.insert("zsource".into(), json!(-1));
        msg_obj.insert("ttl".into(), json!(0));

        let params = s.encoded_params(&Value::Object(msg_obj))?;
        let url = format!("{file_host}{msg_ep}?{}", s.common_params());
        let r = s.post_form(&url, format!("params={params}")).await?;
        s.maybe_decrypt(r, s.session_key_bytes()).await
    } else {
        json!({ "error_code": -1, "error_message": "Không nhận được fileId từ máy chủ Zalo" })
    };

    if send_resp
        .get("error_code")
        .and_then(Value::as_i64)
        .unwrap_or(-1)
        != 0
    {
        eprintln!("[send_attachment] asyncfile/msg failed: {send_resp:?}");
    }

    if let Some(code) = send_resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = send_resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(crate::session::SessionError::new(code, msg).into());
        }
    }

    let final_url = if !file_url.is_empty() {
        file_url
    } else {
        send_resp
            .get("data")
            .and_then(|d| pick_str(d, &["fileUrl", "url", "href"]))
            .unwrap_or_default()
    };
    let msg_id = send_resp
        .get("data")
        .and_then(|d| pick_str(d, &["msgId"]))
        .unwrap_or_else(|| format!("out_{client_id}"));
    let kind_label = if is_video { "Video" } else { "Tập tin" };
    let display_text = if !caption.trim().is_empty() {
        caption.trim().to_string()
    } else {
        format!("[{kind_label}] {file_name}")
    };
    let cm = ChatMessage {
        id: msg_id,
        client_message_id: client_id.to_string(),
        sender: "Tôi".into(),
        text: display_text,
        time: crate::ui::clock(),
        is_outgoing: true,
        ts: client_id as i64,
        delivery: crate::message_model::DeliveryState::ServerAccepted,
        link_url: if final_url.is_empty() {
            None
        } else {
            Some(final_url)
        },
        link_title: Some(format!("{file_name} ({})", format_file_size(total_size))),
        link_desc: if caption.trim().is_empty() {
            None
        } else {
            Some(caption.trim().to_string())
        },
        link_src: Some(format!("{kind_label} Zalo")),
        ..Default::default()
    };
    Ok((send_resp, cm))
}
/// Gửi tin nhắn thoại thu sẵn (`Zalo PC 26.11.10`: `sendVoice` — 1-1 `POST
/// `{file}/api/message/voicemp3` (cmd 11148), nhóm `POST {file}/api/group/sendmp3`
/// (cmd 11169); multipart field `fileContent` + `params={toid|grid, clientId-string}`).
///
/// Lựa chọn format: **M4A/AAC** (ffmpeg) — đúng chuẩn voice Zalo (bundle map
/// `MSG_VOICE → aac`). Thực nghiệm: gửi MP3 thì server tạo message nhưng không
/// gắn URL voice, bên nhận chỉ thấy chữ "[Tin nhắn thoại]".
pub async fn send_voice_message(
    s: &Session,
    to_id: &str,
    is_group: bool,
    voice_path: &std::path::Path,
    mime: &str,
    duration_secs: u64,
) -> Result<(Value, ChatMessage)> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let voice_bytes = std::fs::read(voice_path)?;
    if voice_bytes.is_empty() {
        anyhow::bail!("File ghi âm rỗng (0 byte)");
    }
    let file_name = voice_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("voice.aac")
        .to_string();
    let file_host = if s.domains.file.is_empty() {
        crate::endpoints::FILE_WPA_ZALOAPP
    } else {
        s.domains.file.trim_end_matches('/')
    };
    let clean_target = if is_group {
        to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G')
    } else {
        to_id
    };
    // Zalo PC truyền `clientId` là string trong params của `sendVoice`.
    // Endpoint mới (cmd 12060/12063): voicemp3/sendmp3 cũ đã 404 mọi host.
    let client_id = next_client_message_id();
    // Zalo yêu cầu fileType cho voice: "amr" nếu tên file chứa .amr, else "aac".
    let file_type = if file_name.to_ascii_lowercase().contains(".amr") {
        "amr"
    } else {
        "aac"
    };
    let (upload_ep, target_type, params_obj) = if is_group {
        let m = obj(&[
            ("grid", json!(clean_target)),
            ("clientId", json!(client_id.to_string())),
            ("fileName", json!(file_name.clone())),
            ("fileSize", json!(voice_bytes.len() as u64)),
            ("totalSize", json!(voice_bytes.len() as u64)),
            ("totalChunk", json!(1)),
            ("chunkId", json!(1)),
            ("duration", json!(duration_secs)),
            ("fileType", json!(file_type)),
            ("imei", json!(s.imei.clone())),
            ("isE2EE", json!(0)),
        ]);
        ("/api/group/voice/upload", 11, m)
    } else {
        let m = obj(&[
            ("toid", json!(clean_target)),
            ("clientId", json!(client_id.to_string())),
            ("fileName", json!(file_name.clone())),
            ("fileSize", json!(voice_bytes.len() as u64)),
            ("totalSize", json!(voice_bytes.len() as u64)),
            ("totalChunk", json!(1)),
            ("chunkId", json!(1)),
            ("duration", json!(duration_secs)),
            ("fileType", json!(file_type)),
            ("imei", json!(s.imei.clone())),
            ("isE2EE", json!(0)),
        ]);
        ("/api/message/voice/upload", 2, m)
    };
    let params = s.encoded_params(&params_obj)?;
    let url = format!(
        "{file_host}{upload_ep}?{}&params={params}&type={target_type}",
        s.common_params()
    );
    let up_raw = s
        .post_multipart(&url, "chunkContent", &file_name, mime, &voice_bytes)
        .await
        .map_err(|e| anyhow::anyhow!("tải lên tin nhắn thoại thất bại: {e}"))?;
    let mut send_resp = s.maybe_decrypt(up_raw, s.session_key_bytes()).await;
    // Async upload chỉ trả fileId; fileUrl tới sau qua WS file_done (như attachment).
    // Chờ event rồi nhét URL vào response để parse ra message đầy đủ.
    let need_url = send_resp
        .get("data")
        .and_then(|d| pick_str(d, &["fileUrl", "url", "normalUrl", "href"]))
        .unwrap_or_default()
        .is_empty();
    if need_url && FILE_DONE_LISTENER_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        let fid = send_resp
            .get("data")
            .and_then(|d| pick_str(d, &["fileId"]).filter(|id| id != "-1"))
            .unwrap_or_default();
        if !fid.is_empty() {
            if let Some(url) = wait_for_file_done(&fid, FILE_DONE_TIMEOUT).await {
                if let Some(obj) = send_resp.get_mut("data").and_then(Value::as_object_mut) {
                    obj.insert("fileUrl".into(), Value::String(url));
                }
            } else {
                crate::logger::log_error(
                    "chat::send_voice",
                    &format!("no file_done event for fileId {fid} within {FILE_DONE_TIMEOUT:?}"),
                );
            }
        }
    }
    let cm = parse_voice_send_response(&send_resp, client_id, duration_secs)?;
    Ok((send_resp, cm))
}

/// Parse envelope `sendVoice`/`sendmp3`: success giữ voice URL, error_code
/// tài liệu hoá trả Err (để test fixture không cần network, #2503).
pub fn parse_voice_send_response(
    send_resp: &Value,
    client_id: u64,
    duration_secs: u64,
) -> Result<ChatMessage> {
    if let Some(code) = send_resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = send_resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(crate::session::SessionError::new(code, msg).into());
        }
    }
    let data_node = send_resp.get("data").unwrap_or(send_resp);
    let file_url =
        pick_str(data_node, &["fileUrl", "url", "normalUrl", "href"]).unwrap_or_default();
    let msg_id = pick_str(data_node, &["msgId"]).unwrap_or_else(|| format!("out_{client_id}"));
    let mm = duration_secs / 60;
    let ss = duration_secs % 60;
    Ok(ChatMessage {
        id: msg_id,
        client_message_id: client_id.to_string(),
        sender: "Tôi".into(),
        text: "[Tin nhắn thoại]".into(),
        time: crate::ui::clock(),
        is_outgoing: true,
        ts: client_id as i64,
        delivery: crate::message_model::DeliveryState::ServerAccepted,
        kind: crate::message_model::MessageKind::Voice,
        link_url: if file_url.is_empty() {
            None
        } else {
            Some(file_url)
        },
        link_title: Some(format!("Tin nhắn thoại ({mm:02}:{ss:02})")),
        link_desc: None,
        link_src: Some("Thoại Zalo".into()),
        ..Default::default()
    })
}
/// Đoán ngôn ngữ nguồn để dịch (target mặc định vi). Trả None khi text đã
/// đúng ngôn ngữ đích hoặc quá ngắn/không có chữ → không cần dịch.
pub fn guess_translate_source(text: &str) -> Option<&'static str> {
    translate_source_for_target(text, "vi")
}

/// So sánh mã ngôn ngữ user nhập (case/space-insensitive, rỗng = vi).
pub(super) fn lang_is(code: &str, want: &str) -> bool {
    let t = code.trim();
    if want == "vi" {
        return t.is_empty() || t.eq_ignore_ascii_case("vi");
    }
    t.eq_ignore_ascii_case(want)
}

/// Đoán ngôn ngữ nguồn cho target cụ thể. "Tự động" vẫn là heuristic chữ
/// viết — MyMemory autodetect không đáng tin (fr→vi cho ra EN) nên Latin
/// ngoài en (es/fr/…) cần user chọn nguồn thủ công ở menu Dịch.
pub fn translate_source_for_target(text: &str, target: &str) -> Option<&'static str> {
    let mut latin = 0u32;
    let mut vi_mark = 0u32;
    let mut cjk = 0u32;
    let mut kana = 0u32;
    let mut hangul = 0u32;
    let mut cyrillic = 0u32;
    for ch in text.chars() {
        match ch {
            // Dấu tiếng Việt (đ, ă, â, ê, ô, ơ, ư + nguyên âm dấu, cả HOA).
            'đ' | 'Đ' | 'ă' | 'Ă' | 'â' | 'Â' | 'ê' | 'Ê' | 'ô' | 'Ô' | 'ơ' | 'Ơ' | 'ư' | 'Ư'
            | 'á' | 'à' | 'ả' | 'ã' | 'ạ' | 'ắ' | 'ằ' | 'ẳ' | 'ẵ' | 'ặ' | 'ấ' | 'ầ' | 'ẩ' | 'ẫ'
            | 'ậ' | 'é' | 'è' | 'ẻ' | 'ẽ' | 'ẹ' | 'ế' | 'ề' | 'ể' | 'ễ' | 'ệ' | 'í' | 'ì' | 'ỉ'
            | 'ĩ' | 'ị' | 'ó' | 'ò' | 'ỏ' | 'õ' | 'ọ' | 'ố' | 'ồ' | 'ổ' | 'ỗ' | 'ộ' | 'ớ' | 'ờ'
            | 'ở' | 'ỡ' | 'ợ' | 'ú' | 'ù' | 'ủ' | 'ũ' | 'ụ' | 'ứ' | 'ừ' | 'ử' | 'ữ' | 'ự' | 'ý'
            | 'ỳ' | 'ỷ' | 'ỹ' | 'ỵ' | 'Á' | 'À' | 'Ả' | 'Ã' | 'Ạ' | 'Ắ' | 'Ằ' | 'Ẳ' | 'Ẵ' | 'Ặ'
            | 'Ấ' | 'Ầ' | 'Ẩ' | 'Ẫ' | 'Ậ' | 'É' | 'È' | 'Ẻ' | 'Ẽ' | 'Ẹ' | 'Ế' | 'Ề' | 'Ể' | 'Ễ'
            | 'Ệ' | 'Í' | 'Ì' | 'Ỉ' | 'Ĩ' | 'Ị' | 'Ó' | 'Ò' | 'Ỏ' | 'Õ' | 'Ọ' | 'Ố' | 'Ồ' | 'Ổ'
            | 'Ỗ' | 'Ộ' | 'Ớ' | 'Ờ' | 'Ở' | 'Ỡ' | 'Ợ' | 'Ú' | 'Ù' | 'Ủ' | 'Ũ' | 'Ụ' | 'Ứ' | 'Ừ'
            | 'Ử' | 'Ữ' | 'Ự' | 'Ý' | 'Ỳ' | 'Ỷ' | 'Ỹ' | 'Ỵ' => vi_mark += 1,
            'a'..='z' | 'A'..='Z' => latin += 1,
            '\u{3040}'..='\u{30ff}' => kana += 1,
            '\u{4e00}'..='\u{9fff}' => cjk += 1,
            '\u{ac00}'..='\u{d7af}' => hangul += 1,
            '\u{0400}'..='\u{04ff}' => cyrillic += 1,
            _ => {}
        }
    }
    // Dấu lẻ tẻ kiểu "café" chưa đủ kết luận là Việt: cần ≥2 dấu, hoặc
    // đúng 1 dấu mà chữ Latin rất ngắn; còn lại coi như Latin → dịch tiếp.
    let is_vietnamese = vi_mark >= 2 || (vi_mark == 1 && latin <= 3);
    if is_vietnamese {
        if lang_is(target, "vi") {
            return None; // Đã đúng ngôn ngữ đích.
        }
        return Some("vi");
    }
    // Ưu tiên script phi-Latin (rõ ràng nhất).
    if kana > 0 {
        return if lang_is(target, "ja") {
            None
        } else {
            Some("ja")
        };
    }
    if hangul > 0 {
        return if lang_is(target, "ko") {
            None
        } else {
            Some("ko")
        };
    }
    if cyrillic > cjk && cyrillic > latin {
        return if lang_is(target, "ru") {
            None
        } else {
            Some("ru")
        };
    }
    if cjk > 0 {
        return if lang_is(target, "zh") {
            None
        } else {
            Some("zh")
        };
    }
    if latin >= 3 {
        return if lang_is(target, "en") {
            None
        } else {
            Some("en")
        };
    }
    None
}
/// Key ổn định cho 1 request dịch (thread + msg id).
pub fn translate_request_key(thread_id: &str, msg_id: &str) -> String {
    format!("{thread_id}\u{1f}{msg_id}")
}

/// Lỗi dịch đã phân loại để GUI toast thân thiện.
#[derive(Debug, PartialEq)]
pub enum TranslateError {
    Quota,
    Empty,
    Rejected(String),
}

impl std::fmt::Display for TranslateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Quota => write!(f, "Hết quota dịch miễn phí trong ngày, thử lại mai"),
            Self::Empty => write!(f, "Không dịch được (server trả rỗng)"),
            Self::Rejected(s) => write!(f, "{s}"),
        }
    }
}

/// Parse JSON MyMemory thuần (không mạng) để test offline được.
/// Chấp nhận responseStatus số hoặc chuỗi; 403 + diagnostic trong
/// translatedText (vd "PLEASE SELECT TWO DISTINCT LANGUAGES",
/// "INVALID EMAIL") phải bị từ chối, không hiện như bản dịch.
pub fn parse_mymemory_response(resp: &Value, sent: &str) -> Result<String, TranslateError> {
    // Quota trước: 429 bản thân đã là status lỗi, không lẫn với Rejected.
    let quota_out = resp
        .get("quotaFinished")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let status_429 = matches!(
        resp.get("responseStatus"),
        Some(Value::String(s)) if s.trim() == "429"
    ) || matches!(resp.get("responseStatus"), Some(Value::Number(n)) if n.as_i64() == Some(429));
    if quota_out || status_429 {
        return Err(TranslateError::Quota);
    }
    let status_ok = match resp.get("responseStatus") {
        Some(Value::Number(n)) => n.as_i64() == Some(200),
        Some(Value::String(s)) => s.trim() == "200",
        _ => false,
    };
    if !status_ok {
        let detail = resp
            .get("responseDetails")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if detail.is_empty() {
            return Err(TranslateError::Rejected(
                "Dịch thất bại (mã lỗi không rõ)".into(),
            ));
        }
        return Err(TranslateError::Rejected(format!(
            "Dịch thất bại ({detail})"
        )));
    }
    let out = resp
        .get("responseData")
        .and_then(|d| d.get("translatedText"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    // Diagnostic MyMemory nhét vào translatedText dù status 200 (vd khi
    // langpair trùng nhau "en|en" → "PLEASE SELECT TWO DISTINCT LANGUAGES").
    let upper = out.to_ascii_uppercase();
    let is_diagnostic = out.is_empty()
        || out == sent
        || upper.contains("PLEASE SELECT TWO DISTINCT LANGUAGES")
        || upper.contains("INVALID EMAIL")
        || upper.contains("QUERY LENGTH LIMIT EXCEEDED")
        || upper.contains("NO QUERY SPECIFIED")
        || upper.contains("MYMEMORY WARNING");
    if is_diagnostic {
        return Err(TranslateError::Empty);
    }
    Ok(out)
}

/// Dịch text qua MyMemory API miễn phí (không key, ~5000 từ/ngày/IP).
/// Trả Err thân thiện khi quota hết/mạng lỗi để GUI toast.
pub async fn translate_via_mymemory(
    http: &reqwest::Client,
    text: &str,
    source: &str,
    target: &str,
) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        anyhow::bail!("Tin nhắn trống, không có gì để dịch");
    }
    // MyMemory giới hạn ~500 ký tự/query (q>500 hay 413) → chỉ dịch 450 ký tự
    // đầu và đánh dấu "[dịch 1 phần]" để user biết phần còn lại bị bỏ.
    let truncated = text.chars().count() > 450;
    let short: String = text.chars().take(450).collect();
    let http_resp = http
        .get("https://api.mymemory.translated.net/get")
        .query(&[
            ("q", short.as_str()),
            ("langpair", &format!("{source}|{target}")),
        ])
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| anyhow::anyhow!("Không gọi được dịch vụ dịch ({e})"))?
        .error_for_status()
        .map_err(|e| anyhow::anyhow!("Dịch vụ dịch lỗi HTTP ({e})"))?;
    let resp: Value = http_resp
        .json()
        .await
        .map_err(|e| anyhow::anyhow!("Dịch vụ dịch trả về không hợp lệ ({e})"))?;
    let out = parse_mymemory_response(&resp, &short).map_err(|e| anyhow::anyhow!("{e}"))?;
    if truncated {
        Ok(format!("{out}\n[dịch 1 phần]"))
    } else {
        Ok(out)
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct LinkMetadata {
    pub url: String,
    pub title: String,
    pub desc: String,
    pub thumb: String,
    pub src: String,
}

/// Extract the first `https://` or `http://` URL from a message text string.
pub fn extract_first_url(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let pos = trimmed
        .find("https://")
        .or_else(|| trimmed.find("http://"))?;
    let after = &trimmed[pos..];
    let end = after.find(char::is_whitespace).unwrap_or(after.len());
    let url = after[..end].trim_end_matches([')', ']', ',', ';']);
    if url.len() >= 10 {
        Some(url.to_string())
    } else {
        None
    }
}

pub(super) fn unescape_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

pub(super) fn extract_meta_attr(tag: &str, attr_name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    for pat in [
        format!("{attr_name}=\""),
        format!("{attr_name}='"),
        format!("{attr_name} = \""),
    ] {
        if let Some(idx) = lower.find(&pat) {
            let quote_char = pat.chars().last().unwrap_or('"');
            let rest = &tag[idx + pat.len()..];
            if let Some(end) = rest.find(quote_char) {
                let val = unescape_html_entities(&rest[..end]);
                if !val.is_empty() {
                    return Some(val);
                }
            }
        }
    }
    None
}

/// Scrape OpenGraph / Twitter Card / HTML `<meta>` tags directly from a webpage URL.
pub async fn scrape_opengraph_metadata(url: &str) -> Option<LinkMetadata> {
    let safe_url = crate::endpoints::validate_public_http_url(url).ok()?;
    let redirect_policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5
            || crate::endpoints::validate_public_http_url(attempt.url().as_str()).is_err()
        {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_millis(3800))
        .redirect(redirect_policy)
        .build()
        .ok()?;
    let mut resp = client
        .get(safe_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (compatible; Discordbot/2.0; +https://discordapp.com)",
        )
        .header("Accept-Language", "vi-VN,vi;q=0.9,en-US;q=0.8")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success()
        || crate::endpoints::validate_public_http_url(resp.url().as_str()).is_err()
    {
        return None;
    }
    let mut bytes = Vec::with_capacity(32_768);
    while let Ok(Some(chunk)) = resp.chunk().await {
        let remain = 131_072usize.saturating_sub(bytes.len());
        if remain == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..chunk.len().min(remain)]);
    }
    let html = String::from_utf8_lossy(&bytes);

    let mut og_title = String::new();
    let mut og_desc = String::new();
    let mut og_thumb = String::new();
    let mut og_site = String::new();

    let mut cursor = html.as_ref();
    while let Some(start) = cursor.find('<') {
        let after = &cursor[start..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        cursor = &after[end + 1..];

        if tag
            .get(1..5)
            .is_some_and(|s| s.eq_ignore_ascii_case("meta"))
        {
            let key = extract_meta_attr(tag, "property")
                .or_else(|| extract_meta_attr(tag, "name"))
                .unwrap_or_default()
                .to_ascii_lowercase();
            let Some(content) = extract_meta_attr(tag, "content") else {
                continue;
            };
            match key.as_str() {
                "og:title" | "twitter:title" | "lark:url:video_title" if og_title.is_empty() => {
                    og_title = content;
                }
                "og:description" | "twitter:description" | "description" if og_desc.is_empty() => {
                    og_desc = content;
                }
                "og:image" | "twitter:image" | "lark:url:video_cover_image_url"
                    if og_thumb.is_empty() && content.starts_with("http") =>
                {
                    og_thumb = content;
                }
                "og:site_name" if og_site.is_empty() => {
                    og_site = content;
                }
                _ => {}
            }
        } else if og_title.is_empty()
            && tag
                .get(1..6)
                .is_some_and(|s| s.eq_ignore_ascii_case("title"))
        {
            if let Some(close) = cursor.find("</") {
                let raw_t = unescape_html_entities(&cursor[..close]);
                if !raw_t.is_empty() {
                    og_title = raw_t;
                }
            }
        }
    }

    let domain = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("Liên kết")
        .to_string();
    Some(LinkMetadata {
        url: url.to_string(),
        title: og_title,
        desc: og_desc,
        thumb: og_thumb,
        src: if !og_site.is_empty() { og_site } else { domain },
    })
}

pub(super) fn is_placeholder_zalo_thumb(thumb: &str) -> bool {
    thumb.is_empty()
        || thumb.contains("feed_thumb_link")
        || thumb.contains("im_parselink")
        || thumb.contains("aHR0cHM6Ly9yZXMtemFsby56YWRuLnZuL3VwbG9hZC9tZWRpYS8yMDE5LzEwLzE1L2ZlZWRfdGh1bWJfbGlua19fMV9fMTU3MTEzMzEyMjc3OF85Mzc4MC5wbmc=")
}

/// Parse rich link metadata (`title`, `desc`, `thumb`, `src`) via Zalo's `/api/message/parselink`
/// (`cmd 11285`) combined with direct OpenGraph HTML scraping fallback.
pub async fn parse_link_metadata(s: &Session, raw_url: &str) -> Result<LinkMetadata> {
    let url = raw_url.trim().to_string();
    let domain = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("Liên kết")
        .to_string();
    let mut meta = LinkMetadata {
        url: url.clone(),
        title: String::new(),
        desc: String::new(),
        thumb: String::new(),
        src: domain.clone(),
    };

    if s.login.is_some() {
        let file_host = if s.domains.file.is_empty() {
            crate::endpoints::FILE_WPA_CHAT
        } else {
            s.domains.file.trim_end_matches('/')
        };
        let body = obj(&[
            ("link", json!(url)),
            ("version", json!(1)),
            ("imei", json!(s.imei)),
        ]);
        if let Ok(params) = s.encoded_params(&body) {
            let parse_url = format!(
                "{file_host}/api/message/parselink?{}&params={params}",
                s.common_params()
            );
            if let Ok(resp) = s.get(&parse_url).await {
                let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
                let d = dec
                    .get("data")
                    .and_then(|x| x.get("data").or(Some(x)))
                    .unwrap_or(&dec);
                if let Some(t) = d.get("title").and_then(Value::as_str).map(str::trim) {
                    if !t.is_empty() && t != url {
                        meta.title = t.to_string();
                    }
                }
                if let Some(ds) = d.get("desc").and_then(Value::as_str).map(str::trim) {
                    if !ds.is_empty() && ds != url {
                        meta.desc = ds.to_string();
                    }
                }
                if let Some(th) = d.get("thumb").and_then(Value::as_str).map(str::trim) {
                    if !is_placeholder_zalo_thumb(th) {
                        meta.thumb = th.to_string();
                    }
                }
                if let Some(sr) = d.get("src").and_then(Value::as_str).map(str::trim) {
                    if !sr.is_empty() {
                        meta.src = sr.to_string();
                    }
                }
            }
        }
    }

    if meta.title.is_empty() || meta.thumb.is_empty() || meta.desc.is_empty() {
        if let Some(og) = scrape_opengraph_metadata(&url).await {
            if meta.title.is_empty() && !og.title.is_empty() {
                meta.title = og.title;
            }
            if meta.desc.is_empty() && !og.desc.is_empty() {
                meta.desc = og.desc;
            }
            if meta.thumb.is_empty() && !og.thumb.is_empty() {
                meta.thumb = og.thumb;
            }
            if (meta.src.is_empty() || meta.src == domain) && !og.src.is_empty() {
                meta.src = og.src;
            }
        }
    }

    if meta.title.is_empty() {
        meta.title = domain;
    }
    Ok(meta)
}

/// Send a rich link message (`sendLinkMessage` @ `compact-app-pc.js:14319196`):
/// - 1-1 (`cmd 11286`): `POST {domains.chat}/api/message/link?{common}`
/// - Group (`cmd 11193`): `POST {domains.group}/api/group/sendlink?{common}`
pub async fn send_link_message(
    s: &Session,
    to_id: &str,
    text: &str,
    meta: &LinkMetadata,
    is_group: bool,
) -> Result<Value> {
    send_link_message_with_client_id(s, to_id, text, meta, is_group, next_client_message_id()).await
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub async fn send_link_message_with_client_id(
    s: &Session,
    to_id: &str,
    text: &str,
    meta: &LinkMetadata,
    is_group: bool,
    now: u64,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let msg_str = if text.trim().is_empty() {
        meta.url.as_str()
    } else {
        text.trim()
    };
    let title_str = if meta.title.trim().is_empty() {
        meta.url.as_str()
    } else {
        meta.title.trim()
    };
    let media_json = json!({
        "type": 0,
        "count": 0,
        "mediaTitle": "",
        "artist": "",
        "streamUrl": "",
        "stream_icon": ""
    })
    .to_string();

    let res: Result<Value> = async {
        if is_group {
            let clean_grid = to_id
                .trim_start_matches("group_")
                .trim_start_matches('g')
                .trim_start_matches('G');
            let body = obj(&[
                ("grid", json!(clean_grid)),
                ("msg", json!(msg_str)),
                ("href", json!(meta.url)),
                ("src", json!(meta.src)),
                ("title", json!(title_str)),
                ("desc", json!(meta.desc)),
                ("thumb", json!(meta.thumb)),
                ("type", json!(0)),
                ("media", json!(media_json)),
                ("clientId", json!(now)),
                ("mentionInfo", json!("[]")),
                ("language", json!("vi")),
                ("ttl", json!(0)),
                ("imei", json!(s.imei)),
            ]);
            let params = s.encoded_params(&body)?;
            let url = format!(
                "{}/api/group/sendlink?{}",
                s.domains.group,
                s.common_params()
            );
            let resp = s.post_form(&url, format!("params={params}")).await?;
            let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
                if code != 0 {
                    anyhow::bail!("sendlink group error {code}");
                }
            }
            Ok(dec)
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
                ("toId", json!(to_id)),
                ("msg", json!(msg_str)),
                ("href", json!(meta.url)),
                ("src", json!(meta.src)),
                ("title", json!(title_str)),
                ("desc", json!(meta.desc)),
                ("thumb", json!(meta.thumb)),
                ("type", json!(0)),
                ("media", json!(media_json)),
                ("clientId", json!(now)),
                ("mentionInfo", json!("")),
                ("language", json!("vi")),
                ("ttl", json!(0)),
                ("imei", json!(s.imei)),
            ]);
            let params = s.encoded_params(&body)?;
            let url = format!("{host}/api/message/link?{}", s.common_params());
            let resp = s.post_form(&url, format!("params={params}")).await?;
            let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(code) = dec.get("error_code").and_then(Value::as_i64) {
                if code != 0 {
                    anyhow::bail!("sendlink error {code}");
                }
            }
            Ok(dec)
        }
    }
    .await;

    match res {
        Ok(v) => Ok(v),
        Err(err) => {
            crate::logger::log_error(
                "chat::send_link_message",
                &format!("sendlink failed ({err:?}), falling back to text message with URL"),
            );
            let fallback_text = if msg_str.contains(meta.url.as_str()) {
                msg_str.to_string()
            } else if msg_str.is_empty() {
                meta.url.clone()
            } else {
                format!("{msg_str}\n{}", meta.url)
            };
            if is_group {
                send_group_message_with_client_id(s, to_id, &fallback_text, now).await
            } else {
                send_message_with_client_id(s, to_id, &fallback_text, now).await
            }
        }
    }
}

/// Send a sticker (`sendSticker` in `compact-app-pc.b7bec208c4c8f73e09f8.js:14325410`):
/// - 1-1 (`cmd 11154`): `POST {domains.chat}/api/message/sticker?{common}`
/// - Group (`cmd 11165`): `POST {domains.group}/api/group/sticker?{common}`
pub async fn send_sticker(
    s: &Session,
    to_id: &str,
    sticker_id: u64,
    cate_id: u64,
    sticker_type: u32,
    is_group: bool,
) -> Result<Value> {
    send_sticker_with_client_id(
        s,
        to_id,
        sticker_id,
        cate_id,
        sticker_type,
        is_group,
        next_client_message_id(),
    )
    .await
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub(crate) async fn send_sticker_with_client_id(
    s: &Session,
    to_id: &str,
    sticker_id: u64,
    cate_id: u64,
    sticker_type: u32,
    is_group: bool,
    now: u64,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }

    let url = if is_group {
        let clean_grid = to_id
            .trim_start_matches("group_")
            .trim_start_matches('g')
            .trim_start_matches('G');
        let body = obj(&[
            ("grid", json!(clean_grid)),
            ("stickerId", json!(sticker_id)),
            ("cateId", json!(cate_id)),
            ("type", json!(sticker_type)),
            ("clientId", json!(now)),
            ("imei", json!(s.imei)),
            ("zsource", json!(101)),
        ]);
        let params = s.encoded_params(&body)?;
        let url = format!(
            "{}/api/group/sticker?{}",
            s.domains.group,
            s.common_params()
        );
        let form = format!("params={params}");
        let resp = s.post_form(&url, form).await?;
        let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
        if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
            if code != 0 {
                let msg = resp
                    .get("error_message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown");
                return Err(crate::session::SessionError::new(code, msg).into());
            }
        }
        return Ok(resp);
    } else {
        let host = if s.domains.chat.contains("-msg-chat.")
            || s.domains.chat.contains("tt-chat2-wpa")
            || s.domains.chat.is_empty()
        {
            crate::endpoints::CHAT_API_ZALOAPP
        } else {
            &s.domains.chat
        };
        format!("{host}/api/message/sticker?{}", s.common_params())
    };

    let body = obj(&[
        ("toid", json!(to_id)),
        ("stickerId", json!(sticker_id)),
        ("cateId", json!(cate_id)),
        ("type", json!(sticker_type)),
        ("clientId", json!(now)),
        ("imei", json!(s.imei)),
        ("zsource", json!(101)),
    ]);
    let params = s.encoded_params(&body)?;
    let form = format!("params={params}");
    let resp = s.post_form(&url, form).await?;
    let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
        if code != 0 {
            let msg = resp
                .get("error_message")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            return Err(crate::session::SessionError::new(code, msg).into());
        }
    }
    Ok(resp)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StickerPackInfo {
    pub id: u64,
    pub name: String,
    pub total_image: u32,
    pub icon_url: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StickerItem {
    pub sticker_id: u64,
    pub cate_id: u64,
    pub sticker_type: u32,
    pub label: String,
}

/// Fetch the complete Zalo Sticker Store catalog (`getStickerCatsV2` -> `getAllCate` in `compact-app-pc.js:14288962`).
///
/// Returns ~390 official Zalo sticker packs sorted by newest/featured first and caches them to
/// `store_packs.json` in the active account's media cache.
pub async fn fetch_sticker_store_packs(s: &Session) -> Result<Vec<StickerPackInfo>> {
    let cache_dir = crate::account_manager::ensure_media_cache_dir();
    let cache_path = cache_dir.join("store_packs.json");
    if let Ok(raw_cache) = std::fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<Vec<StickerPackInfo>>(&raw_cache) {
            if cached.len() >= 20 {
                return Ok(cached);
            }
        }
    }

    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let sticker_host = if s.domains.sticker.is_empty() {
        crate::endpoints::STICKER_DEFAULT
    } else {
        s.domains.sticker.trim_end_matches('/')
    };
    let key = s.session_key_bytes();
    if key.is_empty() {
        anyhow::bail!("thiếu session key để tải kho nhãn dán");
    }
    let enc_empty = crate::crypto::encode_aes(key, "")?;
    let mut encoded_param = String::with_capacity(enc_empty.len() + 16);
    for b in enc_empty.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded_param.push(b as char);
            }
            _ => {
                use std::fmt::Write;
                let _ = write!(encoded_param, "%{b:02X}");
            }
        }
    }

    let list_url = format!(
        "{sticker_host}/api/message/sticker/category/list/v2?{}&params={encoded_param}",
        s.common_params()
    );
    let resp = s.get(&list_url).await?;
    let dec = s.maybe_decrypt(resp, key).await;
    let data = dec.get("data").unwrap_or(&dec);

    let ex_ids: std::collections::HashSet<u64> = data
        .get("exCateIds")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_u64).collect())
        .unwrap_or_default();

    let data_url = data
        .get("dataUrl")
        .and_then(Value::as_str)
        .unwrap_or(crate::endpoints::EMOTICON_CATALOG_FALLBACK_URL)
        .replace("http://", "https://");

    let cdn_resp = s.http.get(&data_url).send().await?;
    let raw_bytes = cdn_resp.bytes().await?;
    let json_text = if raw_bytes.len() >= 2 && raw_bytes[0] == 0x1f && raw_bytes[1] == 0x8b {
        use std::io::Read;
        let mut gz = flate2::read::GzDecoder::new(&raw_bytes[..]);
        let mut out = String::new();
        gz.read_to_string(&mut out)?;
        out
    } else {
        String::from_utf8_lossy(&raw_bytes).into_owned()
    };

    let arr: Vec<Value> = serde_json::from_str(&json_text)?;
    let mut packs = Vec::with_capacity(arr.len());
    for item in arr {
        let Some(id) = item.get("id").and_then(Value::as_u64) else {
            continue;
        };
        if id == 0 || ex_ids.contains(&id) {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || name.to_lowercase().contains("test") {
            continue;
        }
        let total_image = item.get("totalImage").and_then(Value::as_u64).unwrap_or(16) as u32;
        let icon_url = item
            .get("iconUrl")
            .or_else(|| item.get("thumbImg"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .replace("http://", "https://");
        packs.push(StickerPackInfo {
            id,
            name,
            total_image,
            icon_url,
        });
    }

    // Sort newest packs first (`id` descending) so modern Zalo packs appear at the top of the store
    packs.sort_by_key(|a| std::cmp::Reverse(a.id));
    if let Ok(txt) = serde_json::to_string(&packs) {
        let _ = std::fs::write(&cache_path, txt);
    }
    Ok(packs)
}

/// Fetch all stickers belonging to a specific category (`getStickerCategoryDetail` — `cmd 11284`).
pub async fn fetch_sticker_pack_items(
    s: &Session,
    cate_id: u64,
    pack_name: &str,
) -> Result<Vec<StickerItem>> {
    if cate_id == 0 {
        return Ok((1..=30)
            .map(|id| StickerItem {
                sticker_id: id,
                cate_id: 0,
                sticker_type: 7,
                label: format!("Củ hành #{id}"),
            })
            .collect());
    }

    let cache_dir = crate::account_manager::ensure_media_cache_dir();
    let cache_path = cache_dir.join(format!("pack_{cate_id}.json"));
    if let Ok(raw_cache) = std::fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<Vec<StickerItem>>(&raw_cache) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }

    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let sticker_host = if s.domains.sticker.is_empty() {
        crate::endpoints::STICKER_DEFAULT
    } else {
        s.domains.sticker.trim_end_matches('/')
    };
    let params = s.encoded_params(&json!({ "cid": cate_id.to_string() }))?;
    let url = format!(
        "{sticker_host}/api/message/sticker/category/sticker_detail?{}&params={params}",
        s.common_params()
    );
    let resp = s.get(&url).await?;
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    let arr = dec
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| dec.as_array())
        .cloned()
        .unwrap_or_default();

    let mut items = Vec::with_capacity(arr.len());
    for (idx, it) in arr.iter().enumerate() {
        let Some(sid) = it
            .get("id")
            .or_else(|| it.get("stickerId"))
            .and_then(Value::as_u64)
        else {
            continue;
        };
        let cid = it.get("cateId").and_then(Value::as_u64).unwrap_or(cate_id);
        let stype = it.get("type").and_then(Value::as_u64).unwrap_or(7) as u32;
        items.push(StickerItem {
            sticker_id: sid,
            cate_id: cid,
            sticker_type: stype,
            label: format!("{pack_name} #{}", idx + 1),
        });
    }

    if !items.is_empty() {
        if let Ok(txt) = serde_json::to_string(&items) {
            let _ = std::fs::write(&cache_path, txt);
        }
    }
    Ok(items)
}

/// Normalize a sticker keyword by converting non-breaking spaces (`\u{a0}`), collapsing
/// consecutive whitespace to a single ASCII space, and converting to lowercase.
pub fn normalize_sticker_keyword(s: &str) -> String {
    s.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Strip Vietnamese diacritics to lowercase ASCII (`simpleStripVietnamese` in `compact-app-pc.js:12955017`).
pub fn strip_vn_for_sticker_kw(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for raw in s.chars() {
        for c in raw.to_lowercase() {
            let mapped = match c {
                'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ'
                | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' => 'a',
                'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => {
                    'e'
                }
                'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
                'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ'
                | 'ớ' | 'ợ' | 'ở' | 'ỡ' => 'o',
                'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => {
                    'u'
                }
                'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
                'đ' => 'd',
                '\u{a0}' => ' ',
                other => other,
            };
            out.push(mapped);
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Map common unaccented Vietnamese keywords, English terms, or chat slang to the accented
/// Vietnamese form indexed by Zalo's `/api/message/sticker/suggest/stickers` (`cmd 11741`) and
/// `/api/message/sticker/search` (`cmd 11747`) endpoints.
pub fn canonical_accented_vn_for_sticker(stripped: &str) -> Option<&'static str> {
    match stripped {
        "nho" | "nho em" | "nho anh" | "nho qua" | "miss" | "miss u" | "miss you" => Some("nhớ"),
        "khoc" | "huhu" | "huhuhu" | "hic" | "cry" => Some("khóc"),
        "buon" | "buon qua" | "sad" | "tui than" => Some("buồn"),
        "vui" | "vui ve" | "vui qua" | "happy" => Some("vui"),
        "cuoi" | "mac cuoi" | "buon cuoi" => Some("cười"),
        "yeu" | "iu" | "yeu em" | "yeu anh" | "iu em" | "iu anh" | "love" | "love u"
        | "love you" | "tha tim" | "tim" => Some("yêu"),
        "thuong" | "thuong em" | "thuong anh" | "thuong qua" => Some("thương"),
        "gian" | "gian doi" | "doi hon" | "tuc" | "buc" | "buc minh" | "cay" | "angry" => {
            Some("giận")
        }
        "met" | "met qua" | "met moi" | "duoi" | "duoi qua" | "tired" => Some("mệt"),
        "doi" | "doi bung" | "doi qua" | "hungry" => Some("đói"),
        "an" | "an com" | "di an" => Some("ăn cơm"),
        "ca phe" | "cf" | "cafe" | "coffee" => Some("cà phê"),
        "tra sua" | "trasua" => Some("trà sữa"),
        "nhau" | "di nhau" | "bia" | "dzoo" | "dzo" => Some("nhậu"),
        "ngu" | "di ngu" | "buon ngu" | "ngu ngon" | "ngu ngon nhe" | "ngu ngon nha"
        | "good night" | "goodnight" | "gn" | "g9" => Some("ngủ"),
        "chao" | "xin chao" | "chao ban" | "chao anh" | "chao chi" | "chao em" | "he lo"
        | "helo" => Some("xin chào"),
        "cam on" | "cam on ban" | "cam on anh" | "cam on chi" | "cam on em" | "cam on nhieu"
        | "thank" | "thanks" | "thank you" | "tks" | "tkss" | "thank kiu" => Some("cảm ơn"),
        "xin loi" | "xin loi nha" | "xin loi nhe" | "sorry" | "sr" | "so ry" => Some("xin lỗi"),
        "tam biet" | "tam biet nhe" | "bye" | "byebye" | "good bye" | "goodbye" | "bibi" | "pp" => {
            Some("tạm biệt")
        }
        "chuc mung" | "happy birthday" | "hpbd" | "sinh nhat" | "cmsn" => Some("chúc mừng"),
        "tet" | "chuc mung nam moi" | "nam moi" => Some("tết"),
        "co len" | "co gang" | "fighting" => Some("cố lên"),
        "tuyet" | "tuyet voi" | "xuat sac" | "dinh" | "dinh qua" | "chuan" | "duoc" => {
            Some("tuyệt vời")
        }
        "ngai" | "ngai qua" | "ngai nhi" | "xau ho" => Some("ngại"),
        "so" | "so qua" | "scared" => Some("sợ"),
        "lanh" | "lanh qua" | "lanh khong" | "ret" | "ret qua" => Some("lạnh"),
        "nong" | "nong qua" | "nong buc" => Some("nóng"),
        "tien" | "luong" => Some("tiền"),
        "het tien" | "ngheo" | "ngheo qua" | "vi rong" => Some("hết tiền"),
        "quy" | "lay" | "xin" | "van xin" => Some("lạy"),
        "ban" | "ban qua" | "busy" => Some("bận"),
        "chan" | "chan qua" | "chan doi" | "boring" => Some("chán"),
        "cho" | "cho chut" | "cho xiu" | "doi chut" | "doi xiu" | "wait" => Some("chờ chút"),
        "di choi" | "choi" | "dao pho" => Some("đi chơi"),
        "di lam" | "lam viec" | "deadline" | "code" => Some("làm"),
        "hong" | "hong chuyen" | "ngac nhien" => Some("ngạc nhiên"),
        _ => None,
    }
}

/// Build the deduplicated list of query variants (accented + unaccented + canonical synonym)
/// to maximize recall across both Zalo Sticker Suggest (`cmd 11741`) and Search (`cmd 11747`).
pub fn canonical_vn_sticker_queries(keyword: &str) -> Vec<String> {
    let norm = normalize_sticker_keyword(keyword);
    if norm.is_empty() {
        return Vec::new();
    }
    let stripped = strip_vn_for_sticker_kw(&norm);
    let mut queries = vec![norm.clone()];
    if !stripped.is_empty() && stripped != norm && !queries.contains(&stripped) {
        queries.push(stripped.clone());
    }
    if let Some(accented) = canonical_accented_vn_for_sticker(&stripped) {
        let acc_s = accented.to_string();
        if !queries.contains(&acc_s) {
            queries.push(acc_s.clone());
        }
        let acc_stripped = strip_vn_for_sticker_kw(&acc_s);
        if !acc_stripped.is_empty() && !queries.contains(&acc_stripped) {
            queries.push(acc_stripped);
        }
    }
    queries.truncate(4);
    queries
}

/// Fetch official Zalo contextual sticker trigger keywords (`getStickerListKeyWords` — `cmd 11740`).
/// Includes both normalized accented/raw forms and ASCII-folded forms so typing accented or
/// unaccented Vietnamese triggers suggestions reliably.
pub async fn fetch_sticker_suggest_keywords(s: &Session) -> Result<Vec<String>> {
    let cache_dir = crate::account_manager::ensure_media_cache_dir();
    let cache_path = cache_dir.join("suggest_keywords_v2.json");
    if let Ok(raw_cache) = std::fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<Vec<String>>(&raw_cache) {
            if cached.len() >= 100 {
                return Ok(cached);
            }
        }
    }
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let sticker_host = if s.domains.sticker.is_empty() {
        crate::endpoints::STICKER_DEFAULT
    } else {
        s.domains.sticker.trim_end_matches('/')
    };
    let params = s.encoded_params(&json!({ "imei": s.imei }))?;
    let url = format!(
        "{sticker_host}/api/message/sticker/suggest/keywords?{}&params={params}",
        s.common_params()
    );
    let resp = match s.get(&url).await {
        Ok(r) => r,
        Err(_) => {
            let fallback_url = format!(
                "{}/api/message/sticker/suggest/keywords?{}&params={params}",
                crate::endpoints::STICKER_ZALOAPP,
                s.common_params()
            );
            s.get(&fallback_url).await?
        }
    };
    let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
    let mut seen = std::collections::HashSet::new();
    let mut kws: Vec<String> = Vec::new();
    if let Some(arr) = dec
        .get("data")
        .or(Some(&dec))
        .and_then(|d| d.get("keywords"))
        .and_then(Value::as_array)
    {
        for raw_v in arr {
            let Some(raw_str) = raw_v.as_str() else {
                continue;
            };
            let norm = normalize_sticker_keyword(raw_str);
            if norm.is_empty() || norm.starts_with("zkwd_") {
                continue;
            }
            if seen.insert(norm.clone()) {
                kws.push(norm.clone());
            }
            let stripped = strip_vn_for_sticker_kw(&norm);
            if !stripped.is_empty() && seen.insert(stripped.clone()) {
                kws.push(stripped);
            }
        }
    }
    if !kws.is_empty() {
        if let Ok(txt) = serde_json::to_string(&kws) {
            let _ = std::fs::write(&cache_path, txt);
        }
    }
    Ok(kws)
}

pub(super) async fn query_sticker_endpoints_once(
    s: &Session,
    sticker_host: &str,
    queries: &[String],
) -> Vec<(u64, u64, u32, u8)> {
    let mut futs = Vec::with_capacity(queries.len() * 2);
    for (q_idx, q) in queries.iter().enumerate() {
        // 1) Contextual suggest endpoint (`getStickerSuggestion` — `cmd 11741`)
        let sugg_body = obj(&[
            ("keyword", json!(q)),
            ("gif", json!(1)),
            ("guggy", json!(0)),
            ("imei", json!(s.imei)),
        ]);
        if let Ok(params) = s.encoded_params(&sugg_body) {
            let url = format!(
                "{sticker_host}/api/message/sticker/suggest/stickers?{}&params={params}",
                s.common_params()
            );
            let is_primary = q_idx == 0;
            futs.push(async move {
                let Ok(resp) = s.get(&url).await else {
                    return Vec::new();
                };
                let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
                let arr = dec
                    .get("data")
                    .or(Some(&dec))
                    .and_then(|d| d.get("sugg_sticker"))
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let mut items = Vec::with_capacity(arr.len());
                for it in arr {
                    let Some(sid) = it
                        .get("sticker_id")
                        .or_else(|| it.get("id"))
                        .and_then(Value::as_u64)
                    else {
                        continue;
                    };
                    let cid = it
                        .get("cate_id")
                        .or_else(|| it.get("cateId"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let stype = it.get("type").and_then(Value::as_u64).unwrap_or(7) as u32;
                    items.push((cid, sid, stype, if is_primary { 3u8 } else { 2u8 }));
                }
                items
            });
        }
    }

    let mut search_futs = Vec::with_capacity(queries.len());
    for (q_idx, q) in queries.iter().enumerate() {
        // 2) Full sticker tag search endpoint (`searchSticker` — `cmd 11747`)
        let search_body = obj(&[
            ("keyword", json!(q)),
            ("limit", json!(30)),
            ("srcType", json!(0)),
            ("imei", json!(s.imei)),
        ]);
        if let Ok(params) = s.encoded_params(&search_body) {
            let url = format!(
                "{sticker_host}/api/message/sticker/search?{}&params={params}",
                s.common_params()
            );
            let is_primary = q_idx == 0;
            search_futs.push(async move {
                let Ok(resp) = s.get(&url).await else {
                    return Vec::new();
                };
                let dec = s.maybe_decrypt(resp, s.session_key_bytes()).await;
                let arr = dec
                    .get("data")
                    .and_then(Value::as_array)
                    .or_else(|| dec.as_array())
                    .cloned()
                    .unwrap_or_default();
                let mut items = Vec::with_capacity(arr.len());
                for it in arr {
                    let Some(sid) = it
                        .get("sticker_id")
                        .or_else(|| it.get("id"))
                        .and_then(Value::as_u64)
                    else {
                        continue;
                    };
                    let cid = it
                        .get("cate_id")
                        .or_else(|| it.get("cateId"))
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    let stype = it.get("type").and_then(Value::as_u64).unwrap_or(7) as u32;
                    items.push((cid, sid, stype, if is_primary { 3u8 } else { 2u8 }));
                }
                items
            });
        }
    }

    let (sugg_batches, search_batches) = tokio::join!(
        futures_util::future::join_all(futs),
        futures_util::future::join_all(search_futs)
    );

    // Merge and boost stickers that matched across multiple endpoints/queries
    let mut score_map: std::collections::HashMap<u64, (u64, u32, u8)> =
        std::collections::HashMap::new();
    for batch in sugg_batches.into_iter().chain(search_batches) {
        for (cid, sid, stype, weight) in batch {
            score_map
                .entry(sid)
                .and_modify(|e| {
                    e.2 = e.2.saturating_add(weight);
                    if e.0 == 0 && cid > 0 {
                        e.0 = cid;
                    }
                })
                .or_insert((cid, stype, weight));
        }
    }

    score_map
        .into_iter()
        .map(|(sid, (cid, stype, score))| (cid, sid, stype, score))
        .collect()
}

/// Search Zalo stickers by Vietnamese, English, or emoji keyword by querying both
/// `/api/message/sticker/suggest/stickers` (`cmd 11741`) and `/api/message/sticker/search` (`cmd 11747`)
/// concurrently across accented and unaccented Vietnamese variants.
pub async fn search_stickers_by_keyword(s: &Session, keyword: &str) -> Result<Vec<StickerItem>> {
    let kw = normalize_sticker_keyword(keyword);
    if kw.is_empty() {
        return Ok(Vec::new());
    }
    let cache_dir = crate::account_manager::ensure_media_cache_dir();
    let cache_path = cache_dir.join(format!("suggest_v2_{}.json", crate::crypto::md5_hex(&kw)));
    if let Ok(raw_cache) = std::fs::read_to_string(&cache_path) {
        if let Ok(cached) = serde_json::from_str::<Vec<StickerItem>>(&raw_cache) {
            if !cached.is_empty() {
                return Ok(cached);
            }
        }
    }
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let sticker_host = if s.domains.sticker.is_empty() {
        crate::endpoints::STICKER_DEFAULT
    } else {
        s.domains.sticker.trim_end_matches('/')
    };

    let queries = canonical_vn_sticker_queries(&kw);
    let mut raw_items = query_sticker_endpoints_once(s, sticker_host, &queries).await;

    // If a multi-word sentence/phrase (e.g. "anh ơi đi chơi", "hôm nay mệt quá") had no direct match,
    // automatically fallback to its trailing 2-word phrase (`tail2`) or trailing word (`last_word`).
    if raw_items.is_empty() {
        let words: Vec<&str> = kw.split_whitespace().collect();
        if words.len() >= 2 && words.len() <= 5 {
            let mut fallback_phrases = Vec::new();
            if words.len() >= 3 {
                fallback_phrases.push(format!(
                    "{} {}",
                    words[words.len() - 2],
                    words[words.len() - 1]
                ));
            }
            let last_w = words[words.len() - 1];
            if last_w.chars().count() >= 2 {
                fallback_phrases.push(last_w.to_string());
            }
            for fb in fallback_phrases {
                let fb_queries = canonical_vn_sticker_queries(&fb);
                raw_items = query_sticker_endpoints_once(s, sticker_host, &fb_queries).await;
                if !raw_items.is_empty() {
                    break;
                }
            }
        }
    }

    // Prioritize modern illustrated Zalo character packs (`cate_id` descending, matching Zalo PC's
    /// `pointCate` ranking) and exclude legacy round-emoji/photo-meme packs when character packs exist.
    const LEGACY_NON_CHAR_PACKS: &[u64] = &[
        0, 50, 10788, 11190, 11984, 11998, 12002, 12003, 12024, 12658,
    ];
    let has_modern_char = raw_items
        .iter()
        .any(|(cid, _, _, _)| *cid >= 10000 && !LEGACY_NON_CHAR_PACKS.contains(cid));
    if has_modern_char {
        raw_items.retain(|(cid, _, _, _)| *cid >= 10000 && !LEGACY_NON_CHAR_PACKS.contains(cid));
    }
    // Sort by relevance score first (matched in both search + suggest), then newest pack (`cate_id` desc)
    raw_items.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| b.0.cmp(&a.0)));

    // Keep at most 2 stickers from the same pack in the first pass so suggestions show diverse characters,
    // then fill up to 24 items if needed for Sticker Picker search grids.
    let mut pack_counts: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    let mut out = Vec::with_capacity(24);
    let mut deferred = Vec::new();
    for &(cid, sid, stype, _) in &raw_items {
        let cnt = pack_counts.entry(cid).or_insert(0);
        if *cnt >= 2 {
            deferred.push((cid, sid, stype));
            continue;
        }
        *cnt += 1;
        let idx = out.len() + 1;
        out.push(StickerItem {
            sticker_id: sid,
            cate_id: cid,
            sticker_type: stype,
            label: format!("{kw} #{idx}"),
        });
        if out.len() >= 24 {
            break;
        }
    }
    for (cid, sid, stype) in deferred {
        if out.len() >= 24 {
            break;
        }
        let idx = out.len() + 1;
        out.push(StickerItem {
            sticker_id: sid,
            cate_id: cid,
            sticker_type: stype,
            label: format!("{kw} #{idx}"),
        });
    }

    if !out.is_empty() {
        if let Ok(txt) = serde_json::to_string(&out) {
            let _ = std::fs::write(&cache_path, txt);
        }
    }
    Ok(out)
}

/// Send a quote/reply message (`sendQuoteMessage` / `sendGroupQuoteMessage` in `compact-app-pc.b7bec208c4c8f73e09f8.js:14317494`):
/// Automatically falls back to `send_message` / `send_group_message` if the quoted message lacks a server ID.
///
/// - 1-1 (`cmd 11771`): `POST {domains.chat}/api/message/quote?{common}`
/// - Group (`cmd 11197`): `POST {domains.group}/api/group/quote?{common}`
pub async fn send_quote_message(
    s: &Session,
    to_id: &str,
    text: &str,
    quoted: &ChatMessage,
    is_group: bool,
) -> Result<Value> {
    send_quote_message_with_client_id(s, to_id, text, quoted, is_group, next_client_message_id())
        .await
}

/// Wire identity of a quoted message, as the quote endpoints expect it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuoteTarget {
    /// `qmsgOwner`: uid of the quoted message's sender.
    pub owner: String,
    /// `qmsgId`: server `msgId`.
    pub msg_id: Option<String>,
    /// `qmsgCliId`: sender's `cliMsgId`.
    pub cli_msg_id: Option<String>,
}

/// Resolve `qmsgOwner` / `qmsgId` / `qmsgCliId` from wire identity.
///
/// `ChatMessage::sender` is a display name for many group rows, and `ChatMessage::id`
/// may hold the `cliMsgId` (`35_exact_message_identity.md`), so neither is used directly.
pub(crate) fn quote_target(
    quoted: &ChatMessage,
    my_uid: &str,
    to_id: &str,
    is_group: bool,
) -> QuoteTarget {
    let owner = if quoted.is_outgoing {
        my_uid.to_string()
    } else if let Some(uid) = sidebar_sender_id(quoted) {
        uid
    } else if !quoted.sender.is_empty() && quoted.sender.bytes().all(|b| b.is_ascii_digit()) {
        quoted.sender.clone()
    } else if !is_group {
        to_id.to_string()
    } else {
        "0".to_string()
    };
    QuoteTarget {
        owner,
        msg_id: server_message_id(quoted),
        cli_msg_id: client_message_id(quoted),
    }
}

pub(super) fn is_video_url_like(url: &str) -> bool {
    let l = url.trim().to_ascii_lowercase();
    (l.starts_with("http://") || l.starts_with("https://"))
        && (l.ends_with(".mp4")
            || l.ends_with(".mov")
            || l.ends_with(".webm")
            || l.ends_with(".mkv")
            || l.ends_with(".avi")
            || l.contains("/video/")
            || l.contains("videomedia")
            || l.contains("video-")
            || l.contains("video.")
            || l.contains(".dlmd.me"))
}

pub(super) fn is_image_filename_only(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    [
        ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".jfif", ".tiff", ".heic", ".avif",
    ]
    .iter()
    .any(|ext| l.ends_with(ext))
}

pub(super) fn is_raw_json_literal(s: &str) -> bool {
    let t = s.trim();
    ((t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']')))
        && serde_json::from_str::<Value>(t).is_ok()
}

pub(super) fn clean_quote_text_candidate(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t == "sendBubbleMessage" || is_raw_json_literal(t) {
        return None;
    }
    Some(t.to_string())
}

pub(super) fn clean_media_quote_caption(
    raw: Option<&str>,
    reject_image_filenames: bool,
    extra_skip: &[&str],
) -> Option<String> {
    let t = clean_quote_text_candidate(raw?)?;
    if t.starts_with("http://") || t.starts_with("https://") {
        return None;
    }
    if t.len() > 20 && !t.contains(' ') && !t.contains('.') {
        return None;
    }
    if extra_skip.iter().any(|s| t.eq_ignore_ascii_case(s)) {
        return None;
    }
    if reject_image_filenames && is_image_filename_only(&t) {
        return None;
    }
    Some(t)
}

pub(super) fn format_media_quote_label(
    prefix: &str,
    alt_prefix: Option<&str>,
    caption: Option<String>,
) -> String {
    let Some(cap) = caption else {
        return prefix.to_string();
    };
    let c = cap.trim();
    if c.is_empty() || c == prefix || alt_prefix.is_some_and(|a| c == a) {
        return prefix.to_string();
    }
    if c.starts_with(prefix) && c[prefix.len()..].starts_with(char::is_whitespace) {
        let rest = c[prefix.len()..].trim();
        return if rest.is_empty() {
            prefix.to_string()
        } else {
            format!("{prefix} {rest}")
        };
    }
    if let Some(alt) = alt_prefix {
        if c.starts_with(alt) && c[alt.len()..].starts_with(char::is_whitespace) {
            let rest = c[alt.len()..].trim();
            return if rest.is_empty() {
                prefix.to_string()
            } else {
                format!("{prefix} {rest}")
            };
        }
    }
    format!("{prefix} {c}")
}

/// Returns `true` when `reply_to_text` is absent, blank, or carries unparsed wire JSON / CDN URLs.
pub(crate) fn is_missing_or_raw_quote_text(text: Option<&str>) -> bool {
    match text.map(str::trim) {
        None | Some("") => true,
        Some(t) => {
            is_raw_json_literal(t)
                || t == "sendBubbleMessage"
                || is_zalo_photo_cdn_url(t)
                || is_video_url_like(t)
        }
    }
}

/// Canonical display summary for a `ChatMessage` when it is quoted in a reply.
pub(crate) fn quote_preview_text(quoted: &ChatMessage) -> String {
    let raw_text = quoted
        .text
        .strip_prefix("[Đã thu hồi] ")
        .unwrap_or(&quoted.text)
        .trim();

    if quoted.sticker_id.is_some()
        || quoted.kind == crate::message_model::MessageKind::Sticker
        || raw_text == "[Nhãn dán]"
    {
        return "[Nhãn dán]".to_string();
    }
    if quoted.kind == crate::message_model::MessageKind::Voice
        || quoted.link_src.as_deref() == Some("Thoại Zalo")
        || raw_text == "[Tin nhắn thoại]"
    {
        return "[Tin nhắn thoại]".to_string();
    }
    if quoted.kind == crate::message_model::MessageKind::Video
        || quoted.link_src.as_deref() == Some("Video Zalo")
        || raw_text == "[Video]"
        || raw_text.starts_with("[Video] ")
        || quoted.link_url.as_deref().is_some_and(is_video_url_like)
    {
        let cap = clean_media_quote_caption(Some(raw_text), false, &["Video", "[Tập tin]"])
            .filter(|s| !s.starts_with("[Tập tin]"))
            .or_else(|| clean_media_quote_caption(quoted.link_desc.as_deref(), false, &["Video"]));
        return format_media_quote_label("[Video]", None, cap);
    }
    let is_photo_like = quoted.kind == crate::message_model::MessageKind::Photo
        || quoted.kind == crate::message_model::MessageKind::Gif
        || quoted.link_src.as_deref() == Some("Hình ảnh Zalo")
        || raw_text == "[Hình ảnh]"
        || raw_text.starts_with("[Hình ảnh] ")
        || raw_text == "[Photo]"
        || raw_text.starts_with("[Photo] ")
        || (!matches!(
            quoted.kind,
            crate::message_model::MessageKind::Link
                | crate::message_model::MessageKind::File
                | crate::message_model::MessageKind::Action
                | crate::message_model::MessageKind::WebContent
        ) && (quoted
            .link_url
            .as_deref()
            .is_some_and(is_zalo_photo_cdn_url)
            || quoted
                .link_thumb
                .as_deref()
                .is_some_and(is_zalo_photo_cdn_url)));
    if is_photo_like {
        let cap = clean_media_quote_caption(Some(raw_text), false, &["Hình ảnh", "Photo"]).or_else(
            || clean_media_quote_caption(quoted.link_desc.as_deref(), true, &["Hình ảnh", "Photo"]),
        );
        return format_media_quote_label("[Hình ảnh]", Some("[Photo]"), cap);
    }
    if quoted.kind == crate::message_model::MessageKind::File
        || quoted.link_src.as_deref() == Some("Tập tin Zalo")
        || raw_text == "[Tập tin]"
        || raw_text.starts_with("[Tập tin] ")
    {
        if raw_text.starts_with("[Tập tin] ")
            && !raw_text.to_ascii_lowercase().contains("renewmedia")
        {
            return raw_text.to_string();
        }
        let has_file_meta = quoted.link_title.is_some() || quoted.link_url.is_some();
        if has_file_meta {
            let resolved = resolve_attachment_file_name(
                quoted.link_title.as_deref(),
                raw_text,
                quoted.link_url.as_deref().unwrap_or_default(),
            );
            if resolved != "tap_tin_zalo" {
                return format!("[Tập tin] {resolved}");
            }
        }
        return "[Tập tin]".to_string();
    }
    if is_raw_json_literal(raw_text) {
        return normalize_quote_raw_msg(raw_text).unwrap_or_default();
    }
    quoted.text.clone()
}

pub(super) fn normalize_quote_type(q: &Value) -> String {
    let raw = q
        .get("cliMsgType")
        .or_else(|| q.get("msgType"))
        .or_else(|| q.get("type"));
    let numeric = raw.and_then(|v| match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    });
    if let Some(code) = numeric {
        return match code {
            1 => "chat.text",
            2 | 11 | 32 => "chat.photo",
            3 | 31 => "chat.voice",
            4 | 13 | 36 | 401..=404 => "chat.sticker",
            5 | 37 => "chat.doodle",
            6 | 38 => "chat.contact",
            7 | 23 | 49 => "chat.gif",
            17 | 24 | 43 => "chat.location",
            18 | 44 => "chat.video",
            19 | 46 => "chat.file",
            20 | 45 => "chat.undo",
            -27 => "chat.deleted",
            -28 => "chat.vanish",
            21 | 52 | 53 => "chat.webcontent",
            25 => "chat.ecard",
            26 => "group.poll",
            40 => "chat.link",
            _ => "",
        }
        .to_string();
    }
    raw.and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default()
}

pub(super) fn quote_attach_str<'a>(
    obj: &'a serde_json::Map<String, Value>,
    keys: &[&str],
) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| obj.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .find(|s| !s.is_empty())
}

pub(super) fn quote_has_voice_params(v: &Value) -> bool {
    let Some(obj) = v.as_object() else {
        return false;
    };
    if obj.get("m4a").is_some() || obj.get("voice").is_some() || obj.get("waveform").is_some() {
        return true;
    }
    obj.get("params")
        .and_then(parse_embedded_json)
        .and_then(|p| p.as_object().cloned())
        .is_some_and(|p| {
            p.get("m4a").is_some() || p.get("voice").is_some() || p.get("waveform").is_some()
        })
}

pub(super) fn quote_has_file_params(v: &Value, link_url: Option<&str>) -> bool {
    let Some(obj) = v.as_object() else {
        return false;
    };
    if obj.get("fileName").is_some()
        || obj.get("fileExt").is_some()
        || obj.get("fileSize").is_some()
        || link_url.is_some_and(|u| u.to_ascii_lowercase().contains("/renewmedia"))
    {
        return true;
    }
    obj.get("params")
        .and_then(parse_embedded_json)
        .and_then(|p| p.as_object().cloned())
        .is_some_and(|p| {
            p.get("fileName").is_some() || p.get("fileExt").is_some() || p.get("fileSize").is_some()
        })
}

/// Normalize a raw quote text field (`q.msg`) when it may hold empty whitespace, JSON, or CDN URLs.
pub(crate) fn normalize_quote_raw_msg(raw: &str) -> Option<String> {
    let t = raw.trim();
    if t.is_empty() || t == "sendBubbleMessage" {
        return None;
    }
    if is_raw_json_literal(t) {
        let parsed = serde_json::from_str::<Value>(t).ok()?;
        let synthetic = json!({ "attach": parsed });
        return resolve_quote_text(&synthetic);
    }
    if is_zalo_photo_cdn_url(t) {
        return Some("[Hình ảnh]".to_string());
    }
    if is_video_url_like(t) {
        return Some("[Video]".to_string());
    }
    Some(t.to_string())
}

pub(super) fn resolve_quote_text(q: &Value) -> Option<String> {
    let q_type = normalize_quote_type(q);
    let attach_val = q.get("attach").and_then(parse_embedded_json);
    let raw_msg_val = q
        .get("msg")
        .or_else(|| q.get("message"))
        .or_else(|| q.get("content"));
    let raw_msg_json = raw_msg_val.and_then(|v| {
        if v.is_object() || v.is_array() {
            Some(v.clone())
        } else {
            parse_embedded_json(v)
        }
    });
    let raw_msg_str = raw_msg_val
        .and_then(Value::as_str)
        .and_then(clean_quote_text_candidate);

    let meta_val = attach_val.as_ref().or(raw_msg_json.as_ref());
    let meta_obj = meta_val.and_then(Value::as_object);
    let (link_url, _link_title, link_desc, link_thumb, link_src) = meta_val
        .map(extract_link_info)
        .unwrap_or((None, None, None, None, None));

    let attach_action = meta_obj
        .and_then(|o| quote_attach_str(o, &["action"]))
        .unwrap_or_default()
        .to_ascii_lowercase();
    let attach_title_raw =
        meta_obj.and_then(|o| quote_attach_str(o, &["fileName", "name", "title"]));
    let attach_desc_raw = link_desc.as_deref().or_else(|| {
        meta_obj.and_then(|o| quote_attach_str(o, &["description", "caption", "desc"]))
    });

    if matches!(q_type.as_str(), "chat.undo" | "undo") {
        return Some("[Tin nhắn đã thu hồi]".to_string());
    }
    if q_type == "chat.deleted" {
        return Some("[Tin nhắn đã bị xóa]".to_string());
    }
    if q_type == "chat.vanish" {
        return Some("[Tin nhắn đã tự xóa]".to_string());
    }

    let is_sticker_quote = matches!(q_type.as_str(), "chat.sticker" | "sticker")
        || meta_val.and_then(extract_sticker_info).is_some()
        || attach_action == "recommened.stickerset"
        || raw_msg_str
            .as_deref()
            .is_some_and(|s| s.contains("ami_fat_cat_"))
        || (q_type == "chat.doodle"
            && link_url.is_none()
            && link_thumb.is_none()
            && raw_msg_str.is_none());
    if is_sticker_quote {
        return Some("[Nhãn dán]".to_string());
    }

    let is_voice_quote = matches!(q_type.as_str(), "chat.voice" | "voice")
        || link_src.as_deref() == Some("Thoại Zalo")
        || meta_val.is_some_and(quote_has_voice_params);
    if is_voice_quote {
        return Some("[Tin nhắn thoại]".to_string());
    }

    let is_video_quote = matches!(
        q_type.as_str(),
        "chat.video" | "video" | "chat.video.msg" | "chat.video.live.msg"
    ) || link_src.as_deref() == Some("Video Zalo")
        || meta_obj.is_some_and(|o| {
            o.get("videoUrl").is_some()
                || o.get("video_width").is_some()
                || o.get("video_height").is_some()
        })
        || link_url.as_deref().is_some_and(is_video_url_like)
        || raw_msg_str.as_deref().is_some_and(is_video_url_like);
    if is_video_quote {
        let cap = clean_media_quote_caption(raw_msg_str.as_deref(), false, &["Video"])
            .or_else(|| clean_media_quote_caption(attach_desc_raw, false, &["Video"]))
            .or_else(|| clean_media_quote_caption(attach_title_raw, true, &["Video"]));
        return Some(format_media_quote_label("[Video]", None, cap));
    }

    let is_contact_or_call = matches!(q_type.as_str(), "chat.contact" | "contact");
    if is_contact_or_call {
        if attach_action == "recommened.link" {
            let fallback = clean_quote_text_candidate(
                raw_msg_str
                    .as_deref()
                    .or(attach_title_raw)
                    .or(attach_desc_raw)
                    .or(link_url.as_deref())
                    .unwrap_or_default(),
            );
            return Some(fallback.unwrap_or_else(|| "[Liên kết]".to_string()));
        }
        if attach_action == "recommened.misscall" {
            return Some("[Cuộc gọi nhỡ]".to_string());
        }
        if attach_action.starts_with("recommened.calling")
            || attach_action.starts_with("recommened.receivecall")
            || attach_action.starts_with("recommened.calltime")
        {
            return Some("[Cuộc gọi]".to_string());
        }
        let detail = clean_media_quote_caption(raw_msg_str.as_deref(), false, &["Danh thiếp"])
            .or_else(|| clean_media_quote_caption(attach_title_raw, false, &["Danh thiếp"]))
            .or_else(|| clean_media_quote_caption(attach_desc_raw, false, &["Danh thiếp"]));
        return Some(format_media_quote_label("[Danh thiếp]", None, detail));
    }

    let is_location_quote = matches!(
        q_type.as_str(),
        "chat.location" | "chat.location.new" | "location"
    );
    if is_location_quote {
        let detail = clean_media_quote_caption(raw_msg_str.as_deref(), false, &["Vị trí"])
            .or_else(|| clean_media_quote_caption(attach_title_raw, false, &["Vị trí"]))
            .or_else(|| clean_media_quote_caption(attach_desc_raw, false, &["Vị trí"]));
        return Some(format_media_quote_label("[Vị trí]", None, detail));
    }

    let is_file_quote = matches!(q_type.as_str(), "chat.file" | "file" | "share.file")
        || link_src.as_deref() == Some("Tập tin Zalo")
        || (!matches!(
            q_type.as_str(),
            "chat.photo" | "photo" | "chat.doodle" | "doodle" | "chat.gif" | "gif"
        ) && meta_val.is_some_and(|v| quote_has_file_params(v, link_url.as_deref())));
    if is_file_quote {
        if let Some(msg) = raw_msg_str.as_deref() {
            if msg.starts_with("[Tập tin]") && !msg.to_ascii_lowercase().contains("renewmedia") {
                return Some(msg.to_string());
            }
        }
        let title_for_file =
            meta_obj.and_then(|o| quote_attach_str(o, &["fileName", "name", "title"]));
        let owned_param_name = meta_obj
            .and_then(|o| o.get("params"))
            .and_then(parse_embedded_json)
            .and_then(|p| {
                p.get("fileName")
                    .or_else(|| p.get("mediaTitle"))
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            });
        let effective_title = title_for_file.or(owned_param_name.as_deref());
        if effective_title.is_some() || link_url.is_some() {
            let resolved = resolve_attachment_file_name(
                effective_title,
                raw_msg_str.as_deref().unwrap_or_default(),
                link_url.as_deref().unwrap_or_default(),
            );
            if resolved != "tap_tin_zalo" {
                return Some(format!("[Tập tin] {resolved}"));
            }
        }
        if let Some(msg) = raw_msg_str.as_deref().filter(|m| {
            !m.starts_with("http://")
                && !m.starts_with("https://")
                && !m.to_ascii_lowercase().contains("renewmedia")
        }) {
            return Some(format!("[Tập tin] {msg}"));
        }
        return Some("[Tập tin]".to_string());
    }

    let is_link_quote = matches!(
        q_type.as_str(),
        "chat.link" | "link" | "chat.recommended" | "share.link"
    ) || attach_action == "recommened.link";
    if is_link_quote {
        return raw_msg_str
            .or_else(|| attach_title_raw.map(str::to_string))
            .or_else(|| attach_desc_raw.map(str::to_string))
            .or(link_url)
            .or_else(|| Some("[Liên kết]".to_string()));
    }

    let is_oa_or_poll = matches!(
        q_type.as_str(),
        "chat.webcontent" | "chat.webcontent.v2" | "chat.ecard" | "chat.list.action" | "group.poll"
    );
    if is_oa_or_poll {
        if let Some(msg) = raw_msg_str {
            return Some(msg);
        }
        if let Some(card) = extract_oa_rich_card(&q_type, meta_val) {
            if let Some(t) = card.title.or(card.description).or_else(|| {
                card.items
                    .into_iter()
                    .find(|it| !it.title.is_empty())
                    .map(|it| it.title)
            }) {
                return Some(t);
            }
        }
        if let Some(extracted) = meta_val.and_then(extract_content_text) {
            if let Some(clean) = clean_quote_text_candidate(&extracted) {
                return Some(clean);
            }
        }
        return Some(if q_type == "group.poll" {
            "[Bình chọn]".to_string()
        } else {
            "[Tin nhắn]".to_string()
        });
    }

    let has_photo_media_url = link_src.as_deref() == Some("Hình ảnh Zalo")
        || link_url.as_deref().is_some_and(is_zalo_photo_cdn_url)
        || link_thumb.as_deref().is_some_and(is_zalo_photo_cdn_url)
        || raw_msg_str.as_deref().is_some_and(is_zalo_photo_cdn_url)
        || (q_type.is_empty()
            && raw_msg_str.is_none()
            && attach_title_raw.is_none()
            && (link_url.is_some() || link_thumb.is_some()));
    let is_photo_quote = matches!(
        q_type.as_str(),
        "chat.photo" | "photo" | "chat.doodle" | "doodle" | "chat.gif" | "gif"
    ) || has_photo_media_url;
    if is_photo_quote {
        let cap = clean_media_quote_caption(raw_msg_str.as_deref(), false, &["Hình ảnh", "Photo"])
            .or_else(|| clean_media_quote_caption(attach_desc_raw, true, &["Hình ảnh", "Photo"]))
            .or_else(|| clean_media_quote_caption(attach_title_raw, true, &["Hình ảnh", "Photo"]));
        return Some(format_media_quote_label("[Hình ảnh]", Some("[Photo]"), cap));
    }

    if let Some(o) = meta_obj {
        if o.get("action").and_then(Value::as_str) == Some("rtf") {
            if let Some(title) = o
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(params_s) = o.get("params").and_then(Value::as_str) {
                    let formatted = format_incoming_zalo_rtf(title, params_s);
                    if !formatted.trim().is_empty() {
                        return Some(formatted);
                    }
                }
                return Some(title.to_string());
            }
        }
    }

    if let Some(msg) = raw_msg_str {
        return Some(msg);
    }

    if let Some(mv) = meta_val {
        if let Some(extracted) = extract_content_text(mv) {
            return normalize_quote_raw_msg(&extracted);
        }
    }

    None
}

/// Extract `(reply_to_id, reply_to_sender, reply_to_text)` from a Zalo `quote` payload.
pub(crate) fn extract_quote_reply_fields(
    q: &Value,
) -> (Option<String>, Option<String>, Option<String>) {
    let parsed = if q.is_object() {
        None
    } else {
        parse_embedded_json(q)
    };
    let q_obj = parsed.as_ref().unwrap_or(q);
    if !q_obj.is_object() {
        return (None, None, None);
    }
    let q_id = ["cliMsgId", "globalMsgId", "msgId"]
        .iter()
        .find_map(|key| wire_identity(q_obj.get(*key)))
        .or_else(|| pick_str(q_obj, &["cliMsgId", "globalMsgId", "msgId"]));
    let q_sender = pick_str(q_obj, &["fromD", "dName", "ownerId", "fromUid", "uidFrom"]);
    let q_text = resolve_quote_text(q_obj);
    (q_id, q_sender, q_text)
}

/// Extract an optional thumbnail image URL and `is_video` flag from a Zalo `quote` payload.
pub(crate) fn extract_quote_thumb_url(q: &Value) -> Option<(String, bool)> {
    let parsed = if q.is_object() {
        None
    } else {
        parse_embedded_json(q)
    };
    let q_obj = parsed.as_ref().unwrap_or(q);
    if !q_obj.is_object() {
        return None;
    }
    let q_type = normalize_quote_type(q_obj);
    if matches!(
        q_type.as_str(),
        "chat.undo"
            | "undo"
            | "chat.deleted"
            | "chat.vanish"
            | "chat.sticker"
            | "sticker"
            | "chat.voice"
            | "voice"
            | "chat.file"
            | "file"
            | "share.file"
    ) {
        return None;
    }
    let attach_val = q_obj
        .get("attach")
        .and_then(parse_embedded_json)
        .or_else(|| {
            q_obj
                .get("msg")
                .or_else(|| q_obj.get("content"))
                .and_then(|v| {
                    if v.is_object() || v.is_array() {
                        Some(v.clone())
                    } else {
                        parse_embedded_json(v)
                    }
                })
        })?;
    if extract_sticker_info(&attach_val).is_some() || quote_has_voice_params(&attach_val) {
        return None;
    }
    let (link_url, _title, _desc, link_thumb, link_src) = extract_link_info(&attach_val);
    let is_video = matches!(
        q_type.as_str(),
        "chat.video" | "video" | "chat.video.msg" | "chat.video.live.msg"
    ) || link_src.as_deref() == Some("Video Zalo")
        || attach_val.as_object().is_some_and(|o| {
            o.get("videoUrl").is_some()
                || o.get("video_width").is_some()
                || o.get("video_height").is_some()
        })
        || link_url.as_deref().is_some_and(is_video_url_like);
    let is_link_like = matches!(
        q_type.as_str(),
        "chat.link" | "link" | "chat.recommended" | "share.link" | "chat.contact" | "contact"
    );
    let candidate = if is_video || is_link_like {
        link_thumb
    } else {
        link_thumb.or_else(|| {
            link_url.filter(|u| {
                !is_video_url_like(u)
                    && (matches!(
                        q_type.as_str(),
                        "chat.photo" | "photo" | "chat.doodle" | "doodle" | "chat.gif" | "gif"
                    ) || is_zalo_photo_cdn_url(u))
            })
        })
    }?;
    if !is_safe_external_image_url(&candidate)
        || candidate.to_ascii_lowercase().contains("/renewmedia")
        || is_video_url_like(&candidate)
    {
        return None;
    }
    Some((candidate, is_video))
}

pub(super) fn merge_reply_metadata(existing: &mut ChatMessage, incoming: &ChatMessage) {
    if existing.reply_to_id.is_none() && incoming.reply_to_id.is_some() {
        existing.reply_to_id = incoming.reply_to_id.clone();
    }
    if existing.reply_to_sender.is_none() && incoming.reply_to_sender.is_some() {
        existing.reply_to_sender = incoming.reply_to_sender.clone();
    }
    if existing.reply_to_thumb.is_none() && incoming.reply_to_thumb.is_some() {
        existing.reply_to_thumb = incoming.reply_to_thumb.clone();
    }
    if is_missing_or_raw_quote_text(existing.reply_to_text.as_deref())
        && !is_missing_or_raw_quote_text(incoming.reply_to_text.as_deref())
    {
        if existing.reply_to_id.is_none() || incoming.reply_to_id.is_some() {
            existing.reply_to_id = incoming
                .reply_to_id
                .clone()
                .or_else(|| existing.reply_to_id.clone());
        }
        if existing.reply_to_sender.is_none() || incoming.reply_to_sender.is_some() {
            existing.reply_to_sender = incoming
                .reply_to_sender
                .clone()
                .or_else(|| existing.reply_to_sender.clone());
        }
        existing.reply_to_text = incoming.reply_to_text.clone();
    }
    if !existing.wire_ref.fields.contains_key("quote") {
        if let Some(q) = incoming.wire_ref.fields.get("quote") {
            existing.wire_ref.fields.insert("quote".into(), q.clone());
        }
    }
}

/// Repair missing, blank, or unparsed quote previews on loaded thread messages from wire metadata
/// and from matching target messages within the loaded conversation.
pub(crate) fn repair_thread_quote_replies(messages: &mut [ChatMessage]) {
    for msg in messages.iter_mut() {
        if msg
            .reply_to_text
            .as_deref()
            .is_some_and(|t| t.trim().is_empty())
        {
            msg.reply_to_text = None;
        }
        if is_missing_or_raw_quote_text(msg.reply_to_text.as_deref()) {
            let wire_q = msg.wire_ref.fields.get("quote").or_else(|| {
                msg.history_source
                    .as_ref()
                    .and_then(|v| v.pointer("/meta/quote"))
            });
            if let Some(q) = wire_q {
                let (q_id, q_sender, q_text) = extract_quote_reply_fields(q);
                if msg.reply_to_id.is_none() {
                    msg.reply_to_id = q_id;
                }
                if msg.reply_to_sender.is_none() {
                    msg.reply_to_sender = q_sender;
                }
                if let Some(txt) = q_text {
                    msg.reply_to_text = Some(txt);
                }
            } else if let Some(raw) = msg.reply_to_text.as_deref() {
                msg.reply_to_text = normalize_quote_raw_msg(raw);
            }
        }
    }

    let len = messages.len();
    let mut backfills: Vec<(usize, String)> = Vec::new();
    for idx in 0..len {
        if !is_missing_or_raw_quote_text(messages[idx].reply_to_text.as_deref()) {
            continue;
        }
        let Some(ref rid) = messages[idx].reply_to_id else {
            continue;
        };
        if let Some(target_idx) = crate::message_navigation::unique_reference_index(messages, rid) {
            if target_idx != idx {
                let preview = quote_preview_text(&messages[target_idx]);
                if !preview.trim().is_empty() {
                    backfills.push((idx, preview));
                }
            }
        }
    }
    for (idx, preview) in backfills {
        messages[idx].reply_to_text = Some(preview);
    }
}

/// Preserve the request client ID for reconciliation with a later server echo.
pub(crate) async fn send_quote_message_with_client_id(
    s: &Session,
    to_id: &str,
    text: &str,
    quoted: &ChatMessage,
    is_group: bool,
    now: u64,
) -> Result<Value> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }

    let my_uid = s
        .login
        .as_ref()
        .map(|l| l.uin.clone())
        .unwrap_or_else(|| "0".into());

    let target = quote_target(quoted, &my_uid, to_id, is_group);
    let qmsg_owner = target.owner.as_str();
    let qmsg_id_num = target
        .msg_id
        .as_deref()
        .and_then(|id| id.parse::<u64>().ok())
        .unwrap_or(0);
    let qmsg_cli_id = target
        .cli_msg_id
        .as_deref()
        .and_then(|id| id.parse::<u64>().ok())
        .unwrap_or(qmsg_id_num);
    let qmsg_ts = if quoted.ts > 0 {
        quoted.ts as u64
    } else {
        now.saturating_sub(1000)
    };

    let qmsg_text = quote_preview_text(quoted);

    let quote_res: Result<Value> = async {
        if quoted.id.starts_with("local_") || qmsg_id_num == 0 {
            anyhow::bail!("quoted message has no server id");
        }
        if is_group {
            let clean_grid = to_id
                .trim_start_matches("group_")
                .trim_start_matches('g')
                .trim_start_matches('G');
            let (clean_text, text_props_opt) = extract_zalo_rtf_text_properties(text);
            let mut body = obj(&[
                ("grid", json!(clean_grid)),
                ("message", json!(clean_text)),
                ("clientId", json!(now)),
                ("language", json!("vi")),
                ("qmsgOwner", json!(qmsg_owner)),
                ("qmsgId", json!(qmsg_id_num)),
                ("qmsgCliId", json!(qmsg_cli_id)),
                ("qmsgType", json!(1)),
                ("qmsg", json!(qmsg_text)),
                ("qmsgTs", json!(qmsg_ts)),
                ("visibility", json!(0)),
                ("ttl", json!(0)),
                ("imei", json!(s.imei)),
                ("zsource", json!(101)),
            ]);
            if let (Some(tp), Some(map)) = (text_props_opt, body.as_object_mut()) {
                map.insert("textProperties".into(), json!(tp));
            }
            let params = s.encoded_params(&body)?;
            let url = format!("{}/api/group/quote?{}", s.domains.group, s.common_params());
            let resp = s.post_form(&url, format!("params={params}")).await?;
            let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
                if code != 0 {
                    anyhow::bail!(
                        "quote error {code}: {}",
                        resp.get("error_message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    );
                }
            }
            Ok(resp)
        } else {
            let host = if s.domains.chat.contains("-msg-chat.")
                || s.domains.chat.contains("tt-chat2-wpa")
                || s.domains.chat.is_empty()
            {
                crate::endpoints::CHAT_API_ZALOAPP
            } else {
                &s.domains.chat
            };
            let (clean_text, text_props_opt) = extract_zalo_rtf_text_properties(text);
            let mut body = obj(&[
                ("toid", json!(to_id)),
                ("message", json!(clean_text)),
                ("clientId", json!(now)),
                ("qmsgOwner", json!(qmsg_owner)),
                ("qmsgId", json!(qmsg_id_num)),
                ("qmsgCliId", json!(qmsg_cli_id)),
                ("qmsgType", json!(1)),
                ("qmsgTs", json!(qmsg_ts)),
                ("qmsg", json!(qmsg_text)),
                ("imei", json!(s.imei)),
                ("ttl", json!(0)),
                ("zsource", json!(101)),
            ]);
            if let (Some(tp), Some(map)) = (text_props_opt, body.as_object_mut()) {
                map.insert("textProperties".into(), json!(tp));
            }
            let params = s.encoded_params(&body)?;
            let url = format!("{host}/api/message/quote?{}", s.common_params());
            let resp = s.post_form(&url, format!("params={params}")).await?;
            let resp = s.maybe_decrypt(resp, s.session_key_bytes()).await;
            if let Some(code) = resp.get("error_code").and_then(Value::as_i64) {
                if code != 0 {
                    anyhow::bail!(
                        "quote error {code}: {}",
                        resp.get("error_message")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                    );
                }
            }
            Ok(resp)
        }
    }
    .await;

    match quote_res {
        Ok(r) => Ok(r),
        Err(err) => {
            // The plain message still goes out, but the reply link is lost; leave a trace.
            crate::logger::log_error(
                "chat::send_quote",
                &format!("quote failed, sending without reply link: {err}"),
            );
            if is_group {
                send_group_message_with_client_id(s, to_id, text, now).await
            } else {
                send_message_with_client_id(s, to_id, text, now).await
            }
        }
    }
}

/// Forward a message or sticker to another conversation (`forwardMultiMessage` @ `compact-app-pc.js:14323900`).
pub async fn forward_message(
    s: &Session,
    target_id: &str,
    target_is_group: bool,
    msg: &ChatMessage,
) -> Result<Value> {
    forward_message_with_client_id(s, target_id, target_is_group, msg, next_client_message_id())
        .await
}
