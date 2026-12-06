//! Chat data: friend/conversation list + last messages, all over REST.
//!
//! Notes: `re-notes/02_chat_data.md`.

use super::*;

/// Single sub-article or list item inside an OA or MiniApp rich card.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OaCardItem {
    #[serde(default)]
    pub is_header: bool,
    #[serde(default)]
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// Action chip or CTA button on an OA, MiniApp, ZInstant, or ECard message.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OaCardButton {
    #[serde(default)]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
}

/// Structured rich card payload for OA (`chat.list.action`), ZInstant/MiniApp
/// (`chat.webcontent`, `chat.webcontent.v2`), ECard (`chat.ecard`), and banner OA notices.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OaRichCard {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub card_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner_thumb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<OaCardItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<OaCardButton>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zinstant_html_url: Option<String>,
}

impl OaRichCard {
    /// Returns true when the card has no renderable banner, text, list items, or action buttons.
    pub fn is_empty(&self) -> bool {
        let has_banner = self
            .banner_thumb
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        let has_title = self.title.as_deref().is_some_and(|s| !s.trim().is_empty());
        let has_desc = self
            .description
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());
        !has_banner
            && !has_title
            && !has_desc
            && self.items.is_empty()
            && self.buttons.is_empty()
            && self
                .zinstant_html_url
                .as_deref()
                .is_none_or(|s| s.trim().is_empty())
    }

    /// Relative completeness score used to prefer hydrated/richer cards over bare summaries.
    pub fn richness(&self) -> u8 {
        let mut score = 0u8;
        if self
            .banner_thumb
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            score += 4;
        }
        if self.title.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            score += 2;
        }
        if !self.buttons.is_empty() {
            score += 2;
        }
        if !self.items.is_empty() {
            score += 2;
        }
        if self.url.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            score += 1;
        }
        if self
            .description
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            score += 1;
        }
        if self
            .zinstant_html_url
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
        {
            score += 1;
        }
        score
    }

    /// True when the card carries an allowed ZInstant PC HTML URL and lacks banner/buttons/items.
    pub fn needs_zinstant_hydrate(&self) -> bool {
        self.zinstant_html_url
            .as_deref()
            .is_some_and(is_allowed_zinstant_url)
            && self.banner_thumb.is_none()
            && self.items.is_empty()
            && self.buttons.is_empty()
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct ChatMessage {
    #[serde(default)]
    pub kind: crate::message_model::MessageKind,
    #[serde(default)]
    pub wire_ref: crate::message_model::WireMessageRef,
    #[serde(default)]
    pub unread_policy: crate::message_model::UnreadPolicy,
    #[serde(default)]
    pub delivery: crate::message_model::DeliveryState,
    pub id: String,
    pub sender: String,
    pub text: String,
    pub time: String,
    pub is_outgoing: bool,
    pub ts: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker_cate_id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sticker_type: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_sender: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to_thumb: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reactions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reaction_summaries: Vec<crate::reactions::ReactionSummary>,
    #[serde(default)]
    pub reaction_snapshot: bool,
    #[serde(default)]
    pub reaction_authoritative_snapshot: bool,
    #[serde(skip)]
    pub reaction_snapshot_fresh: bool,
    #[serde(default)]
    pub reaction_snapshot_provenance: crate::reactions::ReactionSnapshotProvenance,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub reaction_versions: std::collections::BTreeMap<String, crate::reactions::ReactionVersion>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub client_message_id: String,
    #[serde(default)]
    pub is_pinned: bool,
    /// Group-board topic id backing a remote pin (`/api/board/topic/createv2`), needed to unpin.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub board_topic_id: String,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_desc: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_thumb: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub photo_original_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_src: Option<String>,
    /// Rich card payload for OA (`chat.list.action`), ZInstant/MiniApp (`chat.webcontent`), ECard, or banner notices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oa_card: Option<OaRichCard>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_source: Option<Value>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub resolved_mention_uids: std::collections::BTreeMap<String, String>,
    /// Photo album membership (`group_layout_id`); consecutive photos sharing it render as one grid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_group: Option<MediaGroupLayout>,
    /// Pixel size the sender declared for a photo (`params.width`/`height`). Lets the chat
    /// reserve the final size before the thumbnail loads, so the list does not jump.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_size: Option<[u32; 2]>,
    /// Bản dịch hiển thị dưới tin gốc (session-only, không persist).
    #[serde(skip)]
    pub translation: Option<String>,
    /// Tin đã qua sửa (recall + gửi lại). Lịch sử các bản cũ nằm ở SQLite
    /// bảng `message_edits`; RAM chỉ giữ cờ để vẽ nhãn "(đã sửa)".
    #[serde(default)]
    pub edited: bool,
}

impl ChatMessage {
    pub fn merge_message_metadata(&mut self, incoming: &Self) -> bool {
        let previous_mentions = self.resolved_mention_uids.clone();
        self.resolved_mention_uids
            .extend(incoming.resolved_mention_uids.clone());
        let before = (
            self.kind,
            self.wire_ref.clone(),
            self.unread_policy.clone(),
            self.delivery,
            self.history_source.clone(),
        );
        if incoming.kind != crate::message_model::MessageKind::Unknown {
            self.kind = incoming.kind;
        }
        // A system notice's text is built by the parser (e.g. poll votes); a stale label
        // such as "[Hình ảnh]" saved by an older build must not survive the merge.
        let notice_text_changed = incoming.kind == crate::message_model::MessageKind::System
            && !incoming.text.is_empty()
            && self.text != incoming.text;
        if notice_text_changed {
            self.text = incoming.text.clone();
        }
        if !incoming.wire_ref.fields.is_empty() {
            let mut fields = self.wire_ref.fields.clone();
            fields.extend(incoming.wire_ref.fields.clone());
            self.wire_ref = crate::message_model::WireMessageRef::from_raw(&Value::Object(
                fields.into_iter().collect(),
            ));
            if incoming.unread_policy.params_ext_present {
                self.unread_policy = incoming.unread_policy.clone();
            }
        }
        if incoming.history_source.is_some() {
            self.history_source = incoming.history_source.clone();
        }
        let gained_media_group = self.media_group.is_none() && incoming.media_group.is_some();
        if gained_media_group {
            self.media_group = incoming.media_group.clone();
        }
        let cur_oa_richness = self.oa_card.as_ref().map_or(0, OaRichCard::richness);
        let gained_oa_card = incoming
            .oa_card
            .as_ref()
            .is_some_and(|c| c.richness() > cur_oa_richness);
        if gained_oa_card {
            self.oa_card = incoming.oa_card.clone();
        }
        let gained_media_size = self.media_size.is_none() && incoming.media_size.is_some();
        if gained_media_size {
            self.media_size = incoming.media_size;
        }
        self.delivery = self.delivery.merge(incoming.delivery);
        gained_media_group
            || notice_text_changed
            || gained_oa_card
            || gained_media_size
            || previous_mentions != self.resolved_mention_uids
            || before
                != (
                    self.kind,
                    self.wire_ref.clone(),
                    self.unread_policy.clone(),
                    self.delivery,
                    self.history_source.clone(),
                )
    }

    /// Returns a renderable `OaRichCard`: either the explicit `oa_card`, or a synthesized
    /// `"banner"` card for cached OA notifications that carry `link_thumb` + `link_title`/`link_desc`
    /// without a `link_url`. Returns `None` for empty cards or legacy call bubbles.
    pub fn effective_oa_card(&self) -> Option<OaRichCard> {
        let mut best: Option<OaRichCard> = self.oa_card.clone().filter(|c| !c.is_empty());
        let needs_wire_upgrade = best.as_ref().is_none_or(|c| {
            c.banner_thumb.is_none()
                && c.zinstant_html_url.is_none()
                && c.items.is_empty()
                && c.buttons.is_empty()
        });
        if needs_wire_upgrade
            && (best.is_some()
                || matches!(
                    self.kind,
                    crate::message_model::MessageKind::WebContent
                        | crate::message_model::MessageKind::Action
                ))
        {
            if let Some(content_val) = self.wire_ref.fields.get("content") {
                let mt = self
                    .wire_ref
                    .original_type
                    .as_ref()
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or("chat.webcontent");
                if let Some(extracted) = extract_oa_rich_card(mt, Some(content_val)) {
                    let cur = best.as_ref().map_or(0, OaRichCard::richness);
                    if extracted.richness() > cur {
                        best = Some(extracted);
                    }
                }
            }
        }
        if let Some(card) = best {
            return Some(card);
        }
        if matches!(
            self.kind,
            crate::message_model::MessageKind::Sticker
                | crate::message_model::MessageKind::Photo
                | crate::message_model::MessageKind::Video
                | crate::message_model::MessageKind::Voice
                | crate::message_model::MessageKind::File
                | crate::message_model::MessageKind::Recall
                | crate::message_model::MessageKind::Delete
                | crate::message_model::MessageKind::System
        ) {
            return None;
        }
        if self.link_title.as_deref() == Some("sendBubbleMessage") {
            return None;
        }
        if self
            .link_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty())
        {
            return None;
        }
        let banner_thumb = self
            .link_thumb
            .as_deref()
            .map(str::trim)
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .map(str::to_string)?;
        let title = self
            .link_title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let description = self
            .link_desc
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        if title.is_none() && description.is_none() {
            return None;
        }
        Some(OaRichCard {
            card_type: "banner".to_string(),
            banner_thumb: Some(banner_thumb),
            title,
            description,
            url: None,
            source_label: self
                .link_src
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            items: Vec::new(),
            buttons: Vec::new(),
            zinstant_html_url: None,
        })
    }

    /// Keep aggregate counts and event replay cursors across cache/network merges.
    pub fn merge_reaction_metadata(&mut self, incoming: &Self) -> bool {
        let before_total = crate::reactions::total_count(&self.reaction_summaries);
        let changed = self.merge_reaction_metadata_inner(incoming);
        crate::reactions::trace_count_change(
            &format!(
                "merge_reaction_metadata incoming_total={} incoming_snapshot={} incoming_authoritative={} incoming_versions={}",
                crate::reactions::total_count(&incoming.reaction_summaries),
                incoming.reaction_snapshot,
                incoming.reaction_authoritative_snapshot,
                incoming.reaction_versions.len()
            ),
            &self.id,
            before_total,
            crate::reactions::total_count(&self.reaction_summaries),
        );
        changed
    }

    fn merge_reaction_metadata_inner(&mut self, incoming: &Self) -> bool {
        let model_changed = self.merge_message_metadata(incoming);
        let previous_provenance = self.reaction_snapshot_provenance.clone();
        let before = (
            self.reaction_summaries.clone(),
            self.reactions.clone(),
            self.client_message_id.clone(),
            self.reaction_snapshot,
            self.reaction_authoritative_snapshot,
            self.reaction_versions.clone(),
        );
        if self.client_message_id.is_empty() {
            self.client_message_id = incoming.client_message_id.clone();
        }
        let accept_snapshot = incoming.reaction_authoritative_snapshot
            && (incoming.reaction_snapshot_fresh || !self.reaction_authoritative_snapshot)
            && self.reaction_snapshot_provenance.accepts_snapshot(
                &incoming.reaction_snapshot_provenance,
                &self.reaction_versions,
                incoming.reaction_snapshot_fresh,
            );

        if accept_snapshot {
            self.reaction_snapshot_provenance = incoming.reaction_snapshot_provenance.clone();
            self.reaction_summaries = incoming.reaction_summaries.clone();
            self.reaction_authoritative_snapshot = true;
            self.reaction_snapshot = true;
            for (user, version) in &mut self.reaction_versions {
                version.covered_events.append(&mut version.events);
                version.baseline = incoming
                    .reaction_summaries
                    .iter()
                    .filter_map(|s| Some((s.r_type?, *s.reactor_counts.get(user)?)))
                    .collect();
                version.ledger_initialized = true;
                version.snapshot_baseline = true;
            }
            for (user, incoming_version) in &incoming.reaction_versions {
                let covered = self
                    .reaction_versions
                    .get(user)
                    .map(|v| v.covered_events.clone())
                    .unwrap_or_default();
                let mut version = incoming_version.clone();
                version.covered_events.extend(covered);
                if incoming.reaction_snapshot_fresh {
                    version.covered_events.append(&mut version.events);
                    version.baseline = incoming
                        .reaction_summaries
                        .iter()
                        .filter_map(|s| Some((s.r_type?, *s.reactor_counts.get(user)?)))
                        .collect();
                    version.ledger_initialized = true;
                    version.snapshot_baseline = true;
                }
                self.reaction_versions.insert(user.clone(), version);
            }
        }
        if !self.reaction_authoritative_snapshot
            && !incoming.reaction_authoritative_snapshot
            && (incoming.reaction_snapshot || !incoming.reaction_summaries.is_empty())
            && self.reaction_versions.is_empty()
        {
            self.reaction_summaries = incoming.reaction_summaries.clone();
            self.reactions = crate::reactions::legacy_emojis(&self.reaction_summaries);
            self.reaction_snapshot = incoming.reaction_snapshot;
        }
        if !self.reaction_authoritative_snapshot
            && !incoming.reaction_authoritative_snapshot
            && !self.reaction_versions.is_empty()
            && (incoming.reaction_snapshot || !incoming.reaction_summaries.is_empty())
        {
            crate::reactions::merge_untracked_snapshot(
                &mut self.reaction_summaries,
                &incoming.reaction_summaries,
                &self.reaction_versions,
                incoming.reaction_snapshot && incoming.reaction_versions.is_empty(),
            );
        }
        for (user, version) in &incoming.reaction_versions {
            if accept_snapshot {
                continue;
            }
            if !self.reaction_versions.contains_key(user) {
                if self.reaction_authoritative_snapshot {
                    for event in &version.events {
                        if event.r_type >= -1 {
                            self.apply_reaction(event);
                        }
                    }
                    continue;
                }
                self.reaction_versions.insert(user.clone(), version.clone());
                if version.ledger_initialized {
                    version.rebuild(&mut self.reaction_summaries, user);
                }
            } else {
                for event in &version.events {
                    if event.r_type >= -1 {
                        self.apply_reaction(event);
                    }
                }
            }
        }
        if !self.reaction_summaries.is_empty()
            || incoming.reaction_snapshot
            || !incoming.reaction_versions.is_empty()
        {
            self.reactions = crate::reactions::legacy_emojis(&self.reaction_summaries);
        } else if self.reactions.is_empty()
            && self.reaction_versions.is_empty()
            && !self.reaction_snapshot
        {
            self.reactions = incoming.reactions.clone();
        }
        model_changed
            || previous_provenance != self.reaction_snapshot_provenance
            || before
                != (
                    self.reaction_summaries.clone(),
                    self.reactions.clone(),
                    self.client_message_id.clone(),
                    self.reaction_snapshot,
                    self.reaction_authoritative_snapshot,
                    self.reaction_versions.clone(),
                )
    }

    pub fn apply_reaction(&mut self, event: &crate::reactions::ReactionEvent) -> bool {
        let before_total = crate::reactions::total_count(&self.reaction_summaries);
        let changed = self.apply_reaction_inner(event);
        crate::reactions::trace_count_change(
            &format!(
                "apply_reaction event={} sender={}",
                event.event_id, event.sender_id
            ),
            &self.id,
            before_total,
            crate::reactions::total_count(&self.reaction_summaries),
        );
        changed
    }

    fn apply_reaction_inner(&mut self, event: &crate::reactions::ReactionEvent) -> bool {
        if event.sender_id.is_empty() || event.r_type < -1 {
            return false;
        }
        if self.reaction_summaries.is_empty() && !self.reactions.is_empty() {
            self.reaction_summaries =
                crate::reactions::parse_reactions(&json!({"reactions":self.reactions}));
        }
        let changed = self
            .reaction_versions
            .entry(event.sender_id.clone())
            .or_default()
            .record(
                &mut self.reaction_summaries,
                event,
                self.reaction_authoritative_snapshot,
            );
        self.reactions = crate::reactions::legacy_emojis(&self.reaction_summaries);
        self.reaction_snapshot = true;
        changed
    }

    /// Repair cached media metadata without changing captions or signed URL bytes.
    pub fn hydrate_media_metadata(&mut self) -> bool {
        if self.text == "[Tin nhắn đã thu hồi]" {
            return false;
        }
        let before = (
            self.link_url.clone(),
            self.link_thumb.clone(),
            self.link_src.clone(),
        );
        let source_kind = self.history_source.as_ref().and_then(|source| {
            let kind = source
                .get("msgType")
                .and_then(|v| v.as_i64().or_else(|| v.as_str()?.parse().ok()));
            match kind {
                Some(2) | Some(11) => Some("Hình ảnh Zalo"),
                Some(3) => Some("Thoại Zalo"),
                Some(4) | Some(13) => Some("Sticker Zalo"),
                Some(18) => Some("Video Zalo"),
                Some(19) => Some("Tập tin Zalo"),
                _ => None,
            }
        });
        if let Some(source) = &self.history_source {
            if let Some(attachment) = source
                .get("meta")
                .and_then(|m| m.get("attachsList"))
                .and_then(Value::as_array)
                .and_then(|a| a.first())
            {
                let (url, _, _, thumb, _) = extract_link_info(attachment);
                if self.link_url.is_none() {
                    self.link_url = url;
                }
                if self.link_thumb.is_none() {
                    self.link_thumb = thumb;
                }
            }
        }
        let label_kind = match self.text.trim() {
            "[Photo]" | "[Hình ảnh]" => Some("Hình ảnh Zalo"),
            "[Video]" => Some("Video Zalo"),
            _ => None,
        };
        if let Some(kind) = source_kind.or(label_kind) {
            self.link_src = Some(kind.into());
            if kind == "Hình ảnh Zalo" && self.link_thumb.is_none() {
                self.link_thumb = self.link_url.clone();
            }
        }
        before
            != (
                self.link_url.clone(),
                self.link_thumb.clone(),
                self.link_src.clone(),
            )
    }

    /// Fill independently missing card fields when an existing URL already exists.
    /// The parser layer wires this helper in the dependent protocol change.
    #[allow(dead_code)]
    fn merge_media_metadata(&mut self, incoming: &Self) -> bool {
        if self.text == "[Tin nhắn đã thu hồi]" {
            return false;
        }
        let before = (
            self.link_url.clone(),
            self.link_title.clone(),
            self.link_desc.clone(),
            self.link_thumb.clone(),
            self.link_src.clone(),
        );
        if self.link_title.is_none() {
            self.link_title = incoming.link_title.clone();
        }
        if self.link_desc.is_none() {
            self.link_desc = incoming.link_desc.clone();
        }
        if self.link_thumb.is_none() {
            self.link_thumb = incoming.link_thumb.clone();
        }
        if self.link_src.is_none()
            || matches!(
                incoming.link_src.as_deref(),
                Some("Hình ảnh Zalo" | "Video Zalo")
            )
        {
            self.link_src = incoming.link_src.clone().or_else(|| self.link_src.clone());
        }
        self.hydrate_media_metadata();
        before
            != (
                self.link_url.clone(),
                self.link_title.clone(),
                self.link_desc.clone(),
                self.link_thumb.clone(),
                self.link_src.clone(),
            )
    }

    /// Compute the static PNG URL for a Zalo sticker (`compact-app-pc.b7bec208c4c8f73e09f8.js:7739583` & `18589292`).
    pub fn sticker_image_url(&self) -> Option<String> {
        let sid = self.sticker_id?;
        if sid == 0 {
            return None;
        }
        Some(crate::endpoints::sticker_thumb_url(
            self.sticker_cate_id.unwrap_or(u64::MAX),
            sid,
        ))
    }

    pub fn sticker_cache_key(&self) -> Option<String> {
        let sid = self.sticker_id?;
        if sid == 0 {
            return None;
        }
        let cid = self.sticker_cate_id.unwrap_or(0);
        Some(format!("stk_{cid}_{sid}"))
    }
}

/// Sửa tin đã gửi: Zalo không có endpoint edit-in-place nên ctdozlite
/// recall tin cũ + gửi tin mới. Hạn chế PHẢI nói rõ với user: phía bên kia
/// thấy "tin bị thu hồi" + một tin mới, không phải edit liền mạch như Telegram.
/// Giới hạn 15 phút kể từ `msg.ts` (ms) — giống Zalo Web thu hồi có giới hạn thời gian.
pub const EDIT_WINDOW_SECS: i64 = 15 * 60;

/// `true` khi tin của mình, là text thuần (không sticker/link/file/quote),
/// chưa thu hồi, và còn trong 15 phút.
pub fn can_edit_message(msg: &ChatMessage, now_ms: i64) -> bool {
    if !msg.is_outgoing {
        return false;
    }
    if msg.sticker_id.is_some() {
        return false;
    }
    if msg.link_url.as_deref().is_some_and(|u| !u.is_empty()) {
        return false;
    }
    if msg.reply_to_id.is_some() {
        return false;
    }
    let text = msg.text.trim();
    if text.is_empty()
        || text == "[Tin nhắn đã thu hồi]"
        || text.starts_with("[Đã thu hồi]")
        || text == VANISH_EXPIRED_TEXT
    {
        return false;
    }
    if msg.ts <= 0 {
        return false;
    }
    let age_ms = now_ms.saturating_sub(msg.ts);
    (0..=EDIT_WINDOW_SECS * 1000).contains(&age_ms)
}

/// Tin nhắn tự xoá (disappearing messages) — client-side local-only.
// Tham chiếu hành vi Zalo PC (`MSG_VANISH`, TTL picker, `expireOn` cột TTLItem):
// - Chế độ theo hội thoại: bật/tắt + 1 thời gian chung cho mọi tin trong thread.
// - Durations theo config server `chat_privacy_ttl_durations` của Zalo PC:
//   `[36e5, 864e5, 7*864e5, 14*864e5]` = 1 giờ / 1 ngày / 7 ngày / 14 ngày.
// - Zalo thật: server giữ `ttl`/`expireOn` nên phía bên kia vẫn thấy tin hết hạn
//   (khi server xoá). ctdozlite KHÔNG tìm thấy endpoint/cmd nào để gửi TTL lên
//   server trong bundle PC nên chỉ tự ẩn phía mình, phía bên kia vẫn thấy tin.
// Thời điểm bắt đầu (`started_at_sec`, epoch giây) là lúc bật chế độ; mọi tin có
// `ts` (ms, chuẩn hoá về ms) >= `started_at_sec * 1000` đều chịu chế độ tự xoá và
/// hết hạn sau `duration_sec`. Tin cũ hơn lúc bật không bị ảnh hưởng.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VanishSetting {
    /// Thời gian tự xoá chung của thread, tính bằng giây. `0` = tắt.
    pub duration_sec: i64,
    /// Epoch giây lúc bật chế độ (mốc tính tin nào chịu tự xoá).
    pub started_at_sec: i64,
}

/// Các mốc thời gian Zalo cho phép, theo `chat_privacy_ttl_durations` trong bundle PC.
pub const VANISH_DURATIONS: [(i64, &str); 4] = [
    (3600, "1 giờ"),
    (86_400, "1 ngày"),
    (604_800, "7 ngày"),
    (1_209_600, "14 ngày"),
];

/// Text thay thế khi tin hết hạn — khớp `STR_VANISH_MSG` của Zalo PC.
pub const VANISH_EXPIRED_TEXT: &str = "[Tin nhắn đã biến mất]";

impl VanishSetting {
    pub fn enabled(&self) -> bool {
        self.duration_sec > 0
    }

    /// Tin có timestamp `msg_ts_ms` (đã chuẩn hoá ms) có chịu chế độ tự xoá không.
    pub fn covers(&self, msg_ts_ms: i64) -> bool {
        self.enabled() && msg_ts_ms >= self.started_at_sec.saturating_mul(1000)
    }

    /// Epoch ms lúc tin `msg_ts_ms` hết hạn. `None` khi tắt hoặc tin ngoài chế độ.
    pub fn expire_at_ms(&self, msg_ts_ms: i64) -> Option<i64> {
        if !self.covers(msg_ts_ms) {
            return None;
        }
        Some(msg_ts_ms.saturating_add(self.duration_sec.saturating_mul(1000)))
    }

    /// Số ms còn lại tới khi tin hết hạn tại `now_ms`. `None` khi đã hết hạn / ngoài chế độ.
    pub fn remaining_ms(&self, msg_ts_ms: i64, now_ms: i64) -> Option<i64> {
        self.expire_at_ms(msg_ts_ms)
            .map(|exp| exp.saturating_sub(now_ms))
            .filter(|&r| r > 0)
    }

    /// Tin đã hết hạn tại `now_ms` chưa.
    pub fn is_expired(&self, msg_ts_ms: i64, now_ms: i64) -> bool {
        match self.expire_at_ms(msg_ts_ms) {
            Some(exp) => now_ms >= exp,
            None => false,
        }
    }
}

/// Đọc cấu hình vanish của thread. `None` = tắt.
pub fn vanish_of(thread: &Thread) -> Option<&VanishSetting> {
    thread.vanish.as_ref().filter(|v| v.enabled())
}

/// Đặt chế độ tự xoá cho thread. `duration_sec <= 0` = tắt.
/// Trả về `true` khi cấu hình thực sự đổi.
pub fn set_thread_vanish(thread: &mut Thread, duration_sec: i64, now_sec: i64) -> bool {
    if duration_sec <= 0 {
        let changed = thread.vanish.as_ref().is_some_and(|v| v.enabled());
        thread.vanish = None;
        return changed;
    }
    let changed = thread
        .vanish
        .as_ref()
        .map(|v| (v.duration_sec, v.started_at_sec))
        != Some((duration_sec, now_sec));
    thread.vanish = Some(VanishSetting {
        duration_sec,
        started_at_sec: now_sec,
    });
    changed
}

/// Tin có đang hiển thị dưới dạng đã biến mất không.
pub fn is_vanished_message(msg: &ChatMessage) -> bool {
    msg.text.trim() == VANISH_EXPIRED_TEXT
}

/// Lật tin sang trạng thái đã biến mất: text thành `[Tin nhắn đã biến mất]`,
/// vô hiệu media/link (xoá thumb/url/desc/sticker) để không mở lại được.
/// Giữ `id`/`ts`/`sender` để merge/dedup/history không vỡ.
pub fn apply_vanish_expiry(msg: &mut ChatMessage) -> bool {
    if is_vanished_message(msg) {
        return false;
    }
    msg.text = VANISH_EXPIRED_TEXT.to_string();
    msg.translation = None;
    msg.link_url = None;
    msg.link_title = None;
    msg.link_desc = None;
    msg.link_thumb = None;
    msg.photo_original_url = None;
    msg.link_src = None;
    msg.sticker_id = None;
    msg.sticker_cate_id = None;
    msg.sticker_type = None;
    msg.oa_card = None;
    msg.media_group = None;
    msg.media_size = None;
    true
}

/// Quét 1 thread, lật mọi tin đã hết hạn tại `now_ms`.
/// Trả về id các tin vừa lật (để persist + báo GUI).
pub fn sweep_thread_vanish(thread: &mut Thread, now_ms: i64) -> Vec<String> {
    let Some(v) = vanish_of(thread) else {
        return Vec::new();
    };
    let duration_ms = v.duration_sec.saturating_mul(1000);
    let start_ms = v.started_at_sec.saturating_mul(1000);
    let mut expired = Vec::new();
    for m in thread.messages.iter_mut() {
        if is_vanished_message(m) {
            continue;
        }
        let ts = crate::clock::normalize_ts_ms(m.ts);
        if ts < start_ms {
            continue;
        }
        if now_ms.saturating_sub(ts) >= duration_ms {
            apply_vanish_expiry(m);
            expired.push(m.id.clone());
        }
    }
    expired
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Thread {
    #[serde(default)]
    pub presentation: SidebarPresentation,
    pub id: String,
    pub name: String,
    pub preview: String,
    pub time: String,
    pub avatar: Option<String>,
    pub is_group: bool,
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub unread: crate::unread::UnreadState,
    /// Chế độ tin nhắn tự xoá của thread (`None` = tắt). Persist SQLite + cache.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vanish: Option<VanishSetting>,
}

/// Durable sidebar metadata, including metadata-only startup snapshots.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SidebarPresentation {
    /// Whether the current user is restricted from posting in this group.
    pub posting_restricted: Option<bool>,
    pub members: Vec<SidebarMember>,
    /// Server totalMember only; never inferred from message senders or avatar samples.
    pub member_count: Option<u64>,
    pub last_message_ts: i64,
    pub last_message_id: String,
    pub last_sender: String,
    pub last_sender_id: String,
    pub last_outgoing: bool,
    pub pinned: bool,
    pub muted: bool,
    pub hidden: bool,
    pub contact_name: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_oa: Option<bool>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SidebarMember {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    #[serde(default)]
    pub role: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarFontStyle {
    Regular,
    Semibold,
}

impl Thread {
    pub fn sidebar_font_style(&self) -> SidebarFontStyle {
        if self.unread.has_badge() {
            SidebarFontStyle::Semibold
        } else {
            SidebarFontStyle::Regular
        }
    }

    pub fn refresh_sidebar_presentation(&mut self) {
        if let Some(message) = self
            .messages
            .iter()
            .max_by_key(|m| crate::clock::normalize_ts_ms(m.ts))
        {
            let ts = crate::clock::normalize_ts_ms(message.ts);
            if ts >= crate::clock::normalize_ts_ms(self.presentation.last_message_ts) {
                let sender_id = sidebar_sender_id(message)
                    .or_else(|| {
                        (message.id == self.presentation.last_message_id
                            && ts
                                == crate::clock::normalize_ts_ms(self.presentation.last_message_ts))
                        .then(|| self.presentation.last_sender_id.clone())
                    })
                    .unwrap_or_default();
                let keep_resolved = message.id == self.presentation.last_message_id
                    && ts == crate::clock::normalize_ts_ms(self.presentation.last_message_ts)
                    && sender_id == self.presentation.last_sender_id
                    && !self.presentation.last_sender.is_empty()
                    && !self
                        .presentation
                        .last_sender
                        .bytes()
                        .all(|b| b.is_ascii_digit())
                    && message.sender.bytes().all(|b| b.is_ascii_digit());
                self.presentation.last_message_ts = message.ts;
                self.presentation.last_message_id = message.id.clone();
                if !keep_resolved {
                    self.presentation.last_sender = message.sender.clone();
                }
                self.presentation.last_sender_id = sender_id;
                self.presentation.last_outgoing = message.is_outgoing;
            }
        }
    }

    pub fn sidebar_preview(&self) -> String {
        let latest = self
            .messages
            .iter()
            .max_by_key(|m| crate::clock::normalize_ts_ms(m.ts))
            .filter(|m| {
                crate::clock::normalize_ts_ms(m.ts)
                    > crate::clock::normalize_ts_ms(self.presentation.last_message_ts)
                    || self.presentation.last_sender.is_empty()
            });
        let (sender, outgoing) = latest
            .map(|m| (m.sender.as_str(), m.is_outgoing))
            .unwrap_or((
                &self.presentation.last_sender,
                self.presentation.last_outgoing,
            ));
        let sender = self
            .presentation
            .members
            .iter()
            .find(|member| member.id == sender && !member.name.trim().is_empty())
            .map(|member| member.name.as_str())
            .unwrap_or(sender);
        let text = self.preview.replace('\n', " ");
        if text.is_empty() {
            return text;
        }
        if outgoing {
            if text.starts_with("Bạn: ") {
                text
            } else {
                format!("Bạn: {text}")
            }
        } else if self.is_group
            && !sender.trim().is_empty()
            && !sender.trim().chars().all(|c| c.is_ascii_digit())
        {
            let prefix = format!("{}: ", sender.trim());
            if text.starts_with(&prefix) {
                text
            } else {
                format!("{prefix}{text}")
            }
        } else {
            text
        }
    }

    pub fn sidebar_activity_ts(&self) -> i64 {
        self.messages
            .iter()
            .map(|m| crate::clock::normalize_ts_ms(m.ts))
            .chain(std::iter::once(crate::clock::normalize_ts_ms(
                self.presentation.last_message_ts,
            )))
            .max()
            .unwrap_or(0)
    }

    pub fn sidebar_timestamp(&self, now_ms: i64) -> String {
        let ts = self.sidebar_activity_ts();
        if ts > 0 {
            crate::clock::sidebar_time_at(ts, now_ms)
        } else {
            self.time.clone()
        }
    }

    /// Parse only group roster metadata observed in the original getmg-v2 consumer.
    pub fn apply_group_sidebar_metadata(&mut self, info: &Value) {
        if let Some(count) = info
            .get("totalMember")
            .and_then(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()))
        {
            self.presentation.member_count = Some(count);
        }
        let mut ids = Vec::new();
        if let Some(list) = info.get("memVerList").and_then(Value::as_array) {
            for item in list.iter().filter_map(Value::as_str) {
                let id = item.split('_').next().unwrap_or_default();
                if !id.is_empty() && !ids.iter().any(|s| s == id) {
                    ids.push(id.to_owned());
                }
            }
        } else if let Some(map) = info.get("memberVerMap").and_then(Value::as_object) {
            ids.extend(map.keys().cloned());
        }
        let mut leaders = Vec::new();
        if let Some(creator) = pick_str(info, &["creatorId"]) {
            leaders.push(creator);
        }
        if let Some(admins) = info.get("adminIds").and_then(Value::as_array) {
            leaders.extend(admins.iter().filter_map(Value::as_str).map(str::to_owned));
        }
        let mut ordered = Vec::new();
        for id in leaders.into_iter().chain(ids.iter().cloned()) {
            if ids.contains(&id) && !ordered.contains(&id) {
                ordered.push(id);
            }
        }
        ids = ordered;
        let top = info.get("topMember").and_then(Value::as_array);
        if let Some(top) = top {
            for profile in top {
                if let Some(id) = pick_str(profile, &["id", "userId", "uid"]) {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
        }
        if !ids.is_empty() {
            let previous = std::mem::take(&mut self.presentation.members);
            self.presentation.members =
                ids.into_iter()
                    .map(|id| {
                        let profile = top.and_then(|list| {
                            list.iter().find(|p| {
                                pick_str(p, &["id", "userId", "uid"]).as_ref() == Some(&id)
                            })
                        });
                        let mut member = previous.iter().find(|m| m.id == id).cloned().unwrap_or(
                            SidebarMember {
                                id,
                                ..Default::default()
                            },
                        );
                        if let Some(profile) = profile {
                            if let Some(name) =
                                pick_str(profile, &["displayName", "zaloName", "name"])
                            {
                                member.name = name;
                            }
                            if let Some(avatar) = pick_str(profile, &["avatar", "avt"]) {
                                member.avatar = Some(avatar);
                            }
                        }
                        member
                    })
                    .collect();
        }
    }
}

pub fn sidebar_sender_id(message: &ChatMessage) -> Option<String> {
    let raw = message.wire_ref.sender.as_ref().or_else(|| {
        message
            .history_source
            .as_ref()
            .and_then(|v| v.get("senderId"))
    })?;
    let id = match raw {
        Value::String(v) => v.clone(),
        Value::Number(v) if v.is_u64() => v.to_string(),
        _ => return None,
    };
    (!id.is_empty() && id != "0" && id.bytes().all(|b| b.is_ascii_digit())).then_some(id)
}

/// Return `true` if a thread name is empty or a generic placeholder (`"Người dùng ..."`, `"Nhóm ..."`, `"Hội thoại ..."`).
pub fn is_generic_thread_name(name: &str) -> bool {
    let t = name.trim();
    t.is_empty()
        || t.starts_with("Người dùng ")
        || t.starts_with("Nhóm ")
        || t.starts_with("Hội thoại ")
        || t.chars().all(|c| c.is_ascii_digit())
}

/// Return `true` if `name` is empty or a generated placeholder for `thread_id`
/// (`"Người dùng {id}"`, `"Nhóm {id}"`, `"Hội thoại {id}"`, or bare `{id}`), while preserving genuine
/// contact/group aliases like `"123"` or `"Nhóm học"` (#126).
pub fn is_placeholder_thread_name(name: &str, thread_id: &str) -> bool {
    let t = name.trim();
    if t.is_empty() {
        return true;
    }
    let tid = thread_id.trim();
    let clean_tid = tid
        .trim_start_matches("group_")
        .trim_start_matches('g')
        .trim_start_matches('G');
    if !tid.is_empty() && (t == tid || (!clean_tid.is_empty() && t == clean_tid)) {
        return true;
    }
    for prefix in ["Người dùng ", "Nhóm "] {
        if let Some(rest) = t.strip_prefix(prefix).map(str::trim) {
            return rest.is_empty()
                || (!tid.is_empty() && (rest == tid || rest == clean_tid))
                || rest.chars().all(|c| c.is_ascii_digit());
        }
    }
    if let Some(rest) = t.strip_prefix("Hội thoại ").map(str::trim) {
        let looks_like_id_code = (6..=20).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
        return rest.is_empty()
            || rest.chars().all(|c| c.is_ascii_digit())
            || looks_like_id_code
            || (!tid.is_empty()
                && (tid.eq_ignore_ascii_case(rest)
                    || tid
                        .to_ascii_lowercase()
                        .starts_with(&rest.to_ascii_lowercase())
                    || clean_tid
                        .to_ascii_lowercase()
                        .starts_with(&rest.to_ascii_lowercase())));
    }
    false
}

/// Extract the stable avatar filename (e.g. `"00000000000000000000000000000001.jpg"`) from a Zalo CDN URL.
pub fn avatar_file_key(avatar: Option<&str>) -> Option<String> {
    let url = avatar?.trim();
    if url.is_empty() {
        return None;
    }
    let path = url.split('?').next()?;
    let fname = path.rsplit('/').next()?.trim();
    if fname.len() >= 12
        && (fname.ends_with(".jpg") || fname.ends_with(".png") || fname.ends_with(".webp"))
    {
        Some(fname.to_ascii_lowercase())
    } else {
        None
    }
}

/// Extract the `?time=...` expiry timestamp from a Zalo avatar URL so newer session avatars win.
pub fn avatar_url_time(avatar: Option<&str>) -> i64 {
    let Some(url) = avatar else {
        return 0;
    };
    let mut max_ts = 0i64;
    for seg in url.split(';') {
        let Some(query) = seg.split('?').nth(1) else {
            continue;
        };
        for pair in query.split('&') {
            if let Some(val) = pair.strip_prefix("time=") {
                let digits: String = val.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(ts) = digits.parse::<i64>() {
                    if ts > max_ts {
                        max_ts = ts;
                    }
                }
            }
        }
    }
    max_ts
}

/// Count how many real `http(s)://` image URLs (excluding `/default`) an avatar string contains.
pub fn avatar_http_url_count(avatar: Option<&str>) -> usize {
    let Some(raw) = avatar.map(str::trim).filter(|s| !s.is_empty()) else {
        return 0;
    };
    if let Some(rest) = raw.strip_prefix("multi:") {
        rest.split(';')
            .filter_map(|seg| seg.split_once('|').map(|(_, u)| u.trim()))
            .filter(|u| {
                (u.starts_with("http://") || u.starts_with("https://")) && !u.ends_with("/default")
            })
            .count()
    } else if (raw.starts_with("http://") || raw.starts_with("https://"))
        && !raw.ends_with("/default")
    {
        1
    } else {
        0
    }
}

/// Normalize an avatar string by extracting stable image filenames (`avatar_file_key`) so `s120`
/// vs `s160` CDN subdomains and rotating `?key=...&time=...` tokens compare equal.
pub(super) fn normalize_avatar_signature(avatar: &str) -> String {
    let raw = avatar.trim();
    if let Some(rest) = raw.strip_prefix("multi:") {
        let mut out = String::from("multi:");
        for (idx, seg) in rest.split(';').enumerate() {
            if idx > 0 {
                out.push(';');
            }
            if let Some((name, url)) = seg.split_once('|') {
                let u_trim = url.trim();
                let file_key = avatar_file_key(Some(u_trim))
                    .unwrap_or_else(|| u_trim.split('?').next().unwrap_or("").to_string());
                out.push_str(name.trim());
                out.push('|');
                out.push_str(&file_key);
            } else {
                out.push_str(seg.trim());
            }
        }
        out
    } else {
        avatar_file_key(Some(raw))
            .unwrap_or_else(|| raw.split('?').next().unwrap_or(raw).to_string())
    }
}

/// Decide whether `incoming` should replace `current` avatar without downgrading a rich
/// `multi:` composite avatar (with member photo URLs) or flipping between `s120` and `s160` URLs.
pub fn should_replace_avatar(current: Option<&str>, incoming: Option<&str>) -> bool {
    let Some(inc) = incoming.map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(cur) = current.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let cur_urls = avatar_http_url_count(Some(cur));
    let inc_urls = avatar_http_url_count(Some(inc));
    if inc_urls < cur_urls {
        return false;
    }
    if inc_urls > cur_urls {
        return true;
    }
    if cur.starts_with("multi:") && inc.starts_with("multi:") && cur_urls > 0 {
        return false;
    }
    if normalize_avatar_signature(cur) == normalize_avatar_signature(inc) {
        return false;
    }
    avatar_url_time(Some(inc)) > avatar_url_time(Some(cur))
}

/// Return `true` if two `Thread` entries represent the same underlying contact or group,
/// even if Zalo issued a new session-scoped `userId` after a QR re-login.
///
/// Two threads with distinct non-empty IDs are NEVER treated as the same contact solely
/// because their display names match (#63 — multiple Zalo contacts/groups frequently share
/// the same display name). Across different IDs, only the singleton "Cloud của tôi" thread
/// or contacts sharing the same non-default CDN avatar hash (`avatar_file_key`) and name match.
pub fn threads_represent_same_contact(a: &Thread, b: &Thread) -> bool {
    if !a.id.is_empty() && a.id == b.id {
        return true;
    }
    if a.is_group != b.is_group {
        return false;
    }
    if !a.is_group && a.name.contains("Cloud của tôi") && b.name.contains("Cloud của tôi") {
        return true;
    }
    if let (Some(ka), Some(kb)) = (
        avatar_file_key(a.avatar.as_deref()),
        avatar_file_key(b.avatar.as_deref()),
    ) {
        if !ka.contains("default") && ka == kb {
            return is_generic_thread_name(&a.name)
                || is_generic_thread_name(&b.name)
                || a.name.trim() == b.name.trim();
        }
        return false;
    }
    false
}

pub(super) fn wire_identity(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) if !value.trim().is_empty() && value != "0" => Some(value.clone()),
        Value::Number(value) => value.as_u64().filter(|id| *id > 0).map(|id| id.to_string()),
        _ => None,
    }
}

pub(super) fn wire_sender(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(value) if !value.is_empty() => Some(value.clone()),
        Value::Number(value) => value.as_u64().map(|id| id.to_string()),
        _ => None,
    }
}

pub(super) fn server_message_id(message: &ChatMessage) -> Option<String> {
    let wire_server = wire_identity(message.wire_ref.server_id.as_ref());
    let wire_client = wire_identity(message.wire_ref.client_id.as_ref());
    if message.id.starts_with("out_")
        || message.id.is_empty()
        || wire_client.as_deref() == Some(message.id.as_str())
    {
        wire_server
    } else {
        wire_identity(Some(&Value::String(message.id.clone())))
    }
}

pub(super) fn client_message_id(message: &ChatMessage) -> Option<String> {
    let wire = wire_identity(message.wire_ref.client_id.as_ref());
    if message.client_message_id.trim().is_empty() || message.client_message_id == "0" {
        wire
    } else if wire
        .as_ref()
        .is_some_and(|id| id != &message.client_message_id)
    {
        None
    } else {
        Some(message.client_message_id.clone())
    }
}

#[derive(Default)]
pub(super) struct MessageIdentityIndex {
    rows: std::collections::HashMap<(u8, String), std::collections::HashSet<usize>>,
}

impl MessageIdentityIndex {
    fn keys(message: &ChatMessage) -> Vec<(u8, String)> {
        let mut keys = Vec::with_capacity(3);
        if let Some(id) = server_message_id(message) {
            keys.push((0, id));
        } else if message.id.starts_with("out_") {
            keys.push((1, message.id.clone()));
        }
        if !message.id.starts_with("out_") {
            if let Some(id) = wire_identity(Some(&Value::String(message.id.clone()))) {
                // Old caches only retain this ID; it may have come from cliMsgId.
                keys.push((3, id));
            }
        }
        if let Some(id) = client_message_id(message) {
            keys.push((2, id));
        }
        keys
    }

    pub(super) fn insert(&mut self, message: &ChatMessage, index: usize) {
        for key in Self::keys(message) {
            self.rows.entry(key).or_default().insert(index);
        }
    }

    pub(super) fn remove(&mut self, message: &ChatMessage, index: usize) {
        for key in Self::keys(message) {
            if let Some(rows) = self.rows.get_mut(&key) {
                rows.remove(&index);
            }
        }
    }

    pub(super) fn find(&self, messages: &[ChatMessage], incoming: &ChatMessage) -> Option<usize> {
        for key in Self::keys(incoming) {
            let Some(rows) = self.rows.get(&key).filter(|rows| !rows.is_empty()) else {
                continue;
            };
            // A colliding identity is not evidence for selecting any particular row.
            if rows.len() != 1 {
                return None;
            }
            let index = *rows.iter().next()?;
            let existing = &messages[index];
            if existing.is_outgoing != incoming.is_outgoing {
                return None;
            }
            if let (Some(a), Some(b)) = (
                wire_sender(existing.wire_ref.sender.as_ref()),
                wire_sender(incoming.wire_ref.sender.as_ref()),
            ) {
                if a != b {
                    return None;
                }
            }
            let is_recall = incoming.text.trim() == "[Tin nhắn đã thu hồi]"
                || existing.text.trim() == "[Tin nhắn đã thu hồi]"
                || incoming.text.starts_with("[Đã thu hồi]")
                || existing.text.starts_with("[Đã thu hồi]");
            if key.0 != 2 {
                if key.0 == 3 && !is_recall {
                    if let (Some(a), Some(b)) = (
                        wire_identity(existing.wire_ref.server_id.as_ref()),
                        wire_identity(incoming.wire_ref.server_id.as_ref()),
                    ) {
                        if a != b {
                            return None;
                        }
                    }
                }
                return Some(index);
            }
            if is_recall {
                return Some(index);
            }
            // Client-only packets can replay before a server ID is known. A client
            // reference never collapses two distinct pending or server messages.
            let existing_server = server_message_id(existing);
            let incoming_server = server_message_id(incoming);
            let existing_local = existing.id.starts_with("out_") && existing_server.is_none();
            let incoming_local = incoming.id.starts_with("out_") && incoming_server.is_none();
            let client_only_replay = existing_server.is_none()
                && incoming_server.is_none()
                && (existing.id.is_empty() || incoming.id.is_empty());
            return (client_only_replay
                || (existing.is_outgoing
                    && ((existing_local && incoming_server.is_some())
                        || (incoming_local && existing_server.is_some()))))
            .then_some(index);
        }
        None
    }
}

pub(super) fn delivery_rank(state: crate::message_model::DeliveryState) -> u8 {
    use crate::message_model::DeliveryState;
    match state {
        DeliveryState::Unknown | DeliveryState::DeliveryUnknown => 0,
        DeliveryState::Failed => 1,
        DeliveryState::Pending => 2,
        DeliveryState::ServerAccepted => 3,
        DeliveryState::Delivered => 4,
        DeliveryState::Read => 5,
    }
}

pub(super) fn merge_delivery_state(
    existing: &mut crate::message_model::DeliveryState,
    incoming: crate::message_model::DeliveryState,
) {
    if delivery_rank(incoming) > delivery_rank(*existing) {
        *existing = incoming;
    }
}

pub(crate) fn apply_recall_merge(existing: &mut ChatMessage, incoming_text: &str) {
    let inc_trim = incoming_text.trim();
    let ex_trim = existing.text.trim();
    if existing.is_outgoing
        && (inc_trim == "[Tin nhắn đã thu hồi]"
            || inc_trim.starts_with("[Đã thu hồi]")
            || ex_trim == "[Tin nhắn đã thu hồi]"
            || ex_trim.starts_with("[Đã thu hồi]"))
    {
        existing.text = "[Tin nhắn đã thu hồi]".to_string();
        existing.kind = crate::message_model::MessageKind::Text;
        existing.link_url = None;
        existing.link_thumb = None;
        existing.photo_original_url = None;
        existing.link_title = None;
        existing.link_desc = None;
        existing.link_src = None;
        existing.sticker_id = None;
        existing.sticker_cate_id = None;
        existing.sticker_type = None;
        existing.oa_card = None;
        existing.media_group = None;
        return;
    }
    if inc_trim == "[Tin nhắn đã thu hồi]" {
        if ex_trim.is_empty() || ex_trim == "[Tin nhắn đã thu hồi]" {
            existing.text = "[Tin nhắn đã thu hồi]".to_string();
        } else if !ex_trim.starts_with("[Đã thu hồi]") {
            existing.text = format!("[Đã thu hồi] {}", existing.text);
        }
    } else if inc_trim.starts_with("[Đã thu hồi]") {
        let inc_body = inc_trim.strip_prefix("[Đã thu hồi]").unwrap_or("").trim();
        if ex_trim == "[Tin nhắn đã thu hồi]" || ex_trim.is_empty() {
            if !inc_body.is_empty() {
                existing.text = incoming_text.to_string();
            } else if ex_trim.is_empty() {
                existing.text = "[Tin nhắn đã thu hồi]".to_string();
            }
        } else if !ex_trim.starts_with("[Đã thu hồi]") {
            if !inc_body.is_empty() && ex_trim.is_empty() {
                existing.text = incoming_text.to_string();
            } else {
                existing.text = format!("[Đã thu hồi] {}", existing.text);
            }
        }
    } else if ex_trim == "[Tin nhắn đã thu hồi]" && !inc_trim.is_empty() {
        existing.text = format!("[Đã thu hồi] {incoming_text}");
    }
}

/// Merge a local send acknowledgement without replacing an existing server clock.
pub(crate) fn merge_sent_message(thread: &mut Thread, mut message: ChatMessage) {
    if message.is_outgoing
        && matches!(
            message.delivery,
            crate::message_model::DeliveryState::Unknown
                | crate::message_model::DeliveryState::DeliveryUnknown
                | crate::message_model::DeliveryState::Pending
        )
    {
        message.delivery = crate::message_model::DeliveryState::ServerAccepted;
    }
    let mut identities = MessageIdentityIndex::default();
    for (row, existing) in thread.messages.iter().enumerate() {
        identities.insert(existing, row);
    }
    if identities
        .find(&thread.messages, &message)
        .is_some_and(|row| server_message_id(&thread.messages[row]).is_some())
    {
        // The acknowledgement receipt time is not the server's message timestamp.
        message.ts = 0;
        message.time.clear();
    }
    merge_thread_into(
        thread,
        Thread {
            messages: vec![message],
            ..Default::default()
        },
        false,
    );
}

/// Update `target.name` from an incoming thread/friend entry, giving precedence to
/// contact aliases (`is_contact_name == true`) and preventing non-contact or placeholder
/// names from overwriting contact aliases or real names (#125, #126).
pub fn adopt_thread_name(target: &mut Thread, name: String, is_contact_name: bool) {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return;
    }
    if is_contact_name {
        target.name = name;
        target.presentation.contact_name = true;
        return;
    }
    if target.presentation.contact_name {
        return;
    }
    if !is_placeholder_thread_name(trimmed, &target.id)
        && (is_placeholder_thread_name(&target.name, &target.id)
            || (is_generic_thread_name(&target.name) && !is_generic_thread_name(trimmed)))
    {
        target.name = name;
    }
}

/// Merge `incoming` thread into `target`. When `incoming_id_is_authoritative` is `true`,
/// `target.id` is migrated to `incoming.id` so actions (chat/VoIP call) always target the active session's `userId`.
pub fn merge_thread_into(
    target: &mut Thread,
    incoming: Thread,
    incoming_id_is_authoritative: bool,
) {
    if incoming.presentation.posting_restricted.is_some() {
        target.presentation.posting_restricted = incoming.presentation.posting_restricted;
    }
    if incoming_id_is_authoritative && !incoming.id.is_empty() && incoming.id != "0" {
        target.id = incoming.id;
    }
    adopt_thread_name(target, incoming.name, incoming.presentation.contact_name);
    if should_replace_avatar(target.avatar.as_deref(), incoming.avatar.as_deref()) {
        target.avatar = incoming.avatar;
    }
    target.is_group = target.is_group || incoming.is_group;
    // Vanish là local-only: payload sync/poll không mang policy. Nếu thread
    // RAM chưa có mà incoming có (vd. hydrate từ DB), nhận lấy; không bao giờ
    // để merge history ghi đè/xoá policy đang bật trong RAM (#376).
    if target.vanish.as_ref().is_none_or(|v| !v.enabled())
        && incoming.vanish.as_ref().is_some_and(|v| v.enabled())
    {
        target.vanish = incoming.vanish.clone();
    }
    target.presentation.pinned = target.presentation.pinned || incoming.presentation.pinned;
    target.presentation.muted = target.presentation.muted || incoming.presentation.muted;
    target.presentation.hidden = target.presentation.hidden || incoming.presentation.hidden;
    if target.presentation.is_oa != Some(true) && incoming.presentation.is_oa.is_some() {
        target.presentation.is_oa = incoming.presentation.is_oa;
    }
    target.unread.merge_metadata(&incoming.unread);
    if let Some(ref point) = incoming.unread.last_seen_id {
        target.unread.advance_seen(point);
    }

    // Repeated text and timestamps are not identities. Keep ambiguous keys instead of
    // choosing the first candidate, especially when multiple pending sends collide.
    let mut identities = MessageIdentityIndex::default();
    for (index, message) in target.messages.iter().enumerate() {
        identities.insert(message, index);
    }

    for msg in incoming.messages {
        if msg.text == "sendBubbleMessage" {
            continue;
        }
        let found = identities.find(&target.messages, &msg);
        if let Some(idx) = found {
            let existing_msg = &mut target.messages[idx];
            identities.remove(existing_msg, idx);
            existing_msg.merge_reaction_metadata(&msg);
            merge_delivery_state(&mut existing_msg.delivery, msg.delivery);
            merge_reply_metadata(existing_msg, &msg);
            if existing_msg.id.starts_with("out_")
                && !msg.id.is_empty()
                && !msg.id.starts_with("out_")
            {
                existing_msg.id = msg.id.clone();
            }
            let is_undo_msg = msg.text.trim() == "[Tin nhắn đã thu hồi]";
            if msg.ts > 0 && existing_msg.ts != msg.ts && (!is_undo_msg || existing_msg.ts == 0) {
                existing_msg.ts = msg.ts;
                existing_msg.time = msg.time;
            }
            apply_recall_merge(existing_msg, &msg.text);
            // Anti-recall: Retain sticker, link_url, link_thumb so user can still view recalled photos & media!
            if existing_msg.sticker_id.is_none() && msg.sticker_id.is_some() {
                existing_msg.sticker_id = msg.sticker_id;
                existing_msg.sticker_cate_id = msg.sticker_cate_id;
                existing_msg.sticker_type = msg.sticker_type;
            }
            if existing_msg.link_url.is_none() && msg.link_url.is_some() {
                existing_msg.link_url = msg.link_url;
                existing_msg.link_title = msg.link_title;
                existing_msg.link_desc = msg.link_desc;
                existing_msg.link_thumb = msg.link_thumb;
                existing_msg.link_src = msg.link_src;
                if !msg.text.is_empty()
                    && !existing_msg.text.starts_with("[Đã thu hồi]")
                    && existing_msg.text.trim() != "[Tin nhắn đã thu hồi]"
                {
                    existing_msg.text = msg.text;
                }
            }
            if existing_msg.kind == crate::message_model::MessageKind::Text
                && msg.kind != crate::message_model::MessageKind::Text
                && msg.kind != crate::message_model::MessageKind::Recall
            {
                existing_msg.kind = msg.kind;
            }
            if existing_msg.history_source.is_none() && msg.history_source.is_some() {
                existing_msg.history_source = msg.history_source;
            }
            if existing_msg.reactions.is_empty() && !msg.reactions.is_empty() {
                existing_msg.reactions = msg.reactions;
            }
            existing_msg.is_pinned = existing_msg.is_pinned || msg.is_pinned;
            existing_msg.is_starred = existing_msg.is_starred || msg.is_starred;
            identities.insert(existing_msg, idx);
        } else {
            let idx = target.messages.len();
            identities.insert(&msg, idx);
            target.messages.push(msg);
        }
    }

    target.messages.retain(|m| m.text != "sendBubbleMessage");
    target.messages.sort_by_key(|m| m.ts);

    let mut latest_incoming_ts = 0i64;
    for m in target.messages.iter() {
        if !m.is_outgoing && m.ts > latest_incoming_ts {
            latest_incoming_ts = m.ts;
        }
    }
    if latest_incoming_ts > 0 {
        for m in target.messages.iter_mut() {
            if m.is_outgoing && m.ts > 0 && m.ts <= latest_incoming_ts {
                m.delivery = crate::message_model::DeliveryState::Read;
            }
        }
    }

    repair_thread_quote_replies(&mut target.messages);
    if let Some(newest) = target.messages.last() {
        if !newest.text.is_empty() {
            target.preview = newest.text.replace('\n', " ");
            target.time = newest.time.clone();
        }
    } else if !incoming.preview.is_empty() && target.preview.is_empty() {
        target.preview = incoming.preview;
        if !incoming.time.is_empty() {
            target.time = incoming.time;
        }
    } else if target.time.is_empty() && !incoming.time.is_empty() {
        target.time = incoming.time;
    }
}

/// Deduplicate `threads` in-place, merging entries that represent the same contact/group
/// (by `id`, avatar hash, or non-generic display name) and preserving the authoritative/newer `id`.
pub fn deduplicate_threads(
    threads: &mut Vec<Thread>,
    authoritative_ids: Option<&std::collections::HashSet<String>>,
) {
    let mut merged: Vec<Thread> = Vec::with_capacity(threads.len());
    for mut t in threads.drain(..) {
        if t.id.is_empty() || t.id == "0" {
            continue;
        }
        t.messages.retain(|m| m.text != "sendBubbleMessage");
        if let Some(newest) = t.messages.last() {
            if !newest.text.is_empty() && (t.preview.is_empty() || t.preview == "sendBubbleMessage")
            {
                t.preview = newest.text.replace('\n', " ");
                t.time = newest.time.clone();
            }
        }
        if let Some(existing) = merged.iter_mut().find(|e| {
            if e.id == t.id {
                return true;
            }
            if let Some(auth) = authoritative_ids {
                if auth.contains(&e.id) && auth.contains(&t.id) {
                    return false;
                }
            }
            threads_represent_same_contact(e, &t)
        }) {
            let incoming_auth = if let Some(auth) = authoritative_ids {
                auth.contains(&t.id) && !auth.contains(&existing.id)
            } else {
                // In cache order, later entries or entries with newer avatar URL timestamps come from newer sessions
                let t_time = avatar_url_time(t.avatar.as_deref());
                let e_time = avatar_url_time(existing.avatar.as_deref());
                if t_time != e_time {
                    t_time > e_time
                } else {
                    true
                }
            };
            merge_thread_into(existing, t, incoming_auth);
        } else {
            merged.push(t);
        }
    }
    let cloud_msg_ids: std::collections::HashSet<String> = merged
        .iter()
        .filter(|t| t.name.contains("Cloud của tôi"))
        .flat_map(|t| t.messages.iter())
        .filter_map(|m| {
            if !m.id.is_empty() && !m.id.starts_with("out_") && !m.id.starts_with("local_") {
                Some(m.id.clone())
            } else {
                None
            }
        })
        .collect();
    if !cloud_msg_ids.is_empty() {
        for t in merged.iter_mut() {
            if !t.name.contains("Cloud của tôi") {
                let before = t.messages.len();
                t.messages.retain(|m| !cloud_msg_ids.contains(&m.id));
                if t.messages.len() != before {
                    if let Some(newest) = t.messages.last() {
                        t.preview = newest.text.replace('\n', " ");
                        t.time = newest.time.clone();
                    } else {
                        t.preview.clear();
                        t.time.clear();
                    }
                }
            }
        }
    }
    for t in merged.iter_mut() {
        repair_thread_quote_replies(&mut t.messages);
    }
    *threads = merged;
}

pub(super) fn active_uin_from_session() -> Option<String> {
    if let Ok(text) = std::fs::read_to_string("session.json") {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(uin) = val.pointer("/login/uin").and_then(|v| v.as_str()) {
                if !uin.is_empty() {
                    return Some(uin.to_string());
                }
            }
        }
    }
    None
}

pub(super) fn active_uin_resolved() -> Option<String> {
    let mem_uin = crate::account_manager::active_uin();
    if crate::account_manager::is_safe_uin(&mem_uin) {
        return Some(mem_uin);
    }
    active_uin_from_session().filter(|u| crate::account_manager::is_safe_uin(u))
}

/// Load locally cached conversations scoped strictly to `uin` (`accounts/<uin>_threads.json`),
/// falling back to legacy `threads_cache.json` ONLY when `uin` is empty/unassigned.
pub fn load_threads_cache_for(uin: &str) -> Vec<Thread> {
    if crate::account_manager::is_safe_uin(uin) {
        let acc_path = crate::account_manager::threads_snapshot_path(uin);
        if let Ok(text) = std::fs::read_to_string(&acc_path) {
            if let Ok(mut threads) = serde_json::from_str::<Vec<Thread>>(&text) {
                deduplicate_threads(&mut threads, None);
                repair_poll_notices(&mut threads);
                return threads;
            }
        }
        return Vec::new();
    }
    if std::path::Path::new("session.json").exists() {
        if let Ok(text) = std::fs::read_to_string("threads_cache.json") {
            if let Ok(mut threads) = serde_json::from_str::<Vec<Thread>>(&text) {
                deduplicate_threads(&mut threads, None);
                repair_poll_notices(&mut threads);
                return threads;
            }
        }
    }
    Vec::new()
}

/// Notice text for a `group.poll` event, from the localized template Zalo sends in
/// `content.params.msg.vi` (`%1$s` = member name, `%2$s` = poll question). Without a
/// template it falls back to a generic Vietnamese line. `None` if params are unreadable.
pub(crate) fn poll_notice_text(content: &Value, actor: &str) -> Option<String> {
    let parse_json = |v: &Value| -> Option<Value> {
        match v {
            Value::String(s) if s.trim_start().starts_with('{') => serde_json::from_str(s).ok(),
            Value::Object(_) => Some(v.clone()),
            _ => None,
        }
    };
    let params = parse_json(content)?.get("params").and_then(parse_json)?;
    let name = params
        .get("dName")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(actor)
        .trim();
    let name = if name.is_empty() {
        "Thành viên"
    } else {
        name
    };
    let question = params
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let template = params
        .get("msg")
        .and_then(|m| m.get("vi"))
        .and_then(Value::as_str)
        .filter(|t| t.contains("%1$s"));
    Some(match template {
        Some(t) => t.replace("%1$s", name).replace("%2$s", question),
        None if question.is_empty() => format!("{name} đã cập nhật một cuộc bình chọn"),
        None => format!("{name} đã cập nhật cuộc bình chọn: {question}"),
    })
}

/// Cached threads saved before poll events were parsed hold them as "[Hình ảnh]" text.
/// Rebuild the notice from the raw wire content kept in `wire_ref`.
pub(super) fn repair_poll_notices(threads: &mut [Thread]) {
    for msg in threads.iter_mut().flat_map(|t| t.messages.iter_mut()) {
        let is_poll =
            msg.wire_ref.original_type.as_ref().and_then(Value::as_str) == Some("group.poll");
        if !is_poll {
            continue;
        }
        let actor = msg
            .wire_ref
            .fields
            .get("dName")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if let Some(notice) = msg
            .wire_ref
            .fields
            .get("content")
            .and_then(|c| poll_notice_text(c, &actor))
        {
            msg.text = notice;
            msg.kind = crate::message_model::MessageKind::System;
        }
    }
}

/// Load locally cached conversations and message history scoped to active account.
pub fn load_threads_cache() -> Vec<Thread> {
    if let Some(uin) = active_uin_resolved() {
        return load_threads_cache_for(&uin);
    }
    if std::path::Path::new("session.json").exists() {
        return load_threads_cache_for("");
    }
    Vec::new()
}

/// Persist thread-list snapshot strictly to `accounts/<uin>_threads.json` when `uin` is known
/// (never touching a shared `threads_cache.json` across accounts).
pub fn save_threads_cache_for(uin: &str, threads: &[Thread]) {
    let keep = crate::store::MessageStore::PRELOAD_MSGS;
    let slim: Vec<Thread> = threads
        .iter()
        .map(|t| Thread {
            presentation: t.presentation.clone(),
            unread: t.unread.clone(),
            id: t.id.clone(),
            name: t.name.clone(),
            preview: t.preview.clone(),
            time: t.time.clone(),
            avatar: t.avatar.clone(),
            is_group: t.is_group,
            messages: t.messages[t.messages.len().saturating_sub(keep)..].to_vec(),
            vanish: t.vanish.clone(),
        })
        .collect();
    if let Ok(text) = serde_json::to_string(&slim) {
        if crate::account_manager::is_safe_uin(uin) {
            let _ = std::fs::create_dir_all("accounts");
            let path = crate::account_manager::threads_snapshot_path(uin);
            let _ = crate::data_dir::write_private_atomic(&path, text.as_bytes());
            let _ = std::fs::remove_file("threads_cache.json");
        } else {
            let _ = std::fs::write("threads_cache.json", &text);
        }
    }
}

/// Snapshot of the thread list for an instant first paint. Only the newest
/// `PRELOAD_MSGS` messages per thread are kept: full history lives in SQLite, and
/// rewriting every message as pretty JSON on each change cost more than the SQLite write.
pub fn save_threads_cache(threads: &[Thread]) {
    let uin = active_uin_resolved().unwrap_or_default();
    save_threads_cache_for(&uin, threads);
}

/// `/api/social/friend/getfriends` — the friend list.
///
/// Uses `s.domains.friend` (defaulting to `tt-friend-wpa.chat.zalo.me`), falling back
/// to `s.domains.profile` only if `domains.friend` is empty.
pub async fn get_friends(s: &Session) -> Result<Vec<Thread>> {
    if s.login.is_none() {
        anyhow::bail!("chưa đăng nhập");
    }
    let body = obj(&[
        ("incInvalid", json!(1)),
        ("page", json!(1)),
        ("count", json!(20000)),
        ("avatar_size", json!(160)),
        ("actiontime", json!(0)),
        ("imei", json!(s.imei)),
    ]);
    let params = match s.encoded_params(&body) {
        Ok(p) => format!("params={p}"),
        Err(e) => {
            crate::logger::log_error("chat::get_friends::encoded_params", &e.to_string());
            eprintln!("! get_friends: no session key for encoded_params ({e}), falling back to plain_params");
            Session::plain_params(&body)
        }
    };
    let path_and_query = format!(
        "/api/social/friend/getfriends?{}{}",
        s.common_params(),
        if params.is_empty() {
            String::new()
        } else {
            format!("&{params}")
        }
    );
    let raw = s
        .get_endpoint("friend", &path_and_query)
        .await
        .map_err(|e| e.context("không tải được danh sách bạn bè"))?;
    let resp = s.maybe_decrypt(raw, s.session_key_bytes()).await;
    let data_root = resp.get("data").unwrap_or(&resp);
    let mut threads: Vec<Thread> = match data_root {
        Value::Array(items) => items.iter().filter_map(parse_thread).collect(),
        Value::Object(o) if o.contains_key("friends") => o["friends"]
            .as_array()
            .map(|a| a.iter().filter_map(parse_thread).collect())
            .unwrap_or_default(),
        Value::Object(o) if o.get("data").and_then(Value::as_array).is_some() => o["data"]
            .as_array()
            .map(|a| a.iter().filter_map(parse_thread).collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    // If Cloud của tôi (send2me) is available, place it at the top
    if let Some(li) = &s.login {
        if !li.send2me_id.is_empty() && !threads.iter().any(|t| t.id == li.send2me_id) {
            threads.insert(
                0,
                Thread {
                    presentation: Default::default(),
                    unread: Default::default(),
                    id: li.send2me_id.clone(),
                    name: "Cloud của tôi (Lưu trữ)".into(),
                    preview: "".into(),
                    time: crate::ui::clock(),
                    avatar: None,
                    is_group: false,
                    messages: Vec::new(),
                    vanish: None,
                },
            );
        }
    }

    // Hydrate with locally persisted history from SQLite scoped to this account
    let uin = s.login.as_ref().map(|l| l.uin.as_str()).unwrap_or_default();
    let db_path = crate::store::db_path_for_account(uin);
    crate::store::load_history_into_threads(
        &db_path,
        &mut threads,
        crate::store::MessageStore::PRELOAD_MSGS,
    );

    // Merge user groups (`getlg/v4` + `getmg-v2`) into threads list, upgrading any placeholder group names
    if let Ok(mut groups) = get_groups(s).await {
        for g in groups.drain(..) {
            if let Some(existing) = threads.iter_mut().find(|t| t.id == g.id) {
                merge_thread_into(existing, g, true);
            } else {
                threads.push(g);
            }
        }
    }

    resolve_thread_names(s, &mut threads).await;

    Ok(threads)
}

/// Detect Official Account / System account status from Zalo wire profile (`type >= 1` or object `oaInfo`).
pub fn profile_is_oa(v: &Value) -> Option<bool> {
    if let Some(ty) = v.get("type").and_then(|val| match val {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }) {
        return Some(ty >= 1);
    }
    if v.get("oaInfo").is_some_and(Value::is_object) {
        return Some(true);
    }
    None
}

pub(super) fn parse_thread(v: &Value) -> Option<Thread> {
    let id = pick_str(
        v,
        &["userId", "uid", "id", "friendId", "globalId", "groupId"],
    )?;
    let picked_name = pick_str(v, &["displayName", "zaloName", "display_name", "name"])
        .or_else(|| {
            v.get("profile_displayName")
                .or_else(|| v.get("profile").and_then(|p| p.get("displayName")))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|s| !s.trim().is_empty());
    let contact_name = picked_name.is_some();
    let name = picked_name.unwrap_or_else(|| id.clone());
    let avatar = pick_str(v, &["avatar", "avt", "profile_avatar"]);
    let is_group = is_group_flag(v);
    let is_oa = if !is_group { profile_is_oa(v) } else { None };
    let time = v
        .get("lastActionTime")
        .and_then(|val| match val {
            Value::Number(n) => n.as_i64(),
            Value::String(s) => s.parse::<i64>().ok(),
            _ => None,
        })
        .map(crate::clock::message_time)
        .unwrap_or_default();

    Some(Thread {
        presentation: SidebarPresentation {
            contact_name,
            is_oa,
            ..Default::default()
        },
        unread: Default::default(),
        id,
        name,
        preview: String::new(),
        time,
        avatar,
        is_group,
        messages: Vec::new(),
        vanish: None,
    })
}

pub(crate) fn pick_str(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        match v.get(*k) {
            Some(Value::String(s)) if !s.trim().is_empty() => return Some(s.clone()),
            Some(Value::Number(n)) => return Some(n.to_string()),
            _ => {}
        }
    }
    None
}

/// Allocate a millisecond-shaped request ID once per send, including simultaneous sends.
pub(crate) fn next_client_message_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_ID: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0);
    let mut previous = LAST_ID.load(Ordering::Relaxed);
    let mut next_id = now.max(previous.saturating_add(1));
    loop {
        match LAST_ID.compare_exchange_weak(previous, next_id, Ordering::Relaxed, Ordering::Relaxed)
        {
            Ok(_) => return next_id,
            Err(actual) => {
                previous = actual;
                next_id = now.max(previous.saturating_add(1));
            }
        }
    }
}
