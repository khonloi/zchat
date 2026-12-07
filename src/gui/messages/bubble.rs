use super::cards::*;
use super::markdown::*;
use super::*;

/// Detect primary double-click on a bubble without nesting `egui::Context` locks.
pub(in crate::gui) fn check_bubble_double_click_reply(
    ui: &egui::Ui,
    bubble_rect: Rect,
    has_interactive_card: bool,
    vanished: bool,
) -> bool {
    if has_interactive_card || vanished {
        return false;
    }
    let (dbl_reply_enabled, modal_open) = ui.ctx().data(|d| {
        (
            d.get_temp::<bool>(Id::new("pref_double_click_to_reply"))
                .unwrap_or(true),
            d.get_temp::<bool>(Id::new("chat_overlay_modal_open"))
                .unwrap_or(false),
        )
    });
    if !dbl_reply_enabled || modal_open {
        return false;
    }
    let (dbl_clicked, interact_pos) = ui.input(|i| {
        (
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary),
            i.pointer.interact_pos(),
        )
    });
    if !dbl_clicked {
        return false;
    }
    let Some(pos) = interact_pos else {
        return false;
    };
    if !bubble_rect.contains(pos) {
        return false;
    }
    ui.ctx()
        .layer_id_at(pos)
        .is_none_or(|layer| layer == ui.layer_id())
}

#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_chat_bubble(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    prev_same_sender: bool,
    next_same_sender: bool,
    is_latest_outgoing: bool,
    is_group: bool,
    thread_name: &str,
    sender_avatar: Option<&str>,
    pal: &ThemePalette,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
    emoji_textures: &HashMap<String, TextureHandle>,
    idx: usize,
    album: &[(usize, &ChatMessage)],
    quoted_target: Option<&ChatMessage>,
    vanish_remain: Option<i64>,
    pending_translate: bool,
    preview: Option<&str>,
    preview_loading: bool,
    preview_error: Option<&str>,
    md: MdOptions,
) -> Option<BubbleAction> {
    let avail_w = (ui.available_width() - 8.0).max(140.0);
    let max_bubble_width = (avail_w * 0.72).clamp(140.0, 520.0).min(avail_w);
    let max_text_width = (max_bubble_width - 24.0).max(90.0);
    // Tin đã biến mất: vô hiệu mọi media/link card — chỉ render text hệ thống.
    let vanished = msg.text.trim() == crate::chat::VANISH_EXPIRED_TEXT;
    let recalled_plain = msg.text.trim() == "[Tin nhắn đã thu hồi]"
        || (msg.is_outgoing && msg.text.trim().starts_with("[Đã thu hồi]"));
    let is_anti_recalled_msg = !msg.is_outgoing && msg.text.trim().starts_with("[Đã thu hồi]");
    let suppress_cards = vanished || recalled_plain;
    let has_sticker = !suppress_cards && is_sticker_message(msg).is_some();
    let call_card_opt = if suppress_cards {
        None
    } else {
        extract_call_card_view(msg)
    };
    let is_call_card = call_card_opt.is_some();
    let is_photo_card =
        !suppress_cards && !has_sticker && !is_call_card && is_zalo_photo_message(msg);
    let is_file_card =
        !suppress_cards && !has_sticker && !is_call_card && is_zalo_file_or_video_message(msg);
    let oa_card_opt =
        if suppress_cards || has_sticker || is_call_card || is_photo_card || is_file_card {
            None
        } else {
            extract_oa_card_view(msg)
        };
    let is_oa_card = oa_card_opt.is_some();
    let link_view_opt = if suppress_cards
        || has_sticker
        || is_call_card
        || is_photo_card
        || is_file_card
        || is_oa_card
    {
        None
    } else {
        extract_message_link_view(msg)
    };
    let has_link_card = link_view_opt.is_some();
    let has_interactive_card =
        is_call_card || is_oa_card || has_link_card || is_photo_card || is_file_card;

    let show_timestamp = !msg.time.is_empty()
        && (!next_same_sender
            || is_latest_outgoing
            || has_interactive_card
            || !msg.reactions.is_empty()
            || msg.is_starred);

    let quote_view = resolve_quote_view(msg, quoted_target);
    let quote_w = if let Some(ref qv) = quote_view {
        let has_thumb_tex = quote_active_thumb_key(qv, failed_stickers).is_some_and(|(tkey, _)| {
            sticker_textures
                .get(&tkey)
                .is_some_and(|tex| tex.size()[0] > 2 && tex.size()[1] > 2)
        });
        let thumb_extra = if has_thumb_tex || qv.is_media_quote {
            42.0_f32
        } else {
            0.0_f32
        };
        let q_body_w = ui.fonts(|f| {
            f.layout(
                truncate_chars(&qv.text, 80).into_owned(),
                FontId::proportional(12.0),
                Color32::WHITE,
                (max_text_width - 28.0 - thumb_extra).max(60.0),
            )
            .size()
            .x
        });
        let who = msg
            .reply_to_sender
            .as_deref()
            .filter(|sn| !sn.is_empty() && !sn.chars().all(|c| c.is_ascii_digit()))
            .unwrap_or("Tin nhắn trích dẫn");
        let q_who_w = ui.fonts(|f| {
            f.layout_no_wrap(who.to_string(), FontId::proportional(11.5), Color32::WHITE)
                .size()
                .x
        });
        (q_body_w.max(q_who_w) + 30.0 + thumb_extra).min(max_text_width)
    } else {
        0.0_f32
    };

    let photo_caption = if is_photo_card {
        extract_photo_user_caption(msg)
    } else {
        None
    };
    let has_photo_caption = photo_caption.is_some();
    let is_frameless_photo = is_photo_card
        && !has_photo_caption
        && !is_anti_recalled_msg
        && quote_view.is_none()
        && (msg.is_outgoing || !is_group);

    let sender_is_name = !msg.sender.is_empty()
        && msg.sender != "0"
        && !msg.sender.chars().all(|c| c.is_ascii_digit());
    let show_group_sender = !msg.is_outgoing && !prev_same_sender && is_group && sender_is_name;

    // Pre-measure exact content width for both outgoing and incoming bubbles so every bubble,
    // photo, and call card hugs its content tightly without horizontal overflow or inner/outer frame mismatch.
    let anti_recall_min_w = if is_anti_recalled_msg {
        160.0_f32
    } else {
        0.0_f32
    };
    let content_width = (if has_sticker {
        116.0_f32
    } else if is_call_card {
        max_text_width.min(256.0)
    } else if let Some(oa_card) = &oa_card_opt {
        compute_oa_card_width(
            max_text_width,
            oa_card_has_banner(oa_card),
            !oa_card.items.is_empty(),
        )
    } else if is_photo_card && album.len() >= 2 {
        album_rendered_width(album.len(), max_text_width)
    } else if is_photo_card {
        let thumb_u = photo_effective_url(msg, failed_stickers).unwrap_or("");
        let tkey = crate::gui::thumb_cache_key(thumb_u);
        let photo_w = if let Some(tex) = sticker_textures.get(&tkey) {
            crate::gui::mark_texture_used(&tkey);
            let [tw, th] = tex.size();
            if tw <= 2 || th <= 2 {
                max_text_width.min(260.0).max(110.0_f32.min(max_text_width))
            } else {
                let src = media_source_size(msg, Some([tw, th])).unwrap_or(Vec2::splat(1.0));
                photo_display_size(src, max_text_width).x
            }
        } else if let Some(src) = media_source_size(msg, None) {
            photo_display_size(src, max_text_width).x
        } else {
            photo_placeholder_width(max_text_width)
        };
        if let Some(cap_str) = photo_caption {
            let cap_w = ui.fonts(|f| {
                f.layout(
                    cap_str.to_string(),
                    FontId::proportional(14.2),
                    Color32::WHITE,
                    max_text_width,
                )
                .size()
                .x
            });
            photo_w.max(cap_w + 4.0).min(max_text_width).ceil()
        } else {
            photo_w
        }
    } else if is_file_card || has_link_card {
        let att_kind = classify_attachment(msg);
        let is_visual_att = matches!(
            att_kind,
            Some(AttachmentKind::Video) | Some(AttachmentKind::Image)
        );
        let video_thumb_dim = if is_visual_att {
            let thumb_url = msg
                .link_thumb
                .as_deref()
                .filter(|u| {
                    !u.is_empty()
                        && (u.starts_with("http://") || u.starts_with("https://"))
                        && !u.to_ascii_lowercase().contains("/renewmedia")
                })
                .or_else(|| {
                    msg.link_url.as_deref().filter(|u| {
                        !u.is_empty()
                            && !u.to_ascii_lowercase().contains("/renewmedia")
                            && (att_kind == Some(AttachmentKind::Image)
                                || crate::chat::is_zalo_photo_cdn_url(u))
                    })
                });
            let key = thumb_url.map(crate::gui::thumb_cache_key).or_else(|| {
                msg.link_url
                    .as_deref()
                    .filter(|u| !u.is_empty())
                    .map(video_thumb_key)
            });
            let tex_size = key
                .as_ref()
                .and_then(|k| sticker_textures.get(k))
                .map(|t| t.size());
            if let Some(ref k) = key {
                if tex_size.is_some() {
                    crate::gui::mark_texture_used(k);
                }
            }
            let failed = key
                .as_ref()
                .is_some_and(|k| failed_stickers.contains_key(k));
            if att_kind == Some(AttachmentKind::Image) {
                let loaded = tex_size.is_some_and(|[tw, th]| tw > 2 && th > 2);
                let loading = key.is_some() && tex_size.is_none() && !failed;
                (loaded || loading).then(|| image_file_preview_size(max_text_width))
            } else if key.is_none()
                || (tex_size.is_none() && failed)
                || tex_size.is_some_and(|[tw, th]| tw <= 2 || th <= 2)
            {
                None
            } else {
                media_source_size(msg, tex_size).map(|src| {
                    compute_video_thumb_size(src.x as usize, src.y as usize, max_text_width)
                })
            }
        } else {
            None
        };
        if let Some((vw, _)) = video_thumb_dim {
            let min_att_w = if att_kind == Some(AttachmentKind::Image) {
                212.0_f32
            } else {
                0.0_f32
            };
            vw.max(min_att_w).min(max_text_width)
        } else {
            let has_thumb_box = msg
                .link_thumb
                .as_deref()
                .filter(|u| !u.is_empty())
                .map(|u| {
                    let key = crate::gui::thumb_cache_key(u);
                    let is_remote = u.starts_with("http://") || u.starts_with("https://");
                    sticker_textures.contains_key(&key)
                        || (is_remote && !failed_stickers.contains_key(&key))
                })
                .unwrap_or(false);
            if has_thumb_box {
                max_text_width.min(260.0)
            } else {
                let (cap, url, dom) = link_view_opt.clone().unwrap_or_default();
                let title = msg
                    .link_title
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| {
                        if !url.is_empty() {
                            &url
                        } else {
                            msg.text.trim()
                        }
                    });
                let desc = msg.link_desc.as_deref().unwrap_or("");
                let measure = |s: &str, sz: f32| -> f32 {
                    if s.is_empty() {
                        0.0
                    } else {
                        ui.fonts(|f| {
                            f.layout(
                                truncate_chars(s, 110).into_owned(),
                                FontId::proportional(sz),
                                Color32::WHITE,
                                max_text_width.min(340.0),
                            )
                            .size()
                            .x
                        })
                    }
                };
                let w = if is_file_card {
                    (measure(title, 13.5) + 58.0).max(180.0)
                } else {
                    measure(title, 13.8)
                        .max(measure(&cap, 13.8))
                        .max(measure(desc, 12.3))
                        .max(measure(&dom, 12.6))
                        + 8.0
                };
                let max_w = if is_file_card {
                    max_text_width.min(380.0)
                } else {
                    max_text_width.min(360.0)
                };
                let safe_max_w = max_w.max(0.0);
                let preferred_min = if is_file_card { 280.0_f32 } else { 160.0_f32 };
                let min_card_w = preferred_min.min(safe_max_w);
                w.clamp(min_card_w, safe_max_w.max(min_card_w))
                    .min(max_text_width.max(0.0))
                    .ceil()
            }
        }
    } else {
        let measure_sz = FONT_BODY;
        let text_w = if recalled_plain {
            let label = format!("{} Tin nhắn đã được thu hồi", lucide::BAN);
            cached_markdown_width_px(ui, &label, measure_sz, max_text_width)
        } else if let Some(stripped) = msg.text.strip_prefix("[Đã thu hồi] ") {
            cached_markdown_width_px(ui, stripped, measure_sz, max_text_width)
        } else {
            cached_markdown_width_px(ui, &msg.text, measure_sz, max_text_width)
        };
        let sender_w = if show_group_sender {
            ui.fonts(|f| {
                f.layout_no_wrap(
                    truncate_chars(&msg.sender, 22).into_owned(),
                    FontId::proportional(12.0),
                    Color32::WHITE,
                )
                .size()
                .x
            }) + 8.0
        } else {
            0.0_f32
        };
        let marks_w = if !msg.reactions.is_empty() || msg.is_starred {
            78.0_f32
        } else {
            0.0_f32
        };
        let ts_min_w = if show_timestamp && is_latest_outgoing && msg.is_outgoing {
            96.0_f32
        } else {
            44.0_f32
        };
        text_w
            .max(quote_w)
            .max(sender_w)
            .max(marks_w)
            .max(ts_min_w)
            .min(max_text_width)
            .ceil()
            + 4.0
    })
    .max(anti_recall_min_w)
    .max(quote_w)
    .min(max_text_width);

    let h_margin = if has_sticker || is_frameless_photo {
        2.0_f32
    } else {
        12.0_f32
    };
    let v_margin = if has_sticker || is_frameless_photo {
        2.0_f32
    } else {
        10.0_f32
    };
    let total_bubble_w = content_width + h_margin * 2.0;

    if msg.is_outgoing {
        let out_resp = ui.vertical(|ui| {
            let row_resp = ui.horizontal(|ui| {
                // Zero horizontal spacing before the bubble so `left_pad + total_bubble_w`
                // never ratchets `ScrollArea` wider across frames.
                ui.spacing_mut().item_spacing.x = 0.0;
                let left_pad = (ui.available_width() - total_bubble_w - 4.0).max(0.0);
                if left_pad > 0.0 {
                    ui.add_space(left_pad);
                }

                let fill = if has_sticker || is_frameless_photo {
                    Color32::TRANSPARENT
                } else if let Some(card) = &call_card_opt {
                    if card.is_missed_or_failed {
                        pal.soft_tint(pal.danger)
                    } else {
                        pal.bg_elevated
                    }
                } else {
                    pal.bubble_out_bg
                };
                let stroke = if has_sticker || is_frameless_photo {
                    Stroke::NONE
                } else if is_anti_recalled_msg {
                    Stroke::new(1.2_f32, pal.warning)
                } else if let Some(card) = &call_card_opt {
                    let border_col = if card.is_missed_or_failed {
                        pal.soft_stroke(pal.danger)
                    } else {
                        pal.soft_stroke(pal.accent_online)
                    };
                    Stroke::new(1.2_f32, border_col)
                } else if !pal.is_dark {
                    Stroke::new(1.0_f32, pal.bubble_out_border)
                } else {
                    Stroke::NONE
                };
                let rounding = if has_sticker || is_frameless_photo {
                    Rounding::same(RADIUS_LG)
                } else {
                    crate::gui::components::grouped_bubble_rounding(
                        true,
                        prev_same_sender,
                        next_same_sender,
                    )
                };

                let mut card_action = None;
                let mut quote_action = None;
                let mut reaction_action = None;
                let fr = egui::Frame::none()
                    .fill(fill)
                    .stroke(stroke)
                    .rounding(rounding)
                    .inner_margin(Margin::symmetric(h_margin, v_margin))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = ui.ctx().style().spacing.item_spacing;
                        ui.set_min_width(content_width);
                        ui.set_max_width(content_width);
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            quote_action = render_quote_block_with_media_resolved(
                                ui,
                                msg,
                                quote_view.as_ref(),
                                pal,
                                true,
                                content_width,
                                Some(sticker_textures),
                                Some(loading_stickers),
                                Some(failed_stickers),
                            );
                            if let Some(card) = &call_card_opt {
                                card_action = render_call_card_widget(ui, card, pal, content_width);
                            } else if !render_sticker_widget(
                                ui,
                                msg,
                                sticker_textures,
                                loading_stickers,
                                failed_stickers,
                            ) {
                                card_action = render_message_body(
                                    ui,
                                    msg,
                                    thread_name,
                                    pal,
                                    true,
                                    content_width,
                                    sticker_textures,
                                    loading_stickers,
                                    emoji_textures,
                                    album,
                                    failed_stickers,
                                    preview,
                                    preview_loading,
                                    preview_error,
                                    md,
                                );
                            }
                            render_translation(ui, msg, pal);
                            let is_pending_or_failed = matches!(
                                msg.delivery,
                                crate::message_model::DeliveryState::Pending
                                    | crate::message_model::DeliveryState::Failed
                            );
                            let show_ts_row = (show_timestamp || is_pending_or_failed)
                                && !has_sticker
                                && !is_frameless_photo;
                            let has_react_chip = msg.is_starred
                                || !msg.reactions.is_empty()
                                || !msg.reaction_summaries.is_empty();
                            if show_ts_row {
                                ui.add_space(if has_interactive_card { 6.0 } else { 3.0 });
                                let (status_str, status_col) = match msg.delivery {
                                    crate::message_model::DeliveryState::Pending => (
                                        format!("{} · Đang gửi…", msg.time),
                                        pal.text_muted,
                                    ),
                                    crate::message_model::DeliveryState::Failed => (
                                        format!("{} · Lỗi gửi", msg.time),
                                        pal.danger_text,
                                    ),
                                    crate::message_model::DeliveryState::Read if is_latest_outgoing => {
                                        (format!("{} · Đã xem", msg.time), pal.link_text)
                                    }
                                    _ if is_latest_outgoing => {
                                        (format!("{} · Đã nhận", msg.time), pal.bubble_out_meta)
                                    }
                                    _ => (msg.time.clone(), pal.bubble_out_meta),
                                };
                                let status_str = if msg.edited {
                                    format!("{status_str} · (đã sửa)")
                                } else {
                                    status_str
                                };
                                ui.horizontal(|ui| {
                                    let status_resp = ui.label(
                                        RichText::new(status_str).size(FONT_XS).color(status_col),
                                    );
                                    if msg.edited {
                                        status_resp.on_hover_text(
                                            "Tin này đã được sửa (thu hồi + gửi lại). Mở menu chuột phải → Xem lịch sử sửa.",
                                        );
                                    }
                                    if has_react_chip {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if let Some(act) =
                                                render_reactions(ui, msg, pal, emoji_textures)
                                            {
                                                reaction_action = Some(act);
                                            }
                                        });
                                    }
                                });
                            } else if has_react_chip {
                                ui.add_space(2.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if let Some(act) = render_reactions(ui, msg, pal, emoji_textures)
                                    {
                                        reaction_action = Some(act);
                                    }
                                });
                            }
                            if !vanished {
                                if let Some(badge) = vanish_badge_label(vanish_remain) {
                                    if show_timestamp && !has_sticker && !is_frameless_photo {
                                        ui.add_space(1.0);
                                    }
                                    ui.label(
                                        RichText::new(badge).size(10.5).color(pal.text_muted).italics(),
                                    );
                                }
                            }
                        });
                    });
                if check_bubble_double_click_reply(
                    ui,
                    fr.response.rect,
                    has_interactive_card,
                    vanished,
                ) {
                    return Some(BubbleAction::Reply);
                }
                let hover_action = if !vanished && album.len() < 2 {
                    render_hover_reaction_bar(
                        ui,
                        fr.response.rect,
                        msg,
                        idx,
                        true,
                        pal,
                        emoji_textures,
                    )
                } else {
                    None
                };
                reaction_action
                    .or(quote_action)
                    .or(card_action)
                    .or(hover_action)
                    // Album tiles open their own menus; a row-wide one would target photo 1.
                    .or_else(|| if album.len() >= 2 { None } else {
                        bubble_context_menu(
                            ui,
                            &fr.response,
                            msg,
                            idx,
                            pal,
                            emoji_textures,
                            has_interactive_card,
                            "Bạn",
                            pending_translate,
                        )
                    })
            });

            row_resp.inner
        });
        out_resp.inner
    } else {
        ui.vertical(|ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let display_sender = if sender_is_name {
                    &msg.sender
                } else {
                    thread_name
                };
                let sender_accent = avatar_color_for(display_sender, false);

                // Sender Avatar (only on first message of a consecutive group)
                if !prev_same_sender {
                    let (av_rect, _) =
                        ui.allocate_exact_size(Vec2::new(30.0, 30.0), Sense::hover());
                    paint_user_avatar(
                        ui.painter(),
                        av_rect.center(),
                        15.0,
                        display_sender,
                        false,
                        sender_avatar,
                        sticker_textures,
                        loading_stickers,
                    );
                    ui.add_space(8.0);
                } else {
                    ui.add_space(38.0);
                }

                let fill = if has_sticker || is_frameless_photo {
                    Color32::TRANSPARENT
                } else if let Some(card) = &call_card_opt {
                    if card.is_missed_or_failed {
                        pal.soft_tint(pal.danger)
                    } else {
                        pal.bg_elevated
                    }
                } else {
                    pal.bubble_in_bg
                };
                let stroke = if has_sticker || is_frameless_photo {
                    Stroke::NONE
                } else if is_anti_recalled_msg {
                    Stroke::new(1.2_f32, pal.warning)
                } else if let Some(card) = &call_card_opt {
                    let border_col = if card.is_missed_or_failed {
                        pal.soft_stroke(pal.danger)
                    } else {
                        pal.soft_stroke(pal.accent_online)
                    };
                    Stroke::new(1.2_f32, border_col)
                } else {
                    Stroke::new(1.0_f32, pal.bubble_in_border)
                };
                let rounding = if has_sticker || is_frameless_photo {
                    Rounding::same(RADIUS_LG)
                } else {
                    crate::gui::components::grouped_bubble_rounding(
                        false,
                        prev_same_sender,
                        next_same_sender,
                    )
                };

                ui.vertical(|ui| {
                    ui.set_max_width(total_bubble_w);
                    let mut card_action = None;
                    let mut quote_action = None;
                    let mut sender_action = None;
                    let mut reaction_action = None;
                    let fr = egui::Frame::none()
                        .fill(fill)
                        .stroke(stroke)
                        .rounding(rounding)
                        .inner_margin(Margin::symmetric(h_margin, v_margin))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = ui.ctx().style().spacing.item_spacing;
                            ui.set_min_width(content_width);
                            ui.set_max_width(content_width);
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                if show_group_sender {
                                    let sender_resp = ui
                                        .add(
                                            egui::Label::new(
                                                RichText::new(truncate_chars(display_sender, 22))
                                                    .color(sender_accent)
                                                    .size(12.0)
                                                    .strong(),
                                            )
                                            .sense(Sense::click()),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(format!("Xem thông tin {display_sender}"));
                                    if sender_resp.clicked() {
                                        sender_action = Some(BubbleAction::OpenMentionProfile {
                                            name: display_sender.to_string(),
                                        });
                                    }
                                    ui.add_space(2.0);
                                }
                                quote_action = render_quote_block_with_media_resolved(
                                    ui,
                                    msg,
                                    quote_view.as_ref(),
                                    pal,
                                    false,
                                    content_width,
                                    Some(sticker_textures),
                                    Some(loading_stickers),
                                    Some(failed_stickers),
                                );
                                if let Some(card) = &call_card_opt {
                                    card_action =
                                        render_call_card_widget(ui, card, pal, content_width);
                                } else if !render_sticker_widget(
                                    ui,
                                    msg,
                                    sticker_textures,
                                    loading_stickers,
                                    failed_stickers,
                                ) {
                                    card_action = render_message_body(
                                        ui,
                                        msg,
                                        thread_name,
                                        pal,
                                        false,
                                        content_width,
                                        sticker_textures,
                                        loading_stickers,
                                        emoji_textures,
                                        album,
                                        failed_stickers,
                                        preview,
                                        preview_loading,
                                        preview_error,
                                        md,
                                    );
                                }
                                render_translation(ui, msg, pal);
                                let has_react_chip = msg.is_starred
                                    || !msg.reactions.is_empty()
                                    || !msg.reaction_summaries.is_empty();
                                let show_ts_row =
                                    show_timestamp && !has_sticker && !is_frameless_photo;
                                if show_ts_row {
                                    ui.add_space(if has_interactive_card { 6.0 } else { 3.0 });
                                    let ts = if msg.edited {
                                        format!("{} · (đã sửa)", msg.time)
                                    } else {
                                        msg.time.clone()
                                    };
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(ts).color(pal.bubble_in_meta).size(11.0),
                                        );
                                        if has_react_chip {
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    if let Some(act) = render_reactions(
                                                        ui,
                                                        msg,
                                                        pal,
                                                        emoji_textures,
                                                    ) {
                                                        reaction_action = Some(act);
                                                    }
                                                },
                                            );
                                        }
                                    });
                                } else if has_react_chip {
                                    ui.add_space(2.0);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if let Some(act) =
                                            render_reactions(ui, msg, pal, emoji_textures)
                                        {
                                            reaction_action = Some(act);
                                        }
                                    });
                                }
                                if !vanished {
                                    if let Some(badge) = vanish_badge_label(vanish_remain) {
                                        if show_timestamp && !has_sticker && !is_frameless_photo {
                                            ui.add_space(1.0);
                                        }
                                        ui.label(
                                            RichText::new(badge)
                                                .size(10.5)
                                                .color(pal.bubble_in_meta)
                                                .italics(),
                                        );
                                    }
                                }
                            });
                        });
                    if check_bubble_double_click_reply(
                        ui,
                        fr.response.rect,
                        has_interactive_card,
                        vanished,
                    ) {
                        return Some(BubbleAction::Reply);
                    }
                    let hover_action = if !vanished && album.len() < 2 {
                        render_hover_reaction_bar(
                            ui,
                            fr.response.rect,
                            msg,
                            idx,
                            false,
                            pal,
                            emoji_textures,
                        )
                    } else {
                        None
                    };
                    reaction_action
                        .or(quote_action)
                        .or(sender_action)
                        .or(card_action)
                        .or(hover_action)
                        // Album tiles open their own menus; a row-wide one would target photo 1.
                        .or_else(|| {
                            if album.len() >= 2 {
                                None
                            } else {
                                bubble_context_menu(
                                    ui,
                                    &fr.response,
                                    msg,
                                    idx,
                                    pal,
                                    emoji_textures,
                                    has_interactive_card,
                                    display_sender,
                                    pending_translate,
                                )
                            }
                        })
                })
                .inner
            })
            .inner
        })
        .inner
    }
}

#[doc(hidden)]
#[derive(Clone, PartialEq)]
pub enum BubbleAction {
    Reply,
    #[allow(dead_code)]
    Mention(String),
    JumpToQuoted(String),
    Forward,
    /// Open the "who reacted" dialog for this message.
    ShowReactions,
    React(&'static str),
    TogglePin,
    ToggleStar,
    ScheduleReminder,
    /// Mở editor sửa tin (chỉ text của mình, trong 15 phút).
    EditMessage,
    /// Mở modal lịch sử các bản cũ của tin đã sửa.
    ShowEditHistory,
    /// WaveA1: nhắc về tin này (modal chọn giờ). Xử lý ở workspace.
    RemindMessage,
    DeleteForMe,
    RecallForEveryone,
    CallAgain {
        is_video: bool,
    },
    OpenImagePopup {
        tex_key: String,
        full_url: String,
        title: String,
        sender: String,
        time: String,
    },
    OpenVideoPlayer {
        url: String,
        title: String,
        sender: String,
        time: String,
        thumb_key: Option<String>,
    },
    DownloadFile {
        url: String,
        file_name: String,
    },
    /// Save a photo or video into the OS user's Downloads folder.
    SaveMedia {
        url: String,
        file_name: String,
    },
    RetryMediaFetch {
        key: String,
        url: String,
    },
    OpenMentionProfile {
        name: String,
    },
    /// An action picked on one photo of an album row; `idx` is that photo's message index.
    AlbumMember {
        idx: usize,
        action: Box<BubbleAction>,
    },
    /// Tải + trích text xem trước tài liệu trong app (chỉ khi bấm, không tự fetch).
    FetchDocPreview {
        url: String,
        file_name: String,
        msg_id: String,
    },
    /// Mở popup xem đầy đủ text đã trích (session-only).
    OpenDocViewer {
        msg_id: String,
        file_name: String,
    },
    PlayVoice {
        url: String,
        file_name: String,
        msg_id: String,
    },
    Translate,
    TranslateFrom(&'static str),
}

pub(in crate::gui) const BUBBLE_CTX_MENU_KEY: &str = "active_bubble_context_menu";
pub(in crate::gui) const BUBBLE_CTX_OPEN_TIME_KEY: &str = "bubble_context_menu_open_time";
pub(in crate::gui) const BUBBLE_TRANSLATE_SUB_KEY: &str = "bubble_translate_submenu";
pub(in crate::gui) const BUBBLE_FLYOUT_RECT_KEY: &str = "bubble_translate_flyout_rect";

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::gui) struct ContextMenuMetrics {
    inner_w: f32,
    outer_w: f32,
    outer_h: f32,
}

/// Compute context menu dimensions from rendered rows alone so hover flyouts never shift size.
pub(in crate::gui) fn compute_context_menu_metrics(
    msg: &ChatMessage,
    now_ms: i64,
) -> ContextMenuMetrics {
    let vanished = msg.text.trim() == crate::chat::VANISH_EXPIRED_TEXT;
    let has_reactions = !msg.reaction_summaries.is_empty() || !msg.reactions.is_empty();
    let inner_w = if has_reactions { 220.0_f32 } else { 196.0_f32 };
    let mut rows = 0_usize;
    if has_reactions && !vanished {
        rows += 1;
    }
    if !vanished {
        rows += 3;
    }
    if !vanished && !msg.text.trim().is_empty() {
        rows += 1;
    }
    rows += 2;
    if !vanished {
        rows += 2;
    }
    if !vanished && is_zalo_photo_message(msg) && photo_primary_url(msg).is_some() {
        rows += 2;
    }
    if !vanished
        && is_zalo_file_or_video_message(msg)
        && msg.link_url.as_deref().is_some_and(|u| !u.is_empty())
    {
        if matches!(
            classify_attachment(msg),
            Some(AttachmentKind::Voice | AttachmentKind::Audio)
        ) {
            rows += 1;
        }
        rows += 1;
    }
    if crate::chat::can_edit_message(msg, now_ms) {
        rows += 1;
    }
    if msg.is_outgoing && msg.edited {
        rows += 1;
    }
    if !vanished
        && msg.is_outgoing
        && msg.text.trim() != "[Tin nhắn đã thu hồi]"
        && !msg.text.starts_with("[Đã thu hồi]")
    {
        rows += 1;
    }
    rows += 1;
    let outer_w = inner_w + 22.0;
    let outer_h = 76.0 + rows as f32 * 31.0;
    ContextMenuMetrics {
        inner_w,
        outer_w,
        outer_h,
    }
}

/// Clamp the context menu position within `screen` using its full outer width and height.
pub(in crate::gui) fn clamp_context_menu_pos(
    menu_pos: Pos2,
    screen: Rect,
    outer_w: f32,
    outer_h: f32,
) -> Pos2 {
    let min_x = screen.left() + 8.0;
    let max_x = (screen.right() - outer_w - 8.0).max(min_x);
    let min_y = screen.top() + 8.0;
    let max_y = (screen.bottom() - outer_h - 8.0).max(min_y);
    Pos2::new(
        menu_pos.x.clamp(min_x, max_x),
        menu_pos.y.clamp(min_y, max_y),
    )
}

/// Compute screen-clamped position for the translate language flyout beside `outer_menu_rect`.
pub(in crate::gui) fn translate_flyout_pos(
    outer_menu_rect: Rect,
    row: Rect,
    screen: Rect,
    fly_w: f32,
    fly_h: f32,
) -> Pos2 {
    let fly_outer_w = fly_w + 14.0;
    let right_x = outer_menu_rect.right() + 4.0;
    let x = if right_x + fly_outer_w + 8.0 <= screen.right() {
        right_x
    } else {
        (outer_menu_rect.left() - 4.0 - fly_outer_w).max(screen.left() + 8.0)
    };
    let min_y = screen.top() + 8.0;
    let max_y = (screen.bottom() - fly_h - 8.0).max(min_y);
    let y = (row.top() - 6.0).clamp(min_y, max_y);
    Pos2::new(x, y)
}

/// True while `pos` travels horizontally or diagonally across the margin and gap toward `flyout`.
pub(in crate::gui) fn translate_corridor_contains(
    outer_menu_rect: Rect,
    row: Rect,
    flyout: Rect,
    pos: Pos2,
) -> bool {
    let full_y_min = row.top().min(flyout.top()) - 4.0;
    let full_y_max = row.bottom().max(flyout.bottom()) + 4.0;
    let pad_y_max = (row.bottom() + 20.0).min(full_y_max);
    if flyout.center().x >= outer_menu_rect.center().x {
        let in_gap = pos.x >= outer_menu_rect.right() - 1.0
            && pos.x <= flyout.left() + 1.0
            && pos.y >= full_y_min
            && pos.y <= full_y_max;
        let in_pad = pos.x >= row.right() - 1.0
            && pos.x <= outer_menu_rect.right()
            && pos.y >= full_y_min
            && pos.y <= pad_y_max;
        in_gap || in_pad
    } else {
        let in_gap = pos.x >= flyout.right() - 1.0
            && pos.x <= outer_menu_rect.left() + 1.0
            && pos.y >= full_y_min
            && pos.y <= full_y_max;
        let in_pad = pos.x >= outer_menu_rect.left()
            && pos.x <= row.left() + 1.0
            && pos.y >= full_y_min
            && pos.y <= pad_y_max;
        in_gap || in_pad
    }
}

/// Decide whether the translate submenu stays open across row hover, corridor travel, and flyout hover.
pub(in crate::gui) fn should_keep_translate_flyout_open(
    sub_open: bool,
    translate_hovered: bool,
    pointer_pos: Option<Pos2>,
    outer_menu_rect: Rect,
    translate_row: Option<Rect>,
    flyout_rect: Option<Rect>,
) -> bool {
    let Some(row) = translate_row else {
        return false;
    };
    if translate_hovered {
        return true;
    }
    if !sub_open {
        return false;
    }
    let Some(pos) = pointer_pos else {
        return true;
    };
    let in_row_band = pos.y >= row.top()
        && pos.y <= row.bottom()
        && pos.x >= outer_menu_rect.left()
        && pos.x <= outer_menu_rect.right();
    if in_row_band {
        return true;
    }
    if let Some(fr) = flyout_rect {
        if fr.expand(4.0).contains(pos)
            || translate_corridor_contains(outer_menu_rect, row, fr, pos)
        {
            return true;
        }
    }
    false
}

/// Dismiss the context menu when a pointer press/click lands outside both menu frame and open flyout.
pub(in crate::gui) fn should_dismiss_context_menu_on_pointer(
    now_time: f64,
    open_time: f64,
    pointer_pressed_or_clicked: bool,
    pointer_pos: Option<Pos2>,
    outer_menu_rect: Rect,
    flyout_rect: Option<Rect>,
    sub_open: bool,
) -> bool {
    if !pointer_pressed_or_clicked || now_time <= open_time + 0.05 {
        return false;
    }
    let Some(pos) = pointer_pos else {
        return false;
    };
    let in_main = outer_menu_rect.expand(2.0).contains(pos);
    let in_flyout = sub_open && flyout_rect.is_some_and(|r| r.expand(2.0).contains(pos));
    !in_main && !in_flyout
}

/// Open the bubble context menu from either right-click or the hover bar `...` button with synced keys.
pub(in crate::gui) fn open_bubble_context_menu(
    ctx: &egui::Context,
    msg_key: String,
    anchor_pos: Pos2,
    idx: usize,
    open_time: f64,
) {
    let hover_id = Id::new("active_hover_reaction_bubble");
    ctx.data_mut(|d| {
        d.insert_temp(Id::new(BUBBLE_CTX_MENU_KEY), (msg_key, anchor_pos, idx));
        d.insert_temp(Id::new(BUBBLE_CTX_OPEN_TIME_KEY), open_time);
        d.remove::<String>(hover_id);
        d.remove::<(String, Rect, u64)>(hover_id.with("state"));
        d.remove::<bool>(Id::new(BUBBLE_TRANSLATE_SUB_KEY));
        d.remove::<Rect>(Id::new(BUBBLE_FLYOUT_RECT_KEY));
    });
    ctx.request_repaint();
}

/// Allocates nothing while comparing a `"{id}_{ts}"` composite cache key.
fn eq_msg_key(composite: &str, id: &str, ts: i64) -> bool {
    let Some(rest) = composite.strip_prefix(id) else {
        return false;
    };
    let Some(ts_part) = rest.strip_prefix('_') else {
        return false;
    };
    ts_part.parse::<i64>() == Ok(ts)
}

#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn bubble_context_menu(
    ui: &mut egui::Ui,
    bubble: &egui::Response,
    msg: &ChatMessage,
    idx: usize,
    pal: &ThemePalette,
    emoji_textures: &HashMap<String, TextureHandle>,
    _has_interactive_card: bool,
    _display_sender: &str,
    pending_translate: bool,
) -> Option<BubbleAction> {
    let ctx_menu_key = Id::new(BUBBLE_CTX_MENU_KEY);
    let open_time_key = Id::new(BUBBLE_CTX_OPEN_TIME_KEY);
    let translate_sub_key = Id::new(BUBBLE_TRANSLATE_SUB_KEY);
    let flyout_rect_key = Id::new(BUBBLE_FLYOUT_RECT_KEY);

    let (pointer_pos, secondary_clicked, current_time) = ui.ctx().input(|i| {
        (
            i.pointer.hover_pos().or(i.pointer.interact_pos()),
            i.pointer.button_clicked(egui::PointerButton::Secondary)
                || (i.pointer.button_clicked(egui::PointerButton::Primary)
                    && (i.modifiers.ctrl || i.modifiers.command)),
            i.time,
        )
    });
    let in_bubble = pointer_pos.is_some_and(|p| bubble.rect.contains(p));
    let active_menu: Option<(String, Pos2, usize)> = ui.ctx().data(|d| d.get_temp(ctx_menu_key));
    if !secondary_clicked && active_menu.is_none() {
        return None;
    }

    if in_bubble && secondary_clicked {
        let click_pos = pointer_pos.unwrap_or(bubble.rect.left_top());
        let this_key = format!("{}_{}", msg.id, msg.ts);
        open_bubble_context_menu(ui.ctx(), this_key.clone(), click_pos, idx, current_time);
        let (_, menu_pos, _) = (this_key, click_pos, idx);
        let _ = menu_pos;
    }

    let active_menu: Option<(String, Pos2, usize)> = if secondary_clicked && in_bubble {
        ui.ctx().data(|d| d.get_temp(ctx_menu_key))
    } else {
        active_menu
    };
    let (_, menu_pos, _) = active_menu.filter(|(k, _, _)| eq_msg_key(k, &msg.id, msg.ts))?;
    let mut action = None;
    let mut close_menu = false;

    let has_reactions = !msg.reaction_summaries.is_empty() || !msg.reactions.is_empty();
    let now_ms = crate::login::unix_now() * 1000;
    let metrics = compute_context_menu_metrics(msg, now_ms);
    let screen = ui.ctx().screen_rect();
    let menu_w = metrics.inner_w;
    let pos = clamp_context_menu_pos(menu_pos, screen, metrics.outer_w, metrics.outer_h);

    let mut translate_row: Option<Rect> = None;
    let mut translate_hovered = false;
    let area_resp = egui::Area::new(Id::new(("active_ctx_menu_area", idx, msg.ts, &msg.id)))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            let frame_resp = floating_popup_frame(pal)
                .inner_margin(Margin::same(10.0))
                .show(ui, |ui| {
                    ui.set_width(menu_w);
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                    // No outlines on anything inside the menu; hover shows a soft fill.
                    {
                        let w = &mut ui.visuals_mut().widgets;
                        w.inactive.bg_stroke = Stroke::NONE;
                        w.inactive.weak_bg_fill = Color32::TRANSPARENT;
                        w.hovered.bg_stroke = Stroke::NONE;
                        w.active.bg_stroke = Stroke::NONE;
                    }

                    // Tin đã biến mất: vô hiệu mọi thao tác media/link (chỉ cho xoá).
                    let vanished = msg.text.trim() == crate::chat::VANISH_EXPIRED_TEXT;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                        for &(code, key, tooltip) in &REACTION_LIST {
                            let btn_resp = if let Some(tex) = emoji_textures.get(key) {
                                let img =
                                    egui::Image::new(tex).fit_to_exact_size(Vec2::splat(18.0));
                                ui.add(egui::ImageButton::new(img).rounding(Rounding::same(4.0)))
                            } else {
                                ui.add(
                                    egui::Button::new(RichText::new(code).size(15.0))
                                        .fill(Color32::TRANSPARENT)
                                        .rounding(Rounding::same(4.0)),
                                )
                            };
                            let btn_resp = btn_resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(tooltip);
                            if btn_resp.clicked() {
                                action = Some(BubbleAction::React(code));
                                close_menu = true;
                            }
                        }
                        if has_reactions {
                            let clear_resp = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(lucide::X).size(13.0).color(pal.text_muted),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .min_size(Vec2::splat(20.0))
                                    .rounding(Rounding::same(4.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Bỏ thả cảm xúc");
                            if clear_resp.clicked() {
                                action =
                                    Some(BubbleAction::React(crate::chat::CLEAR_REACTION_CODE));
                                close_menu = true;
                            }
                        }
                    });
                    context_menu_divider(ui, pal);
                    let row = |ui: &mut egui::Ui, icon: &str, label: &str, tone: MenuItemTone| {
                        context_menu_item_ex(
                            ui,
                            label,
                            MenuItemOpts {
                                icon: Some(icon),
                                trailing_icon: None,
                                tone,
                                enabled: true,
                            },
                            pal,
                        )
                    };
                    if has_reactions
                        && !vanished
                        && row(ui, lucide::X, "Bỏ thả cảm xúc", MenuItemTone::Danger).clicked()
                    {
                        action = Some(BubbleAction::React(crate::chat::CLEAR_REACTION_CODE));
                        close_menu = true;
                    }
                    if !vanished
                        && row(ui, lucide::QUOTE, "Trả lời", MenuItemTone::Normal).clicked()
                    {
                        action = Some(BubbleAction::Reply);
                        close_menu = true;
                    }

                    if !vanished
                        && row(ui, lucide::FORWARD, "Chia sẻ", MenuItemTone::Normal).clicked()
                    {
                        action = Some(BubbleAction::Forward);
                        close_menu = true;
                    }

                    if !vanished
                        && row(ui, lucide::COPY, "Copy tin nhắn", MenuItemTone::Normal).clicked()
                    {
                        ui.ctx().copy_text(msg.text.clone());
                        close_menu = true;
                    }
                    // dịch"; đang pending → disable; còn lại chọn nguồn
                    // ("Tự động" = heuristic; Latin ngoài en nên chọn tay vì
                    // MyMemory autodetect không đáng tin).
                    if !vanished && !msg.text.trim().is_empty() {
                        if msg.translation.is_some() {
                            if row(ui, lucide::GLOBE, "Ẩn bản dịch", MenuItemTone::Normal).clicked()
                            {
                                action = Some(BubbleAction::Translate);
                                close_menu = true;
                            }
                        } else if pending_translate {
                            let _ = context_menu_item_ex(
                                ui,
                                "Đang dịch…",
                                MenuItemOpts {
                                    icon: Some(lucide::GLOBE),
                                    trailing_icon: None,
                                    tone: MenuItemTone::Normal,
                                    enabled: false,
                                },
                                pal,
                            );
                        } else {
                            let sub_open: bool = ui
                                .ctx()
                                .data(|d| d.get_temp(translate_sub_key).unwrap_or(false));
                            let resp = context_menu_item_ex(
                                ui,
                                "Dịch tin nhắn",
                                MenuItemOpts {
                                    icon: Some(lucide::GLOBE),
                                    trailing_icon: Some(lucide::CHEVRON_RIGHT),
                                    tone: MenuItemTone::Normal,
                                    enabled: true,
                                },
                                pal,
                            );
                            if sub_open && !resp.hovered() {
                                ui.painter().rect_stroke(
                                    resp.rect,
                                    Rounding::same(RADIUS_SM),
                                    Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)),
                                );
                            }
                            if resp.clicked() {
                                action = Some(BubbleAction::TranslateFrom("auto"));
                                close_menu = true;
                            }
                            // Hover opens the source-language flyout beside the menu.
                            if resp.hovered() {
                                translate_hovered = true;
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(translate_sub_key, true);
                                });
                            }
                            translate_row = Some(resp.rect);
                        }
                    }

                    let pin_label = if msg.is_pinned {
                        "Bỏ ghim tin nhắn"
                    } else {
                        "Ghim tin nhắn"
                    };
                    if row(ui, lucide::PIN, pin_label, MenuItemTone::Normal).clicked() {
                        action = Some(BubbleAction::TogglePin);
                        close_menu = true;
                    }

                    let star_label = if msg.is_starred {
                        "Bỏ lưu tin nhắn"
                    } else {
                        "Lưu tin nhắn"
                    };
                    if row(ui, lucide::STAR, star_label, MenuItemTone::Normal).clicked() {
                        action = Some(BubbleAction::ToggleStar);
                        close_menu = true;
                    }

                    if !vanished
                        && row(
                            ui,
                            lucide::BELL,
                            "Nhắc tôi về tin này",
                            MenuItemTone::Normal,
                        )
                        .clicked()
                    {
                        action = Some(BubbleAction::RemindMessage);
                        close_menu = true;
                    }

                    if !vanished
                        && row(
                            ui,
                            lucide::CLOCK,
                            "Hẹn giờ / Nhắc hẹn",
                            MenuItemTone::Normal,
                        )
                        .clicked()
                    {
                        action = Some(BubbleAction::ScheduleReminder);
                        close_menu = true;
                    }

                    if !vanished && is_zalo_photo_message(msg) {
                        if let Some(thumb_url) = photo_primary_url(msg) {
                            if row(ui, lucide::SEARCH, "Xem ảnh phóng to", MenuItemTone::Normal)
                                .clicked()
                            {
                                action = Some(BubbleAction::OpenImagePopup {
                                    tex_key: crate::gui::thumb_cache_key(thumb_url),
                                    full_url: msg
                                        .link_url
                                        .clone()
                                        .filter(|u| !u.is_empty())
                                        .unwrap_or_else(|| thumb_url.to_string()),
                                    title: msg
                                        .link_title
                                        .clone()
                                        .filter(|t| {
                                            !t.is_empty()
                                                && !t.starts_with("http://")
                                                && !t.starts_with("https://")
                                        })
                                        .unwrap_or_else(|| "Hình ảnh".to_string()),
                                    sender: if msg.is_outgoing {
                                        "Bạn".to_string()
                                    } else {
                                        msg.sender.clone()
                                    },
                                    time: msg.time.clone(),
                                });
                                close_menu = true;
                            }
                            if row(ui, lucide::DOWNLOAD, "Tải ảnh về máy", MenuItemTone::Normal)
                                .clicked()
                            {
                                action = Some(BubbleAction::SaveMedia {
                                    url: msg
                                        .link_url
                                        .clone()
                                        .filter(|u| !u.is_empty())
                                        .unwrap_or_else(|| thumb_url.to_string()),
                                    file_name: msg.link_title.clone().unwrap_or_default(),
                                });
                                close_menu = true;
                            }
                        }
                    }

                    // 7. Nếu là file / video / voice: Lưu tập tin (+ Nghe thoại cho voice)
                    if !vanished && is_zalo_file_or_video_message(msg) {
                        if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                            let resolved_name = crate::chat::resolve_attachment_file_name(
                                msg.link_title.as_deref(),
                                msg.text.trim(),
                                url,
                            );
                            let label = if resolved_name.chars().count() > 18 {
                                format!("Lưu \"{}…\"", truncate_chars(&resolved_name, 16))
                            } else {
                                format!("Lưu \"{resolved_name}\"")
                            };
                            if matches!(
                                classify_attachment(msg),
                                Some(AttachmentKind::Voice | AttachmentKind::Audio)
                            ) && row(
                                ui,
                                lucide::MIC,
                                "Nghe tin nhắn thoại",
                                MenuItemTone::Normal,
                            )
                            .clicked()
                            {
                                action = Some(BubbleAction::PlayVoice {
                                    url: url.to_string(),
                                    file_name: resolved_name.clone(),
                                    msg_id: msg.id.clone(),
                                });
                                close_menu = true;
                            }
                            // Photos and videos go to the OS Downloads folder; other files keep
                            // the configurable per-account download folder.
                            let is_media = matches!(
                                classify_attachment(msg),
                                Some(AttachmentKind::Image | AttachmentKind::Video)
                            );
                            if is_media {
                                if row(ui, lucide::DOWNLOAD, "Tải về máy", MenuItemTone::Normal)
                                    .clicked()
                                {
                                    action = Some(BubbleAction::SaveMedia {
                                        url: url.to_string(),
                                        file_name: resolved_name,
                                    });
                                    close_menu = true;
                                }
                            } else if row(ui, lucide::PAPERCLIP, &label, MenuItemTone::Normal)
                                .clicked()
                            {
                                action = Some(BubbleAction::DownloadFile {
                                    url: url.to_string(),
                                    file_name: resolved_name,
                                });
                                close_menu = true;
                            }
                        }
                    }

                    let show_edit = crate::chat::can_edit_message(msg, now_ms);
                    let show_hist = msg.is_outgoing && msg.edited;
                    if show_edit || show_hist {
                        context_menu_divider(ui, pal);
                        if show_edit
                            && row(ui, lucide::SLIDERS, "Sửa", MenuItemTone::Normal).clicked()
                        {
                            action = Some(BubbleAction::EditMessage);
                            close_menu = true;
                        }
                        if show_hist
                            && row(ui, lucide::CLOCK, "Xem lịch sử sửa", MenuItemTone::Normal)
                                .clicked()
                        {
                            action = Some(BubbleAction::ShowEditHistory);
                            close_menu = true;
                        }
                    }

                    context_menu_divider(ui, pal);
                    if !vanished
                        && msg.is_outgoing
                        && msg.text.trim() != "[Tin nhắn đã thu hồi]"
                        && !msg.text.starts_with("[Đã thu hồi]")
                        && row(ui, lucide::BAN, "Thu hồi", MenuItemTone::Warning).clicked()
                    {
                        action = Some(BubbleAction::RecallForEveryone);
                        close_menu = true;
                    }

                    if row(
                        ui,
                        lucide::TRASH_2,
                        "Xoá chỉ ở phía tôi",
                        MenuItemTone::Danger,
                    )
                    .clicked()
                    {
                        action = Some(BubbleAction::DeleteForMe);
                        close_menu = true;
                    }
                });
            frame_resp.response.rect
        });
    let outer_menu_rect = area_resp.inner;

    let (hover_pos, interact_pos, pointer_pressed_or_clicked, esc_pressed, now_time) =
        ui.ctx().input(|i| {
            (
                i.pointer.hover_pos(),
                i.pointer.interact_pos(),
                i.pointer.any_pressed() || i.pointer.any_click(),
                i.key_pressed(egui::Key::Escape),
                i.time,
            )
        });
    let (prev_sub_open, prev_flyout_rect, open_time): (bool, Option<Rect>, f64) =
        ui.ctx().data(|d| {
            (
                d.get_temp(translate_sub_key).unwrap_or(false),
                d.get_temp(flyout_rect_key),
                d.get_temp(open_time_key).unwrap_or(0.0),
            )
        });

    let next_sub_open = if close_menu {
        false
    } else {
        should_keep_translate_flyout_open(
            prev_sub_open,
            translate_hovered,
            hover_pos,
            outer_menu_rect,
            translate_row,
            prev_flyout_rect,
        )
    };
    if next_sub_open != prev_sub_open {
        ui.ctx().data_mut(|d| {
            if next_sub_open {
                d.insert_temp(translate_sub_key, true);
            } else {
                d.remove::<bool>(translate_sub_key);
            }
        });
        ui.ctx().request_repaint();
    }

    let mut current_flyout_rect: Option<Rect> = None;
    match (next_sub_open && !close_menu, translate_row) {
        (true, Some(row)) => {
            const FLY_W: f32 = 150.0;
            const FLY_H: f32 = 314.0;
            let fly_pos = translate_flyout_pos(outer_menu_rect, row, screen, FLY_W, FLY_H);
            let shown = egui::Area::new(Id::new(("bubble_translate_flyout", idx, msg.ts, &msg.id)))
                .order(egui::Order::Foreground)
                .fixed_pos(fly_pos)
                .show(ui.ctx(), |ui| {
                    floating_popup_frame(pal)
                        .inner_margin(Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.set_width(FLY_W);
                            ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
                            ui.label(
                                RichText::new("Dịch từ ngôn ngữ")
                                    .size(FONT_XS)
                                    .color(pal.text_muted),
                            );
                            for (code, label) in [
                                ("auto", "Tự động nhận diện"),
                                ("en", "Tiếng Anh"),
                                ("zh", "Tiếng Trung"),
                                ("ja", "Tiếng Nhật"),
                                ("ko", "Tiếng Hàn"),
                                ("fr", "Tiếng Pháp"),
                                ("es", "Tây Ban Nha"),
                                ("de", "Tiếng Đức"),
                                ("ru", "Tiếng Nga"),
                            ] {
                                if context_menu_item_ex(
                                    ui,
                                    label,
                                    MenuItemOpts {
                                        icon: None,
                                        trailing_icon: None,
                                        tone: MenuItemTone::Normal,
                                        enabled: true,
                                    },
                                    pal,
                                )
                                .clicked()
                                {
                                    action = Some(BubbleAction::TranslateFrom(code));
                                    close_menu = true;
                                }
                            }
                        });
                });
            let r = shown.response.rect;
            current_flyout_rect = Some(r);
            ui.ctx().data_mut(|d| d.insert_temp(flyout_rect_key, r));
        }
        _ => {
            ui.ctx().data_mut(|d| d.remove::<Rect>(flyout_rect_key));
        }
    }

    if !close_menu {
        let dismiss_pos = interact_pos.or(hover_pos);
        if esc_pressed
            || should_dismiss_context_menu_on_pointer(
                now_time,
                open_time,
                pointer_pressed_or_clicked,
                dismiss_pos,
                outer_menu_rect,
                current_flyout_rect,
                next_sub_open,
            )
        {
            close_menu = true;
        }
    }

    if close_menu {
        ui.ctx().data_mut(|d| {
            d.remove::<Rect>(flyout_rect_key);
            d.remove::<(String, Pos2, usize)>(ctx_menu_key);
            d.remove::<bool>(translate_sub_key);
            d.remove::<f64>(open_time_key);
        });
        ui.ctx().request_repaint();
    }

    action
}

pub(in crate::gui) struct ResolvedQuoteView {
    pub(in crate::gui) text: String,
    pub(in crate::gui) thumb_url: Option<String>,
    pub(in crate::gui) thumb_fallback_url: Option<String>,
    pub(in crate::gui) sticker_key_url: Option<(String, String)>,
    pub(in crate::gui) is_video: bool,
    pub(in crate::gui) is_media_quote: bool,
}

pub(in crate::gui) fn quote_active_thumb_key(
    qv: &ResolvedQuoteView,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
) -> Option<(String, String)> {
    if let Some(ref primary) = qv.thumb_url {
        let pkey = crate::gui::thumb_cache_key(primary);
        if crate::gui::is_sticker_fetch_exhausted(failed_stickers, &pkey) {
            if let Some(ref fallback) = qv.thumb_fallback_url {
                return Some((crate::gui::thumb_cache_key(fallback), fallback.clone()));
            }
        }
        return Some((pkey, primary.clone()));
    }
    qv.sticker_key_url.clone()
}

/// Resolve display text and optional thumbnail URL for a quoted message block.
pub(in crate::gui) fn resolve_quote_view(
    msg: &ChatMessage,
    quoted_target: Option<&ChatMessage>,
) -> Option<ResolvedQuoteView> {
    let wire_q = msg.wire_ref.fields.get("quote").or_else(|| {
        msg.history_source
            .as_ref()
            .and_then(|v| v.pointer("/meta/quote"))
    });
    let wire_parsed = wire_q.map(crate::chat::extract_quote_reply_fields);
    let wire_thumb = wire_q.and_then(crate::chat::extract_quote_thumb_url);

    let mut text = msg
        .reply_to_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(|t| {
            if !crate::chat::is_missing_or_raw_quote_text(Some(t)) {
                Some(t.to_string())
            } else if let Some((_, _, Some(wt))) = &wire_parsed {
                Some(wt.clone())
            } else {
                crate::chat::normalize_quote_raw_msg(t)
            }
        });

    if text.is_none() {
        text = wire_parsed.and_then(|(_, _, wt)| wt);
    }
    if text.is_none() {
        if let Some(target) = quoted_target {
            let preview = crate::chat::quote_preview_text(target);
            if !preview.trim().is_empty() {
                text = Some(preview);
            }
        }
    }

    let final_text = text?;
    let is_recalled_quote = matches!(
        final_text.trim(),
        "[Tin nhắn đã thu hồi]" | "[Tin nhắn đã bị xóa]" | "[Tin nhắn đã tự xóa]"
    );
    let is_video = !is_recalled_quote
        && (wire_thumb.as_ref().is_some_and(|(_, v)| *v)
            || quoted_target.is_some_and(|t| {
                classify_attachment(t) == Some(AttachmentKind::Video)
                    || t.kind == crate::message_model::MessageKind::Video
            }));
    let thumb_url = if is_recalled_quote {
        None
    } else {
        wire_thumb
            .map(|(u, _)| u)
            .or_else(|| {
                msg.reply_to_thumb
                    .as_deref()
                    .filter(|u| !u.is_empty())
                    .map(str::to_string)
            })
            .or_else(|| {
                quoted_target.and_then(|target| {
                    photo_primary_url(target)
                        .map(str::to_string)
                        .or_else(|| target.link_thumb.clone().filter(|u| !u.is_empty()))
                })
            })
    };
    let thumb_fallback_url = if is_recalled_quote {
        None
    } else {
        quoted_target
            .and_then(|t| t.link_url.as_deref())
            .filter(|u| {
                !u.is_empty()
                    && Some(*u) != thumb_url.as_deref()
                    && (crate::chat::is_zalo_photo_cdn_url(u)
                        || crate::chat::is_safe_external_image_url(u))
            })
            .map(str::to_string)
    };
    let sticker_key_url = if !is_recalled_quote && thumb_url.is_none() {
        quoted_target.and_then(|t| {
            let (sid, cid) = is_sticker_message(t)?;
            let url = t.sticker_image_url()?;
            Some((format!("stk_{cid}_{sid}"), url))
        })
    } else {
        None
    };
    let is_media_quote = !is_recalled_quote
        && (thumb_url.is_some()
            || sticker_key_url.is_some()
            || is_video
            || final_text.starts_with("[Hình ảnh]")
            || final_text.starts_with("[Ảnh]")
            || final_text.starts_with("[Video]")
            || final_text.starts_with("[Nhãn dán]"));

    Some(ResolvedQuoteView {
        text: final_text,
        thumb_url,
        thumb_fallback_url,
        sticker_key_url,
        is_video,
        is_media_quote,
    })
}

/// Quoted-message block with optional thumbnail fetching and `ResourceLru` protection.
#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub(in crate::gui) fn render_quote_block_with_media(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    pal: &ThemePalette,
    outgoing: bool,
    max_w: f32,
    quoted_target: Option<&ChatMessage>,
    sticker_textures: Option<&HashMap<String, TextureHandle>>,
    loading_stickers: Option<&mut HashSet<String>>,
    failed_stickers: Option<&HashMap<String, (u8, std::time::Instant)>>,
) -> Option<BubbleAction> {
    let resolved = resolve_quote_view(msg, quoted_target);
    render_quote_block_with_media_resolved(
        ui,
        msg,
        resolved.as_ref(),
        pal,
        outgoing,
        max_w,
        sticker_textures,
        loading_stickers,
        failed_stickers,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_quote_block_with_media_resolved(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    qv_opt: Option<&ResolvedQuoteView>,
    pal: &ThemePalette,
    outgoing: bool,
    max_w: f32,
    sticker_textures: Option<&HashMap<String, TextureHandle>>,
    loading_stickers: Option<&mut HashSet<String>>,
    failed_stickers: Option<&HashMap<String, (u8, std::time::Instant)>>,
) -> Option<BubbleAction> {
    let qv = qv_opt?;
    let (_text_col, meta_col) = if outgoing {
        (pal.bubble_out_text, pal.bubble_out_meta)
    } else {
        (pal.bubble_in_text, pal.bubble_in_meta)
    };
    let bar_col = pal.link_text;
    let bg_col = if outgoing {
        pal.quote_bg_out
    } else {
        pal.quote_bg_in
    };

    let empty_failed = HashMap::new();
    let failed_ref = failed_stickers.unwrap_or(&empty_failed);
    let mut thumb_tex: Option<TextureHandle> = None;
    if let (Some((tkey, url)), Some(textures)) =
        (quote_active_thumb_key(qv, failed_ref), sticker_textures)
    {
        if let Some(loading) = loading_stickers {
            crate::gui::queue_sticker_fetch(textures, loading, failed_ref, tkey.clone(), url);
        }
        if let Some(tex) = textures.get(&tkey) {
            crate::gui::mark_texture_used(&tkey);
            let [tw, th] = tex.size();
            if tw > 2 && th > 2 {
                thumb_tex = Some(tex.clone());
            }
        }
    }

    let thumb_reserved = if thumb_tex.is_some() || qv.is_media_quote {
        42.0_f32
    } else {
        0.0_f32
    };
    let inner_col_w = (max_w - 28.0 - thumb_reserved).max(60.0);
    let frame = egui::Frame::none()
        .fill(bg_col)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(8.0, 5.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(3.0, 28.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar_rect, Rounding::same(1.5), bar_col);
                if let Some(ref tex) = thumb_tex {
                    let thumb_img = egui::Image::new(tex)
                        .fit_to_exact_size(Vec2::splat(36.0))
                        .maintain_aspect_ratio(false)
                        .rounding(Rounding::same(5.0))
                        .sense(Sense::hover());
                    let img_resp = ui.add(thumb_img);
                    if qv.is_video {
                        ui.painter().circle_filled(
                            img_resp.rect.center(),
                            8.0,
                            Color32::from_rgba_unmultiplied(0, 0, 0, 145),
                        );
                        let c = img_resp.rect.center();
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![
                                Pos2::new(c.x - 2.5, c.y - 4.0),
                                Pos2::new(c.x - 2.5, c.y + 4.0),
                                Pos2::new(c.x + 4.0, c.y),
                            ],
                            Color32::WHITE,
                            Stroke::NONE,
                        ));
                    }
                } else if qv.is_media_quote {
                    let (box_r, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    ui.painter()
                        .rect_filled(box_r, Rounding::same(5.0), pal.bg_hover);
                    ui.painter().rect_stroke(
                        box_r,
                        Rounding::same(5.0),
                        Stroke::new(1.0_f32, pal.border),
                    );
                    let ic = if qv.is_video {
                        lucide::FILM
                    } else if qv.sticker_key_url.is_some() || qv.text.starts_with("[Nhãn dán]") {
                        lucide::SMILE
                    } else {
                        lucide::IMAGE
                    };
                    draw_lucide_icon(ui.painter(), box_r.center(), ic, 16.0, pal.text_secondary);
                }
                ui.vertical(|ui| {
                    ui.set_width(inner_col_w);
                    let who = msg
                        .reply_to_sender
                        .as_deref()
                        .filter(|sn| !sn.is_empty() && !sn.chars().all(|c| c.is_ascii_digit()))
                        .unwrap_or("Tin nhắn trích dẫn");
                    ui.label(RichText::new(who).color(bar_col).size(11.5).strong());
                    ui.add(
                        egui::Label::new(
                            RichText::new(truncate_chars(&qv.text, 84))
                                .color(meta_col)
                                .size(12.0),
                        )
                        .wrap(),
                    );
                });
            });
        });
    let reference = crate::message_navigation::message_reply_reference(msg);
    let response = ui.interact(
        frame.response.rect,
        frame.response.id.with("quote_jump"),
        Sense::click(),
    );
    let clicked = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Đi tới tin nhắn gốc đã tải")
        .clicked();
    ui.add_space(5.0);
    clicked.then(|| BubbleAction::JumpToQuoted(reference.unwrap_or_default()))
}

pub(in crate::gui) fn render_hover_reaction_bar(
    ui: &mut egui::Ui,
    bubble_rect: Rect,
    msg: &ChatMessage,
    idx: usize,
    outgoing: bool,
    pal: &ThemePalette,
    emoji_textures: &HashMap<String, TextureHandle>,
) -> Option<BubbleAction> {
    let hover_id = Id::new("active_hover_reaction_bubble");
    let hover_state_id = hover_id.with("state");
    let (modal_open, ctx_menu_open, active_key): (bool, bool, Option<String>) =
        ui.ctx().data(|d| {
            (
                d.get_temp::<bool>(Id::new("chat_overlay_modal_open"))
                    .unwrap_or(false),
                d.get_temp::<(String, Pos2, usize)>(Id::new("active_bubble_context_menu"))
                    .is_some(),
                d.get_temp::<String>(hover_id),
            )
        });
    if ctx_menu_open || modal_open || ui.memory(|m| m.any_popup_open()) {
        if active_key.is_some() {
            ui.ctx().data_mut(|d| {
                d.remove::<String>(hover_id);
                d.remove::<(String, Rect, u64)>(hover_state_id);
            });
        }
        return None;
    }

    let pointer_pos = ui
        .ctx()
        .input(|i| i.pointer.hover_pos().or(i.pointer.interact_pos()));
    let is_active_bubble = active_key
        .as_deref()
        .is_some_and(|k| eq_msg_key(k, &msg.id, msg.ts));
    let near_bubble =
        pointer_pos.is_some_and(|p| bubble_rect.expand2(Vec2::new(148.0, 56.0)).contains(p));
    if !is_active_bubble && !near_bubble {
        return None;
    }

    let bar_w = 119.0_f32;
    let bar_h = 28.0_f32;

    let clip_right = ui.clip_rect().right();
    let clip_left = ui.clip_rect().left();
    // Place compact 3-button action pill beside the bubble (Zalo Desktop style); fall back above/below.
    let lo = clip_left + 8.0;
    let hi = (clip_right - bar_w - 8.0).max(lo);
    let side_gap = 6.0_f32;
    let fits_left = outgoing && bubble_rect.left() - side_gap - bar_w >= lo;
    let fits_right = !outgoing && bubble_rect.right() + side_gap + bar_w <= clip_right - 8.0;

    let (x, y) = if fits_left {
        (
            bubble_rect.left() - side_gap - bar_w,
            (bubble_rect.center().y - bar_h * 0.5).clamp(
                ui.clip_rect().top() + 4.0,
                (ui.clip_rect().bottom() - bar_h - 4.0).max(ui.clip_rect().top() + 4.0),
            ),
        )
    } else if fits_right {
        (
            bubble_rect.right() + side_gap,
            (bubble_rect.center().y - bar_h * 0.5).clamp(
                ui.clip_rect().top() + 4.0,
                (ui.clip_rect().bottom() - bar_h - 4.0).max(ui.clip_rect().top() + 4.0),
            ),
        )
    } else {
        let fx = if outgoing {
            (bubble_rect.right() - bar_w).clamp(lo, hi)
        } else {
            let desired_x = (bubble_rect.right() - bar_w).max(bubble_rect.left());
            desired_x.clamp(lo, hi)
        };
        let fy = if bubble_rect.top() >= bar_h + 6.0 {
            bubble_rect.top() - bar_h - 4.0
        } else {
            bubble_rect.bottom() + 4.0
        };
        (fx, fy)
    };

    let bar_rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(bar_w, bar_h));
    // The unified hover zone covers both the message bubble and the floating bar + 10px buffer
    let hover_zone = bubble_rect.union(bar_rect).expand2(Vec2::new(10.0, 10.0));

    let bar_area_id = Id::new(("hover_reaction_bar", idx, msg.ts, &msg.id));
    let bar_layer_id = egui::LayerId::new(egui::Order::Foreground, bar_area_id);

    let top_layer = pointer_pos.and_then(|p| ui.ctx().layer_id_at(p));
    let pointer_hits_chat = top_layer.is_none_or(|l| l == ui.layer_id());
    let pointer_hits_chat_or_bar =
        top_layer.is_none_or(|l| l == ui.layer_id() || l == bar_layer_id);
    let in_hover_zone =
        pointer_hits_chat_or_bar && pointer_pos.is_some_and(|p| hover_zone.contains(p));
    let in_bubble = pointer_hits_chat
        && pointer_pos.is_some_and(|p| bubble_rect.expand2(Vec2::new(4.0, 4.0)).contains(p));

    // Active hover state: (message key, bar rect, frame it was last shown). The bar floats over the
    // previous message, so without the rect a neighbour's bubble under the bar stole the hover and
    // the bar vanished as soon as the pointer reached it.
    let frame_now = ui.ctx().cumulative_pass_nr();
    let active_state: Option<(String, Rect, u64)> = ui.ctx().data(|d| d.get_temp(hover_state_id));

    let pointer_on_other_bar = match (&active_state, pointer_pos) {
        (Some((key, rect, seen)), Some(p)) => {
            !eq_msg_key(key, &msg.id, msg.ts)
                && frame_now.saturating_sub(*seen) <= 2
                && rect.expand2(Vec2::new(10.0, 10.0)).contains(p)
        }
        _ => false,
    };

    let mut cached_msg_key: Option<String> = None;
    let should_show = if is_active_bubble {
        if in_hover_zone {
            true
        } else {
            ui.ctx().data_mut(|d| {
                d.remove::<String>(hover_id);
                d.remove::<(String, Rect, u64)>(hover_state_id);
            });
            false
        }
    } else if in_bubble && !pointer_on_other_bar {
        let mk = format!("{}_{}", msg.id, msg.ts);
        ui.ctx().data_mut(|d| d.insert_temp(hover_id, mk.clone()));
        cached_msg_key = Some(mk);
        true
    } else {
        false
    };

    if !should_show {
        return None;
    }
    let msg_key = cached_msg_key.unwrap_or_else(|| format!("{}_{}", msg.id, msg.ts));
    ui.ctx()
        .data_mut(|d| d.insert_temp(hover_state_id, (msg_key.clone(), bar_rect, frame_now)));

    let mut action = None;

    egui::Area::new(bar_area_id)
        .order(egui::Order::Foreground)
        .movable(false)
        .default_pos(Pos2::new(x, y))
        .default_size(Vec2::new(bar_w, bar_h))
        .fixed_pos(Pos2::new(x, y))
        .show(ui.ctx(), |ui| {
            floating_popup_frame(pal)
                .inner_margin(Margin::symmetric(5.0, 2.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);

                        let (h_rect, h_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if h_resp.hovered() {
                            ui.painter()
                                .rect_filled(h_rect, Rounding::same(6.0), pal.bg_hover);
                        }
                        if let Some(tex) = emoji_textures.get("heart") {
                            let icon = Rect::from_center_size(
                                h_rect.center(),
                                Vec2::splat(if h_resp.hovered() { 16.0 } else { 14.0 }),
                            );
                            ui.painter().image(
                                tex.id(),
                                icon,
                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            draw_lucide_icon(
                                ui.painter(),
                                h_rect.center(),
                                lucide::HEART,
                                13.0,
                                pal.danger_text,
                            );
                        }
                        if h_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Thả tim · chuột phải vào tin để chọn cảm xúc khác")
                            .clicked()
                        {
                            action = Some(BubbleAction::React("❤️"));
                        }

                        let (r_rect, r_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if r_resp.hovered() {
                            ui.painter()
                                .rect_filled(r_rect, Rounding::same(6.0), pal.bg_hover);
                        }
                        ui.painter().text(
                            r_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            lucide::QUOTE,
                            FontId::proportional(13.5),
                            if r_resp.hovered() {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if r_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Trả lời")
                            .clicked()
                        {
                            action = Some(BubbleAction::Reply);
                        }

                        let (f_rect, f_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if f_resp.hovered() {
                            ui.painter()
                                .rect_filled(f_rect, Rounding::same(6.0), pal.bg_hover);
                        }
                        ui.painter().text(
                            f_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            lucide::FORWARD,
                            FontId::proportional(13.5),
                            if f_resp.hovered() {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if f_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Chia sẻ")
                            .clicked()
                        {
                            action = Some(BubbleAction::Forward);
                        }

                        // 3. More Options (`...` -> crisp vector dots, opens full message menu)
                        let (m_rect, m_resp) =
                            ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if m_resp.hovered() {
                            ui.painter()
                                .rect_filled(m_rect, Rounding::same(6.0), pal.bg_hover);
                        }
                        let dot_col = if m_resp.hovered() {
                            pal.text_primary
                        } else {
                            pal.text_secondary
                        };
                        draw_lucide_icon(
                            ui.painter(),
                            m_rect.center(),
                            lucide::ELLIPSIS,
                            14.0,
                            dot_col,
                        );
                        let menu_anchor = m_rect.left_bottom();
                        if m_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Thêm tùy chọn")
                            .clicked()
                        {
                            let current_time = ui.ctx().input(|i| i.time);
                            open_bubble_context_menu(
                                ui.ctx(),
                                msg_key.clone(),
                                menu_anchor,
                                idx,
                                current_time,
                            );
                        }
                    });
                });
        });

    if action.is_some() {
        ui.ctx().data_mut(|d| d.remove::<String>(hover_id));
        ui.ctx().request_repaint();
    }

    action
}

/// Vẽ bản dịch dưới tin gốc: đường kẻ + text nghiêng màu muted.
pub(in crate::gui) fn render_translation(ui: &mut egui::Ui, msg: &ChatMessage, pal: &ThemePalette) {
    let Some(tr) = msg.translation.as_deref().filter(|t| !t.trim().is_empty()) else {
        return;
    };
    ui.add_space(4.0);
    ui.separator();
    ui.label(
        RichText::new(format!("{} {tr}", lucide::GLOBE))
            .size(12.5)
            .color(pal.text_muted)
            .italics(),
    );
}

pub(in crate::gui) fn render_reactions(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    pal: &ThemePalette,
    emoji_textures: &HashMap<String, TextureHandle>,
) -> Option<BubbleAction> {
    // Pin badge display parked until server-side pinning is fully integrated (avoid showing mock data).
    let has_pin = false;
    let has_star = msg.is_starred;
    let has_react = !msg.reactions.is_empty() || !msg.reaction_summaries.is_empty();

    if !has_pin && !has_star && !has_react {
        return None;
    }

    // Clicking the summary pill opens the "who reacted" dialog.
    let mut action: Option<BubbleAction> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(4.0, 2.0);

        if has_star {
            egui::Frame::none()
                .fill(pal.soft_tint(pal.reaction_star))
                .stroke(Stroke::new(1.0_f32, pal.reaction_star))
                .rounding(Rounding::same(8.0))
                .inner_margin(Margin::symmetric(5.0, 2.0))
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(lucide::STAR)
                                .size(11.0)
                                .color(pal.reaction_star)
                                .strong(),
                        )
                        .selectable(false)
                        .wrap_mode(egui::TextWrapMode::Extend),
                    )
                    .on_hover_text("Tin nhắn đã đánh dấu");
                });
        }

        if has_react {
            let mut items: Vec<(String, u64)> = Vec::new();
            if !msg.reaction_summaries.is_empty() {
                for s in &msg.reaction_summaries {
                    if s.count > 0 {
                        if let Some(pos) = items.iter().position(|(e, _)| e == &s.emoji) {
                            items[pos].1 = items[pos].1.saturating_add(s.count);
                        } else {
                            items.push((s.emoji.clone(), s.count));
                        }
                    }
                }
            } else {
                for r in &msg.reactions {
                    if let Some(pos) = items.iter().position(|(e, _)| e == r) {
                        items[pos].1 = items[pos].1.saturating_add(1);
                    } else {
                        items.push((r.clone(), 1));
                    }
                }
            }
            // Most used first, so the pill shows the dominant icons.
            items.sort_by_key(|item| std::cmp::Reverse(item.1));
            let total: u64 = items.iter().map(|(_, c)| *c).sum();

            if total > 0 {
                // One compact pill like Zalo: up to 3 icons + the total. Separate pills per icon
                // grew wider than a sticker bubble and were clipped at the window edge.
                let fr_resp = egui::Frame::none()
                    .fill(pal.surface_subtle)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(RADIUS_SM))
                    .inner_margin(Margin::symmetric(5.0, 1.5))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(2.0, 0.0);
                            for (emoji, _) in items.iter().take(3) {
                                let key = emoji_to_tex_key(emoji);
                                if let Some(tex) = emoji_textures.get(key) {
                                    ui.add(
                                        egui::Image::new(tex).fit_to_exact_size(Vec2::splat(12.0)),
                                    );
                                } else {
                                    ui.label(RichText::new(emoji).size(11.5));
                                }
                            }
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(total.to_string())
                                    .size(10.5)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                        });
                    })
                    .response;
                let pill_resp = ui.interact(
                    fr_resp.rect,
                    Id::new(("react_pill", &msg.id, msg.ts)),
                    Sense::click(),
                );
                if pill_resp.clicked() {
                    action = Some(BubbleAction::ShowReactions);
                } else if pill_resp.secondary_clicked() {
                    action = Some(BubbleAction::React(crate::chat::CLEAR_REACTION_CODE));
                }
                pill_resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_ui(|ui| {
                        // Per-reaction breakdown with the real icons instead of plain text.
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
                            for (emoji, count) in &items {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(3.0, 0.0);
                                    match emoji_textures.get(emoji_to_tex_key(emoji)) {
                                        Some(tex) => {
                                            ui.add(
                                                egui::Image::new(tex)
                                                    .fit_to_exact_size(Vec2::splat(18.0)),
                                            );
                                        }
                                        None => {
                                            ui.label(RichText::new(emoji).size(14.0));
                                        }
                                    }
                                    ui.label(RichText::new(count.to_string()).size(12.5).strong());
                                });
                            }
                        });
                    });
            }
        }
    });

    action
}
