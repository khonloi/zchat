use super::markdown::*;
use super::*;

/// Returns true if `url` is a safe, externally openable HTTP(S) URL.
pub(crate) fn is_openable_oa_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.len() >= 10 && (trimmed.starts_with("https://") || trimmed.starts_with("http://"))
}

/// Extract a renderable OA / MiniApp rich card from `msg`, skipping vanished or recalled messages.
pub(crate) fn extract_oa_card_view(msg: &ChatMessage) -> Option<crate::chat::OaRichCard> {
    let trimmed = msg.text.trim();
    if trimmed == crate::chat::VANISH_EXPIRED_TEXT || trimmed == "[Tin nhắn đã thu hồi]" {
        return None;
    }
    msg.effective_oa_card().filter(|c| !c.is_empty())
}

/// Returns true when the card carries a banner image either at top-level or on its leading header item.
pub(crate) fn oa_card_has_banner(card: &crate::chat::OaRichCard) -> bool {
    card.banner_thumb.as_deref().is_some_and(is_openable_oa_url)
        || card
            .items
            .first()
            .filter(|it| it.is_header)
            .and_then(|it| it.thumb.as_deref())
            .is_some_and(is_openable_oa_url)
}

/// Compute a safe, responsive OA rich card content width for any viewport width (including `< 320px`).
pub(crate) fn compute_oa_card_width(max_text_width: f32, has_banner: bool, has_items: bool) -> f32 {
    if !max_text_width.is_finite() || max_text_width <= 0.0 {
        return 0.0;
    }
    let preferred = if has_banner || has_items {
        340.0_f32
    } else {
        300.0_f32
    };
    preferred.min(max_text_width)
}

/// Compute clamped banner dimensions preserving safe aspect ratios across wide and tall cover images.
pub(crate) fn compute_oa_banner_size(tw: usize, th: usize, card_width: f32) -> (f32, f32) {
    if !card_width.is_finite() || card_width <= 0.0 {
        return (0.0, 0.0);
    }
    let aspect = if tw > 0 && th > 0 {
        (th as f32 / tw as f32).clamp(0.38_f32, 0.72_f32)
    } else {
        0.52_f32
    };
    let h = (card_width * aspect).clamp(0.0_f32, 210.0_f32);
    (card_width, h)
}

/// Resolve the primary openable URL for an OA card (card URL, header item URL, or first openable CTA).
pub(crate) fn resolve_oa_card_primary_url(card: &crate::chat::OaRichCard) -> Option<&str> {
    card.url
        .as_deref()
        .map(str::trim)
        .filter(|u| is_openable_oa_url(u))
        .or_else(|| {
            card.items
                .first()
                .filter(|it| it.is_header)
                .and_then(|it| it.url.as_deref())
                .map(str::trim)
                .filter(|u| is_openable_oa_url(u))
        })
        .or_else(|| {
            card.buttons
                .iter()
                .filter_map(|b| b.url.as_deref())
                .map(str::trim)
                .find(|u| is_openable_oa_url(u))
        })
}

/// Resolve the promoted header (`banner_thumb`, `title`, `description`, `skip_first_item`) so
/// `chat.list.action` header items render as a full-width cover without duplicating row 0.
pub(crate) fn resolve_oa_card_header(
    card: &crate::chat::OaRichCard,
) -> (Option<&str>, Option<&str>, Option<&str>, bool) {
    let top_banner = card
        .banner_thumb
        .as_deref()
        .map(str::trim)
        .filter(|u| is_openable_oa_url(u));
    let top_title = card
        .title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let top_desc = card
        .description
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(first) = card.items.first().filter(|it| it.is_header) {
        let h_thumb = first
            .thumb
            .as_deref()
            .map(str::trim)
            .filter(|u| is_openable_oa_url(u));
        let h_title = Some(first.title.trim()).filter(|s| !s.is_empty());
        let h_desc = Some(first.description.trim()).filter(|s| !s.is_empty());
        let promote_or_dedup = top_title.is_none()
            || (top_title == h_title && (top_banner.is_none() || top_banner == h_thumb));
        if promote_or_dedup {
            return (
                top_banner.or(h_thumb),
                top_title.or(h_title),
                top_desc.or(h_desc),
                true,
            );
        }
    }

    (top_banner, top_title, top_desc, false)
}

pub(in crate::gui) fn oa_card_badge_label(card: &crate::chat::OaRichCard) -> Option<String> {
    if let Some(src) = card
        .source_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(truncate_chars(src, 36).into_owned());
    }
    match card.card_type.trim() {
        "miniapp" => Some("Zalo Mini App".to_string()),
        "webcontent" => {
            if card.banner_thumb.is_none()
                && card.title.is_none()
                && card.buttons.is_empty()
                && card.items.is_empty()
            {
                Some("Nội dung Zalo OA".to_string())
            } else {
                None
            }
        }
        "ecard" => Some("Thiệp Zalo".to_string()),
        _ => None,
    }
}

pub(in crate::gui) fn attach_url_copy_menu(resp: &egui::Response, url: &str) {
    let owned = url.to_string();
    resp.context_menu(|ui| {
        let menu_pal = if ui.visuals().dark_mode {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };
        style_context_menu(ui, &menu_pal, 164.0);
        if context_menu_item(
            ui,
            Some(lucide::COPY),
            "Sao chép liên kết",
            &menu_pal,
            false,
        )
        .clicked()
        {
            ui.ctx().copy_text(owned.clone());
            ui.close_menu();
        }
    });
}

pub(in crate::gui) fn render_oa_divider(ui: &mut egui::Ui, width: f32, pal: &ThemePalette) {
    if width <= 0.0 {
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::ZERO, pal.border.linear_multiply(0.75));
}

#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_oa_rich_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    card: &crate::chat::OaRichCard,
    pal: &ThemePalette,
    text_col: Color32,
    meta_col: Color32,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
) {
    let card_width = compute_oa_card_width(
        max_text_width,
        oa_card_has_banner(card),
        !card.items.is_empty(),
    );
    if card_width <= 1.0 {
        return;
    }
    let primary_url = resolve_oa_card_primary_url(card);
    if card.needs_zinstant_hydrate() {
        if let Some(z_url) = card.zinstant_html_url.as_deref() {
            crate::gui::queue_zinstant_fetch(
                loading_stickers,
                failed_stickers,
                msg.id.clone(),
                z_url.to_string(),
                card.clone(),
            );
        }
    }
    let (banner_url, title_opt, desc_opt, skip_first_item) = resolve_oa_card_header(card);
    let mut rendered_any_top = false;

    ui.set_max_width(card_width);

    if let Some(badge) = oa_card_badge_label(card) {
        let badge_col = if card.card_type == "miniapp" {
            pal.primary
        } else {
            meta_col
        };
        ui.label(RichText::new(badge).size(11.0).color(badge_col).strong());
        ui.add_space(4.0);
        rendered_any_top = true;
    }

    if let Some(b_url) = banner_url {
        let key = crate::gui::thumb_cache_key(b_url);
        crate::gui::queue_sticker_fetch(
            sticker_textures,
            loading_stickers,
            failed_stickers,
            key.clone(),
            b_url.to_string(),
        );
        if let Some(tex) = sticker_textures.get(&key) {
            crate::gui::mark_texture_used(&key);
            let [tw, th] = tex.size();
            if tw > 2 && th > 2 {
                let (bw, bh) = compute_oa_banner_size(tw, th, card_width);
                let sense = if primary_url.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                };
                let img = egui::Image::new(tex)
                    .fit_to_exact_size(Vec2::new(bw, bh))
                    .maintain_aspect_ratio(false)
                    .uv(cover_uv_for(tw as f32, th as f32, bw / bh.max(1.0)))
                    .rounding(Rounding::same(8.0))
                    .sense(sense);
                let resp = ui.add(img);
                ui.painter().rect_stroke(
                    resp.rect,
                    Rounding::same(8.0),
                    Stroke::new(
                        if resp.hovered() && primary_url.is_some() {
                            1.4_f32
                        } else {
                            0.8_f32
                        },
                        if resp.hovered() && primary_url.is_some() {
                            pal.primary
                        } else {
                            pal.border.linear_multiply(0.8)
                        },
                    ),
                );
                if let Some(u) = primary_url {
                    let resp = resp
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(u);
                    if resp.clicked() {
                        let _ = open_external_url(u);
                    }
                    attach_url_copy_menu(&resp, u);
                }
                ui.add_space(6.0);
                rendered_any_top = true;
            }
        } else if !failed_stickers.contains_key(&key) {
            let ph_h = (card_width * 0.44_f32).clamp(56.0_f32, 128.0_f32);
            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(card_width, ph_h),
                if primary_url.is_some() {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            ui.painter()
                .rect_filled(rect, Rounding::same(8.0), text_col.linear_multiply(0.05));
            ui.painter().rect_stroke(
                rect,
                Rounding::same(8.0),
                Stroke::new(0.8_f32, pal.border.linear_multiply(0.8)),
            );
            draw_icon_image(
                ui.painter(),
                rect.center(),
                22.0,
                text_col.linear_multiply(0.38),
            );
            if let Some(u) = primary_url {
                let resp = resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(u);
                if resp.clicked() {
                    let _ = open_external_url(u);
                }
            }
            ui.add_space(6.0);
            rendered_any_top = true;
        }
    }

    let title_opt = title_opt.or_else(|| {
        Some(msg.text.trim())
            .filter(|s| !s.is_empty() && !s.starts_with('[') && Some(*s) != desc_opt)
    });

    if let Some(title) = title_opt {
        let title_widget = egui::Label::new(
            RichText::new(truncate_chars(title, 140))
                .size(14.0)
                .color(text_col)
                .strong(),
        )
        .wrap()
        .sense(if primary_url.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        });
        let resp = ui.add(title_widget);
        if let Some(u) = primary_url {
            let resp = resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(u);
            if resp.clicked() {
                let _ = open_external_url(u);
            }
            attach_url_copy_menu(&resp, u);
        }
        rendered_any_top = true;
    }

    if let Some(desc) = desc_opt.filter(|d| Some(*d) != title_opt) {
        if title_opt.is_some() {
            ui.add_space(3.0);
        }
        let desc_widget = egui::Label::new(
            RichText::new(truncate_chars(desc, 900))
                .size(12.6)
                .color(meta_col),
        )
        .wrap()
        .sense(if primary_url.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        });
        let resp = ui.add(desc_widget);
        if let Some(u) = primary_url {
            let resp = resp
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text(u);
            if resp.clicked() {
                let _ = open_external_url(u);
            }
            attach_url_copy_menu(&resp, u);
        }
        rendered_any_top = true;
    }

    let list_items: &[crate::chat::OaCardItem] = if skip_first_item && !card.items.is_empty() {
        &card.items[1..]
    } else {
        &card.items[..]
    };

    for (item_idx, item) in list_items.iter().enumerate() {
        let item_title = item.title.trim();
        let item_desc = item.description.trim();
        let item_thumb = item
            .thumb
            .as_deref()
            .map(str::trim)
            .filter(|u| is_openable_oa_url(u));
        if item_title.is_empty() && item_desc.is_empty() && item_thumb.is_none() {
            continue;
        }
        if rendered_any_top || item_idx > 0 {
            ui.add_space(6.0);
            render_oa_divider(ui, card_width, pal);
            ui.add_space(6.0);
        }
        let item_url = item
            .url
            .as_deref()
            .map(str::trim)
            .filter(|u| is_openable_oa_url(u))
            .or(primary_url);

        let thumb_dim = 50.0_f32;
        let show_thumb_slot = item_thumb.is_some() && card_width >= 160.0;
        let text_col_w = if show_thumb_slot {
            (card_width - thumb_dim - 10.0).max(70.0)
        } else {
            card_width
        };

        let row_resp = ui.horizontal_top(|ui| {
            ui.set_width(card_width);
            ui.vertical(|ui| {
                ui.set_width(text_col_w);
                if !item_title.is_empty() {
                    let lbl = ui.add(
                        egui::Label::new(
                            RichText::new(truncate_chars(item_title, 110))
                                .size(13.0)
                                .color(text_col)
                                .strong(),
                        )
                        .wrap()
                        .sense(if item_url.is_some() {
                            Sense::click()
                        } else {
                            Sense::hover()
                        }),
                    );
                    if let Some(u) = item_url {
                        let lbl = lbl
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(u);
                        if lbl.clicked() {
                            let _ = open_external_url(u);
                        }
                        attach_url_copy_menu(&lbl, u);
                    }
                }
                if !item_desc.is_empty() && item_desc != item_title {
                    ui.add_space(2.0);
                    let dlbl = ui.add(
                        egui::Label::new(
                            RichText::new(truncate_chars(item_desc, 120))
                                .size(11.8)
                                .color(meta_col),
                        )
                        .wrap()
                        .sense(if item_url.is_some() {
                            Sense::click()
                        } else {
                            Sense::hover()
                        }),
                    );
                    if let Some(u) = item_url {
                        let dlbl = dlbl
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(u);
                        if dlbl.clicked() {
                            let _ = open_external_url(u);
                        }
                        attach_url_copy_menu(&dlbl, u);
                    }
                }
            });

            if show_thumb_slot {
                if let Some(t_url) = item_thumb {
                    let tkey = crate::gui::thumb_cache_key(t_url);
                    crate::gui::queue_sticker_fetch(
                        sticker_textures,
                        loading_stickers,
                        failed_stickers,
                        tkey.clone(),
                        t_url.to_string(),
                    );
                    if let Some(tex) = sticker_textures.get(&tkey) {
                        crate::gui::mark_texture_used(&tkey);
                        let [tw, th] = tex.size();
                        if tw > 2 && th > 2 {
                            let img = egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::splat(thumb_dim))
                                .maintain_aspect_ratio(false)
                                .uv(cover_uv(tw as f32, th as f32))
                                .rounding(Rounding::same(6.0))
                                .sense(if item_url.is_some() {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                });
                            let r = ui.add(img);
                            if let Some(u) = item_url {
                                let r =
                                    r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(u);
                                if r.clicked() {
                                    let _ = open_external_url(u);
                                }
                                attach_url_copy_menu(&r, u);
                            }
                        }
                    } else if !failed_stickers.contains_key(&tkey) {
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::splat(thumb_dim),
                            if item_url.is_some() {
                                Sense::click()
                            } else {
                                Sense::hover()
                            },
                        );
                        ui.painter().rect_filled(
                            r,
                            Rounding::same(6.0),
                            text_col.linear_multiply(0.06),
                        );
                        draw_icon_image(
                            ui.painter(),
                            r.center(),
                            16.0,
                            text_col.linear_multiply(0.35),
                        );
                        if let Some(u) = item_url {
                            let resp = resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(u);
                            if resp.clicked() {
                                let _ = open_external_url(u);
                            }
                        }
                    }
                }
            }
        });
        if let Some(u) = item_url {
            let row_click = ui.interact(
                row_resp.response.rect,
                Id::new(("oa_item", &msg.id, msg.ts, item_idx)),
                Sense::hover(),
            );
            if row_click.hovered() {
                ui.painter().rect_filled(
                    row_resp.response.rect.expand(2.0),
                    Rounding::same(6.0),
                    pal.primary.linear_multiply(0.06),
                );
            }
            let _ = u;
        }
        rendered_any_top = true;
    }

    let visible_buttons: Vec<&crate::chat::OaCardButton> = card
        .buttons
        .iter()
        .filter(|b| !b.label.trim().is_empty())
        .collect();
    if !visible_buttons.is_empty() {
        if rendered_any_top {
            ui.add_space(7.0);
            render_oa_divider(ui, card_width, pal);
            ui.add_space(7.0);
        }
        let compact_row = visible_buttons.len() <= 2
            && card_width >= 240.0
            && visible_buttons
                .iter()
                .all(|b| b.label.trim().chars().count() <= 18);
        if compact_row {
            let btn_w = if visible_buttons.len() == 1 {
                Some(card_width)
            } else {
                Some(((card_width - 6.0) * 0.5).max(80.0))
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for btn in &visible_buttons {
                    render_oa_action_button(ui, btn, primary_url, pal, btn_w);
                }
            });
        } else {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                for btn in &visible_buttons {
                    render_oa_action_button(ui, btn, primary_url, pal, Some(card_width));
                }
            });
        }
    } else if let Some(u) = primary_url {
        ui.add_space(5.0);
        let domain = extract_clean_domain(u);
        let dom_label = if domain.is_empty() {
            clean_display_url(u, 48)
        } else {
            format!("{} {}", lucide::EXTERNAL_LINK, domain)
        };
        let resp = ui
            .add(
                egui::Label::new(RichText::new(dom_label).size(12.0).color(pal.link_text))
                    .wrap()
                    .sense(Sense::click()),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(u);
        if resp.clicked() {
            let _ = open_external_url(u);
        }
        attach_url_copy_menu(&resp, u);
    }
}

pub(in crate::gui) fn render_oa_action_button(
    ui: &mut egui::Ui,
    btn: &crate::chat::OaCardButton,
    fallback_url: Option<&str>,
    pal: &ThemePalette,
    full_width: Option<f32>,
) {
    let label = truncate_chars(btn.label.trim(), 42);
    let target_url = btn
        .url
        .as_deref()
        .map(str::trim)
        .filter(|u| is_openable_oa_url(u))
        .or_else(|| {
            if btn
                .action
                .as_deref()
                .is_some_and(|a| a.eq_ignore_ascii_case("oa.open.url"))
            {
                fallback_url
            } else {
                None
            }
        });

    let (fill, stroke_col, txt_col) = if target_url.is_some() {
        (
            pal.primary,
            pal.primary_hover.gamma_multiply(0.35),
            pal.primary_fg,
        )
    } else {
        (pal.bg_elevated, pal.border, pal.text_muted)
    };
    let mut widget = egui::Button::new(
        RichText::new(label.as_ref())
            .size(12.4)
            .color(txt_col)
            .strong(),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0_f32, stroke_col))
    .rounding(Rounding::same(7.0));
    if let Some(w) = full_width {
        widget = widget.min_size(Vec2::new(w, 28.0));
    } else {
        widget = widget.min_size(Vec2::new(72.0, 28.0));
    }
    let resp = ui.add(widget);
    if let Some(u) = target_url {
        let resp = resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(u);
        if resp.clicked() {
            let _ = open_external_url(u);
        }
        attach_url_copy_menu(&resp, u);
    } else {
        let tip = btn
            .action
            .as_deref()
            .filter(|a| !a.trim().is_empty())
            .map(|a| format!("Thao tác Zalo OA ({a}) — không có liên kết web trực tiếp"))
            .unwrap_or_else(|| "Thao tác Zalo OA — không có liên kết web trực tiếp".to_string());
        resp.on_hover_text(tip);
    }
}

/// Classified attachment kind for the file/video/voice/doc bubble (#74 follow-up).
/// Pure filename + `link_src`/text-prefix heuristics; unknown extensions stay `GenericFile`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachmentKind {
    Image,
    Video,
    Voice,
    Audio,
    Pdf,
    Word,
    Excel,
    PowerPoint,
    Archive,
    Text,
    GenericFile,
}

pub(in crate::gui) fn classify_attachment(
    msg: &crate::chat::ChatMessage,
) -> Option<AttachmentKind> {
    if !is_zalo_file_or_video_message(msg) {
        return None;
    }
    let trimmed = strip_recall_prefix(&msg.text);
    let is_video = msg.kind == crate::message_model::MessageKind::Video
        || msg.link_src.as_deref() == Some("Video Zalo")
        || trimmed.starts_with("[Video]")
        || msg.link_url.as_deref().is_some_and(|u| {
            let l = u.to_ascii_lowercase();
            l.contains("video") || l.contains(".dlmd.me")
        });
    if is_video {
        return Some(AttachmentKind::Video);
    }
    if msg.kind == crate::message_model::MessageKind::Voice
        || trimmed.starts_with("[Tin nhắn thoại]")
    {
        return Some(AttachmentKind::Voice);
    }
    let name = crate::chat::resolve_attachment_file_name(
        msg.link_title.as_deref(),
        trimmed,
        msg.link_url.as_deref().unwrap_or_default(),
    );
    let ext = name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    if ext.is_empty() || ext == name.to_ascii_lowercase() {
        return Some(AttachmentKind::GenericFile);
    }
    if crate::chat::is_video_file_extension(&ext) {
        return Some(AttachmentKind::Video);
    }
    Some(match ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "jfif" | "tif" | "tiff"
        | "tga" | "qoi" | "pnm" | "avif" | "heic" | "heif" | "jxl" => AttachmentKind::Image,
        "amr" | "awb" | "opus" => AttachmentKind::Voice,
        "mp3" | "m4a" | "wav" | "ogg" | "flac" | "aac" => AttachmentKind::Audio,
        "pdf" => AttachmentKind::Pdf,
        "doc" | "docx" | "odt" | "rtf" => AttachmentKind::Word,
        "xls" | "xlsx" | "csv" | "ods" => AttachmentKind::Excel,
        "ppt" | "pptx" | "odp" | "key" => AttachmentKind::PowerPoint,
        "zip" | "rar" | "7z" | "tar" | "gz" => AttachmentKind::Archive,
        "txt" | "md" | "log" => AttachmentKind::Text,
        _ => AttachmentKind::GenericFile,
    })
}

pub(in crate::gui) fn attachment_kind_label(kind: AttachmentKind) -> (&'static str, &'static str) {
    match kind {
        AttachmentKind::Image => (crate::gui::lucide::IMAGE, "Hình ảnh"),
        AttachmentKind::Video => (crate::gui::lucide::FILM, "Video"),
        AttachmentKind::Voice => (crate::gui::lucide::MIC, "Tin nhắn thoại"),
        AttachmentKind::Audio => (crate::gui::lucide::MIC, "Âm thanh"),
        AttachmentKind::Pdf => (crate::gui::lucide::FILE_TEXT, "Tài liệu PDF"),
        AttachmentKind::Word => (crate::gui::lucide::FILE_TEXT, "Tài liệu Word"),
        AttachmentKind::Excel => (crate::gui::lucide::FILE_TEXT, "Bảng tính Excel"),
        AttachmentKind::PowerPoint => (crate::gui::lucide::FILE_TEXT, "Bài thuyết trình"),
        AttachmentKind::Archive => (crate::gui::lucide::FILE_TEXT, "Tập tin nén"),
        AttachmentKind::Text => (crate::gui::lucide::FILE_TEXT, "Tập tin văn bản"),
        AttachmentKind::GenericFile => (crate::gui::lucide::PAPERCLIP, "Tập tin"),
    }
}

/// Cache key for a video-bubble thumbnail derived from the attachment URL.
pub(in crate::gui) fn video_thumb_key(url: &str) -> String {
    format!("vid_{}", crate::crypto::md5_hex(url))
}
/// Render one classified attachment bubble: video w/ thumbnail, voice w/ play, doc/file card.
#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_attachment_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    kind: AttachmentKind,
    file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
    preview: Option<&str>,
    preview_loading: bool,
    preview_error: Option<&str>,
) -> Option<BubbleAction> {
    match kind {
        AttachmentKind::Image => render_image_file_card(
            ui,
            msg,
            file_name,
            text_col,
            pal,
            max_text_width,
            sticker_textures,
            loading_stickers,
            failed_stickers,
            preview,
            preview_loading,
            preview_error,
        ),
        AttachmentKind::Video => render_video_card(
            ui,
            msg,
            file_name,
            text_col,
            pal,
            max_text_width,
            sticker_textures,
            loading_stickers,
            failed_stickers,
        ),
        AttachmentKind::Voice | AttachmentKind::Audio => {
            render_voice_card(ui, msg, kind, file_name, text_col, pal, max_text_width)
        }
        _ => render_doc_card(
            ui,
            msg,
            kind,
            file_name,
            text_col,
            pal,
            preview,
            preview_loading,
            preview_error,
        ),
    }
}

/// Image sent as a file attachment (`chat.file` / `Tập tin · JPG/PNG/WebP/...`):
/// fetches and renders an inline preview thumbnail clickable to open `ImageViewerModal`,
/// keeping filename + `Mở` / `Lưu về máy` controls, and falls back to `render_doc_card`.
#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_image_file_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
    preview: Option<&str>,
    preview_loading: bool,
    preview_error: Option<&str>,
) -> Option<BubbleAction> {
    let preview_url = msg
        .link_thumb
        .as_deref()
        .filter(|u| !u.is_empty() && !u.to_ascii_lowercase().contains("/renewmedia"))
        .or_else(|| {
            msg.link_url
                .as_deref()
                .filter(|u| !u.is_empty() && !u.to_ascii_lowercase().contains("/renewmedia"))
        });

    if let Some(url) = preview_url {
        let key = crate::gui::thumb_cache_key(url);
        crate::gui::queue_sticker_fetch(
            sticker_textures,
            loading_stickers,
            failed_stickers,
            key.clone(),
            url.to_string(),
        );
        let tex = sticker_textures.get(&key).filter(|t| {
            let [tw, th] = t.size();
            tw > 2 && th > 2
        });
        if tex.is_some() {
            crate::gui::mark_texture_used(&key);
        }
        let loading = !sticker_textures.contains_key(&key) && !failed_stickers.contains_key(&key);
        if tex.is_some() || loading {
            let (thumb_w, thumb_h) = image_file_preview_size(max_text_width);
            let full_url = msg
                .link_url
                .as_deref()
                .filter(|u| !u.is_empty() && !u.to_ascii_lowercase().contains("/renewmedia"))
                .unwrap_or(url)
                .to_string();
            let mut action = None;
            let avail_w = ui.available_width();
            let left_offset = ((avail_w - thumb_w) * 0.5).max(0.0);
            let img_resp = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    if left_offset > 0.0 {
                        ui.add_space(left_offset);
                    }
                    let size = Vec2::new(thumb_w, thumb_h);
                    match tex {
                        Some(tex) => {
                            let [tw, th] = tex.size();
                            ui.add(
                                egui::Image::new(tex)
                                    .uv(cover_uv_for(tw as f32, th as f32, thumb_w / thumb_h))
                                    .fit_to_exact_size(size)
                                    .maintain_aspect_ratio(false)
                                    .rounding(Rounding::same(8.0))
                                    .sense(Sense::click()),
                            )
                        }
                        None => {
                            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                            ui.painter().rect_filled(
                                rect,
                                Rounding::same(8.0),
                                text_col.linear_multiply(0.06),
                            );
                            draw_icon_image(
                                ui.painter(),
                                rect.center(),
                                22.0,
                                text_col.linear_multiply(0.4),
                            );
                            resp
                        }
                    }
                })
                .inner
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Bấm để phóng to ảnh");
            ui.painter().rect_stroke(
                img_resp.rect,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, pal.border),
            );
            if img_resp.clicked() {
                action = Some(BubbleAction::OpenImagePopup {
                    tex_key: key.clone(),
                    full_url: full_url.clone(),
                    title: file_name.to_string(),
                    sender: msg.sender.clone(),
                    time: msg.time.clone(),
                });
            }
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(truncate_chars(file_name, 42))
                        .size(12.5)
                        .color(text_col)
                        .strong(),
                )
                .truncate(),
            )
            .on_hover_text(file_name);
            let ext = file_name
                .rsplit('.')
                .next()
                .filter(|_| file_name.contains('.'))
                .unwrap_or_default()
                .to_ascii_uppercase();
            let meta = if ext.is_empty() {
                "Hình ảnh".to_string()
            } else {
                format!("Hình ảnh · {ext}")
            };
            ui.label(
                RichText::new(meta)
                    .size(11.0)
                    .color(text_col.linear_multiply(0.7)),
            );
            ui.add_space(6.0);
            let secondary_btn_fill = if pal.is_dark {
                Color32::from_rgba_unmultiplied(255, 255, 255, 14)
            } else {
                pal.bg_elevated
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
                let open_resp = ui
                    .add(
                        egui::Button::new(
                            RichText::new("Mở")
                                .size(12.0)
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(pal.primary)
                        .stroke(Stroke::NONE)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(64.0, 28.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Xem ảnh phóng to trong ứng dụng");
                if open_resp.clicked() {
                    action = Some(BubbleAction::OpenImagePopup {
                        tex_key: key,
                        full_url,
                        title: file_name.to_string(),
                        sender: msg.sender.clone(),
                        time: msg.time.clone(),
                    });
                }
                let save_resp = ui
                    .add(
                        egui::Button::new(RichText::new("Lưu về máy").size(12.0).color(text_col))
                            .fill(secondary_btn_fill)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(98.0, 28.0)),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Tải ảnh về máy (thư mục Downloads)");
                if save_resp.clicked() {
                    if let Some(dl_url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                        action = Some(BubbleAction::SaveMedia {
                            url: dl_url.to_string(),
                            file_name: file_name.to_string(),
                        });
                    }
                }
            });
            return action;
        }
    }

    render_doc_card(
        ui,
        msg,
        AttachmentKind::Image,
        file_name,
        text_col,
        pal,
        preview,
        preview_loading,
        preview_error,
    )
}

pub fn compute_video_thumb_size(tw: usize, th: usize, max_text_width: f32) -> (f32, f32) {
    let tw_f = (tw.max(1)) as f32;
    let th_f = (th.max(1)) as f32;
    if th_f > tw_f {
        // Portrait / vertical video (e.g. 9:16 or 3:4)
        let max_h = 260.0_f32;
        let max_w = max_text_width.clamp(1.0, 220.0);
        let scale = (max_w / tw_f).min(max_h / th_f);
        let w = (tw_f * scale).clamp(140.0_f32.min(max_w), max_w).ceil();
        let h = (th_f * scale).clamp(160.0_f32.min(max_h), max_h).ceil();
        (w, h)
    } else {
        // Landscape / horizontal video (e.g. 16:9 or 4:3)
        let max_w = max_text_width.clamp(1.0, 280.0);
        let max_h = 180.0_f32;
        let scale = (max_w / tw_f).min(max_h / th_f);
        let w = (tw_f * scale).clamp(160.0_f32.min(max_w), max_w).ceil();
        let h = (th_f * scale).clamp(100.0_f32.min(max_h), max_h).ceil();
        (w, h)
    }
}

/// Round download button over the top-right corner of a photo or video, shown while the
/// pointer is over `media_rect`. Registered after the media widget so it wins the click.
/// Returns `true` when it was clicked.
pub(in crate::gui) fn media_save_overlay(ui: &mut egui::Ui, media_rect: Rect, id: Id) -> bool {
    if !ui.rect_contains_pointer(media_rect) {
        return false;
    }
    let size = (media_rect.width().min(media_rect.height()) * 0.4).clamp(18.0, 30.0);
    let btn = Rect::from_min_size(
        Pos2::new(media_rect.right() - size - 6.0, media_rect.top() + 6.0),
        Vec2::splat(size),
    );
    let resp = ui
        .interact(btn, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Tải về máy (thư mục Downloads)");
    let alpha = if resp.hovered() { 240 } else { 190 };
    ui.painter().circle_filled(
        btn.center(),
        size * 0.5,
        Color32::from_rgba_unmultiplied(15, 23, 42, alpha),
    );
    draw_lucide_icon(
        ui.painter(),
        btn.center(),
        lucide::DOWNLOAD,
        size * 0.55,
        Color32::WHITE,
    );
    resp.clicked()
}

/// Video thumbnail with a play overlay and the title below. With `tex` `None` it draws an
/// empty box of the declared video size, holding the space until the thumbnail loads.
pub(in crate::gui) fn render_video_thumb_block(
    ui: &mut egui::Ui,
    tex: Option<&TextureHandle>,
    key: &str,
    msg: &ChatMessage,
    title_str: &str,
    text_col: Color32,
    max_text_width: f32,
) -> Option<BubbleAction> {
    let tex_size = tex.map(|t| t.size());
    if tex_size.is_some_and(|[tw, th]| tw <= 2 || th <= 2) {
        return None;
    }
    let src = media_source_size(msg, tex_size)?;
    let (thumb_w, img_h) = compute_video_thumb_size(src.x as usize, src.y as usize, max_text_width);
    let size = Vec2::new(thumb_w, img_h);
    let img_resp = match tex {
        Some(tex) => ui.add(
            egui::Image::new(tex)
                .fit_to_exact_size(size)
                .maintain_aspect_ratio(false)
                .rounding(Rounding::same(8.0))
                .sense(Sense::click()),
        ),
        None => {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
            ui.painter()
                .rect_filled(rect, Rounding::same(8.0), text_col.linear_multiply(0.06));
            resp
        }
    }
    .on_hover_cursor(CursorIcon::PointingHand)
    .on_hover_text("Bấm để xem video");
    let pill_r = egui::Rect::from_center_size(img_resp.rect.center(), Vec2::new(46.0, 46.0));
    ui.painter()
        .circle_filled(pill_r.center(), 23.0, Color32::from_black_alpha(140));
    draw_icon_play(
        ui.painter(),
        pill_r.center() + Vec2::new(2.0, 0.0),
        20.0,
        Color32::WHITE,
    );
    let save_clicked =
        media_save_overlay(ui, img_resp.rect, Id::new(("video_save", &msg.id, msg.ts)));
    ui.add_space(4.0);
    ui.label(
        RichText::new(truncate_chars(title_str, 60))
            .size(12.5)
            .color(text_col),
    );
    if save_clicked {
        if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
            return Some(BubbleAction::SaveMedia {
                url: url.to_string(),
                file_name: title_str.to_string(),
            });
        }
    }
    if img_resp.clicked() {
        if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
            return Some(BubbleAction::OpenVideoPlayer {
                url: url.to_string(),
                title: title_str.to_string(),
                sender: msg.sender.clone(),
                time: msg.time.clone(),
                thumb_key: Some(key.to_string()),
            });
        }
    }
    None
}

/// Video bubble: inline thumbnail (Zalo `link_thumb`, photo CDN, or ffmpeg frame) + play overlay.
/// Missing ffmpeg or missing thumbnail falls back to the plain clickable card, never a crash.
#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_video_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
) -> Option<BubbleAction> {
    let raw_title = msg
        .link_title
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or(file_name);
    let title_str = if raw_title.len() > 20 && !raw_title.contains(' ') && !raw_title.contains('.')
    {
        "Video".to_string()
    } else {
        raw_title.to_string()
    };
    let thumb_url = msg
        .link_thumb
        .as_deref()
        .filter(|u| {
            !u.is_empty()
                && (u.starts_with("http://") || u.starts_with("https://"))
                && !u.to_ascii_lowercase().contains("/renewmedia")
        })
        .or_else(|| {
            msg.link_url
                .as_deref()
                .filter(|u| !u.is_empty() && crate::chat::is_zalo_photo_cdn_url(u))
        });
    if let Some(thumb_url) = thumb_url {
        let key = crate::gui::thumb_cache_key(thumb_url);
        crate::gui::queue_sticker_fetch(
            sticker_textures,
            loading_stickers,
            failed_stickers,
            key.clone(),
            thumb_url.to_string(),
        );
        let tex = sticker_textures.get(&key);
        if tex.is_some() {
            crate::gui::mark_texture_used(&key);
        }
        if tex.is_some() || (msg.media_size.is_some() && !failed_stickers.contains_key(&key)) {
            return render_video_thumb_block(
                ui,
                tex,
                &key,
                msg,
                &title_str,
                text_col,
                max_text_width,
            );
        }
    }
    if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
        let key = video_thumb_key(url);
        if !sticker_textures.contains_key(&key)
            && !failed_stickers.contains_key(&key)
            && loading_stickers.insert(key.clone())
        {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::FetchVideoThumbnail {
                    key: key.clone(),
                    url: url.to_string(),
                });
            }
        }
        let tex = sticker_textures.get(&key);
        if tex.is_some() {
            crate::gui::mark_texture_used(&key);
        }
        if tex.is_some()
            || (msg.media_size.is_some()
                && loading_stickers.contains(&key)
                && !failed_stickers.contains_key(&key))
        {
            return render_video_thumb_block(
                ui,
                tex,
                &key,
                msg,
                &title_str,
                text_col,
                max_text_width,
            );
        }
    }
    render_video_fallback_card(ui, msg, &title_str, file_name, text_col, pal)
}

pub(in crate::gui) fn render_video_fallback_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    title_str: &str,
    _file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
) -> Option<BubbleAction> {
    let link_col = if pal.is_dark {
        Color32::from_rgb(97, 175, 239)
    } else {
        pal.primary
    };
    let (icon, kind_label) = attachment_kind_label(AttachmentKind::Video);
    ui.label(
        RichText::new(format!("{icon}  {}", truncate_chars(title_str, 48)))
            .size(13.8)
            .color(text_col)
            .strong(),
    );
    ui.add_space(2.0);
    let sub_resp = ui
        .add(
            egui::Label::new(
                RichText::new(format!("{kind_label} · Bấm để xem"))
                    .size(12.5)
                    .color(link_col),
            )
            .sense(Sense::click()),
        )
        .on_hover_cursor(CursorIcon::PointingHand);
    if sub_resp.clicked() {
        if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
            return Some(BubbleAction::OpenVideoPlayer {
                url: url.to_string(),
                title: title_str.to_string(),
                sender: msg.sender.clone(),
                time: msg.time.clone(),
                thumb_key: None,
            });
        }
    }
    None
}

/// Voice bubble: play button + duration. Playback downloads bytes on the worker
/// then opens them in the OS default player (no new audio dep).
pub(in crate::gui) fn render_voice_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    kind: AttachmentKind,
    file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
    max_text_width: f32,
) -> Option<BubbleAction> {
    let (icon, kind_label) = attachment_kind_label(kind);
    let duration = voice_duration_secs(msg);
    let mut action = None;
    ui.horizontal(|ui| {
        let play_resp = ui
            .add(
                egui::Button::new("")
                    .min_size(Vec2::new(34.0, 34.0))
                    .rounding(Rounding::same(17.0))
                    .fill(pal.primary),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Bấm để nghe tin nhắn thoại");
        draw_icon_play(
            ui.painter(),
            play_resp.rect.center() + Vec2::new(1.5, 0.0),
            15.0,
            pal.primary_fg,
        );
        if play_resp.clicked() {
            if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                action = Some(BubbleAction::PlayVoice {
                    url: url.to_string(),
                    file_name: file_name.to_string(),
                    msg_id: msg.id.clone(),
                });
            }
        }
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("{icon}  {kind_label}"))
                    .size(12.8)
                    .color(text_col)
                    .strong(),
            );
            // Vector waveform bars deterministically seeded by message id
            let wave_w = (max_text_width - 52.0).clamp(56.0, 148.0);
            let bar_count = ((wave_w / 5.0) as usize).clamp(8, 24);
            let (wave_rect, _) = ui.allocate_exact_size(Vec2::new(wave_w, 16.0), Sense::hover());
            let mut seed = msg.id.bytes().fold(0x9E37_79B9_7F4A_7C15_u64, |acc, b| {
                acc.rotate_left(5) ^ (b as u64)
            });
            for i in 0..bar_count {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let amp = 0.25 + ((seed >> 48) as f32 / 65535.0) * 0.72;
                let bh = (14.0 * amp).max(3.5);
                let bx = wave_rect.left() + (i as f32) * 5.0 + 1.5;
                if bx + 2.5 <= wave_rect.right() {
                    let bar_r = Rect::from_center_size(
                        Pos2::new(bx, wave_rect.center().y),
                        Vec2::new(2.5, bh),
                    );
                    ui.painter()
                        .rect_filled(bar_r, Rounding::same(1.2), pal.primary);
                }
            }
            ui.label(
                RichText::new(format_duration_mmss(duration))
                    .size(11.5)
                    .color(text_col.linear_multiply(0.75)),
            );
        });
    });
    action
}

/// File/doc bubble: per-type icon + name + meta line + "Mở"/"Lưu về máy" buttons.
/// PDF first-page render was evaluated and deliberately skipped: no pdf-render dep exists
/// in the tree and adding a heavy renderer for a thumbnail is not worth it, so PDF/office
/// files get a classified card + open-outside instead. Preview text (when extracted)
/// renders inline below the buttons.
/// Extensions whose text can be extracted in-app (matches `doc_preview::extract_text`).
pub(in crate::gui) fn previewable_ext(file_name: &str) -> bool {
    matches!(
        file_name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "pdf"
            | "doc"
            | "docx"
            | "xls"
            | "xlsx"
            | "xlsm"
            | "xlsb"
            | "ods"
            | "ppt"
            | "pptx"
            | "txt"
            | "csv"
            | "tsv"
            | "md"
            | "log"
            | "json"
            | "xml"
            | "yaml"
            | "yml"
            | "ini"
            | "toml"
            | "rtf"
    )
}

#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn render_doc_card(
    ui: &mut egui::Ui,
    msg: &ChatMessage,
    kind: AttachmentKind,
    file_name: &str,
    text_col: Color32,
    pal: &ThemePalette,
    preview: Option<&str>,
    preview_loading: bool,
    preview_error: Option<&str>,
) -> Option<BubbleAction> {
    let (icon, kind_label) = attachment_kind_label(kind);
    let mut action = None;

    // 1. Header: 40x40 Icon Badge on left + File Name & Metadata on right
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(10.0, 0.0);
        let (badge_rect, _) = ui.allocate_exact_size(Vec2::new(40.0, 40.0), Sense::hover());
        let badge_bg = if pal.is_dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 14)
        } else {
            pal.bg_elevated
        };
        ui.painter()
            .rect_filled(badge_rect, Rounding::same(8.0), badge_bg);
        ui.painter().rect_stroke(
            badge_rect,
            Rounding::same(8.0),
            Stroke::new(1.0_f32, pal.border),
        );

        let icon_col = match kind {
            AttachmentKind::Pdf => Color32::from_rgb(235, 87, 87),
            AttachmentKind::Word => Color32::from_rgb(45, 120, 240),
            AttachmentKind::Excel => Color32::from_rgb(39, 174, 96),
            AttachmentKind::PowerPoint => Color32::from_rgb(242, 153, 74),
            AttachmentKind::Archive => Color32::from_rgb(242, 201, 76),
            _ => pal.primary,
        };
        draw_lucide_icon(ui.painter(), badge_rect.center(), icon, 20.0, icon_col);

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(0.0, 2.0);
            let display_name = truncate_chars(file_name, 50);
            ui.add(
                egui::Label::new(
                    RichText::new(display_name)
                        .size(13.5)
                        .color(text_col)
                        .strong(),
                )
                .wrap(),
            )
            .on_hover_text(file_name);

            let ext = if file_name.contains('.') {
                file_name
                    .rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_uppercase()
            } else {
                String::new()
            };
            let meta = if ext.is_empty() {
                kind_label.to_string()
            } else {
                format!("{kind_label} · {ext}")
            };
            ui.label(
                RichText::new(meta)
                    .size(11.5)
                    .color(text_col.linear_multiply(0.7)),
            );
        });
    });

    ui.add_space(8.0);

    // 2. Action buttons: harmonious dimensions, matching rounding and styling
    let secondary_btn_fill = if pal.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
    } else {
        pal.bg_elevated
    };
    let primary_btn_fill = pal.primary;
    let secondary_btn_stroke = Stroke::new(1.0_f32, pal.border);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(8.0, 0.0);
        let open_resp = ui
            .add(
                egui::Button::new(
                    RichText::new("Mở")
                        .size(12.0)
                        .color(Color32::WHITE)
                        .strong(),
                )
                .fill(primary_btn_fill)
                .stroke(Stroke::NONE)
                .rounding(Rounding::same(6.0))
                .min_size(Vec2::new(64.0, 28.0)),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Mở bằng ứng dụng mặc định / trình duyệt");
        if open_resp.clicked() {
            if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                if !url.to_ascii_lowercase().contains("/renewmedia") {
                    let _ = open_external_url(url);
                } else {
                    action = Some(BubbleAction::DownloadFile {
                        url: url.to_string(),
                        file_name: file_name.to_string(),
                    });
                }
            }
        }
        let save_resp = ui
            .add(
                egui::Button::new(RichText::new("Lưu về máy").size(12.0).color(text_col))
                    .fill(secondary_btn_fill)
                    .stroke(secondary_btn_stroke)
                    .rounding(Rounding::same(6.0))
                    .min_size(Vec2::new(96.0, 28.0)),
            )
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Tải và lưu tập tin về máy tính");
        if save_resp.clicked() {
            if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                action = Some(BubbleAction::DownloadFile {
                    url: url.to_string(),
                    file_name: file_name.to_string(),
                });
            }
        }
    });
    // Inline preview snippet (text đã trích, session-only) hoặc nút "Xem trước".
    if let Some(text) = preview {
        let snippet = crate::doc_preview::snippet_lines(text, 6);
        ui.add_space(2.0);
        egui::Frame::none()
            .fill(pal.bg_elevated)
            .inner_margin(Margin::symmetric(8.0, 6.0))
            .stroke(Stroke::new(1.0_f32, pal.border))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(snippet)
                        .size(11.5)
                        .color(text_col.linear_multiply(0.75)),
                );
            });
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let full_resp = ui
                .add(
                    egui::Button::new(RichText::new("Xem đầy đủ").size(12.5).color(text_col))
                        .fill(secondary_btn_fill)
                        .stroke(secondary_btn_stroke)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(92.0, 26.0)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Mở toàn bộ nội dung trong app");
            if full_resp.clicked() {
                action = Some(BubbleAction::OpenDocViewer {
                    msg_id: msg.id.clone(),
                    file_name: file_name.to_string(),
                });
            }
        });
    } else if preview_loading {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new("Đang trích nội dung…")
                    .size(12.0)
                    .color(text_col.linear_multiply(0.7)),
            );
        });
    } else if let Some(err) = preview_error {
        ui.add_space(2.0);
        ui.label(
            RichText::new(format!("Lỗi: {err}"))
                .size(12.0)
                .color(pal.danger_text),
        );
    } else if previewable_ext(file_name) {
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            let prev_resp = ui
                .add(
                    egui::Button::new(RichText::new("Xem trước").size(12.5).color(text_col))
                        .fill(secondary_btn_fill)
                        .stroke(secondary_btn_stroke)
                        .rounding(Rounding::same(6.0))
                        .min_size(Vec2::new(92.0, 26.0)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_text("Đọc nội dung ngay trong app");
            if prev_resp.clicked() {
                if let Some(url) = msg.link_url.as_deref().filter(|u| !u.is_empty()) {
                    action = Some(BubbleAction::FetchDocPreview {
                        url: url.to_string(),
                        file_name: file_name.to_string(),
                        msg_id: msg.id.clone(),
                    });
                }
            }
        });
    }
    ui.add_space(4.0);
    action
}

/// Best-effort voice duration in seconds from `history_source` params (`duration`, `fileSize`).
/// Unknown durations render as `--:--`; never fabricates a value.
pub(in crate::gui) fn voice_duration_secs(msg: &ChatMessage) -> Option<u64> {
    let from_src = msg.history_source.as_ref().and_then(|v| {
        v.get("meta")
            .and_then(|m| m.get("attachsList"))
            .and_then(|a| a.as_array())
            .and_then(|a| a.first())
            .or(Some(v))
    });
    from_src.and_then(|node| {
        let raw: u64 = node
            .get("duration")
            .or_else(|| node.get("dur"))
            .or_else(|| node.get("time"))
            .and_then(|d| match d {
                serde_json::Value::Number(n) => {
                    n.as_u64().or_else(|| n.as_i64().map(|i| i.max(0) as u64))
                }
                serde_json::Value::String(s) => s.trim().parse::<u64>().ok(),
                _ => None,
            })?;
        // Params voice Zalo là ms (vd 1610); >3600 thì chắc chắn là ms.
        Some(if raw > 3600 { raw / 1000 } else { raw })
    })
}

pub(in crate::gui) fn format_duration_mmss(secs: Option<u64>) -> String {
    match secs {
        Some(s) => format!("{:02}:{:02}", s / 60, s % 60),
        None => "--:--".to_string(),
    }
}

pub(in crate::gui) fn is_zalo_file_or_video_message(msg: &ChatMessage) -> bool {
    let trimmed = strip_recall_prefix(&msg.text);
    msg.kind == crate::message_model::MessageKind::Video
        || msg.kind == crate::message_model::MessageKind::File
        || matches!(
            msg.link_src.as_deref(),
            Some("Tập tin Zalo") | Some("Video Zalo")
        )
        || trimmed.starts_with("[Tập tin]")
        || trimmed.starts_with("[Video]")
        || trimmed.starts_with("[Tin nhắn thoại]")
        || msg.link_url.as_deref().is_some_and(|u| {
            let l = u.to_ascii_lowercase();
            l.contains("/renewmedia") || l.contains("video-") || l.contains(".dlmd.me")
        })
}

/// Full-size URL the image viewer opens for a photo message (falls back to the thumb).
pub(in crate::gui) fn photo_open_target(msg: &ChatMessage, thumb_url: &str) -> String {
    msg.link_url
        .as_deref()
        .filter(|u| !u.is_empty() && crate::chat::is_safe_external_image_url(u))
        .or(Some(thumb_url).filter(|u| crate::chat::is_safe_external_image_url(u)))
        .unwrap_or(thumb_url)
        .to_string()
}

pub(in crate::gui) fn photo_primary_url(msg: &ChatMessage) -> Option<&str> {
    if let Some(th) = msg
        .link_thumb
        .as_deref()
        .filter(|u| !u.is_empty() && crate::chat::is_zalo_photo_cdn_url(u))
    {
        return Some(th);
    }
    if let Some(lu) = msg
        .link_url
        .as_deref()
        .filter(|u| !u.is_empty() && crate::chat::is_zalo_photo_cdn_url(u))
    {
        return Some(lu);
    }
    let t = strip_recall_prefix(&msg.text);
    if crate::chat::is_zalo_photo_cdn_url(t) {
        return Some(t);
    }
    if let Some(pos) = t.find("https://").or_else(|| t.find("http://")) {
        let after = &t[pos..];
        let end = after.find(char::is_whitespace).unwrap_or(after.len());
        let candidate = after[..end].trim_end_matches([')', ']', ',', ';', '>']);
        if crate::chat::is_zalo_photo_cdn_url(candidate) {
            return Some(candidate);
        }
    }
    None
}

pub(in crate::gui) fn photo_effective_url<'a>(
    msg: &'a ChatMessage,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
) -> Option<&'a str> {
    let original = msg
        .photo_original_url
        .as_deref()
        .filter(|url| crate::chat::is_safe_external_image_url(url));
    let primary = photo_primary_url(msg).or(original)?;
    let mut current = primary;
    for candidate in [msg.link_url.as_deref(), original].into_iter().flatten() {
        let key = crate::gui::thumb_cache_key(current);
        if !crate::gui::is_sticker_fetch_exhausted(failed_stickers, &key) {
            break;
        }
        if candidate != primary
            && (crate::chat::is_zalo_photo_cdn_url(candidate)
                || crate::chat::is_safe_external_image_url(candidate))
        {
            current = candidate;
        }
    }
    Some(current)
}

/// For each message in display order: the album run length when it starts a run of two or
/// more consecutive photos from the same side and sender sharing a `media_group` id (or sent
/// consecutively within a short burst when `media_group` is absent), `0` when it belongs to a
/// run started earlier (not drawn on its own), and `1` otherwise.
pub(crate) fn album_run_lengths(msgs: &[&ChatMessage]) -> Vec<usize> {
    let is_eligible_photo = |m: &ChatMessage| -> bool {
        let text = m.text.trim();
        let recalled = text == "[Tin nhắn đã thu hồi]" || text.starts_with("[Đã thu hồi]");
        !recalled && is_zalo_photo_message(m)
    };
    let album_key = |m: &ChatMessage| -> Option<(String, bool, String)> {
        let group = m.media_group.as_ref()?;
        let sender_key = if m.is_outgoing {
            String::new()
        } else {
            m.sender.clone()
        };
        is_eligible_photo(m).then(|| (group.id.clone(), m.is_outgoing, sender_key))
    };
    let mut out = vec![1usize; msgs.len()];
    let mut i = 0;
    while i < msgs.len() {
        if let Some(key) = album_key(msgs[i]) {
            let mut end = i + 1;
            while end < msgs.len() && album_key(msgs[end]).as_ref() == Some(&key) {
                end += 1;
            }
            if end - i >= 2 {
                out[i] = end - i;
                for slot in &mut out[i + 1..end] {
                    *slot = 0;
                }
            }
            i = end;
            continue;
        }
        if is_eligible_photo(msgs[i]) && msgs[i].media_group.is_none() && msgs[i].ts > 0 {
            let mut end = i + 1;
            while end < msgs.len()
                && end - i < 9
                && is_eligible_photo(msgs[end])
                && msgs[end].media_group.is_none()
                && msgs[end].ts > 0
                && msgs[end].is_outgoing == msgs[i].is_outgoing
                && (msgs[end].is_outgoing || msgs[end].sender == msgs[i].sender)
                && (msgs[end].ts - msgs[end - 1].ts).abs() <= 15_000
            {
                end += 1;
            }
            if end - i >= 2 {
                out[i] = end - i;
                for slot in &mut out[i + 1..end] {
                    *slot = 0;
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }
    out
}

/// On-screen size of a single photo whose source is `src` pixels: at most 360 pt wide (never
/// past the text area) and 340 pt tall, never upscaled, with floors so small images stay easy
/// to click.
pub fn photo_display_size(src: Vec2, max_text_width: f32) -> Vec2 {
    let max_w = max_text_width
        .min(360.0)
        .max(110.0_f32.min(max_text_width.max(1.0)));
    let max_h = 340.0_f32;
    let (w, h) = (src.x.max(1.0), src.y.max(1.0));
    let scale = (max_w / w).min(max_h / h).min(1.0);
    Vec2::new(
        (w * scale).clamp(max_w.min(140.0), max_w).ceil(),
        (h * scale).clamp(90.0_f32.min(max_h), max_h).ceil(),
    )
}

/// Source size to lay out a single photo or video with. The sender's declared size wins, so the
/// loading placeholder and the loaded thumbnail take the same space. Once the thumbnail (`texture` pixels)
/// is loaded, the declared size is kept only if its aspect ratio matches the thumbnail's, so a
/// wrong or rotated declaration never stretches the image. `None` when neither is known.
pub fn media_source_size(msg: &ChatMessage, texture: Option<[usize; 2]>) -> Option<Vec2> {
    let declared = msg
        .media_size
        .filter(|&[w, h]| w > 0 && h > 0)
        .map(|[w, h]| Vec2::new(w as f32, h as f32));
    let texture = texture
        .filter(|&[tw, th]| tw > 0 && th > 0)
        .map(|[tw, th]| Vec2::new(tw as f32, th as f32));
    match (declared, texture) {
        (Some(d), Some(t)) if ((d.x / d.y) / (t.x / t.y) - 1.0).abs() > 0.03 => Some(t),
        (Some(d), _) => Some(d),
        (None, t) => t,
    }
}

/// Width of an album grid: up to 360 pt, never wider than the bubble's text area.
pub(in crate::gui) fn album_grid_width(max_text_width: f32) -> f32 {
    max_text_width.min(360.0).floor()
}

/// Pre-measure exact rendered width of an album grid: sum of tile widths plus gaps.
pub(in crate::gui) fn album_rendered_width(count: usize, max_text_width: f32) -> f32 {
    let cols = album_columns(count);
    let gap = 3.0_f32;
    let grid_w = album_grid_width(max_text_width);
    let tile = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let actual_cols = count.min(cols);
    (tile * actual_cols as f32 + gap * (actual_cols.saturating_sub(1) as f32)).min(grid_w)
}

/// Columns for an album grid: pairs and quads read best two-wide, everything else three-wide.
pub(in crate::gui) fn album_columns(count: usize) -> usize {
    match count {
        0..=2 | 4 => 2,
        _ => 3,
    }
}

/// UV sub-rectangle that center-crops a `tw`×`th` texture to a square tile ("cover").
pub(in crate::gui) fn cover_uv(tw: f32, th: f32) -> Rect {
    cover_uv_for(tw, th, 1.0)
}

/// UV sub-rectangle that center-crops a `tw`×`th` texture to a box of aspect ratio `target`
/// (width / height), so it fills the box without stretching.
pub fn cover_uv_for(tw: f32, th: f32, target: f32) -> Rect {
    if tw <= 0.0 || th <= 0.0 || target <= 0.0 || !target.is_finite() {
        return Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    }
    let ratio = (tw / th) / target;
    if ratio > 1.0 {
        let span = 1.0 / ratio;
        let start = (1.0 - span) / 2.0;
        Rect::from_min_max(Pos2::new(start, 0.0), Pos2::new(start + span, 1.0))
    } else {
        let span = ratio;
        let start = (1.0 - span) / 2.0;
        Rect::from_min_max(Pos2::new(0.0, start), Pos2::new(1.0, start + span))
    }
}

/// Size of a link preview's thumbnail box. Zalo sends no size for these, so the box is fixed
/// and the thumbnail is center-cropped into it.
pub(in crate::gui) fn link_thumb_box_size(max_text_width: f32) -> Vec2 {
    let w = max_text_width.min(260.0);
    Vec2::new(w, (w * 0.56).min(132.0).round())
}

/// Size of an image file's preview: a fixed 4:3 box, since files carry no image size.
pub fn image_file_preview_size(max_text_width: f32) -> (f32, f32) {
    compute_video_thumb_size(4, 3, max_text_width)
}

/// Draw an album as a grid of square, center-cropped thumbnails; clicking a tile opens it.
#[allow(clippy::too_many_arguments)]
pub(in crate::gui) fn render_photo_album_grid(
    ui: &mut egui::Ui,
    album: &[(usize, &ChatMessage)],
    sender_label: &str,
    pal: &ThemePalette,
    text_col: Color32,
    max_text_width: f32,
    sticker_textures: &HashMap<String, TextureHandle>,
    loading_stickers: &mut HashSet<String>,
    failed_stickers: &HashMap<String, (u8, std::time::Instant)>,
    emoji_textures: &HashMap<String, TextureHandle>,
) -> Option<BubbleAction> {
    let mut action = None;
    let mut members: Vec<(usize, &ChatMessage)> = album.to_vec();
    members.sort_by_key(|(_, m)| m.media_group.as_ref().map(|g| g.index).unwrap_or(0));
    let cols = album_columns(members.len());
    let gap = 3.0_f32;
    let grid_w = album_grid_width(max_text_width);
    let tile = ((grid_w - gap * (cols as f32 - 1.0)) / cols as f32).floor();

    ui.spacing_mut().item_spacing = Vec2::splat(gap);
    for row in members.chunks(cols) {
        ui.horizontal(|ui| {
            for &(member_idx, m) in row {
                let Some(thumb_url) = photo_effective_url(m, failed_stickers) else {
                    continue;
                };
                let key = crate::gui::thumb_cache_key(thumb_url);
                crate::gui::queue_sticker_fetch(
                    sticker_textures,
                    loading_stickers,
                    failed_stickers,
                    key.clone(),
                    thumb_url.to_string(),
                );
                let open_target = m
                    .link_url
                    .as_deref()
                    .filter(|u| !u.is_empty() && crate::chat::is_zalo_photo_cdn_url(u))
                    .unwrap_or(thumb_url)
                    .to_string();
                let size = Vec2::splat(tile);
                let is_exhausted = !sticker_textures.contains_key(&key)
                    && crate::gui::is_sticker_fetch_exhausted(failed_stickers, &key);
                let resp = match sticker_textures.get(&key) {
                    Some(tex) => {
                        crate::gui::mark_texture_used(&key);
                        let [tw, th] = tex.size();
                        ui.add(
                            egui::Image::new(tex)
                                .uv(cover_uv(tw as f32, th as f32))
                                .fit_to_exact_size(size)
                                .maintain_aspect_ratio(false)
                                .rounding(Rounding::same(6.0))
                                .sense(Sense::click()),
                        )
                    }
                    None => {
                        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                        ui.painter().rect_filled(
                            rect,
                            Rounding::same(6.0),
                            text_col.linear_multiply(0.06),
                        );
                        draw_icon_image(
                            ui.painter(),
                            rect.center() - Vec2::new(0.0, if is_exhausted { 8.0 } else { 0.0 }),
                            20.0,
                            text_col.linear_multiply(0.4),
                        );
                        if is_exhausted {
                            ui.painter().text(
                                rect.center() + Vec2::new(0.0, 14.0),
                                egui::Align2::CENTER_CENTER,
                                "Lỗi ảnh",
                                FontId::proportional(10.5),
                                text_col.linear_multiply(0.65),
                            );
                        }
                        resp
                    }
                };
                if resp.hovered() {
                    ui.painter().rect_stroke(
                        resp.rect,
                        Rounding::same(6.0),
                        Stroke::new(1.6_f32, pal.primary),
                    );
                }
                let save_clicked =
                    media_save_overlay(ui, resp.rect, Id::new(("album_save", &m.id, m.ts)));
                // Each tile has its own menu so reply / delete / recall hit this photo,
                // not the album's first one.
                if let Some(tile_action) = bubble_context_menu(
                    ui,
                    &resp,
                    m,
                    member_idx,
                    pal,
                    emoji_textures,
                    true,
                    sender_label,
                    false,
                ) {
                    action = Some(BubbleAction::AlbumMember {
                        idx: member_idx,
                        action: Box::new(tile_action),
                    });
                }
                let open_clicked = resp
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(if is_exhausted {
                        "Ảnh không khả dụng · Nhấn để thử tải lại"
                    } else {
                        "Bấm để xem ảnh phóng to trong ứng dụng"
                    })
                    .clicked();
                if save_clicked {
                    action = Some(BubbleAction::SaveMedia {
                        url: open_target,
                        file_name: "Hình ảnh".to_string(),
                    });
                } else if open_clicked {
                    if is_exhausted {
                        action = Some(BubbleAction::RetryMediaFetch {
                            key,
                            url: thumb_url.to_string(),
                        });
                    } else {
                        action = Some(BubbleAction::OpenImagePopup {
                            tex_key: key,
                            full_url: open_target,
                            title: "Hình ảnh".to_string(),
                            sender: sender_label.to_string(),
                            time: m.time.clone(),
                        });
                    }
                }
            }
        });
    }
    if let Some(cap) = members
        .iter()
        .find_map(|(_, m)| extract_photo_user_caption(m))
    {
        ui.add_space(5.0);
        if let Some(name) = render_chat_markdown_block(ui, cap, text_col, pal) {
            if action.is_none() {
                action = Some(BubbleAction::OpenMentionProfile { name });
            }
        }
    }
    action
}

pub(in crate::gui) fn is_zalo_photo_message(msg: &ChatMessage) -> bool {
    if is_sticker_message(msg).is_some() || is_zalo_file_or_video_message(msg) {
        return false;
    }
    // msgType photo là authoritative (#118): server đã bảo đây là ảnh thì render
    // ảnh, kể cả khi link_url lạ/không thuộc allowlist CDN (host mới, renewmedia).
    let trimmed = strip_recall_prefix(&msg.text);
    if msg.link_src.as_deref() == Some("Hình ảnh Zalo")
        || trimmed == "[Hình ảnh]"
        || trimmed.starts_with("[Hình ảnh] ")
    {
        return true;
    }
    // Marked photo (link_src/[Hình ảnh]) giữ photo card + viewer kể cả khi
    // link_url extensionless/host lạ — mở bằng photo_primary_url an toàn (#2508).
    let marked_photo = msg.link_src.as_deref() == Some("Hình ảnh Zalo")
        || trimmed == "[Hình ảnh]"
        || trimmed.starts_with("[Hình ảnh] ");
    // If link_url points to a non-image webpage (e.g. YouTube, Google Docs, News), it is a rich link card, not a photo message.
    if !marked_photo {
        if let Some(lu) = msg.link_url.as_deref() {
            if !lu.is_empty() && !crate::chat::is_zalo_photo_cdn_url(lu) {
                return false;
            }
        }
    }
    msg.link_src.as_deref() == Some("Hình ảnh Zalo")
        || trimmed == "[Hình ảnh]"
        || trimmed.starts_with("[Hình ảnh] ")
        || msg
            .link_url
            .as_deref()
            .is_some_and(crate::chat::is_zalo_photo_cdn_url)
        || msg
            .link_thumb
            .as_deref()
            .is_some_and(crate::chat::is_zalo_photo_cdn_url)
        || crate::chat::is_zalo_photo_cdn_url(trimmed)
        || photo_primary_url(msg).is_some()
}

pub(in crate::gui) fn extract_photo_user_caption(msg: &ChatMessage) -> Option<&str> {
    let is_valid_caption = |s: &str| -> bool {
        let t = s.trim();
        if t.is_empty() || t == "[Hình ảnh]" {
            return false;
        }
        let lower = t.to_ascii_lowercase();
        if [
            ".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".jfif", ".tiff",
        ]
        .iter()
        .any(|ext| lower.ends_with(ext))
        {
            return false;
        }
        !t.starts_with("http://")
            && !t.starts_with("https://")
            && !t.ends_with(".zdn.vn")
            && !t.ends_with(".zadn.vn")
            && !t.ends_with(".dlfl.vn")
            && !t.contains("photo-stal")
            && !t.contains("zpcloud")
            && !t.contains("zpg-r")
            && Some(t) != msg.link_src.as_deref()
    };
    if let Some(desc) = msg.link_desc.as_deref().map(str::trim) {
        if is_valid_caption(desc) {
            return Some(desc);
        }
    }
    let mut trimmed = msg.text.trim();
    if let Some(s) = trimmed.strip_prefix("[Đã thu hồi]") {
        trimmed = s.trim();
    }
    let stripped = trimmed
        .strip_prefix("[Hình ảnh]")
        .map(str::trim)
        .unwrap_or(trimmed);
    if is_valid_caption(stripped) {
        Some(stripped)
    } else {
        None
    }
}
/// Badge `⏳ còn …` cho tin trong thread bật vanish. `None` = không hiển thị.
pub(in crate::gui) fn vanish_badge_label(remain_ms: Option<i64>) -> Option<String> {
    let ms = remain_ms?;
    if ms <= 0 {
        return None;
    }
    Some(format!("⏳ {}", format_vanish_remaining(ms)))
}

/// Format thời gian còn lại ngắn gọn: `59p`, `23g`, `6ng`.
pub(in crate::gui) fn format_vanish_remaining(remain_ms: i64) -> String {
    if remain_ms <= 0 {
        return "hết hạn".to_string();
    }
    let secs = remain_ms / 1000;
    if secs < 3600 {
        let m = (secs / 60).max(1);
        format!("{m}p")
    } else if secs < 86_400 {
        format!("{}g", secs / 3600)
    } else {
        format!("{}ng", secs / 86_400)
    }
}
