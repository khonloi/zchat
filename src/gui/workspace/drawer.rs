//! Conversation and group Info Drawer panel extracted from workspace shell.

use super::*;
use crate::gui::components::{
    full_width_secondary_button, hairline_left, hairline_top, panel_header, search_input,
    SearchInputOpts,
};

#[allow(clippy::type_complexity)]
impl ZaloGuiApp {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_info_drawer(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
        thread_meta: &Option<(
            String,
            String,
            Option<String>,
            bool,
            usize,
            Option<crate::chat::VanishSetting>,
        )>,
        selected_is_oa: bool,
        show_info_drawer: bool,
        drawer_w: f32,
        is_compact_w: bool,
        drawer_slide_t: f32,
        open_chat_member: &mut Option<crate::chat::SidebarMember>,
        view_profile_member: &mut Option<String>,
    ) {
        if show_info_drawer {
            if let Some((ref d_id, ref d_name, ref d_ava, d_is_group, d_msg_count, ref d_vanish)) =
                *thread_meta
            {
                let (shared_photos, shared_files, shared_links, pinned_msgs) =
                    if let Some((c_id, c_gen, c_idx, photos, files, links, pins)) =
                        &self.drawer_scan_cache
                    {
                        if *c_id == *d_id
                            && *c_gen == self.threads_generation
                            && *c_idx == self.selected_thread_index
                        {
                            (
                                std::sync::Arc::clone(photos),
                                std::sync::Arc::clone(files),
                                std::sync::Arc::clone(links),
                                std::sync::Arc::clone(pins),
                            )
                        } else {
                            self.drawer_scan_cache = None;
                            (
                                std::sync::Arc::new(Vec::new()),
                                std::sync::Arc::new(Vec::new()),
                                std::sync::Arc::new(Vec::new()),
                                std::sync::Arc::new(Vec::new()),
                            )
                        }
                    } else {
                        (
                            std::sync::Arc::new(Vec::new()),
                            std::sync::Arc::new(Vec::new()),
                            std::sync::Arc::new(Vec::new()),
                            std::sync::Arc::new(Vec::new()),
                        )
                    };

                let (shared_photos, shared_files, shared_links, pinned_msgs) = if self
                    .drawer_scan_cache
                    .is_some()
                {
                    (shared_photos, shared_files, shared_links, pinned_msgs)
                } else {
                    let photos = std::sync::Arc::new(
                        self.threads
                            .get(self.selected_thread_index)
                            .map(|t| {
                                t.messages
                                    .iter()
                                    .rev()
                                    .filter_map(|m| {
                                        let is_photo = is_zalo_photo_message(m)
                                            || m.link_src.as_deref() == Some("Hình ảnh Zalo")
                                            || m.text.trim() == "[Hình ảnh]"
                                            || m.text.trim().starts_with("[Hình ảnh] ");
                                        if is_sticker_message(m).is_some() || !is_photo {
                                            return None;
                                        }
                                        let thumb = photo_primary_url(m)
                                            .or(m.link_thumb.as_deref())
                                            .or(m.link_url.as_deref())
                                            .filter(|u| !u.is_empty())?;
                                        let full =
                                            m.link_url.as_deref().unwrap_or(thumb).to_string();
                                        let title = m
                                            .link_title
                                            .clone()
                                            .unwrap_or_else(|| "Hình ảnh đã chia sẻ".into());
                                        Some((
                                            crate::gui::thumb_cache_key(thumb),
                                            thumb.to_string(),
                                            full,
                                            title,
                                        ))
                                    })
                                    .take(40)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );

                    let files = std::sync::Arc::new(
                        self.threads
                            .get(self.selected_thread_index)
                            .map(|t| {
                                t.messages
                                    .iter()
                                    .rev()
                                    .filter_map(|m| {
                                        if !is_zalo_file_or_video_message(m) {
                                            return None;
                                        }
                                        let url = m.link_url.as_deref().unwrap_or("").to_string();
                                        let fname = crate::chat::resolve_attachment_file_name(
                                            m.link_title.as_deref(),
                                            m.text.trim(),
                                            &url,
                                        );
                                        let display_name = if fname.trim().is_empty() {
                                            m.link_title
                                                .clone()
                                                .filter(|s| !s.trim().is_empty())
                                                .unwrap_or_else(|| m.text.trim().to_string())
                                        } else {
                                            fname
                                        };
                                        let lower = display_name.to_ascii_lowercase();
                                        let (badge, bcol, kind_lbl): (&'static str, Color32, &str) =
                                            if lower.ends_with(".doc") || lower.ends_with(".docx") {
                                                ("W", pal.file_badge_fg("word"), "Word")
                                            } else if lower.ends_with(".xls")
                                                || lower.ends_with(".xlsx")
                                                || lower.ends_with(".csv")
                                            {
                                                ("X", pal.file_badge_fg("excel"), "Excel")
                                            } else if lower.ends_with(".ppt")
                                                || lower.ends_with(".pptx")
                                            {
                                                ("P", pal.file_badge_fg("powerpoint"), "PowerPoint")
                                            } else if lower.ends_with(".pdf") {
                                                ("PDF", pal.file_badge_fg("pdf"), "PDF")
                                            } else if lower.ends_with(".mp4")
                                                || lower.ends_with(".mov")
                                                || lower.ends_with(".mkv")
                                                || lower.ends_with(".webm")
                                                || m.link_src.as_deref() == Some("Video Zalo")
                                                || m.text.trim().starts_with("[Video]")
                                            {
                                                ("PLAY", pal.file_badge_fg("video"), "Video")
                                            } else if lower.ends_with(".zip")
                                                || lower.ends_with(".rar")
                                                || lower.ends_with(".7z")
                                            {
                                                ("ZIP", pal.file_badge_fg("archive"), "Nén")
                                            } else {
                                                (
                                                    lucide::FILE_TEXT,
                                                    pal.file_badge_fg("other"),
                                                    "Tập tin",
                                                )
                                            };
                                        let sub_lbl = m
                                            .link_desc
                                            .as_deref()
                                            .filter(|s| !s.trim().is_empty() && s.len() < 24)
                                            .map(str::to_string)
                                            .unwrap_or_else(|| kind_lbl.to_string());
                                        Some((
                                            m.id.clone(),
                                            display_name,
                                            url,
                                            badge,
                                            bcol,
                                            sub_lbl,
                                            m.time.clone(),
                                        ))
                                    })
                                    .take(30)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );

                    let links = std::sync::Arc::new(
                        self.threads
                            .get(self.selected_thread_index)
                            .map(|t| {
                                t.messages
                                    .iter()
                                    .rev()
                                    .filter_map(|m| {
                                        if is_sticker_message(m).is_some()
                                            || is_zalo_photo_message(m)
                                            || is_zalo_file_or_video_message(m)
                                        {
                                            return None;
                                        }
                                        let raw_url = m
                                            .link_url
                                            .as_deref()
                                            .filter(|u| {
                                                u.starts_with("http://")
                                                    || u.starts_with("https://")
                                            })
                                            .or_else(|| {
                                                let txt = m.text.trim();
                                                let pos = txt
                                                    .find("https://")
                                                    .or_else(|| txt.find("http://"))?;
                                                let after = &txt[pos..];
                                                let end = after
                                                    .find(char::is_whitespace)
                                                    .unwrap_or(after.len());
                                                Some(&after[..end])
                                            })?;
                                        if crate::chat::is_zalo_photo_cdn_url(raw_url) {
                                            return None;
                                        }
                                        let domain = raw_url
                                            .split("://")
                                            .nth(1)
                                            .unwrap_or(raw_url)
                                            .split('/')
                                            .next()
                                            .unwrap_or("link")
                                            .trim_start_matches("www.")
                                            .to_string();
                                        let title = m
                                            .link_title
                                            .as_deref()
                                            .filter(|s| !s.trim().is_empty())
                                            .unwrap_or(raw_url)
                                            .to_string();
                                        Some((title, raw_url.to_string(), domain, m.time.clone()))
                                    })
                                    .take(30)
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );

                    let pins = std::sync::Arc::new(
                        self.threads
                            .get(self.selected_thread_index)
                            .map(|t| {
                                t.messages
                                    .iter()
                                    .rev()
                                    .filter(|m| m.is_pinned)
                                    .map(|m| {
                                        (
                                            m.id.clone(),
                                            m.sender.clone(),
                                            m.text.clone(),
                                            m.time.clone(),
                                        )
                                    })
                                    .collect()
                            })
                            .unwrap_or_default(),
                    );

                    self.drawer_scan_cache = Some((
                        d_id.clone(),
                        self.threads_generation,
                        self.selected_thread_index,
                        std::sync::Arc::clone(&photos),
                        std::sync::Arc::clone(&files),
                        std::sync::Arc::clone(&links),
                        std::sync::Arc::clone(&pins),
                    ));
                    (photos, files, links, pins)
                };

                let drawer_thread_muted = self
                    .threads
                    .get(self.selected_thread_index)
                    .map(|t| (t.presentation.muted, t.unread.muted, t.unread.muted_until));

                let mut close_drawer_requested = false;
                let mut render_drawer_inner = |ui: &mut egui::Ui, close_req: &mut bool| {
                    let drawer_rect = ui.max_rect();
                    ui.set_clip_rect(drawer_rect);
                    ui.set_max_width(drawer_w);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    // 0. Top Header ("Thông tin nhóm" / "Thông tin hội thoại") matching WORKSPACE_HEADER_H (56px)
                    panel_header(ui, drawer_w, SPACE_LG, pal, |ui| {
                        ui.add_space(22.0);
                        let title_w = (ui.available_width() - 26.0).max(60.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(title_w, 24.0),
                            Layout::centered_and_justified(egui::Direction::LeftToRight),
                            |ui| {
                                ui.label(
                                    RichText::new(if d_is_group {
                                        "Thông tin nhóm"
                                    } else {
                                        "Thông tin hội thoại"
                                    })
                                    .size(14.5)
                                    .color(pal.text_primary)
                                    .strong(),
                                );
                            },
                        );
                        let close_btn = ui.add(
                            egui::Button::new(
                                RichText::new(lucide::X)
                                    .size(13.0)
                                    .color(pal.text_secondary),
                            )
                            .frame(false)
                            .min_size(Vec2::new(22.0, 22.0)),
                        );
                        if close_btn
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Đóng")
                            .clicked()
                        {
                            *close_req = true;
                        }
                    });

                    egui::ScrollArea::vertical()
                    .id_salt("info_drawer_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width(drawer_w - 4.0);
                        ui.vertical_centered(|ui| {
                            ui.add_space(16.0);
                            let (av_rect, _) = ui
                                .allocate_exact_size(Vec2::new(64.0, 64.0), Sense::hover());
                            paint_user_avatar(
                                ui.painter(),
                                av_rect.center(),
                                32.0,
                                d_name,
                                d_is_group,
                                d_ava.as_deref(),
                                &self.sticker_textures,
                                &mut self.loading_stickers,
                            );
                            ui.add_space(10.0);

                            // Name + Edit Alias Pencil button (like Zalo)
                            let rename_open_id = Id::new(("drw_rename_open", d_id.as_str()));
                            let rename_buf_id = Id::new(("drw_rename_buf", d_id.as_str()));
                            let mut is_renaming: bool =
                                ui.ctx().data(|d| d.get_temp(rename_open_id)).unwrap_or(false);

                            ui.horizontal(|ui| {
                                let display_name = truncate_chars(d_name, 26);
                                let name_font = FontId::new(15.0, semibold_family_for(ui));
                                let exact_w = ui.fonts(|f| {
                                    f.layout_no_wrap(
                                        display_name.to_string(),
                                        name_font.clone(),
                                        pal.text_primary,
                                    )
                                    .size()
                                    .x
                                });
                                let pad_left = ((ui.available_width() - exact_w) * 0.5).max(0.0);
                                ui.add_space(pad_left);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(display_name)
                                            .size(15.0)
                                            .color(pal.text_primary)
                                            .family(semibold_family_for(ui)),
                                    )
                                    .truncate(),
                                );
                                let (edit_r, edit_resp) =
                                    ui.allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                                ui.painter().circle_filled(
                                    edit_r.center(),
                                    11.0,
                                    if edit_resp.hovered() {
                                        pal.bg_hover
                                    } else {
                                        pal.bg_elevated
                                    },
                                );
                                draw_icon_pencil(
                                    ui.painter(),
                                    edit_r.center(),
                                    11.5,
                                    pal.text_secondary,
                                );
                                if edit_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đổi tên gợi nhớ")
                                    .clicked()
                                {
                                    is_renaming = !is_renaming;
                                    ui.ctx().data_mut(|d| {
                                        d.insert_temp(rename_open_id, is_renaming);
                                        if is_renaming {
                                            d.insert_temp(rename_buf_id, d_name.clone());
                                        }
                                    });
                                }
                            });

                            if is_renaming {
                                ui.add_space(6.0);
                                let mut buf: String = ui
                                    .ctx()
                                    .data(|d| d.get_temp(rename_buf_id))
                                    .unwrap_or_else(|| d_name.clone());
                                ui.horizontal(|ui| {
                                    ui.add_space(16.0);
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut buf)
                                            .desired_width(drawer_w - 96.0)
                                            .margin(Margin::symmetric(6.0, 4.0)),
                                    );
                                    let save_clicked = ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new("Lưu")
                                                    .size(11.0)
                                                    .color(Color32::WHITE),
                                            )
                                            .fill(pal.primary)
                                            .rounding(Rounding::same(6.0)),
                                        )
                                        .clicked();
                                    let enter = te.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if save_clicked || enter {
                                        let trimmed = buf.trim().to_string();
                                        if !trimmed.is_empty() {
                                            if let Some(th) =
                                                self.threads.iter_mut().find(|t| &t.id == d_id)
                                            {
                                                th.name = trimmed.clone();
                                                th.presentation.contact_name = true;
                                            }
                                            self.persist_threads_async();
                                            self.show_toast(format!(
                                                "Đã cập nhật tên hội thoại: {trimmed}"
                                            ));
                                        }
                                        ui.ctx().data_mut(|d| d.insert_temp(rename_open_id, false));
                                    } else {
                                        ui.ctx().data_mut(|d| d.insert_temp(rename_buf_id, buf));
                                    }
                                });
                            }

                            ui.add_space(2.0);
                            let d_is_cloud = d_name.contains("Cloud của tôi");
                            let d_is_system = !d_is_group
                                && !d_is_cloud
                                && (selected_is_oa
                                    || crate::chat::is_system_or_oa_thread(d_id, d_name));
                            let d_is_self = !d_is_group
                                && !d_is_cloud
                                && !self.user_uin.is_empty()
                                && d_id == &self.user_uin;
                            let d_fr_status = if d_is_group || d_is_cloud || d_is_system || d_is_self {
                                crate::chat::FriendshipStatus::Friend
                            } else {
                                self.friend_status_map
                                    .get(d_id)
                                    .copied()
                                    .unwrap_or(crate::chat::FriendshipStatus::Unknown)
                            };
                            let d_onl = self.user_online_map.get(d_id);
                            let (sub_txt, sub_col): (String, Color32) = if d_is_group {
                                ("Nhóm đang hoạt động".into(), pal.accent_online)
                            } else if d_is_cloud {
                                ("Lưu trữ đám mây cá nhân".into(), pal.link_text)
                            } else if d_is_system {
                                ("Tài khoản hệ thống · OA".into(), pal.link_text)
                            } else if d_is_self {
                                ("Tài khoản của bạn".into(), pal.link_text)
                            } else {
                                match d_fr_status {
                                    crate::chat::FriendshipStatus::Friend => match d_onl {
                                        Some((true, lbl)) if !lbl.is_empty() => (
                                            format!("{} Đã kết bạn · {lbl}", lucide::CHECK),
                                            pal.accent_online,
                                        ),
                                        Some((false, lbl)) if !lbl.is_empty() => (
                                            format!("{} Đã kết bạn · {lbl}", lucide::CHECK),
                                            pal.text_secondary,
                                        ),
                                        _ => (format!("{} Đã kết bạn", lucide::CHECK), pal.text_secondary),
                                    },
                                    crate::chat::FriendshipStatus::IncomingPending => (
                                        "Đã gửi lời mời kết bạn cho bạn".into(),
                                        pal.link_text,
                                    ),
                                    crate::chat::FriendshipStatus::OutgoingPending => (
                                        format!("{} Đã gửi lời mời kết bạn", lucide::CLOCK),
                                        pal.warning,
                                    ),
                                    crate::chat::FriendshipStatus::Stranger => (
                                        "Người lạ · Chưa kết bạn".into(),
                                        pal.stranger_fg(),
                                    ),
                                    crate::chat::FriendshipStatus::Unknown => {
                                        ("Đang kiểm tra kết bạn…".into(), pal.text_muted)
                                    }
                                }
                            };
                            ui.label(RichText::new(sub_txt).size(11.5).color(sub_col));

                            ui.add_space(14.0);

                            // 4 Circular Icon Action Buttons (matching native Zalo Desktop)
                            let now_unix_drawer = crate::login::unix_now();
                            let (d_pres_muted, d_unread_muted, d_unread_until) =
                                drawer_thread_muted.unwrap_or((false, false, None));
                            let is_muted = crate::unread::is_muted_state(
                                &self.settings.muted_threads,
                                d_id,
                                d_is_group,
                                d_pres_muted,
                                d_unread_muted,
                                d_unread_until,
                                now_unix_drawer,
                            );
                            let is_pinned = self.settings.pinned_threads.contains(d_id);
                            let col_w = ((drawer_w - 24.0) / 4.0).max(58.0);

                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.add_space(10.0);

                                // Helper closure to draw 1 circular Zalo icon + 2-line caption
                                let draw_circle_action =
                                    |ui: &mut egui::Ui,
                                     icon: &str,
                                     line1: &str,
                                     line2: &str,
                                     active: bool|
                                     -> egui::Response {
                                        let (rect, resp) = ui.allocate_exact_size(
                                            Vec2::new(col_w, 68.0),
                                            Sense::click(),
                                        );
                                        let c_pos = Pos2::new(rect.center().x, rect.top() + 18.0);
                                        let bg = if active {
                                            pal.primary.linear_multiply(0.18)
                                        } else if resp.hovered() {
                                            pal.bg_hover
                                        } else {
                                            pal.bg_elevated
                                        };
                                        let fg = if active {
                                            pal.primary_hover
                                        } else {
                                            pal.text_primary
                                        };
                                        ui.painter().circle_filled(c_pos, 17.0, bg);
                                        ui.painter().text(
                                            c_pos,
                                            egui::Align2::CENTER_CENTER,
                                            icon,
                                            FontId::proportional(14.5),
                                            fg,
                                        );
                                        ui.painter().text(
                                            Pos2::new(rect.center().x, rect.top() + 44.0),
                                            egui::Align2::CENTER_CENTER,
                                            line1,
                                            FontId::proportional(10.8),
                                            pal.text_secondary,
                                        );
                                        ui.painter().text(
                                            Pos2::new(rect.center().x, rect.top() + 57.0),
                                            egui::Align2::CENTER_CENTER,
                                            line2,
                                            FontId::proportional(10.8),
                                            pal.text_secondary,
                                        );
                                        resp.on_hover_cursor(CursorIcon::PointingHand)
                                    };

                                if draw_circle_action(
                                    ui,
                                    lucide::BELL,
                                    if is_muted { "Bật" } else { "Tắt thông" },
                                    if is_muted { "thông báo" } else { "báo" },
                                    is_muted,
                                )
                                .clicked()
                                {
                                    let new_mute = !is_muted;
                                    let dur_sec = if new_mute { -1 } else { 0 };
                                    if new_mute {
                                        crate::unread::set_muted_thread(
                                            &mut self.settings.muted_threads,
                                            d_id,
                                            d_is_group,
                                            -1,
                                        );
                                    } else {
                                        crate::unread::clear_muted_thread(
                                            &mut self.settings.muted_threads,
                                            d_id,
                                            d_is_group,
                                        );
                                    }
                                    for th in self.threads.iter_mut().filter(|t| {
                                        t.is_group == d_is_group
                                            && crate::unread::mute_key_matches(
                                                d_id,
                                                &t.id,
                                                d_is_group,
                                            )
                                    }) {
                                        th.presentation.muted = new_mute;
                                        th.unread.muted = new_mute;
                                        th.unread.muted_until = None;
                                        th.unread.settings_fresh = true;
                                        th.unread.fresh = true;
                                    }
                                    self.settings.save();
                                    self.persist_threads_async();
                                    self.show_toast(if new_mute {
                                        "Đã tắt thông báo hội thoại"
                                    } else {
                                        "Đã bật lại thông báo hội thoại"
                                    });
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::MuteThread {
                                            thread_id: d_id.clone(),
                                            is_group: d_is_group,
                                            duration_sec: dur_sec,
                                            mute: new_mute,
                                        });
                                    }
                                }

                                if draw_circle_action(
                                    ui,
                                    lucide::PIN,
                                    if is_pinned { "Bỏ ghim" } else { "Ghim hội" },
                                    if is_pinned { "hội thoại" } else { "thoại" },
                                    is_pinned,
                                )
                                .clicked()
                                {
                                    let new_pin = !is_pinned;
                                    if new_pin {
                                        self.settings.pinned_threads.push(d_id.clone());
                                    } else {
                                        self.settings.pinned_threads.retain(|x| x != d_id);
                                    }
                                    if let Some(th) =
                                        self.threads.iter_mut().find(|t| &t.id == d_id)
                                    {
                                        th.presentation.pinned = new_pin;
                                    }
                                    self.settings.save();
                                    self.persist_threads_async();
                                    self.show_toast(if new_pin {
                                        "Đã ghim hội thoại"
                                    } else {
                                        "Đã bỏ ghim hội thoại"
                                    });
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::PinThread {
                                            thread_id: d_id.clone(),
                                            is_group: d_is_group,
                                            pin: new_pin,
                                        });
                                    }
                                }

                                if d_is_group {
                                    if draw_circle_action(
                                        ui,
                                        lucide::USERS,
                                        "Thêm",
                                        "thành viên",
                                        false,
                                    )
                                    .clicked()
                                    {
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(
                                                Id::new(("drw_sec_members", d_id.as_str())),
                                                true,
                                            );
                                        });
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::FetchGroupMembers {
                                                group_id: d_id.clone(),
                                            });
                                        }
                                        self.fetching_group_members.insert(d_id.clone());
                                        self.show_toast("Đã mở danh sách thành viên nhóm");
                                    }
                                } else if draw_circle_action(
                                    ui,
                                    lucide::NEWSPAPER,
                                    "Xem hồ sơ",
                                    "& Nhật ký",
                                    false,
                                )
                                .clicked()
                                {
                                    self.feed_modal_open = true;
                                    self.feed_modal_tab = FeedModalTab::Profile;
                                    self.feed_target_uid = d_id.clone();
                                    self.feed_loading_profile = true;
                                    self.feed_profile_error = None;
                                    self.trigger_feed_timeline_load();
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::FetchSocialProfile {
                                            target_uid: d_id.clone(),
                                        });
                                    }
                                }

                                let ext_id = Id::new(("drw_sec_ext", d_id.as_str()));
                                let ext_open: bool = d_is_group
                                    && ui.ctx().data(|d| d.get_temp(ext_id)).unwrap_or(false);
                                if draw_circle_action(
                                    ui,
                                    lucide::SETTINGS,
                                    if d_is_group { "Quản lý" } else { "Đồng bộ" },
                                    if d_is_group { "nhóm" } else { "lịch sử" },
                                    ext_open,
                                )
                                .clicked()
                                {
                                    let (next_open, should_scroll, should_sync) =
                                        resolve_group_manage_click(d_is_group, ext_open);
                                    if d_is_group {
                                        let scroll_id =
                                            Id::new(("drw_sec_ext_scroll", d_id.as_str()));
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(ext_id, next_open);
                                            if should_scroll {
                                                d.insert_temp(scroll_id, true);
                                            } else {
                                                d.remove::<bool>(scroll_id);
                                            }
                                        });
                                        ctx.request_repaint();
                                    }
                                    if should_sync {
                                        self.history_reached_start.remove(d_id.as_str());
                                        self.hydrated_threads.remove(d_id.as_str());
                                        self.hydrating_threads.remove(d_id.as_str());
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::RefreshThreads);
                                            let _ = tx.send(WorkerCmd::LoadGroupHistory {
                                                group_id: d_id.clone(),
                                                is_group: d_is_group,
                                                have: d_msg_count,
                                                user_initiated: true,
                                            });
                                        }
                                        self.show_toast("Đang đồng bộ dữ liệu hội thoại…");
                                    }
                                }
                            });

                            ui.add_space(6.0);
                            // Compact utility pills (Đồng bộ · Tin đánh dấu · Đã lưu)
                            let pill_gap = 6.0_f32;
                            let pill_pad = 14.0_f32;
                            let pill_w =
                                ((drawer_w - pill_pad * 2.0 - pill_gap * 2.0) / 3.0).max(66.0);
                            egui::Frame::none()
                                .inner_margin(Margin::symmetric(pill_pad, 0.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = pill_gap;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("{} Đồng bộ", lucide::REFRESH))
                                                        .size(10.8)
                                                        .color(pal.text_secondary),
                                                )
                                                .fill(pal.bg_elevated)
                                                .stroke(Stroke::new(1.0_f32, pal.border))
                                                .rounding(Rounding::same(6.0))
                                                .min_size(Vec2::new(pill_w, 25.0)),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.history_reached_start.remove(d_id.as_str());
                                            self.hydrated_threads.remove(d_id.as_str());
                                            self.hydrating_threads.remove(d_id.as_str());
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ = tx.send(WorkerCmd::RefreshThreads);
                                                let _ = tx.send(WorkerCmd::LoadGroupHistory {
                                                    group_id: d_id.clone(),
                                                    is_group: d_is_group,
                                                    have: d_msg_count,
                                                    user_initiated: true,
                                                });
                                            }
                                            self.show_toast("Đang đồng bộ lịch sử hội thoại…");
                                        }

                                        let star_active = self.filter_starred_only;
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(if star_active {
                                                        "Hiện tất cả"
                                                    } else {
                                                        "Tin đánh dấu"
                                                    })
                                                    .size(10.8)
                                                    .color(if star_active {
                                                        Color32::WHITE
                                                    } else {
                                                        pal.text_secondary
                                                    }),
                                                )
                                                .fill(if star_active {
                                                    pal.primary
                                                } else {
                                                    pal.bg_elevated
                                                })
                                                .stroke(Stroke::new(1.0_f32, pal.border))
                                                .rounding(Rounding::same(6.0))
                                                .min_size(Vec2::new(pill_w, 25.0)),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.filter_starred_only = !self.filter_starred_only;
                                        }

                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new(format!("{} Đã lưu", lucide::STAR))
                                                        .size(10.8)
                                                        .color(pal.text_secondary),
                                                )
                                                .fill(pal.bg_elevated)
                                                .stroke(Stroke::new(1.0_f32, pal.border))
                                                .rounding(Rounding::same(6.0))
                                                .min_size(Vec2::new(pill_w, 25.0)),
                                            )
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            self.refresh_saved_items();
                                            self.toast_due_saved();
                                        }
                                    });
                                });
                            ui.add_space(12.0);
                        });

                let (sep0_r, _) =
                    ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                ui.painter().rect_filled(sep0_r, Rounding::ZERO, pal.bg_app);

                if d_is_group {
                    let group_members = self
                        .group_members_map
                        .get(d_id)
                        .cloned()
                        .or_else(|| {
                            self.threads
                                .get(self.selected_thread_index)
                                .map(|t| t.presentation.members.clone())
                        })
                        .unwrap_or_default();
                    let is_fetching = self.fetching_group_members.contains(d_id);
                    let sec_mem_id = Id::new(("drw_sec_members", d_id.as_str()));
                    let mut sec_mem_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_mem_id)).unwrap_or(true);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "Thành viên nhóm",
                                sec_mem_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_mem_open = !sec_mem_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_mem_id, sec_mem_open));
                            }

                            if sec_mem_open {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(lucide::USERS)
                                            .size(13.5)
                                            .color(pal.text_secondary),
                                    );
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "{} thành viên",
                                            group_members.len()
                                        ))
                                        .size(12.5)
                                        .color(pal.text_primary),
                                    );
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if icon_button(
                                                ui,
                                                pal,
                                                lucide::REFRESH,
                                                IconBtnOpts {
                                                    size: Vec2::splat(24.0),
                                                    rounding: RADIUS_SM,
                                                    icon_size: 12.0,
                                                    active: false,
                                                    danger: false,
                                                    tooltip: Some("Tải lại danh sách thành viên"),
                                                },
                                            )
                                            .clicked()
                                            {
                                                if let Some(tx) = WORKER_TX.get() {
                                                    let _ = tx.send(
                                                        WorkerCmd::FetchGroupMembers {
                                                            group_id: d_id.clone(),
                                                        },
                                                    );
                                                }
                                                self.fetching_group_members
                                                    .insert(d_id.clone());
                                            }
                                        },
                                    );
                                });
                            ui.add_space(8.0);

                            if is_fetching && group_members.is_empty() {
                                ui.horizontal(|ui| {
                                    ui.spinner();
                                    ui.label(
                                        RichText::new("Đang tải danh sách thành viên…")
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    );
                                });
                            } else if group_members.is_empty() {
                                let load_btn = egui::Button::new(
                                    RichText::new("Tải danh sách thành viên")
                                        .size(11.5)
                                        .color(pal.primary_hover),
                                )
                                .fill(pal.soft_tint(pal.primary))
                                .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                .rounding(Rounding::same(6.0));
                                if ui.add(load_btn).clicked() {
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::FetchGroupMembers {
                                            group_id: d_id.clone(),
                                        });
                                    }
                                    self.fetching_group_members.insert(d_id.clone());
                                }
                            } else {
                                if group_members.len() > 5 {
                                    let _ = search_input(
                                        ui,
                                        &mut self.group_member_search,
                                        pal,
                                        SearchInputOpts {
                                            id: Id::new("info_drawer_member_search"),
                                            width: ui.available_width(),
                                            height: 30.0,
                                            hint: "Tìm thành viên…",
                                            tooltip: None,
                                            clear_tooltip: "Xóa tìm kiếm",
                                            is_ime_busy: self.ime_is_cjk
                                                && (self.ime_active || self.ime_just_committed),
                                        },
                                    );
                                    ui.add_space(6.0);
                                }

                                let q = self.group_member_search.trim().to_lowercase();
                                let q_folded = crate::gui::fold_vn_search(&q);
                                let filtered_members: Vec<&crate::chat::SidebarMember> =
                                    group_members
                                        .iter()
                                        .filter(|m| {
                                            q.is_empty()
                                                || crate::gui::matches_vn_query(
                                                    &m.name,
                                                    &q,
                                                    &q_folded,
                                                )
                                                || m.id.contains(&q)
                                        })
                                        .collect();

                                ui.scope(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(0.0, 5.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("info_drawer_members_scroll")
                                        .max_height(200.0)
                                        .auto_shrink([false, false])
                                        .show_rows(ui, 26.0, filtered_members.len(), |ui, range| {
                                            for &m in &filtered_members[range] {
                                            ui.horizontal(|ui| {
                                                let (av_r, _) = ui.allocate_exact_size(
                                                    Vec2::new(26.0, 26.0),
                                                    Sense::hover(),
                                                );
                                                paint_user_avatar(
                                                    ui.painter(),
                                                    av_r.center(),
                                                    13.0,
                                                    &m.name,
                                                    false,
                                                    m.avatar.as_deref(),
                                                    &self.sticker_textures,
                                                    &mut self.loading_stickers,
                                                );

                                                ui.add_space(4.0);
                                                ui.vertical(|ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(truncate_chars(
                                                                &m.name, 16,
                                                            ))
                                                            .size(12.0)
                                                            .color(pal.text_primary)
                                                            .strong(),
                                                        );
                                                        if m.role == "creator" {
                                                            ui.label(
                                                                RichText::new(
                                                                    "Trưởng nhóm",
                                                                )
                                                                .size(9.5)
                                                                .color(pal.warning),
                                                            );
                                                        } else if m.role == "admin" {
                                                            ui.label(
                                                                RichText::new("Phó nhóm")
                                                                    .size(9.5)
                                                                    .color(pal.link_text),
                                                            );
                                                        }
                                                    });
                                                });

                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        let chat_btn = ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(
                                                                        lucide::SEND,
                                                                    )
                                                                    .size(11.0)
                                                                    .color(
                                                                        pal.text_secondary,
                                                                    ),
                                                                )
                                                                .fill(Color32::TRANSPARENT)
                                                                .frame(false),
                                                            )
                                                            .on_hover_cursor(
                                                                CursorIcon::PointingHand,
                                                            )
                                                            .on_hover_text(
                                                                "Nhắn tin riêng",
                                                            );
                                                        if chat_btn.clicked() {
                                                            *open_chat_member =
                                                                Some(m.clone());
                                                        }

                                                        let prof_btn = ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(
                                                                        lucide::USER,
                                                                    )
                                                                    .size(12.0)
                                                                    .color(
                                                                        pal.text_secondary,
                                                                    ),
                                                                )
                                                                .fill(Color32::TRANSPARENT)
                                                                .frame(false),
                                                            )
                                                            .on_hover_cursor(
                                                                CursorIcon::PointingHand,
                                                            )
                                                            .on_hover_text(
                                                                "Xem trang cá nhân",
                                                            );
                                                        if prof_btn.clicked() {
                                                            *view_profile_member =
                                                                Some(m.id.clone());
                                                        }
                                                    },
                                                );
                                            });
                                        }
                                        });
                                });
                            }
                            }
                        });

                    let (sep_m, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_m, Rounding::ZERO, pal.bg_app);
                }

                // ── SECTION 2: Bảng tin nhóm / Bảng tin hội thoại (Zalo style) ──
                {
                    let sec_board_id = Id::new(("drw_sec_board", d_id.as_str()));
                    let mut sec_board_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_board_id)).unwrap_or(true);
                    let notes_expand_id = Id::new(("drw_board_notes", d_id.as_str()));
                    let mut notes_expanded: bool =
                        ui.ctx().data(|d| d.get_temp(notes_expand_id)).unwrap_or(false);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            let board_title = if d_is_group {
                                "Bảng tin nhóm"
                            } else {
                                "Bảng tin hội thoại"
                            };
                            if drawer_accordion_header(
                                ui,
                                pal,
                                board_title,
                                sec_board_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_board_open = !sec_board_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_board_id, sec_board_open));
                            }

                            if sec_board_open {
                                ui.add_space(8.0);
                                // Row 1: Danh sách nhắc hẹn
                                let rem_resp = ui
                                    .horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lucide::CLOCK)
                                                .size(13.5)
                                                .color(pal.text_secondary),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new("Danh sách nhắc hẹn")
                                                .size(12.3)
                                                .color(pal.text_primary),
                                        );
                                    })
                                    .response
                                    .interact(Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if rem_resp.clicked() {
                                    self.refresh_draft_reminder_cache();
                                    self.reminder_modal_open = true;
                                }

                                ui.add_space(8.0);
                                // Row 2: Ghi chú, ghim, bình chọn
                                let pin_note_resp = ui
                                    .horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lucide::FILE_TEXT)
                                                .size(13.5)
                                                .color(pal.text_secondary),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(if pinned_msgs.is_empty() {
                                                "Ghi chú, ghim, bình chọn".to_string()
                                            } else {
                                                format!(
                                                    "Ghi chú, ghim ({}), bình chọn",
                                                    pinned_msgs.len()
                                                )
                                            })
                                            .size(12.3)
                                            .color(pal.text_primary),
                                        );
                                    })
                                    .response
                                    .interact(Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if pin_note_resp.clicked() {
                                    notes_expanded = !notes_expanded;
                                    ui.ctx()
                                        .data_mut(|d| d.insert_temp(notes_expand_id, notes_expanded));
                                }

                                if notes_expanded || !pinned_msgs.is_empty() {
                                    ui.add_space(6.0);
                                    for (pmid, psender, ptext, ptime) in pinned_msgs.iter().take(4) {
                                        let pbtn = egui::Button::new(
                                            RichText::new(format!(
                                                "{} {} · {}\n{}",
                                                lucide::PIN,
                                                truncate_chars(psender, 16),
                                                ptime,
                                                truncate_chars(ptext, 46)
                                            ))
                                            .size(11.0)
                                            .color(pal.text_secondary),
                                        )
                                        .fill(pal.bg_elevated)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(ui.available_width(), 0.0))
                                        .wrap();
                                        if ui
                                            .add(pbtn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Nhảy tới tin nhắn đã ghim")
                                            .clicked()
                                        {
                                            self.group_jump_pending =
                                                Some((d_id.clone(), pmid.clone()));
                                        }
                                    }
                                }
                            }
                        });

                    let (sep_b, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_b, Rounding::ZERO, pal.bg_app);
                }

                // Group Workspace: ghi chú + thống kê + theo dõi (mặc định thu gọn dưới mục Bảng tin / Quản lý nhóm)
                let ext_sec_open: bool = ui
                    .ctx()
                    .data(|d| d.get_temp(Id::new(("drw_sec_ext", d_id.as_str()))))
                    .unwrap_or(false)
                    || ui
                        .ctx()
                        .data(|d| d.get_temp(Id::new(("drw_board_notes", d_id.as_str()))))
                        .unwrap_or(false);
                if d_is_group && ext_sec_open {
                    let ws_id = d_id.clone();
                    let load_err = self.group_note_load_error.get(&ws_id).cloned();
                    let draft = self
                        .group_note_drafts
                        .entry(ws_id.clone())
                        .or_default()
                        .clone();
                    let mut draft_new = draft.clone();
                    let saved_label = self
                        .group_note_saved_label
                        .get(&ws_id)
                        .cloned()
                        .unwrap_or_default();
                    let ws_resp = egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Workspace nhóm")
                                        .size(12.5)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                if !self.thread_privacy_cache.contains_key(&ws_id)
                                    && !self.thread_privacy_loading.contains(&ws_id)
                                {
                                    if let Some(tx) = WORKER_TX.get() {
                                        self.thread_privacy_loading.insert(ws_id.clone());
                                        let _ = tx.send(WorkerCmd::LoadThreadPrivacy {
                                            uin: self.user_uin.clone(),
                                            thread_id: ws_id.clone(),
                                        });
                                    }
                                }
                                let stored = self
                                    .thread_privacy_cache
                                    .get(&ws_id)
                                    .copied()
                                    .unwrap_or(false);
                                let mut cur = stored;
                                ui.add_space(4.0);
                                let tog_sw = render_toggle_switch(ui, &mut cur, pal);
                                ui.label(
                                    RichText::new("LLM đọc ảnh/file")
                                        .size(10.5)
                                        .color(pal.text_secondary),
                                );
                                if tog_sw.changed() {
                                    if let Some(tx) = WORKER_TX.get() {
                                        self.thread_privacy_cache.insert(ws_id.clone(), cur);
                                        let _ = tx.send(WorkerCmd::SetThreadPrivacy {
                                            uin: self.user_uin.clone(),
                                            thread_id: ws_id.clone(),
                                            allowed: cur,
                                        });
                                    }
                                }
                                ui.with_layout(
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        if !saved_label.is_empty() {
                                            ui.label(
                                                RichText::new(&saved_label)
                                                    .size(10.5)
                                                    .color(pal.text_muted),
                                            );
                                        }
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            // a. Ghi chú (multiline, auto-save debounce).
                            // DB lỗi → disable editor + nút thử lại.
                    let note_resp: Option<egui::Response> = if load_err.is_some() {
                        ui.label(
                            RichText::new("Không tải được ghi chú (lỗi DB).")
                                .size(11.0)
                                .color(pal.text_muted),
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Thử lại")
                                        .size(11.0)
                                        .color(pal.primary_hover),
                                )
                                .fill(pal.soft_tint(pal.primary))
                                .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                                .rounding(Rounding::same(6.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.group_note_load_error.remove(&ws_id);
                            self.group_note_loading.remove(&ws_id);
                            self.group_note_loaded.remove(&ws_id);
                        }
                        None
                    } else {
                        Some(ui.add(
                            egui::TextEdit::multiline(&mut draft_new)
                                .hint_text("Ghi chú riêng cho nhóm này…")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .margin(Margin::symmetric(6.0, 4.0)),
                        ))
                    };
                    if let Some(resp) = note_resp {
                        if resp.changed() {
                            self.group_note_drafts.insert(ws_id.clone(), draft_new);
                            self.group_note_edited_at
                                .insert(ws_id.clone(), std::time::Instant::now());
                            self.group_note_saved_label.insert(
                                ws_id.clone(),
                                "Đang nhập…".to_string(),
                            );
                        }
                    }
                            // b. Thống kê (tính từ DB + RAM, rẻ). Nút Làm mới buộc tính lại.
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Thống kê")
                                        .size(12.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                ui.with_layout(
                                    Layout::right_to_left(Align::Center),
                                    |ui| {
                                        let rb = egui::Button::new(
                                            RichText::new("Làm mới")
                                                .size(10.5)
                                                .color(pal.text_secondary),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .frame(false);
                                        if ui
                                            .add(rb)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Tính lại thống kê")
                                            .clicked()
                                        {
                                            self.group_stats_cache.remove(&ws_id);
                                        }
                                    },
                                );
                            });
                            // Cache 30s để không tính lại mỗi frame.
                            // DB + tính toán chạy worker thread (spawn + GuiEvent).
                            let stats_fresh = self
                                .group_stats_cache
                                .get(&ws_id)
                                .is_some_and(|(at, _)| {
                                    at.elapsed() < std::time::Duration::from_secs(30)
                                });
                            if !stats_fresh && !self.group_stats_loading.contains(&ws_id) {
                                self.group_stats_loading.insert(ws_id.clone());
                                let tid = ws_id.clone();
                                let uin = self.user_uin.clone();
                                let thread_now = self
                                    .threads
                                    .iter()
                                    .find(|t| t.id == tid)
                                    .cloned();
                                if let Some(tx) = WORKER_TX.get() {
                                    let _ = tx.send(WorkerCmd::ComputeGroupStats {
                                        uin,
                                        thread_id: tid,
                                        thread_snap: thread_now,
                                    });
                                } else {
                                    self.group_stats_loading.remove(&tid);
                                }
                            }
                            if let Some((_, st)) =
                                self.group_stats_cache.get(&ws_id)
                            {
                                ui.label(
                                    RichText::new(format!(
                                        "Tổng {} tin · 7 ngày {} tin",
                                        st.total, st.last_7d
                                    ))
                                    .size(11.0)
                                    .color(pal.text_secondary),
                                );
                                // Bar mini 7 ngày (rect vẽ tay, cũ → mới).
                                let max_day = st.daily.iter().max().copied().unwrap_or(0);
                                if max_day > 0 {
                                    let (bar_rect, _) = ui.allocate_exact_size(
                                        Vec2::new(ui.available_width(), 28.0),
                                        Sense::hover(),
                                    );
                                    let bw = (bar_rect.width() - 6.0 * 6.0) / 7.0;
                                    for (i, c) in st.daily.iter().enumerate() {
                                        let h = if max_day == 0 {
                                            0.0
                                        } else {
                                            (*c as f32 / max_day as f32) * 22.0
                                        };
                                        let x0 = bar_rect.left()
                                            + i as f32 * (bw + 6.0);
                                        let r = Rect::from_min_size(
                                            Pos2::new(x0, bar_rect.bottom() - h),
                                            Vec2::new(bw, h.max(2.0)),
                                        );
                                        ui.painter().rect_filled(
                                            r,
                                            Rounding::same(3.0),
                                            if i == 6 {
                                                pal.primary
                                            } else {
                                                pal.primary.linear_multiply(0.45)
                                            },
                                        );
                                    }
                                }
                                if !st.top_senders.is_empty() {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("Top người gửi")
                                            .size(11.0)
                                            .color(pal.text_primary)
                                            .strong(),
                                    );
                                    for (name, cnt) in st.top_senders.iter().take(5) {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new(truncate_chars(name, 18))
                                                    .size(11.0)
                                                    .color(pal.text_secondary),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        RichText::new(format!("{cnt}"))
                                                            .size(11.0)
                                                            .color(pal.primary_hover)
                                                            .strong(),
                                                    );
                                                },
                                            );
                                        });
                                    }
                                }
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "Ảnh {} · File {} · Link {} · Voice {}",
                                        st.photos, st.files, st.links, st.voices
                                    ))
                                    .size(11.0)
                                    .color(pal.text_secondary),
                                );
                                let peak_txt = match st.peak_hour {
                                    Some(h) => format!(
                                        "Giờ sôi động: {:02}h ({} tin)",
                                        h, st.peak_hour_count
                                    ),
                                    None => "Giờ sôi động: —".to_string(),
                                };
                                ui.label(
                                    RichText::new(peak_txt)
                                        .size(11.0)
                                        .color(pal.text_secondary),
                                );
                            }
                            ui.add_space(10.0);
                            // c. Theo dõi từ khóa.
                            ui.label(
                                RichText::new("Theo dõi từ khóa")
                                    .size(12.0)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            let mut watch_input = self
                                .group_watch_inputs
                                .get(&ws_id)
                                .cloned()
                                .unwrap_or_default();
                            ui.horizontal(|ui| {
                                let ie = egui::TextEdit::singleline(&mut watch_input)
                                    .hint_text("Thêm từ khóa, Enter để theo dõi…")
                                    .desired_width(ui.available_width() - 52.0)
                                    .margin(Margin::symmetric(6.0, 3.0));
                                let iresp = ui.add(ie);
                                let add_clicked = ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new(lucide::PLUS)
                                                .size(13.0)
                                                .color(pal.primary_hover),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .frame(false),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked();
                                let enter_pressed = iresp.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if add_clicked || enter_pressed {
                                    let kw = watch_input.trim().to_string();
                                    if !kw.is_empty() {
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::ModifyGroupWatch {
                                                uin: self.user_uin.clone(),
                                                thread_id: ws_id.clone(),
                                                keyword: kw,
                                                add: true,
                                            });
                                            watch_input.clear();
                                            iresp.request_focus();
                                        }
                                    }
                                }
                            });
                            self.group_watch_inputs.insert(ws_id.clone(), watch_input);
                            // List keyword + nút xóa từng cái.
                            let kws = self
                                .group_watch_cache
                                .get(&ws_id)
                                .cloned()
                                .unwrap_or_default();
                            let mut removed_kw: Option<String> = None;
                            for kw in &kws {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} {kw}", lucide::SEARCH))
                                            .size(11.0)
                                            .color(pal.text_secondary),
                                    );
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if ui
                                                .add(
                                                    egui::Button::new(
                                                        RichText::new(lucide::X)
                                                            .size(11.0)
                                                            .color(pal.text_muted),
                                                    )
                                                    .fill(Color32::TRANSPARENT)
                                                    .frame(false),
                                                )
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text("Bỏ theo dõi từ khóa")
                                                .clicked()
                                            {
                                                removed_kw = Some(kw.clone());
                                            }
                                        },
                                    );
                                });
                            }
                            if let Some(kw) = removed_kw {
                                if let Some(tx) = WORKER_TX.get() {
                                    let _ = tx.send(WorkerCmd::ModifyGroupWatch {
                                        uin: self.user_uin.clone(),
                                        thread_id: ws_id.clone(),
                                        keyword: kw,
                                        add: false,
                                    });
                                }
                            }
                            // Tin khớp mới nhất (10 tin, click nhảy tới tin dùng QuoteJump).
                            if !kws.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new("Tin khớp mới nhất")
                                        .size(11.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                let kws_hash = {
                                    use std::hash::{Hash, Hasher};
                                    let mut h = std::collections::hash_map::DefaultHasher::new();
                                    kws.hash(&mut h);
                                    h.finish()
                                };
                                let hits = if let Some((c_id, c_gen, c_kh, cached_hits)) =
                                    &self.drawer_watch_hits_cache
                                {
                                    if *c_id == ws_id
                                        && *c_gen == self.threads_generation
                                        && *c_kh == kws_hash
                                    {
                                        std::sync::Arc::clone(cached_hits)
                                    } else {
                                        let lower_kws: Vec<String> =
                                            kws.iter().map(|k| k.to_lowercase()).collect();
                                        let computed = std::sync::Arc::new(
                                            self.threads
                                                .iter()
                                                .find(|t| t.id == ws_id)
                                                .map(|t| {
                                                    t.messages
                                                        .iter()
                                                        .rev()
                                                        .filter(|m| {
                                                            let hay = m.text.to_lowercase();
                                                            !hay.is_empty()
                                                                && lower_kws.iter().any(|k| {
                                                                    !k.is_empty()
                                                                        && hay.contains(k)
                                                                })
                                                        })
                                                        .take(10)
                                                        .map(|m| {
                                                            (
                                                                m.id.clone(),
                                                                m.sender.clone(),
                                                                m.time.clone(),
                                                                m.text.clone(),
                                                            )
                                                        })
                                                        .collect()
                                                })
                                                .unwrap_or_default(),
                                        );
                                        self.drawer_watch_hits_cache = Some((
                                            ws_id.clone(),
                                            self.threads_generation,
                                            kws_hash,
                                            std::sync::Arc::clone(&computed),
                                        ));
                                        computed
                                    }
                                } else {
                                    let lower_kws: Vec<String> =
                                        kws.iter().map(|k| k.to_lowercase()).collect();
                                    let computed = std::sync::Arc::new(
                                        self.threads
                                            .iter()
                                            .find(|t| t.id == ws_id)
                                            .map(|t| {
                                                t.messages
                                                    .iter()
                                                    .rev()
                                                    .filter(|m| {
                                                        let hay = m.text.to_lowercase();
                                                        !hay.is_empty()
                                                            && lower_kws.iter().any(|k| {
                                                                !k.is_empty() && hay.contains(k)
                                                            })
                                                    })
                                                    .take(10)
                                                    .map(|m| {
                                                        (
                                                            m.id.clone(),
                                                            m.sender.clone(),
                                                            m.time.clone(),
                                                            m.text.clone(),
                                                        )
                                                    })
                                                    .collect()
                                            })
                                            .unwrap_or_default(),
                                    );
                                    self.drawer_watch_hits_cache = Some((
                                        ws_id.clone(),
                                        self.threads_generation,
                                        kws_hash,
                                        std::sync::Arc::clone(&computed),
                                    ));
                                    computed
                                };
                                if hits.is_empty() {
                                    ui.label(
                                        RichText::new("Chưa có tin nào khớp từ khóa.")
                                            .size(11.0)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    for (mid, sender, mtime, mtext) in hits.iter() {
                                        let preview: String = if mtext.chars().count() > 48
                                        {
                                            let s: String =
                                                mtext.chars().take(48).collect();
                                            format!("{s}…")
                                        } else {
                                            mtext.clone()
                                        };
                                        let btn = egui::Button::new(
                                            RichText::new(format!(
                                                "{sender} · {mtime}\n{preview}"
                                            ))
                                            .size(11.0)
                                            .color(pal.text_secondary),
                                        )
                                        .fill(pal.bg_elevated)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(ui.available_width(), 0.0))
                                        .wrap();
                                        if ui
                                            .add(btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Nhảy tới tin nhắn")
                                            .clicked()
                                        {
                                            self.group_jump_pending =
                                                Some((ws_id.clone(), mid.clone()));
                                        }
                                    }
                                }
                            }
                            ui.add_space(10.0);
                            // LLM: nút tóm tắt (StubProvider → toast "sắp có").
                            let sum_btn = egui::Button::new(
                                RichText::new(format!("{} Tóm tắt nhóm (sắp có)", lucide::SPARKLES))
                                    .size(11.5)
                                    .color(pal.primary_hover),
                            )
                            .fill(pal.soft_tint(pal.primary))
                            .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(ui.available_width(), 28.0));
                            if ui
                                .add(sum_btn)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.group_summary_pending =
                                    Some("⏳ Đang tổng hợp tóm tắt nhóm…".to_string());
                                if let Some(tx) = WORKER_TX.get() {
                                    let _ = tx.send(WorkerCmd::SummarizeGroup {
                                        uin: self.user_uin.clone(),
                                        thread_id: ws_id.clone(),
                                        threads_snap: self.threads.clone(),
                                    });
                                }
                            }
                        });
                    let scroll_id = Id::new(("drw_sec_ext_scroll", d_id.as_str()));
                    if ui.ctx().data(|d| d.get_temp::<bool>(scroll_id)).unwrap_or(false) {
                        ui.ctx().data_mut(|d| d.remove::<bool>(scroll_id));
                        let focus_rect = Rect::from_min_size(
                            ws_resp.response.rect.min,
                            Vec2::new(
                                ws_resp.response.rect.width(),
                                ws_resp.response.rect.height().min(260.0),
                            ),
                        );
                        ui.scroll_to_rect(focus_rect, Some(Align::Center));
                    }
                }
                    if let Some(m) = self.group_summary_pending.take() {
                        self.show_toast(m);
                    }
                    if let Some((tid, reference)) = self.group_jump_pending.take() {
                        let index = self
                            .threads
                            .iter()
                            .find(|t| t.id == tid)
                            .and_then(|thread| {
                                crate::message_navigation::unique_reference_index(
                                    &thread.messages,
                                    &reference,
                                )
                            });
                        if index.is_some() {
                            self.filter_starred_only = false;
                            self.in_chat_search_open = false;
                            self.in_chat_search_query.clear();
                            self.quote_jump = Some(QuoteJump {
                                thread_id: tid,
                                reference,
                                highlight_until: std::time::Instant::now()
                                    + std::time::Duration::from_secs(3),
                                scroll_pending: true,
                            });
                            ctx.request_repaint();
                        } else {
                            self.show_toast("Chưa tải tin nhắn gốc — hãy tải thêm lịch sử rồi thử lại.");
                        }
                    }

                // ── SECTION 3: Ảnh/Video (4-column grid + "Xem tất cả" like native Zalo) ──
                {
                    let sec_media_id = Id::new(("drw_sec_media", d_id.as_str()));
                    let mut sec_media_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_media_id)).unwrap_or(true);
                    let all_media_id = Id::new(("drw_all_media", d_id.as_str()));
                    let mut show_all_media: bool =
                        ui.ctx().data(|d| d.get_temp(all_media_id)).unwrap_or(false);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "Ảnh/Video",
                                sec_media_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_media_open = !sec_media_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_media_id, sec_media_open));
                            }

                            if sec_media_open {
                                ui.add_space(8.0);
                                if shared_photos.is_empty() {
                                    ui.label(
                                        RichText::new("Chưa có Ảnh/Video được chia sẻ trong hội thoại này")
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    let limit = if show_all_media { 40 } else { 8 };
                                    let gap = 6.0_f32;
                                    let cell_sz =
                                        ((drawer_w - 32.0 - gap * 3.0) / 4.0).floor().max(48.0);
                                    for chunk in shared_photos
                                        .iter()
                                        .take(limit)
                                        .collect::<Vec<_>>()
                                        .chunks(4)
                                    {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = gap;
                                            for (tkey, thumb_u, full_u, ptitle) in chunk {
                                                let (cell_r, cell_resp) = ui
                                                    .allocate_exact_size(
                                                        Vec2::splat(cell_sz),
                                                        Sense::click(),
                                                    );
                                                if ui.is_rect_visible(cell_r) {
                                                    queue_sticker_fetch(
                                                        &self.sticker_textures,
                                                        &mut self.loading_stickers,
                                                        &self.failed_stickers,
                                                        tkey.clone(),
                                                        thumb_u.clone(),
                                                    );
                                                }
                                                ui.painter().rect_filled(
                                                    cell_r,
                                                    Rounding::same(6.0),
                                                    pal.bg_elevated,
                                                );
                                                if let Some(tex) =
                                                    self.sticker_textures.get(tkey)
                                                {
                                                    crate::gui::mark_texture_used(tkey);
                                                    ui.painter().image(
                                                        tex.id(),
                                                        cell_r,
                                                        Rect::from_min_max(
                                                            Pos2::ZERO,
                                                            Pos2::new(1.0, 1.0),
                                                        ),
                                                        Color32::WHITE,
                                                    );
                                                } else {
                                                    draw_icon_image(
                                                        ui.painter(),
                                                        cell_r.center(),
                                                        18.0,
                                                        pal.text_muted,
                                                    );
                                                }
                                                ui.painter().rect_stroke(
                                                    cell_r,
                                                    Rounding::same(6.0),
                                                    Stroke::new(
                                                        1.0_f32,
                                                        if cell_resp.hovered() {
                                                            pal.primary
                                                        } else {
                                                            pal.border
                                                        },
                                                    ),
                                                );
                                                if cell_resp
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .on_hover_text("Xem ảnh phóng to")
                                                    .clicked()
                                                {
                                                    self.image_viewer =
                                                        Some(ImageViewerModal {
                                                            tex_key: tkey.clone(),
                                                            hd_tex_key: self
                                                                .request_hd_texture(full_u),
                                                            full_url: full_u.clone(),
                                                            title: ptitle.clone(),
                                                            sender: d_name.clone(),
                                                            time: String::new(),
                                                            zoom: 1.0,
                                                            pan: Vec2::ZERO,
                                                            gallery: Vec::new(),
                                                            gallery_index: 0,
                                                        });
                                                }
                                            }
                                        });
                                        ui.add_space(gap);
                                    }

                                    ui.add_space(4.0);
                                    if full_width_secondary_button(
                                        ui,
                                        if show_all_media {
                                            "Thu gọn"
                                        } else {
                                            "Xem tất cả"
                                        },
                                        drawer_w - 32.0,
                                        BTN_HEIGHT_MD,
                                        pal,
                                    )
                                    .clicked()
                                    {
                                        show_all_media = !show_all_media;
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(all_media_id, show_all_media)
                                        });
                                    }
                                }
                            }
                        });

                    let (sep_media, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_media, Rounding::ZERO, pal.bg_app);
                }

                // ── SECTION 4: File (Colored file badges + "Xem tất cả" like native Zalo) ──
                {
                    let sec_file_id = Id::new(("drw_sec_file", d_id.as_str()));
                    let mut sec_file_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_file_id)).unwrap_or(true);
                    let all_file_id = Id::new(("drw_all_file", d_id.as_str()));
                    let mut show_all_files: bool =
                        ui.ctx().data(|d| d.get_temp(all_file_id)).unwrap_or(false);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "File",
                                sec_file_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_file_open = !sec_file_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_file_id, sec_file_open));
                            }

                            if sec_file_open {
                                ui.add_space(8.0);
                                if shared_files.is_empty() {
                                    ui.label(
                                        RichText::new("Chưa có File được chia sẻ trong hội thoại này")
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    let limit = if show_all_files { 30 } else { 3 };
                                    for (_fmid, fname, furl, badge, bcol, sub_lbl, ftime) in
                                        shared_files.iter().take(limit)
                                    {
                                        let row_resp = ui
                                            .horizontal(|ui| {
                                                let (icon_r, _) = ui.allocate_exact_size(
                                                    Vec2::new(36.0, 36.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    icon_r,
                                                    Rounding::same(RADIUS_MD),
                                                    pal.soft_tint(*bcol),
                                                );
                                                ui.painter().rect_stroke(
                                                    icon_r,
                                                    Rounding::same(RADIUS_MD),
                                                    Stroke::new(
                                                        1.0_f32,
                                                        pal.soft_stroke(*bcol),
                                                    ),
                                                );
                                                if *badge == "PLAY" {
                                                    draw_icon_play(
                                                        ui.painter(),
                                                        icon_r.center(),
                                                        13.5,
                                                        *bcol,
                                                    );
                                                } else {
                                                    ui.painter().text(
                                                        icon_r.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        *badge,
                                                        FontId::proportional(11.5),
                                                        *bcol,
                                                    );
                                                }
                                                ui.add_space(8.0);
                                                let text_col_w =
                                                    (drawer_w - 32.0 - 46.0).max(100.0);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(text_col_w, 36.0),
                                                    Layout::top_down(Align::Min),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.y = 2.0;
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(truncate_chars(
                                                                    fname, 28,
                                                                ))
                                                                .size(12.2)
                                                                .color(pal.text_primary)
                                                                .strong(),
                                                            )
                                                            .truncate(),
                                                        );
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(sub_lbl)
                                                                    .size(10.8)
                                                                    .color(pal.text_muted),
                                                            );
                                                            let (clk_r, _) = ui.allocate_exact_size(
                                                                Vec2::new(11.0, 11.0),
                                                                Sense::hover(),
                                                            );
                                                            draw_icon_clock(
                                                                ui.painter(),
                                                                clk_r.center(),
                                                                10.5,
                                                                pal.text_muted,
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(ftime)
                                                                            .size(10.8)
                                                                            .color(
                                                                                pal.text_muted,
                                                                            ),
                                                                    );
                                                                },
                                                            );
                                                        });
                                                    },
                                                );
                                            })
                                            .response
                                            .interact(Sense::click())
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(format!("Tải tập tin: {fname}"));
                                        if row_resp.clicked() && !furl.is_empty() {
                                            self.show_toast(format!(
                                                "⏳ Đang tải tập tin \"{fname}\"…"
                                            ));
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ = tx.send(WorkerCmd::DownloadFile {
                                                    url: furl.clone(),
                                                    file_name: fname.clone(),
                                                    download_dir: self
                                                        .settings
                                                        .download_dir
                                                        .clone(),
                                                });
                                            }
                                        }
                                        ui.add_space(6.0);
                                    }

                                    ui.add_space(2.0);
                                    if full_width_secondary_button(
                                        ui,
                                        if show_all_files {
                                            "Thu gọn"
                                        } else {
                                            "Xem tất cả"
                                        },
                                        drawer_w - 32.0,
                                        BTN_HEIGHT_MD,
                                        pal,
                                    )
                                    .clicked()
                                    {
                                        show_all_files = !show_all_files;
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(all_file_id, show_all_files)
                                        });
                                    }
                                }
                            }
                        });

                    let (sep_f, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_f, Rounding::ZERO, pal.bg_app);
                }

                // ── SECTION 5: Link (Title + blue domain + "Xem tất cả" like native Zalo) ──
                {
                    let sec_link_id = Id::new(("drw_sec_link", d_id.as_str()));
                    let mut sec_link_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_link_id)).unwrap_or(true);
                    let all_link_id = Id::new(("drw_all_link", d_id.as_str()));
                    let mut show_all_links: bool =
                        ui.ctx().data(|d| d.get_temp(all_link_id)).unwrap_or(false);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "Link",
                                sec_link_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_link_open = !sec_link_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_link_id, sec_link_open));
                            }

                            if sec_link_open {
                                ui.add_space(8.0);
                                if shared_links.is_empty() {
                                    ui.label(
                                        RichText::new("Chưa có Link được chia sẻ trong hội thoại này")
                                            .size(11.5)
                                            .color(pal.text_muted),
                                    );
                                } else {
                                    let limit = if show_all_links { 30 } else { 3 };
                                    for (ltitle, lurl, ldomain, ltime) in
                                        shared_links.iter().take(limit)
                                    {
                                        let row_resp = ui
                                            .horizontal(|ui| {
                                                let (icon_r, _) = ui.allocate_exact_size(
                                                    Vec2::new(36.0, 36.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    icon_r,
                                                    Rounding::same(8.0),
                                                    pal.bg_elevated,
                                                );
                                                ui.painter().rect_stroke(
                                                    icon_r,
                                                    Rounding::same(8.0),
                                                    Stroke::new(1.0_f32, pal.border),
                                                );
                                                draw_lucide_icon(
                                                    ui.painter(),
                                                    icon_r.center(),
                                                    lucide::LINK,
                                                    15.5,
                                                    pal.primary_hover,
                                                );
                                                ui.add_space(8.0);
                                                let text_col_w =
                                                    (drawer_w - 32.0 - 46.0).max(100.0);
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(text_col_w, 36.0),
                                                    Layout::top_down(Align::Min),
                                                    |ui| {
                                                        ui.spacing_mut().item_spacing.y = 2.0;
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(truncate_chars(
                                                                    ltitle, 28,
                                                                ))
                                                                .size(12.2)
                                                                .color(pal.text_primary)
                                                                .strong(),
                                                            )
                                                            .truncate(),
                                                        );
                                                        ui.horizontal(|ui| {
                                                            ui.label(
                                                                RichText::new(truncate_chars(
                                                                    ldomain, 20,
                                                                ))
                                                                .size(11.0)
                                                                .color(pal.primary_hover),
                                                            );
                                                            ui.with_layout(
                                                                Layout::right_to_left(
                                                                    Align::Center,
                                                                ),
                                                                |ui| {
                                                                    ui.label(
                                                                        RichText::new(ltime)
                                                                            .size(10.8)
                                                                            .color(
                                                                                pal.text_muted,
                                                                            ),
                                                                    );
                                                                },
                                                            );
                                                        });
                                                    },
                                                );
                                            })
                                            .response
                                            .interact(Sense::click())
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(lurl);
                                        if row_resp.clicked() {
                                            ui.ctx()
                                                .open_url(egui::OpenUrl::new_tab(lurl));
                                        }
                                        ui.add_space(6.0);
                                    }

                                    ui.add_space(2.0);
                                    if full_width_secondary_button(
                                        ui,
                                        if show_all_links {
                                            "Thu gọn"
                                        } else {
                                            "Xem tất cả"
                                        },
                                        drawer_w - 32.0,
                                        BTN_HEIGHT_MD,
                                        pal,
                                    )
                                    .clicked()
                                    {
                                        show_all_links = !show_all_links;
                                        ui.ctx().data_mut(|d| {
                                            d.insert_temp(all_link_id, show_all_links)
                                        });
                                    }
                                }
                            }
                        });

                    let (sep_l, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_l, Rounding::ZERO, pal.bg_app);
                }

                // ── SECTION 6: Thiết lập bảo mật (Tin nhắn tự xóa + Ẩn trò chuyện) ──
                {
                    let sec_sec_id = Id::new(("drw_sec_security", d_id.as_str()));
                    let mut sec_sec_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_sec_id)).unwrap_or(true);
                    let is_hidden = self.settings.hidden_threads.contains(d_id);

                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "Thiết lập bảo mật",
                                sec_sec_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_sec_open = !sec_sec_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_sec_id, sec_sec_open));
                            }

                            if sec_sec_open {
                                ui.add_space(8.0);
                                // Row 1: Tin nhắn tự xóa
                                let vanish_sub = match d_vanish {
                                    Some(v) if v.duration_sec > 0 => format!(
                                        "Đang bật ({} giây)",
                                        v.duration_sec
                                    ),
                                    _ if d_is_group => {
                                        "Chỉ dành cho trưởng nhóm".to_string()
                                    }
                                    _ => "Không tự xóa".to_string(),
                                };
                                let v_resp = ui
                                    .horizontal(|ui| {
                                        ui.label(
                                            RichText::new(lucide::CLOCK)
                                                .size(14.0)
                                                .color(pal.text_muted),
                                        );
                                        ui.add_space(8.0);
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 1.0;
                                            ui.label(
                                                RichText::new("Tin nhắn tự xóa")
                                                    .size(12.2)
                                                    .color(pal.text_secondary),
                                            );
                                            ui.label(
                                                RichText::new(vanish_sub)
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            );
                                        });
                                    })
                                    .response
                                    .interact(Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if v_resp.clicked() {
                                    self.vanish_picker_open = !self.vanish_picker_open;
                                }

                                ui.add_space(10.0);
                                // Row 2: Ẩn trò chuyện + Toggle Switch
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(lucide::EYE)
                                            .size(13.5)
                                            .color(pal.text_secondary),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("Ẩn trò chuyện")
                                            .size(12.3)
                                            .color(pal.text_primary),
                                    );
                                    ui.with_layout(
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            let mut next_hide = is_hidden;
                                            if render_toggle_switch(ui, &mut next_hide, pal)
                                                .changed()
                                            {
                                                let new_hide = next_hide;
                                                if !new_hide
                                                    && self.is_thread_hidden_locked(
                                                        d_id, is_hidden,
                                                    )
                                                {
                                                    self.open_hidden_pin_modal(
                                                        HiddenPinAction::UnhideThread {
                                                            thread_id: d_id.clone(),
                                                            is_group: d_is_group,
                                                        },
                                                    );
                                                } else {
                                                    self.apply_hide_thread(
                                                        d_id.clone(),
                                                        d_is_group,
                                                        new_hide,
                                                    );
                                                }
                                            }
                                        },
                                    );
                                });
                            }
                        });

                    let (sep_s, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_s, Rounding::ZERO, pal.bg_app);
                }

                if let Some((d_id2, _, _, _, _, _)) = &thread_meta {
                    let ws_id2 = d_id2.clone();
                    let sec_scr_id = Id::new(("drw_sec_script", ws_id2.as_str()));
                    let mut sec_scr_open: bool =
                        ui.ctx().data(|d| d.get_temp(sec_scr_id)).unwrap_or(false);
                    egui::Frame::none()
                        .inner_margin(Margin::symmetric(16.0, 12.0))
                        .show(ui, |ui| {
                            if drawer_accordion_header(
                                ui,
                                pal,
                                "Tự động hóa & Script",
                                sec_scr_open,
                                drawer_w - 32.0,
                            )
                            .clicked()
                            {
                                sec_scr_open = !sec_scr_open;
                                ui.ctx().data_mut(|d| d.insert_temp(sec_scr_id, sec_scr_open));
                            }
                            if sec_scr_open {
                                ui.add_space(8.0);
                                self.render_script_tab(ui, pal, &ws_id2);
                            }
                        });

                    let (sep_sc, _) =
                        ui.allocate_exact_size(Vec2::new(drawer_w, 6.0), Sense::hover());
                    ui.painter().rect_filled(sep_sc, Rounding::ZERO, pal.bg_app);
                }

                // ── SECTION 8: Báo xấu / Xoá lịch sử trò chuyện / Rời nhóm (Zalo style) ──
                egui::Frame::none()
                    .inner_margin(Margin::symmetric(16.0, 12.0))
                    .show(ui, |ui| {
                        let danger_col = pal.danger_text;

                        let rep_resp = ui
                            .horizontal(|ui| {
                                let (warn_r, _) = ui.allocate_exact_size(
                                    Vec2::new(14.0, 14.0),
                                    Sense::hover(),
                                );
                                draw_icon_warning(
                                    ui.painter(),
                                    warn_r.center(),
                                    13.5,
                                    pal.text_secondary,
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Báo xấu")
                                        .size(12.5)
                                        .color(pal.text_primary),
                                );
                            })
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if rep_resp.clicked() {
                            self.show_toast(format!(
                                "Đã gửi báo xấu hội thoại \"{d_name}\" tới hệ thống Zalo"
                            ));
                        }

                        ui.add_space(10.0);
                        let del_resp = ui
                            .horizontal(|ui| {
                                ui.label(
                                    RichText::new(lucide::TRASH_2)
                                        .size(13.5)
                                        .color(danger_col),
                                );
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new("Xoá lịch sử trò chuyện")
                                        .size(12.5)
                                        .color(danger_col),
                                );
                            })
                            .response
                            .interact(Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if del_resp.clicked() {
                            self.pending_confirm =
                                Some(modals::PendingConfirmAction::ClearThreadHistory {
                                    thread_id: d_id.clone(),
                                    name: d_name.to_string(),
                                });
                        }

                        if d_is_group {
                            ui.add_space(10.0);
                            let leave_resp = ui
                                .horizontal(|ui| {
                                    ui.label(
                                        RichText::new(lucide::LOG_OUT)
                                            .size(13.5)
                                            .color(danger_col),
                                    );
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new("Rời nhóm")
                                            .size(12.5)
                                            .color(danger_col),
                                    );
                                })
                                .response
                                .interact(Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if leave_resp.clicked() {
                                self.pending_leave_group = Some((
                                    self.selected_thread_index,
                                    d_id.to_string(),
                                    d_name.to_string(),
                                ));
                            }
                        }
                    });

                let footer_resp = egui::Frame::none()
                    .fill(pal.bg_sidebar)
                    .inner_margin(Margin::symmetric(16.0, 12.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Tổng số tin nhắn:")
                                    .size(11.5)
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{d_msg_count} tin nhắn"))
                                        .size(11.5)
                                        .color(pal.text_secondary)
                                        .strong(),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("Mã định danh (ID):")
                                    .size(11.5)
                                    .color(pal.text_muted),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let char_cnt = d_id.chars().count();
                                let short_id = if char_cnt > 10 {
                                    let prefix: String = d_id.chars().take(4).collect();
                                    let suffix: String =
                                        d_id.chars().skip(char_cnt - 4).collect();
                                    format!("{prefix}...{suffix}")
                                } else {
                                    d_id.clone()
                                };
                                let (id_rect, id_resp) = ui.allocate_exact_size(
                                    Vec2::new(98.0, 22.0),
                                    Sense::click(),
                                );
                                ui.painter().rect_filled(
                                    id_rect,
                                    Rounding::same(5.0),
                                    if id_resp.hovered() {
                                        pal.bg_hover
                                    } else {
                                        pal.bg_elevated
                                    },
                                );
                                ui.painter().text(
                                    Pos2::new(id_rect.left() + 7.0, id_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    short_id,
                                    FontId::monospace(10.5),
                                    pal.text_secondary,
                                );
                                draw_icon_copy(
                                    ui.painter(),
                                    Pos2::new(id_rect.right() - 10.0, id_rect.center().y),
                                    11.5,
                                    pal.text_secondary,
                                );
                                if id_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(format!("Sao chép ID: {d_id}"))
                                    .clicked()
                                {
                                    ui.ctx().copy_text(d_id.clone());
                                    self.show_toast(
                                        "Đã sao chép ID hội thoại vào bộ nhớ tạm",
                                    );
                                }
                            });
                        });
                    })
                    .response;
                hairline_top(ui.painter(), footer_resp.rect, pal);
                ui.add_space(18.0);
                    });
                };
                if is_compact_w {
                    let screen = ctx.screen_rect();
                    let top_offset = ctx.available_rect().top();
                    let avail_h = (screen.bottom() - top_offset).max(160.0);
                    let x_pos = egui::lerp(
                        (screen.right() + 12.0)..=(screen.right() - drawer_w),
                        drawer_slide_t,
                    );
                    let backdrop_alpha = (110.0 * drawer_slide_t).round() as u8;
                    if backdrop_alpha > 0 {
                        egui::Area::new(egui::Id::new("info_drawer_backdrop"))
                            .order(egui::Order::Middle)
                            .fixed_pos(Pos2::new(screen.left(), top_offset))
                            .show(ctx, |ui| {
                                let dim_rect = egui::Rect::from_min_size(
                                    Pos2::new(screen.left(), top_offset),
                                    Vec2::new(
                                        (screen.width() - drawer_w * drawer_slide_t).max(0.0),
                                        avail_h,
                                    ),
                                );
                                ui.painter().rect_filled(
                                    dim_rect,
                                    0.0,
                                    Color32::from_black_alpha(backdrop_alpha),
                                );
                                if ui.allocate_rect(dim_rect, Sense::click()).clicked() {
                                    close_drawer_requested = true;
                                }
                            });
                    }
                    egui::Area::new(egui::Id::new("conversation_info_drawer_overlay"))
                        .order(egui::Order::Foreground)
                        .fixed_pos(Pos2::new(x_pos, top_offset))
                        .show(ctx, |ui| {
                            egui::Frame::none()
                                .fill(pal.bg_sidebar)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .shadow(pal.modal_shadow())
                                .show(ui, |ui| {
                                    ui.set_width(drawer_w);
                                    ui.set_min_height(avail_h);
                                    ui.set_max_height(avail_h);
                                    render_drawer_inner(ui, &mut close_drawer_requested);
                                });
                        });
                } else {
                    egui::SidePanel::right("conversation_info_drawer")
                        .resizable(false)
                        .exact_width(drawer_w)
                        .frame(egui::Frame::none().fill(pal.bg_sidebar))
                        .show(ctx, |ui| {
                            let panel_rect = ui.max_rect();
                            render_drawer_inner(ui, &mut close_drawer_requested);
                            hairline_left(ui.painter(), panel_rect, pal);
                        });
                }
                if close_drawer_requested {
                    self.info_drawer_open = false;
                    if !is_compact_w {
                        self.settings.info_drawer_open = false;
                        self.settings.save();
                    }
                }
            }
        }
    }
}
