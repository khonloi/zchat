use super::*;

/// Return `true` when two adjacent messages belong to the same visual bubble group.
/// Render chat message text with full Markdown support:
/// - Fenced code blocks (` ```lang ... ``` `)
/// - Headings (`#`, `##`, `###`)
/// - Bullet lists (`- `, `* `) and blockquotes (`> `)
/// - Inline `**bold**`, `*italic*`, `~~strikethrough~~`, `` `inline code` ``, and `[link](url)`
pub(in crate::gui) fn strip_markdown_syntax_for_width(s: &str) -> String {
    s.replace("```", "")
        .replace("**", "")
        .replace("__", "")
        .replace("~~", "")
        .replace('`', "")
}

/// Bounded thread-local LRU-like cache eliminating redundant per-frame Markdown parsing,
/// UTF-16 mention extraction, and throwaway width measurement layouts.
struct MdParseCache {
    blocks: HashMap<u64, std::sync::Arc<Vec<MdBlock>>>,
    runs: HashMap<(u64, u64, bool), std::sync::Arc<Vec<InlineMdRun>>>,
    mentions: HashMap<(u64, u64), Option<Vec<String>>>,
    widths: HashMap<(u64, i32, i32), f32>,
    link_meta_keys: HashMap<String, String>,
}

impl MdParseCache {
    fn new() -> Self {
        Self {
            blocks: HashMap::with_capacity(256),
            runs: HashMap::with_capacity(512),
            mentions: HashMap::with_capacity(256),
            widths: HashMap::with_capacity(512),
            link_meta_keys: HashMap::with_capacity(128),
        }
    }
}

thread_local! {
    static MD_PARSE_CACHE: std::cell::RefCell<MdParseCache> =
        std::cell::RefCell::new(MdParseCache::new());
}

fn hash_str(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn current_mention_names_hash() -> u64 {
    use std::hash::{Hash, Hasher};
    MENTION_NAMES.with(|cell| match &*cell.borrow() {
        None => 0,
        Some(names) => {
            let mut h = std::collections::hash_map::DefaultHasher::new();
            names.len().hash(&mut h);
            for n in names {
                n.hash(&mut h);
            }
            h.finish().max(1)
        }
    })
}

/// Cached `split_md_blocks` preserving exact AST output without per-frame allocations.
fn cached_split_md_blocks(raw: &str) -> std::sync::Arc<Vec<MdBlock>> {
    let key = hash_str(raw);
    MD_PARSE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.blocks.get(&key) {
            return std::sync::Arc::clone(hit);
        }
        let parsed = std::sync::Arc::new(split_md_blocks(raw));
        if cache.blocks.len() >= 512 {
            cache.blocks.clear();
        }
        cache.blocks.insert(key, std::sync::Arc::clone(&parsed));
        parsed
    })
}

/// Cached `parse_inline_md_runs` keyed by `(text_hash, mentions_hash, zalo_bold)`.
fn cached_parse_inline_md_runs(text: &str, zalo_bold: bool) -> std::sync::Arc<Vec<InlineMdRun>> {
    let key = (hash_str(text), current_mention_names_hash(), zalo_bold);
    MD_PARSE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.runs.get(&key) {
            return std::sync::Arc::clone(hit);
        }
        let parsed = std::sync::Arc::new(parse_inline_md_runs(text, zalo_bold));
        if cache.runs.len() >= 1024 {
            cache.runs.clear();
        }
        cache.runs.insert(key, std::sync::Arc::clone(&parsed));
        parsed
    })
}

/// Measure stripped plain width for bubble sizing, reusing cached pixel width across frames.
pub(in crate::gui) fn cached_markdown_width_px(
    ui: &egui::Ui,
    raw: &str,
    font_size: f32,
    max_width: f32,
) -> f32 {
    let max_w_half = (max_width * 2.0).round() as i32;
    let ppp_pct = (ui.ctx().pixels_per_point() * 100.0).round() as i32;
    let key = (
        hash_str(raw),
        max_w_half,
        ppp_pct ^ ((font_size * 10.0) as i32),
    );
    if let Some(w) = MD_PARSE_CACHE.with(|c| c.borrow().widths.get(&key).copied()) {
        return w;
    }
    let clean = strip_markdown_syntax_for_width(raw);
    let w = ui.fonts(|f| {
        f.layout(
            clean,
            FontId::proportional(font_size),
            Color32::WHITE,
            max_width,
        )
        .size()
        .x
    });
    MD_PARSE_CACHE.with(|c| {
        let mut cache = c.borrow_mut();
        if cache.widths.len() >= 1024 {
            cache.widths.clear();
        }
        cache.widths.insert(key, w);
    });
    w
}
/// Pure markdown helpers (không cần egui::Ui → test được bằng cargo test).
#[derive(Debug, Clone, PartialEq)]
pub(in crate::gui) enum MdBlock {
    Code {
        lang: String,
        body: String,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Lines(Vec<String>),
}

/// Tách text thành các block: code fence / bảng / dòng thường.
/// Bảng = header `| a | b |` + dòng separator `| --- | --- |` + ≥1 dòng `|...|`.
/// Bảng hỏng cú pháp (separator sai, số cột lệch) → trả về Lines để vẽ plaintext.
pub(in crate::gui) fn split_md_blocks(raw: &str) -> Vec<MdBlock> {
    let mut out: Vec<MdBlock> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    let mut in_code = false;
    let mut code_lang = String::new();
    let mut code_body: Vec<String> = Vec::new();
    let flush = |pending: &mut Vec<String>, out: &mut Vec<MdBlock>| {
        if !pending.is_empty() {
            out.push(MdBlock::Lines(std::mem::take(pending)));
        }
    };
    let lines: Vec<&str> = raw.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_end();
        if in_code {
            if t.trim_start().starts_with("```") {
                in_code = false;
                out.push(MdBlock::Code {
                    lang: std::mem::take(&mut code_lang),
                    body: code_body.join("\n"),
                });
                code_body.clear();
            } else {
                code_body.push(line.to_string());
            }
            i += 1;
            continue;
        }
        if let Some(lang) = t.trim_start().strip_prefix("```") {
            flush(&mut pending, &mut out);
            in_code = true;
            code_lang = lang.trim().to_string();
            i += 1;
            continue;
        }
        if is_table_header(t) && i + 1 < lines.len() && is_table_separator(lines[i + 1].trim_end())
        {
            let headers = split_table_row(t);
            let mut rows: Vec<Vec<String>> = Vec::new();
            let mut j = i + 2;
            let mut ok = false;
            while j < lines.len() {
                let rl = lines[j].trim_end();
                if !rl.trim_start().starts_with('|') || !rl.trim_end().ends_with('|') {
                    break;
                }
                let cells = split_table_row(rl);
                if cells.len() != headers.len() {
                    break;
                }
                rows.push(cells);
                ok = true;
                j += 1;
            }
            if ok {
                flush(&mut pending, &mut out);
                out.push(MdBlock::Table { headers, rows });
                i = j;
                continue;
            }
        }
        pending.push(line.to_string());
        i += 1;
    }
    if in_code {
        // Fence không đóng → vẽ nguyên văn như code (vẫn đẹp hơn rớt mất nội dung).
        let mut all = vec![format!("```{}", code_lang)];
        all.extend(code_body);
        pending.extend(all);
        flush(&mut pending, &mut out);
    } else {
        flush(&mut pending, &mut out);
    }
    out
}

pub(in crate::gui) fn is_table_header(line: &str) -> bool {
    let t = line.trim();
    t.starts_with('|') && t.ends_with('|') && t.contains('|') && split_table_row(line).len() >= 2
}

pub(in crate::gui) fn is_table_separator(line: &str) -> bool {
    let t = line.trim();
    if !t.starts_with('|') || !t.ends_with('|') {
        return false;
    }
    let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
    if cells.len() < 2 {
        return false;
    }
    cells.iter().all(|c| {
        let c = c.trim_matches(':');
        !c.is_empty() && c.len() >= 3 && c.chars().all(|ch| ch == '-')
    })
}

pub(in crate::gui) fn split_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|c| c.trim().to_string())
        .collect()
}

/// Detect list số `1. ` (1-3 số, dấu chấm + space). Trả về (số, indent, nội dung).
pub(in crate::gui) fn parse_ordered_item(line: &str) -> Option<(String, usize, String)> {
    let indent = line.bytes().take_while(|&b| b == b' ').count().min(12);
    let t = line.trim_start();
    let dot = t.find(". ")?;
    let (num, _) = t.split_at(dot);
    if !num.is_empty() && num.len() <= 3 && num.chars().all(|c| c.is_ascii_digit()) {
        Some((num.to_string(), indent, t[dot + 2..].to_string()))
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InlineMdRun {
    Plain(String),
    Bold(String),
    Underline(String),
    Strike(String),
    Italic(String),
    Code(String),
    Mention(String),
    Link { label: String, url: String },
}

pub(in crate::gui) fn try_consume_zalo_bold_span(rest: &str) -> Option<(usize, &str)> {
    if !rest.starts_with('*') || rest.starts_with("**") {
        return None;
    }
    let after = &rest[1..];
    let end = after.find('*')?;
    if end == 0 || end > 120 {
        return None;
    }
    let inner = &after[..end];
    if inner.starts_with(char::is_whitespace)
        || inner.ends_with(char::is_whitespace)
        || inner.contains('\n')
        || inner.contains("http")
        || inner.contains('@')
    {
        return None;
    }
    Some((1 + end + 1, inner))
}

pub(in crate::gui) fn push_plain_run(runs: &mut Vec<InlineMdRun>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(InlineMdRun::Plain(last)) = runs.last_mut() {
        last.push_str(s);
    } else {
        runs.push(InlineMdRun::Plain(s.to_string()));
    }
}

pub(in crate::gui) fn find_next_single_star(s: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = s[offset..].find('*') {
        let idx = offset + rel;
        if s.get(idx..idx + 2) != Some("**") {
            return Some(idx);
        }
        offset = idx + 2;
    }
    None
}

pub(in crate::gui) fn find_next_italic_underscore(s: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = s[offset..].find('_') {
        let idx = offset + rel;
        let is_double = s.get(idx..idx + 2) == Some("__");
        let prev_alnum = s[..idx]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric);
        if !is_double && !prev_alnum {
            return Some(idx);
        }
        offset = idx + if is_double { 2 } else { 1 };
    }
    None
}

pub(in crate::gui) fn find_next_mention(s: &str) -> Option<usize> {
    let mut offset = 0;
    while let Some(rel) = s[offset..].find('@') {
        let idx = offset + rel;
        let prev_ident = s[..idx]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '.' || c == '_');
        if !prev_ident {
            return Some(idx);
        }
        offset = idx + 1;
    }
    None
}

pub(in crate::gui) fn find_next_bare_url(s: &str) -> Option<usize> {
    let mut best: Option<usize> = None;
    for scheme in ["https://", "http://"] {
        let mut offset = 0;
        while let Some(rel) = s[offset..].find(scheme) {
            let idx = offset + rel;
            let prev_alnum = s[..idx]
                .chars()
                .next_back()
                .is_some_and(char::is_alphanumeric);
            if !prev_alnum {
                best = Some(best.map_or(idx, |b| b.min(idx)));
                break;
            }
            offset = idx + scheme.len();
        }
    }
    best
}

thread_local! {
    /// Exact display names tagged in the message currently being rendered (from the wire
    /// `mentions` pos/len). Lets the inline parser underline only the name, not the words after.
    static MENTION_NAMES: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

/// Names tagged in `msg`, taken from `mentions` (live) or `meta/mentionsList` (history).
/// `pos`/`len` are UTF-16 offsets into the text, as produced by the Zalo web client.
/// `None` when the message carries no mention data.
pub(in crate::gui) fn mention_names(msg: &ChatMessage, text: &str) -> Option<Vec<String>> {
    let raw = msg.wire_ref.fields.get("mentions").or_else(|| {
        msg.history_source
            .as_ref()
            .and_then(|s| s.pointer("/meta/mentionsList"))
    });
    let Some(raw) = raw else {
        if let Some(rs) = msg
            .reply_to_sender
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "0" && !s.chars().all(|c| c.is_ascii_digit()))
        {
            if text.contains(&format!("@{rs}")) {
                return Some(vec![rs.to_string()]);
            }
        }
        return None;
    };
    let list: Vec<serde_json::Value> = match raw {
        serde_json::Value::Array(a) => a.clone(),
        serde_json::Value::String(s) => serde_json::from_str(s).ok()?,
        _ => return None,
    };
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let num = |v: Option<&serde_json::Value>| {
        v.and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        })
        .map(|n| n as usize)
    };
    let mut names: Vec<String> = list
        .iter()
        .filter_map(|m| {
            let pos = num(m.get("pos"))?;
            let len = num(m.get("len"))?;
            let slice = utf16.get(pos..pos.checked_add(len)?)?;
            let name = String::from_utf16(slice).ok()?;
            let name = name.trim().trim_start_matches('@').trim().to_string();
            (!name.is_empty()).then_some(name)
        })
        .collect();
    names.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    names.dedup();
    Some(names)
}

/// Render `f` with the tagged names of `msg` available to the inline parser (cached per message).
pub(in crate::gui) fn with_mention_names<R>(
    msg: &ChatMessage,
    text: &str,
    f: impl FnOnce() -> R,
) -> R {
    use std::hash::{Hash, Hasher};
    let wire_sig = {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        if let Some(raw) = msg.wire_ref.fields.get("mentions") {
            raw.to_string().hash(&mut h);
        } else if let Some(rs) = msg.reply_to_sender.as_deref() {
            rs.hash(&mut h);
        }
        h.finish()
    };
    let key = (hash_str(text), wire_sig);
    let names = MD_PARSE_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.mentions.get(&key) {
            return hit.clone();
        }
        let computed = mention_names(msg, text);
        if cache.mentions.len() >= 512 {
            cache.mentions.clear();
        }
        cache.mentions.insert(key, computed.clone());
        computed
    });
    MENTION_NAMES.with(|m| *m.borrow_mut() = names);
    let out = f();
    MENTION_NAMES.with(|m| *m.borrow_mut() = None);
    out
}

pub fn parse_inline_md_runs_for_message(
    msg: &ChatMessage,
    text: &str,
    zalo_bold: bool,
) -> Vec<InlineMdRun> {
    with_mention_names(msg, text, || parse_inline_md_runs(text, zalo_bold))
}

pub fn parse_inline_md_runs(text: &str, zalo_bold: bool) -> Vec<InlineMdRun> {
    let mut runs: Vec<InlineMdRun> = Vec::new();
    let mut rest = text;

    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_under = rest.find("__");
        let next_strike = rest.find("~~");
        let next_code = rest.find('`');
        let next_star = find_next_single_star(rest);
        let next_underscore = find_next_italic_underscore(rest);
        let next_mention = find_next_mention(rest);
        let next_bare_url = find_next_bare_url(rest);
        let next_link = rest.find('[').and_then(|lb| {
            let after_lb = &rest[lb + 1..];
            let rb = after_lb.find("](")?;
            let after_rb = &after_lb[rb + 2..];
            let rp = after_rb.find(')')?;
            Some((lb, lb + 1 + rb, lb + 1 + rb + 2 + rp))
        });

        let min_pos = [
            next_bold,
            next_under,
            next_strike,
            next_code,
            next_star,
            next_underscore,
            next_mention,
            next_bare_url,
            next_link.map(|(lb, _, _)| lb),
        ]
        .into_iter()
        .flatten()
        .min();
        let Some(pos) = min_pos else {
            push_plain_run(&mut runs, rest);
            break;
        };

        if pos > 0 {
            push_plain_run(&mut runs, &rest[..pos]);
            rest = &rest[pos..];
            continue;
        }

        if let Some((0, rb_idx, rp_idx)) = next_link {
            let label = &rest[1..rb_idx];
            let url = &rest[rb_idx + 2..rp_idx];
            runs.push(InlineMdRun::Link {
                label: label.trim_matches('*').trim_matches('`').to_string(),
                url: url.to_string(),
            });
            rest = &rest[rp_idx + 1..];
            continue;
        }

        if next_bare_url == Some(0) {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let raw_token = &rest[..end];
            let clean_url = raw_token.trim_end_matches(|c: char| {
                matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')' | ']' | '}' | '>')
            });
            if clean_url.len() > 8 {
                runs.push(InlineMdRun::Link {
                    label: clean_url.to_string(),
                    url: clean_url.to_string(),
                });
                rest = &rest[clean_url.len()..];
                continue;
            }
        }

        // Render @All and @Name mentions as styled chips/links in Zalo Blue
        if rest.starts_with('@') && next_mention == Some(0) {
            let after = &rest[1..];
            let is_all = after.starts_with("All")
                || after.starts_with("all")
                || after.starts_with("ALL")
                || after.starts_with("Tất cả")
                || after.starts_with("tất cả")
                || after.starts_with("Tat ca")
                || after.starts_with("tat ca");
            if is_all {
                let all_len = if after.starts_with("Tất cả") || after.starts_with("tất cả")
                {
                    "Tất cả".len()
                } else if after.starts_with("Tat ca") || after.starts_with("tat ca") {
                    6
                } else {
                    3
                };
                let next_char = after[all_len..].chars().next();
                if next_char.is_none_or(|ch| {
                    ch.is_whitespace() || matches!(ch, '.' | ',' | '!' | '?' | ':' | ';')
                }) {
                    runs.push(InlineMdRun::Mention(rest[..1 + all_len].to_string()));
                    rest = &after[all_len..];
                    continue;
                }
            }

            let known = MENTION_NAMES.with(|m| m.borrow().clone());
            if let Some(names) = &known {
                if let Some(name) = names.iter().find(|n| {
                    after.starts_with(n.as_str())
                        && after[n.len()..]
                            .chars()
                            .next()
                            .is_none_or(|ch| !ch.is_alphanumeric() && ch != '_')
                }) {
                    let mention_len = 1 + name.len();
                    runs.push(InlineMdRun::Mention(rest[..mention_len].to_string()));
                    rest = &rest[mention_len..];
                    continue;
                }
            }
            let max_words = if known.is_some() { 0 } else { 5 };

            let mut end_idx = 0;
            let mut word_count = 0;
            let mut prev_is_space = false;
            for (idx, ch) in after.char_indices() {
                if ch == '\n'
                    || ch == '\r'
                    || matches!(
                        ch,
                        ',' | '.'
                            | '!'
                            | '?'
                            | ':'
                            | ';'
                            | '('
                            | ')'
                            | '['
                            | ']'
                            | '"'
                            | '\''
                            | '`'
                            | '<'
                            | '>'
                    )
                {
                    break;
                }
                if ch.is_whitespace() {
                    word_count += 1;
                    if word_count >= max_words || prev_is_space {
                        break;
                    }
                    prev_is_space = true;
                } else {
                    if prev_is_space && !ch.is_uppercase() {
                        break;
                    }
                    prev_is_space = false;
                }
                end_idx = idx + ch.len_utf8();
            }
            let candidate_name = after[..end_idx].trim_end();
            if max_words > 0
                && !candidate_name.is_empty()
                && candidate_name
                    .chars()
                    .next()
                    .is_some_and(char::is_alphanumeric)
            {
                let mention_len = 1 + candidate_name.len();
                runs.push(InlineMdRun::Mention(rest[..mention_len].to_string()));
                rest = &rest[mention_len..];
                continue;
            }
        }

        if rest.starts_with("**") {
            let after = &rest[2..];
            if let Some(end_b) = after.find("**") {
                runs.push(InlineMdRun::Bold(after[..end_b].to_string()));
                rest = &after[end_b + 2..];
                continue;
            }
        }

        if rest.starts_with("__") {
            let after = &rest[2..];
            if let Some(end_u) = after.find("__") {
                runs.push(InlineMdRun::Underline(after[..end_u].to_string()));
                rest = &after[end_u + 2..];
                continue;
            }
        }

        if rest.starts_with("~~") {
            let after = &rest[2..];
            if let Some(end_s) = after.find("~~") {
                runs.push(InlineMdRun::Strike(after[..end_s].to_string()));
                rest = &after[end_s + 2..];
                continue;
            }
        }
        if rest.starts_with('*') && !rest.starts_with("**") {
            if zalo_bold {
                if let Some((consumed, inner)) = try_consume_zalo_bold_span(rest) {
                    runs.push(InlineMdRun::Bold(inner.to_string()));
                    rest = &rest[consumed..];
                    continue;
                }
            }
            let after = &rest[1..];
            if let Some(end_i) = after.find('*') {
                if end_i > 0 && !zalo_bold {
                    runs.push(InlineMdRun::Italic(after[..end_i].to_string()));
                    rest = &after[end_i + 1..];
                    continue;
                }
            }
        }
        if rest.starts_with('_') && !rest.starts_with("__") && next_underscore == Some(0) {
            let after = &rest[1..];
            if let Some(end_i) = after.find('_') {
                let inner = &after[..end_i];
                if end_i > 0
                    && !inner.starts_with(char::is_whitespace)
                    && !inner.ends_with(char::is_whitespace)
                    && after.get(end_i..end_i + 2) != Some("__")
                {
                    runs.push(InlineMdRun::Italic(inner.to_string()));
                    rest = &after[end_i + 1..];
                    continue;
                }
            }
        }

        if rest.starts_with('`') {
            let after = &rest[1..];
            if let Some(end_c) = after.find('`') {
                runs.push(InlineMdRun::Code(after[..end_c].to_string()));
                rest = &after[end_c + 1..];
                continue;
            }
        }

        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            let mut buf = [0u8; 4];
            push_plain_run(&mut runs, ch.encode_utf8(&mut buf));
            rest = chars.as_str();
        } else {
            break;
        }
    }

    runs
}

pub(in crate::gui) fn append_md_run_to_job(
    job: &mut egui::text::LayoutJob,
    run: &InlineMdRun,
    base_size: f32,
    base_color: Color32,
    pal: &ThemePalette,
    semibold_family: &egui::FontFamily,
) {
    match run {
        InlineMdRun::Plain(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: base_color,
                ..Default::default()
            },
        ),
        InlineMdRun::Bold(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::new(base_size, semibold_family.clone()),
                color: base_color,
                ..Default::default()
            },
        ),
        InlineMdRun::Underline(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: base_color,
                underline: Stroke::new(1.0_f32, base_color),
                ..Default::default()
            },
        ),
        InlineMdRun::Strike(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: base_color.linear_multiply(0.75),
                strikethrough: Stroke::new(1.0_f32, base_color),
                ..Default::default()
            },
        ),
        InlineMdRun::Italic(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: base_color,
                italics: true,
                ..Default::default()
            },
        ),
        InlineMdRun::Code(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::monospace((base_size - 0.8).max(11.0)),
                color: pal.text_primary,
                background: pal.code_bg,
                ..Default::default()
            },
        ),
        InlineMdRun::Mention(s) => job.append(
            s,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: pal.link_text,
                ..Default::default()
            },
        ),
        InlineMdRun::Link { label, .. } => job.append(
            label,
            0.0,
            egui::TextFormat {
                font_id: FontId::proportional(base_size),
                color: pal.link_text,
                underline: Stroke::new(1.0_f32, pal.link_text),
                ..Default::default()
            },
        ),
    }
}

pub(in crate::gui) fn is_all_mention(mention_with_at: &str) -> bool {
    matches!(
        mention_with_at,
        "@All" | "@all" | "@ALL" | "@Tất cả" | "@tất cả" | "@Tat ca" | "@tat ca"
    )
}

#[allow(dead_code)]
pub(in crate::gui) fn render_markdown_inline_rich(
    ui: &mut egui::Ui,
    text: &str,
    base_size: f32,
    base_color: Color32,
    pal: &ThemePalette,
) -> Option<String> {
    render_markdown_inline_rich_opts(ui, text, base_size, base_color, pal, true)
}

pub(in crate::gui) fn render_markdown_inline_rich_opts(
    ui: &mut egui::Ui,
    text: &str,
    base_size: f32,
    base_color: Color32,
    pal: &ThemePalette,
    zalo_bold: bool,
) -> Option<String> {
    let runs = cached_parse_inline_md_runs(text, zalo_bold);
    let has_links = runs.iter().any(|r| {
        matches!(
            r,
            InlineMdRun::Link { url, .. }
                if url.starts_with("http://") || url.starts_with("https://")
        )
    });
    let has_clickable_mention = runs
        .iter()
        .any(|r| matches!(r, InlineMdRun::Mention(s) if !is_all_mention(s)));

    let sb_fam = semibold_family_for(ui);
    if !has_links && !has_clickable_mention {
        let mut job = egui::text::LayoutJob::default();
        for run in runs.iter() {
            append_md_run_to_job(&mut job, run, base_size, base_color, pal, &sb_fam);
        }
        ui.add(egui::Label::new(job).wrap());
        return None;
    }

    let mut clicked_mention: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let mut chunk = egui::text::LayoutJob::default();
        for run in runs.iter() {
            match run {
                InlineMdRun::Link { label, url } => {
                    if !chunk.is_empty() {
                        ui.add(egui::Label::new(std::mem::take(&mut chunk)).wrap());
                    }
                    let safe = validate_external_http_url(url).is_ok();
                    let mut link_job = egui::text::LayoutJob::default();
                    let run_view = if safe {
                        InlineMdRun::Link {
                            label: label.clone(),
                            url: url.clone(),
                        }
                    } else {
                        InlineMdRun::Plain(label.clone())
                    };
                    append_md_run_to_job(
                        &mut link_job,
                        &run_view,
                        base_size,
                        base_color,
                        pal,
                        &sb_fam,
                    );
                    if safe {
                        let resp = ui.add(egui::Label::new(link_job).wrap().sense(Sense::click()));
                        if resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(url.as_str())
                            .clicked()
                        {
                            let _ = open_external_url(url);
                        }
                    } else {
                        ui.add(egui::Label::new(link_job).wrap());
                    }
                }
                InlineMdRun::Mention(s) if !is_all_mention(s) => {
                    if !chunk.is_empty() {
                        ui.add(egui::Label::new(std::mem::take(&mut chunk)).wrap());
                    }
                    let clean = s.trim_start_matches('@').to_string();
                    let mut m_job = egui::text::LayoutJob::default();
                    append_md_run_to_job(
                        &mut m_job,
                        &InlineMdRun::Mention(s.clone()),
                        base_size,
                        base_color,
                        pal,
                        &sb_fam,
                    );
                    let resp = ui.add(egui::Label::new(m_job).sense(Sense::click()));
                    if resp.hovered() {
                        ui.painter().rect_filled(
                            resp.rect.expand2(Vec2::new(2.0, 1.0)),
                            Rounding::same(4.0),
                            pal.primary.linear_multiply(0.10),
                        );
                    }
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("Xem thông tin {clean}"))
                        .clicked()
                    {
                        clicked_mention = Some(clean);
                    }
                }
                _ => {
                    append_md_run_to_job(&mut chunk, run, base_size, base_color, pal, &sb_fam);
                }
            }
        }
        if !chunk.is_empty() {
            ui.add(egui::Label::new(chunk).wrap());
        }
    });
    clicked_mention
}

#[allow(dead_code)]
pub(in crate::gui) fn render_chat_markdown_block(
    ui: &mut egui::Ui,
    raw: &str,
    text_col: Color32,
    pal: &ThemePalette,
) -> Option<String> {
    render_chat_markdown_block_opts(ui, raw, text_col, pal, true, true)
}

/// Bản có toggle: `enabled=false` → plaintext nguyên văn (không parse gì);
/// `zalo_bold` điều khiển `*đậm*` kiểu Zalo (xem consume_zalo_bold).
pub(in crate::gui) fn render_chat_markdown_block_opts(
    ui: &mut egui::Ui,
    raw: &str,
    text_col: Color32,
    pal: &ThemePalette,
    enabled: bool,
    zalo_bold: bool,
) -> Option<String> {
    if !enabled {
        ui.add(egui::Label::new(RichText::new(raw).size(14.0).color(text_col)).wrap());
        return None;
    }
    let mut clicked_mention: Option<String> = None;
    let blocks = cached_split_md_blocks(raw);
    for block in blocks.iter() {
        match block {
            MdBlock::Code { lang, body } => render_code_block(ui, lang, body, pal),
            MdBlock::Table { headers, rows } => {
                if let Some(m) = render_md_table(ui, headers, rows, text_col, pal, zalo_bold) {
                    clicked_mention = Some(m);
                }
            }
            MdBlock::Lines(lines) => {
                for line in lines {
                    let trimmed = line.trim_end();
                    let t_start = trimmed.trim_start();
                    let line_hit = if let Some(h3) = t_start.strip_prefix("### ") {
                        render_markdown_inline_rich_opts(ui, h3, 15.0, text_col, pal, zalo_bold)
                    } else if let Some(h2) = t_start.strip_prefix("## ") {
                        render_markdown_inline_rich_opts(ui, h2, 16.0, text_col, pal, zalo_bold)
                    } else if let Some(h1) = t_start.strip_prefix("# ") {
                        render_markdown_inline_rich_opts(ui, h1, 17.0, text_col, pal, zalo_bold)
                    } else if let Some(quote) = t_start.strip_prefix("> ") {
                        ui.horizontal(|ui| {
                            let (bar_r, _) =
                                ui.allocate_exact_size(Vec2::new(3.0, 16.0), Sense::hover());
                            ui.painter()
                                .rect_filled(bar_r, Rounding::same(1.5), pal.primary_hover);
                            render_markdown_inline_rich_opts(
                                ui,
                                quote,
                                13.8,
                                text_col.linear_multiply(0.88),
                                pal,
                                zalo_bold,
                            )
                        })
                        .inner
                    } else if let Some((num, indent, body)) = parse_ordered_item(trimmed) {
                        ui.horizontal(|ui| {
                            ui.add_space(indent as f32 * 4.0);
                            ui.label(RichText::new(format!("{num}.")).size(14.0).color(text_col));
                            render_markdown_inline_rich_opts(
                                ui, &body, 14.0, text_col, pal, zalo_bold,
                            )
                        })
                        .inner
                    } else if let Some(bullet) = t_start
                        .strip_prefix("- ")
                        .or_else(|| t_start.strip_prefix("* "))
                    {
                        let bullet_line = format!("• {bullet}");
                        render_markdown_inline_rich_opts(
                            ui,
                            &bullet_line,
                            14.0,
                            text_col,
                            pal,
                            zalo_bold,
                        )
                    } else {
                        render_markdown_inline_rich_opts(
                            ui, trimmed, 14.0, text_col, pal, zalo_bold,
                        )
                    };
                    if line_hit.is_some() && clicked_mention.is_none() {
                        clicked_mention = line_hit;
                    }
                }
            }
        }
    }
    clicked_mention
}

pub(in crate::gui) fn render_code_block(
    ui: &mut egui::Ui,
    lang: &str,
    body: &str,
    pal: &ThemePalette,
) {
    let title = if lang.is_empty() {
        "code".to_string()
    } else {
        lang.to_string()
    };
    egui::Frame::none()
        .fill(pal.code_bg)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(FONT_XS)
                        .color(pal.text_muted)
                        .monospace(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn_secondary(ui, format!("{} Sao chép", lucide::COPY), pal)
                        .on_hover_text("Sao chép code")
                        .clicked()
                    {
                        ui.ctx().copy_text(body.to_string());
                    }
                });
            });
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(body)
                        .font(FontId::monospace(12.6))
                        .color(pal.text_primary),
                )
                .wrap(),
            );
        });
}

pub(in crate::gui) fn render_md_table(
    ui: &mut egui::Ui,
    headers: &[String],
    rows: &[Vec<String>],
    text_col: Color32,
    pal: &ThemePalette,
    zalo_bold: bool,
) -> Option<String> {
    let table_id = ui
        .next_auto_id()
        .with(("md_table", headers.len(), rows.len()));
    let mut clicked_mention: Option<String> = None;
    egui::Frame::none()
        .fill(pal.bg_input)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(6.0))
        .inner_margin(Margin::symmetric(8.0, 6.0))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(table_id.with("scroll"))
                .show(ui, |ui| {
                    egui::Grid::new(table_id)
                        .striped(true)
                        .spacing([10.0, 4.0])
                        .show(ui, |ui| {
                            for h in headers {
                                ui.label(RichText::new(h).size(13.5).color(text_col).strong());
                            }
                            ui.end_row();
                            for row in rows {
                                for cell in row {
                                    let hit = render_markdown_inline_rich_opts(
                                        ui, cell, 13.5, text_col, pal, zalo_bold,
                                    );
                                    if hit.is_some() && clicked_mention.is_none() {
                                        clicked_mention = hit;
                                    }
                                }
                                ui.end_row();
                            }
                        });
                });
        });
    clicked_mention
}

pub(in crate::gui) fn same_message_cluster(a: &ChatMessage, b: &ChatMessage) -> bool {
    if is_system_notice_message(a) || is_system_notice_message(b) {
        return false;
    }
    if a.is_outgoing != b.is_outgoing || a.sender != b.sender {
        return false;
    }
    if should_show_time_divider(Some(a), b) {
        return false;
    }
    let a_ms = normalize_ts_ms(a.ts);
    let b_ms = normalize_ts_ms(b.ts);
    !(a_ms > 0 && b_ms > 0 && (b_ms - a_ms).abs() > 10 * 60 * 1000)
}

/// Cách render markdown của một bubble (truyền từ settings → ít đổi callsite nhất).
#[derive(Debug, Clone, Copy)]
pub(crate) struct MdOptions {
    pub enabled: bool,
    pub zalo_bold: bool,
}

impl Default for MdOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            zalo_bold: true,
        }
    }
}

/// Compute a bounded width for the single-photo loading placeholder so it never exceeds `max_text_width`.
pub(in crate::gui) fn photo_placeholder_width(max_text_width: f32) -> f32 {
    max_text_width.min(280.0).max(110.0_f32.min(max_text_width))
}

/// Resolve the short single-line status text painted inside an unloaded photo placeholder box.
pub(in crate::gui) fn photo_placeholder_status_label() -> &'static str {
    "Đang tải hình ảnh..."
}

#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_message_body(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    thread_name: &str,
    pal: &ThemePalette,
    outgoing: bool,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    emoji_textures: &HashMap<String, TextureHandle>,
    album: &[(usize, &ChatMessage)],
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
    preview: Option<&str>,
    preview_loading: bool,
    preview_error: Option<&str>,
    md: MdOptions,
) -> Option<BubbleAction> {
    let mut body_action = None;
    let (text_col, meta_col) = if outgoing {
        (pal.bubble_out_text, pal.bubble_out_meta)
    } else {
        (pal.bubble_in_text, pal.bubble_in_meta)
    };

    let trimmed_text = msg.text.trim();
    if trimmed_text == crate::chat::VANISH_EXPIRED_TEXT {
        ui.label(
            RichText::new(format!(
                "{} {}",
                lucide::BAN,
                crate::chat::VANISH_EXPIRED_TEXT
            ))
            .color(meta_col)
            .italics()
            .size(13.8),
        );
        return None;
    }
    if trimmed_text == "[Tin nhắn đã thu hồi]"
        || (msg.is_outgoing && trimmed_text.starts_with("[Đã thu hồi]"))
    {
        ui.label(
            RichText::new(format!("{} Tin nhắn đã được thu hồi", lucide::BAN))
                .color(meta_col)
                .italics()
                .size(13.8),
        );
        return None;
    }
    let is_e2ee = msg
        .history_source
        .as_ref()
        .and_then(|v| v.get("isE2EE"))
        .and_then(|x| x.as_i64())
        == Some(1)
        || trimmed_text.contains("[Mã hóa đầu cuối]");
    if is_e2ee {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} Mã hóa đầu cuối", lucide::LOCK))
                    .size(11.0)
                    .color(meta_col)
                    .strong(),
            );
        });
        ui.add_space(2.0);
    }
    let is_anti_recalled = !msg.is_outgoing && trimmed_text.starts_with("[Đã thu hồi]");
    if is_anti_recalled {
        let badge_bg = if pal.is_dark {
            Color32::from_rgba_unmultiplied(245, 158, 11, 36)
        } else {
            Color32::from_rgba_unmultiplied(245, 158, 11, 28)
        };
        let badge_fg = if pal.is_dark {
            Color32::from_rgb(251, 191, 36)
        } else {
            Color32::from_rgb(180, 83, 9)
        };
        egui::Frame::none()
            .fill(badge_bg)
            .rounding(Rounding::same(6.0))
            .inner_margin(Margin::symmetric(8.0, 3.0))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!("{} Đã thu hồi (giữ lại)", lucide::SHIELD_CHECK))
                        .size(11.0)
                        .color(badge_fg)
                        .strong(),
                );
            });
        ui.add_space(4.0);
    }

    let sender_label = if msg.is_outgoing {
        "Bạn".to_string()
    } else if !msg.sender.is_empty() && msg.sender != "0" {
        msg.sender.clone()
    } else {
        thread_name.to_string()
    };

    // Dedicated inline Photo Card when the message is an uploaded/received Zalo photo (#72)
    let is_zalo_photo = is_zalo_photo_message(msg);
    if is_zalo_photo && album.len() >= 2 {
        return render_photo_album_grid(
            ui,
            album,
            &sender_label,
            pal,
            text_col,
            max_text_width,
            sticker_textures,
            loading_stickers,
            failed_stickers,
            emoji_textures,
        );
    }
    if is_zalo_photo {
        if let Some(thumb_url) = photo_effective_url(msg, failed_stickers) {
            let key = crate::gui::thumb_cache_key(thumb_url);
            crate::gui::queue_sticker_fetch(
                sticker_textures,
                loading_stickers,
                failed_stickers,
                key.clone(),
                thumb_url.to_string(),
            );
            let open_target = photo_open_target(msg, thumb_url);
            let title_label = msg
                .link_title
                .as_deref()
                .map(str::trim)
                .filter(|t| {
                    !t.is_empty()
                        && !t.starts_with("http://")
                        && !t.starts_with("https://")
                        && !t.ends_with(".zdn.vn")
                        && !t.ends_with(".zadn.vn")
                        && !t.ends_with(".dlfl.vn")
                        && !t.contains("zpcloud")
                        && !t.contains("zpg-r")
                        && !t.contains("photo-stal")
                        && !t.contains("photo-zmp")
                })
                .unwrap_or("Hình ảnh")
                .to_string();

            if let Some(tex) = sticker_textures.get(&key) {
                crate::gui::mark_texture_used(&key);
                let [tw, th] = tex.size();
                if tw <= 2 || th <= 2 {
                    // Expired or empty tombstone image on Zalo CDN (e.g. 1x1 jpeg)
                    let ph_w = max_text_width.clamp(110.0, 260.0);
                    let ph_frame = egui::Frame::none()
                        .fill(text_col.linear_multiply(0.05))
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(12.0))
                        .inner_margin(Margin::symmetric(16.0, 14.0))
                        .show(ui, |ui| {
                            ui.set_min_width(ph_w);
                            ui.vertical_centered(|ui| {
                                let (ir, _) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                                draw_icon_image(
                                    ui.painter(),
                                    ir.center(),
                                    22.0,
                                    text_col.linear_multiply(0.4),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Ảnh đã hết hạn trên Zalo")
                                        .size(12.5)
                                        .color(text_col.linear_multiply(0.6)),
                                );
                            });
                        });
                    if ui
                        .interact(
                            ph_frame.response.rect,
                            Id::new(("photo_exp_click", &msg.id, msg.ts)),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Bấm để thử mở liên kết ảnh gốc")
                        .clicked()
                    {
                        let _ = open_external_url(&open_target);
                    }
                } else {
                    let src = media_source_size(msg, Some([tw, th])).unwrap_or(Vec2::splat(1.0));
                    let disp = photo_display_size(src, max_text_width);
                    let img = egui::Image::new(tex)
                        .fit_to_exact_size(disp)
                        .maintain_aspect_ratio(false)
                        .rounding(Rounding::same(12.0))
                        .sense(Sense::click());
                    let resp = ui
                        .add(img)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Bấm để xem ảnh phóng to trong ứng dụng");
                    ui.painter().rect_stroke(
                        resp.rect,
                        Rounding::same(12.0),
                        Stroke::new(
                            if resp.hovered() { 1.6_f32 } else { 1.0_f32 },
                            if resp.hovered() {
                                pal.primary
                            } else {
                                pal.border
                            },
                        ),
                    );
                    // Pointer-in-rect rather than `hovered()`: the save button on top steals
                    // hover, and the dimmed overlay should not flicker off under it.
                    if ui.rect_contains_pointer(resp.rect) {
                        ui.painter().rect_filled(
                            resp.rect,
                            Rounding::same(12.0),
                            Color32::from_rgba_unmultiplied(6, 10, 20, 88),
                        );
                        let pill_r =
                            Rect::from_center_size(resp.rect.center(), Vec2::new(108.0, 26.0));
                        ui.painter().rect_filled(
                            pill_r,
                            Rounding::same(13.0),
                            Color32::from_rgba_unmultiplied(15, 23, 42, 225),
                        );
                        ui.painter().text(
                            pill_r.center(),
                            egui::Align2::CENTER_CENTER,
                            "Phóng to ảnh",
                            FontId::proportional(11.5),
                            Color32::WHITE,
                        );
                    }
                    if media_save_overlay(ui, resp.rect, Id::new(("photo_save", &msg.id, msg.ts))) {
                        body_action = Some(BubbleAction::SaveMedia {
                            url: open_target.clone(),
                            file_name: title_label.clone(),
                        });
                    } else if resp.clicked() {
                        body_action = Some(BubbleAction::OpenImagePopup {
                            tex_key: key,
                            full_url: open_target,
                            title: title_label,
                            sender: sender_label,
                            time: msg.time.clone(),
                        });
                    }
                }
            } else {
                let exhausted = crate::gui::is_sticker_fetch_exhausted(failed_stickers, &key);
                let retrying = !exhausted && failed_stickers.contains_key(&key);
                let disp = media_source_size(msg, None)
                    .map(|src| photo_display_size(src, max_text_width))
                    .unwrap_or_else(|| Vec2::new(photo_placeholder_width(max_text_width), 150.0));
                let (rect, resp) = ui.allocate_exact_size(disp, Sense::click());
                let is_hover = resp.hovered();
                let bg_col = if is_hover {
                    text_col.linear_multiply(0.09)
                } else {
                    text_col.linear_multiply(0.05)
                };
                let stroke_col = if is_hover { pal.primary } else { pal.border };
                ui.painter().rect_filled(rect, Rounding::same(12.0), bg_col);
                ui.painter().rect_stroke(
                    rect,
                    Rounding::same(12.0),
                    Stroke::new(1.0_f32, stroke_col),
                );

                let icon_center =
                    rect.center() - Vec2::new(0.0, if exhausted { 20.0 } else { 14.0 });
                draw_icon_image(
                    ui.painter(),
                    icon_center,
                    26.0,
                    text_col.linear_multiply(0.45),
                );
                let clipped = ui.painter().with_clip_rect(rect.shrink(6.0));
                if exhausted {
                    clipped.text(
                        rect.center() + Vec2::new(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        "Ảnh không khả dụng hoặc đã hết hạn",
                        FontId::proportional(12.0),
                        text_col.linear_multiply(0.75),
                    );
                    clipped.text(
                        rect.center() + Vec2::new(0.0, 29.0),
                        egui::Align2::CENTER_CENTER,
                        format!("{} Nhấn để thử tải lại", lucide::REFRESH),
                        FontId::proportional(FONT_XS),
                        pal.link_text,
                    );
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Ảnh lỗi hoặc đã hết hạn trên Zalo · Nhấn để thử tải lại")
                        .clicked()
                    {
                        body_action = Some(BubbleAction::RetryMediaFetch {
                            key,
                            url: thumb_url.to_string(),
                        });
                    }
                } else if retrying {
                    clipped.text(
                        rect.center() + Vec2::new(0.0, 20.0),
                        egui::Align2::CENTER_CENTER,
                        "Đang thử tải lại ảnh...",
                        FontId::proportional(12.5),
                        text_col.linear_multiply(0.7),
                    );
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Nhấn để thử tải lại ngay")
                        .clicked()
                    {
                        body_action = Some(BubbleAction::RetryMediaFetch {
                            key,
                            url: thumb_url.to_string(),
                        });
                    }
                } else {
                    clipped.text(
                        rect.center() + Vec2::new(0.0, 20.0),
                        egui::Align2::CENTER_CENTER,
                        photo_placeholder_status_label(),
                        FontId::proportional(12.5),
                        text_col.linear_multiply(0.7),
                    );
                    if resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Đang tải ảnh · Bấm để xem ảnh phóng to")
                        .clicked()
                    {
                        body_action = Some(BubbleAction::OpenImagePopup {
                            tex_key: key,
                            full_url: open_target,
                            title: title_label,
                            sender: sender_label,
                            time: msg.time.clone(),
                        });
                    }
                }
            }
            if let Some(cap) = extract_photo_user_caption(msg) {
                ui.add_space(5.0);
                let cap = crate::chat::text_emoticons_to_emoji(cap);
                if let Some(name) = render_chat_markdown_block_opts(
                    ui,
                    &cap,
                    text_col,
                    pal,
                    md.enabled,
                    md.zalo_bold,
                ) {
                    if body_action.is_none() {
                        body_action = Some(BubbleAction::OpenMentionProfile { name });
                    }
                }
            }
            return body_action;
        }
    }
    // Classified File / Video / Voice / Doc Attachment Card (#74 follow-up)
    if let Some(kind) = classify_attachment(msg) {
        let clean_text = strip_recall_prefix(trimmed_text);
        let url_str = msg.link_url.as_deref().unwrap_or_default();
        let resolved_file_name = crate::chat::resolve_attachment_file_name(
            msg.link_title.as_deref(),
            clean_text,
            url_str,
        );
        return render_attachment_card(
            ui,
            msg,
            kind,
            &resolved_file_name,
            text_col,
            pal,
            max_text_width,
            sticker_textures,
            loading_stickers,
            failed_stickers,
            preview,
            preview_loading,
            preview_error,
        );
    }

    // Compact structured cards for Location, Contact, Poll/Vote, and Album messages.
    let card_text = strip_recall_prefix(trimmed_text);
    if msg.kind == crate::message_model::MessageKind::Location || card_text.starts_with("[Vị trí]")
    {
        embedded_card_frame(pal).show(ui, |ui| {
            ui.set_max_width(max_text_width);
            ui.label(semibold_text(
                format!("{} Vị trí đã chia sẻ", lucide::MAP_PIN),
                FONT_MD,
                pal.text_primary,
            ));
            let detail = card_text
                .strip_prefix("[Vị trí]")
                .unwrap_or(card_text)
                .trim();
            if !detail.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(detail)
                            .size(FONT_SM)
                            .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            }
        });
        return None;
    }
    if msg.kind == crate::message_model::MessageKind::Contact
        || card_text.starts_with("[Danh thiếp]")
    {
        embedded_card_frame(pal).show(ui, |ui| {
            ui.set_max_width(max_text_width);
            ui.label(semibold_text(
                format!("{} Danh thiếp Zalo", lucide::USER),
                FONT_MD,
                pal.text_primary,
            ));
            let detail = card_text
                .strip_prefix("[Danh thiếp]")
                .unwrap_or(card_text)
                .trim();
            if !detail.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(detail)
                            .size(FONT_SM)
                            .color(pal.text_secondary),
                    )
                    .wrap(),
                );
            }
        });
        return None;
    }
    if card_text.starts_with("[Khảo sát]")
        || card_text.starts_with("[Bình chọn]")
        || card_text.starts_with("[Album]")
    {
        let title_tag = if card_text.starts_with("[Album]") {
            format!("{} Album ảnh", lucide::IMAGE)
        } else {
            format!("{} Bình chọn nhóm", lucide::BAR_CHART_2)
        };
        let rest = card_text
            .split_once(']')
            .map(|(_, r)| r.trim())
            .unwrap_or(card_text);
        embedded_card_frame(pal).show(ui, |ui| {
            ui.set_max_width(max_text_width);
            ui.label(semibold_text(title_tag, FONT_MD, pal.text_primary));
            if !rest.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(rest).size(FONT_SM).color(pal.text_secondary))
                        .wrap(),
                );
            }
        });
        return None;
    }

    if let Some(oa_card) = extract_oa_card_view(msg) {
        render_oa_rich_card(
            ui,
            msg,
            &oa_card,
            pal,
            text_col,
            meta_col,
            max_text_width,
            sticker_textures,
            loading_stickers,
            failed_stickers,
        );
        return None;
    }

    let Some((caption, url, domain)) = extract_message_link_view(msg) else {
        let display_text = if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
            stripped
        } else {
            &msg.text
        };
        let shown = crate::chat::text_emoticons_to_emoji(display_text);
        let clicked = with_mention_names(msg, display_text, || {
            render_chat_markdown_block_opts(ui, &shown, text_col, pal, md.enabled, md.zalo_bold)
        });
        return clicked.map(|name| BubbleAction::OpenMentionProfile { name });
    };

    let link_col = pal.link_text;

    // Auto-enrich link metadata if title or thumbnail is missing/expired
    let needs_meta_enrich = msg.link_title.is_none()
        || msg.link_thumb.is_none()
        || msg
            .link_thumb
            .as_deref()
            .map(|th| {
                th.contains("zpcloud.zdn.vn")
                    && !sticker_textures.contains_key(&crate::gui::thumb_cache_key(th))
            })
            .unwrap_or(false);
    if needs_meta_enrich {
        let meta_key = MD_PARSE_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            if let Some(cached) = cache.link_meta_keys.get(&url) {
                return cached.clone();
            }
            let computed = format!("linkmeta_{}", crate::crypto::md5_hex(&url));
            if cache.link_meta_keys.len() >= 512 {
                cache.link_meta_keys.clear();
            }
            cache.link_meta_keys.insert(url.clone(), computed.clone());
            computed
        });
        if loading_stickers.insert(meta_key) {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ParseLinkPreview { url: url.clone() });
            }
        }
    }

    if !caption.is_empty() && caption != url {
        let caption = crate::chat::text_emoticons_to_emoji(&caption);
        if let Some(name) =
            render_chat_markdown_block_opts(ui, &caption, text_col, pal, md.enabled, md.zalo_bold)
        {
            if body_action.is_none() {
                body_action = Some(BubbleAction::OpenMentionProfile { name });
            }
        }
        ui.add_space(4.0);
    }

    // 2. Optional compact thumbnail directly inside the bubble (no nested card box)
    if let Some(thumb_url) = msg.link_thumb.as_deref().filter(|u| !u.is_empty()) {
        let key = crate::gui::thumb_cache_key(thumb_url);
        let is_remote = thumb_url.starts_with("http://") || thumb_url.starts_with("https://");
        if is_remote {
            crate::gui::queue_sticker_fetch(
                sticker_textures,
                loading_stickers,
                failed_stickers,
                key.clone(),
                thumb_url.to_string(),
            );
        }
        let box_size = link_thumb_box_size(max_text_width);
        if let Some(tex) = sticker_textures.get(&key) {
            crate::gui::mark_texture_used(&key);
            let [tw, th] = tex.size();
            let img = egui::Image::new(tex)
                .uv(cover_uv_for(tw as f32, th as f32, box_size.x / box_size.y))
                .fit_to_exact_size(box_size)
                .maintain_aspect_ratio(false)
                .rounding(Rounding::same(6.0))
                .sense(Sense::click());
            if ui
                .add(img)
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(&url)
                .clicked()
            {
                let _ = open_external_url(&url);
            }
            ui.add_space(5.0);
        } else if is_remote && !failed_stickers.contains_key(&key) {
            let (rect, _) = ui.allocate_exact_size(box_size, Sense::hover());
            ui.painter()
                .rect_filled(rect, Rounding::same(6.0), text_col.linear_multiply(0.06));
            ui.add_space(5.0);
        }
    }

    // 3. Bold Title (exact Zalo PC style: no globe icon, no vertical accent bar, no nested border)
    let header_title = msg
        .link_title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != domain)
        .unwrap_or_else(|| {
            url.strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .unwrap_or(&url)
        });
    let title_resp = ui
        .add(
            egui::Label::new(
                RichText::new(truncate_chars(header_title, 95))
                    .size(13.8)
                    .color(text_col)
                    .strong(),
            )
            .wrap()
            .sense(Sense::click()),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(&url);
    if title_resp.clicked() {
        let _ = open_external_url(&url);
    }

    // 4. Optional short description (only if concise and distinct)
    let desc_opt = msg
        .link_desc
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty() && *d != header_title && *d != url && caption.is_empty());
    if let Some(desc) = desc_opt {
        ui.add_space(2.0);
        let d_resp = ui
            .add(
                egui::Label::new(
                    RichText::new(truncate_chars(desc, 110))
                        .size(12.3)
                        .color(meta_col),
                )
                .wrap()
                .sense(Sense::click()),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&url);
        if d_resp.clicked() {
            let _ = open_external_url(&url);
        }
    }

    // 5. URL rút gọn click được + domain (#111: trước đây chỉ hiện domain,
    //    user không thấy/không copy được link gốc).
    ui.add_space(2.5);
    let url_line = format!("{} · {}", clean_display_url(&url, 60), domain);
    let dom_resp = ui
        .add(
            egui::Label::new(RichText::new(&url_line).size(12.6).color(link_col))
                .wrap()
                .sense(Sense::click()),
        )
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(&url);
    if dom_resp.clicked() {
        let _ = open_external_url(&url);
    }
    dom_resp.context_menu(|ui| {
        style_context_menu(ui, pal, 164.0);
        if context_menu_item(ui, Some(lucide::COPY), "Sao chép liên kết", pal, false).clicked()
        {
            ui.ctx().copy_text(url.clone());
            ui.close_menu();
        }
    });

    body_action
}
