use super::*;

impl crate::gui::ZaloGuiApp {
    pub(in crate::gui) fn render_call_overlay(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(mut call) = self.active_call.clone() else {
            return;
        };
        // Keep timer and video textures updating smoothly while call window is open
        ctx.request_repaint_after(Duration::from_millis(66));

        let elapsed_f = call.started_at.elapsed().as_secs_f32();
        let elapsed = elapsed_f as u64;
        let mins = elapsed / 60;
        let secs = elapsed % 60;
        let timer_str = format!("{mins:02}:{secs:02}");

        let mut hangup_clicked = false;
        let mut retry_clicked = false;

        let has_err = call.error_reason.is_some();
        let is_video_stage = (call.is_video || call.is_group) && !has_err;
        let default_w = if call.is_video || call.is_group {
            860.0
        } else {
            560.0
        };
        let default_h = if call.is_video || call.is_group {
            660.0
        } else {
            520.0
        };
        let win_title = if call.is_group {
            format!("Họp nhóm Zavi — {}", call.partner_name)
        } else if call.is_video {
            format!("Zalo Video Call — {}", call.partner_name)
        } else {
            format!("Zalo Voice Call — {}", call.partner_name)
        };

        let call_ava = self
            .threads
            .iter()
            .find(|t| !call.partner_id.is_empty() && t.id == call.partner_id)
            .or_else(|| self.threads.iter().find(|t| t.name == call.partner_name))
            .and_then(|t| t.avatar.clone());

        if call.is_group
            && !self.group_members_map.contains_key(&call.partner_id)
            && self.fetching_group_members.insert(call.partner_id.clone())
        {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::FetchGroupMembers {
                    group_id: call.partner_id.clone(),
                });
            }
        }
        // Extract participants for Zavi SFU group call multi-tile view (tile 0 = local user `(Bạn)`, followed by remote members)
        let mut group_remotes: Vec<(String, Option<String>)> = Vec::new();
        if call.is_group || self.sticker_textures.contains_key("call_remote_video_1") {
            let self_disp = if self.user_name.trim().is_empty() {
                "Tôi".to_string()
            } else {
                self.user_name.trim().to_string()
            };
            group_remotes.push((format!("{self_disp} (Bạn)"), self.user_avatar.clone()));
            let my_low = self.user_name.trim().to_lowercase();
            let my_tokens: Vec<&str> = my_low.split_whitespace().collect();
            let is_me = |cand: &str| -> bool {
                let c_low = cand.trim().to_lowercase();
                if c_low.is_empty() || my_low.is_empty() {
                    return false;
                }
                c_low == my_low
                    || (c_low.split_whitespace().count() >= 2
                        && c_low.split_whitespace().all(|t| my_tokens.contains(&t)))
            };
            for part in call
                .partner_name
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if !is_me(part) {
                    let p_low = part.to_lowercase();
                    let matched_ava = self
                        .threads
                        .iter()
                        .find(|t| !t.is_group && t.name.to_lowercase().contains(&p_low))
                        .and_then(|t| t.avatar.clone());
                    group_remotes.push((part.to_string(), matched_ava));
                }
            }
            if group_remotes.len() < 3 {
                if let Some(members) = self.group_members_map.get(&call.partner_id) {
                    for m in members {
                        if m.id != self.user_uin
                            && !is_me(&m.name)
                            && !group_remotes.iter().any(|(n, _)| n == &m.name)
                        {
                            group_remotes.push((m.name.clone(), m.avatar.clone()));
                        }
                    }
                }
            }
            if group_remotes.len() < 3 {
                if let Some(rest) = call_ava.as_deref().and_then(|s| s.strip_prefix("multi:")) {
                    for (idx, seg) in rest.split(';').enumerate() {
                        if idx == 0 && !seg.contains('|') {
                            continue;
                        }
                        if let Some((m_name, m_url)) = seg.split_once('|') {
                            let mn = m_name.trim();
                            if !mn.is_empty()
                                && !is_me(mn)
                                && !group_remotes.iter().any(|(n, _)| n == mn)
                            {
                                let url_opt = if m_url.trim().is_empty() {
                                    None
                                } else {
                                    Some(m_url.trim().to_string())
                                };
                                group_remotes.push((mn.to_string(), url_opt));
                            }
                        }
                    }
                }
            }
            while group_remotes.len() < 2 {
                let n = group_remotes.len();
                group_remotes.push((format!("Thành viên {n}"), None));
            }
        }
        let viewport_id = egui::ViewportId::from_hash_of("zalo_dedicated_call_window");
        let builder = egui::ViewportBuilder::default()
            .with_title(win_title)
            .with_inner_size([default_w, default_h])
            .with_min_inner_size([520.0, 460.0]);

        ctx.show_viewport_immediate(viewport_id, builder, |vp_ctx, _class| {
            pal.apply_to_ctx_with_anim(
                vp_ctx,
                self.settings.animations_enabled,
                self.settings.animation_speed,
            );
            if vp_ctx.input(|i| i.viewport().close_requested()) {
                hangup_clicked = true;
            }
            if vp_ctx.input(|i| i.key_pressed(Key::Escape)) && call.error_reason.is_some() {
                hangup_clicked = true;
            }

            let vp_w = vp_ctx.screen_rect().width();

            // 1. TOP TOOLBAR PANEL: Badge · Mic · Camera · Refresh (vertically centered, responsive width)
            egui::TopBottomPanel::top("call_vp_top_panel")
                .resizable(false)
                .exact_height(60.0)
                .show_separator_line(false)
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_sidebar)
                        .inner_margin(Margin {
                            left: 16.0,
                            right: 16.0,
                            top: 12.0,
                            bottom: 4.0,
                        }),
                )
                .show(vp_ctx, |ui| {
                    let max_bar_w = (vp_w - 32.0).max(320.0);
                    let badge_w = 132.0_f32;
                    let ref_w = 28.0_f32;
                    let gap = 8.0_f32;
                    let pad_x = 10.0_f32;
                    let combo_w = ((max_bar_w - badge_w - ref_w - gap * 3.0 - pad_x * 2.0) * 0.5)
                        .clamp(110.0, 195.0);
                    let bar_w = badge_w + combo_w * 2.0 + ref_w + gap * 3.0 + pad_x * 2.0;
                    let combo_chars = if combo_w < 145.0 { 13 } else { 20 };

                    ui.vertical_centered(|ui| {
                        let (bar_rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, 40.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar_rect, Rounding::same(14.0), pal.bg_elevated);
                        ui.painter().rect_stroke(
                            bar_rect,
                            Rounding::same(14.0),
                            Stroke::new(1.0_f32, pal.border),
                        );

                        let item_cy = bar_rect.center().y;
                        let item_h = 28.0_f32;
                        let x0 = bar_rect.left() + pad_x;
                        let x1 = x0 + badge_w + gap;
                        let x2 = x1 + combo_w + gap;
                        let x3 = x2 + combo_w + gap;

                        let badge_rect = Rect::from_center_size(
                            Pos2::new(x0 + badge_w * 0.5, item_cy),
                            Vec2::new(badge_w, item_h),
                        );
                        let mic_rect = Rect::from_center_size(
                            Pos2::new(x1 + combo_w * 0.5, item_cy),
                            Vec2::new(combo_w, item_h),
                        );
                        let cam_rect = Rect::from_center_size(
                            Pos2::new(x2 + combo_w * 0.5, item_cy),
                            Vec2::new(combo_w, item_h),
                        );
                        let ref_rect = Rect::from_center_size(
                            Pos2::new(x3 + ref_w * 0.5, item_cy),
                            Vec2::new(ref_w, item_h),
                        );

                        let pill_col = if has_err {
                            pal.soft_tint(pal.danger)
                        } else {
                            pal.soft_tint(pal.accent_online)
                        };
                        let pill_fg = if has_err {
                            pal.danger_text
                        } else {
                            pal.accent_online
                        };
                        let badge_txt = if call.is_group {
                            format!("{} Họp Zavi", lucide::VIDEO)
                        } else if call.is_video {
                            format!("{} Zalo Video · ZRTP", lucide::VIDEO)
                        } else {
                            format!("{} Zalo Voice · ZRTP", lucide::SHIELD_CHECK)
                        };
                        ui.painter()
                            .rect_filled(badge_rect, Rounding::same(8.0), pill_col);
                        ui.painter().text(
                            badge_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            badge_txt,
                            FontId::proportional(11.5),
                            pill_fg,
                        );

                        let (mics, cams, call_dev_scanning) =
                            crate::media::list_media_devices_nonblocking(false);
                        if call_dev_scanning {
                            ctx.request_repaint_after(Duration::from_millis(120));
                        }

                        let cur_mic_lbl = if self.settings.selected_mic_device.is_empty() {
                            mics.first().map(String::as_str).unwrap_or("Mic mặc định")
                        } else {
                            &self.settings.selected_mic_device
                        };
                        let mic_id = Id::new("call_vp_mic_popup");
                        let mic_resp = ui.interact(mic_rect, mic_id, Sense::click());
                        if mic_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(mic_id));
                        }
                        ui.painter().rect_filled(
                            mic_rect,
                            Rounding::same(8.0),
                            if mic_resp.hovered() {
                                pal.bg_hover
                            } else {
                                pal.bg_input
                            },
                        );
                        ui.painter().rect_stroke(
                            mic_rect,
                            Rounding::same(8.0),
                            Stroke::new(1.0_f32, pal.border),
                        );
                        ui.painter().text(
                            Pos2::new(mic_rect.left() + 10.0, item_cy),
                            egui::Align2::LEFT_CENTER,
                            format!(
                                "{} {}",
                                lucide::MIC,
                                truncate_chars(cur_mic_lbl, combo_chars)
                            ),
                            FontId::proportional(11.5),
                            pal.text_primary,
                        );
                        draw_lucide_icon(
                            ui.painter(),
                            Pos2::new(mic_rect.right() - 12.0, item_cy),
                            lucide::CHEVRON_DOWN,
                            11.5,
                            pal.text_secondary,
                        );
                        egui::popup::popup_below_widget(
                            ui,
                            mic_id,
                            &mic_resp,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(combo_w.max(190.0));
                                if ui
                                    .selectable_label(
                                        self.settings.selected_mic_device.is_empty(),
                                        "Mặc định hệ thống",
                                    )
                                    .clicked()
                                {
                                    self.settings.selected_mic_device.clear();
                                    crate::media::set_selected_mic_device("");
                                    self.settings.save();
                                }
                                for m in &mics {
                                    if ui
                                        .selectable_label(
                                            self.settings.selected_mic_device == *m,
                                            m,
                                        )
                                        .clicked()
                                    {
                                        self.settings.selected_mic_device = m.clone();
                                        crate::media::set_selected_mic_device(m);
                                        self.settings.save();
                                    }
                                }
                            },
                        );

                        let cur_cam_lbl = crate::gui::format_call_camera_label(
                            &self.settings.selected_camera_device,
                            &cams,
                            call_dev_scanning,
                        );
                        let cam_id = Id::new("call_vp_cam_popup");
                        let cam_resp = ui.interact(cam_rect, cam_id, Sense::click());
                        if cam_resp.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(cam_id));
                        }
                        ui.painter().rect_filled(
                            cam_rect,
                            Rounding::same(8.0),
                            if cam_resp.hovered() {
                                pal.bg_hover
                            } else {
                                pal.bg_input
                            },
                        );
                        ui.painter().rect_stroke(
                            cam_rect,
                            Rounding::same(8.0),
                            Stroke::new(1.0_f32, pal.border),
                        );
                        ui.painter().text(
                            Pos2::new(cam_rect.left() + 10.0, item_cy),
                            egui::Align2::LEFT_CENTER,
                            format!(
                                "{} {}",
                                lucide::VIDEO,
                                truncate_chars(cur_cam_lbl, combo_chars)
                            ),
                            FontId::proportional(11.5),
                            pal.text_primary,
                        );
                        draw_lucide_icon(
                            ui.painter(),
                            Pos2::new(cam_rect.right() - 12.0, item_cy),
                            lucide::CHEVRON_DOWN,
                            11.5,
                            pal.text_secondary,
                        );
                        egui::popup::popup_below_widget(
                            ui,
                            cam_id,
                            &cam_resp,
                            egui::PopupCloseBehavior::CloseOnClick,
                            |ui| {
                                ui.set_min_width(combo_w.max(190.0));
                                if ui
                                    .selectable_label(
                                        self.settings.selected_camera_device.is_empty(),
                                        "Tự động (Camera đầu tiên)",
                                    )
                                    .clicked()
                                {
                                    self.settings.selected_camera_device.clear();
                                    crate::media::set_selected_camera_device("");
                                    self.settings.save();
                                }
                                for c in &cams {
                                    if ui
                                        .selectable_label(
                                            self.settings.selected_camera_device == *c,
                                            c,
                                        )
                                        .clicked()
                                    {
                                        self.settings.selected_camera_device = c.clone();
                                        crate::media::set_selected_camera_device(c);
                                        self.settings.save();
                                    }
                                }
                                if cams.is_empty() {
                                    ui.label(
                                        RichText::new(if call_dev_scanning {
                                            format!("{} Đang quét thiết bị…", lucide::CLOCK)
                                        } else {
                                            format!(
                                                "{} Không phát hiện camera (bấm Quét lại)",
                                                lucide::ALERT_TRIANGLE
                                            )
                                        })
                                        .size(11.5)
                                        .color(pal.text_muted),
                                    );
                                }
                            },
                        );

                        let ref_resp =
                            ui.interact(ref_rect, Id::new("call_vp_ref_btn"), Sense::click());
                        ui.painter().rect_filled(
                            ref_rect,
                            Rounding::same(8.0),
                            if ref_resp.hovered() {
                                pal.bg_hover
                            } else {
                                pal.bg_input
                            },
                        );
                        ui.painter().rect_stroke(
                            ref_rect,
                            Rounding::same(8.0),
                            Stroke::new(1.0_f32, pal.border),
                        );
                        draw_icon_refresh(
                            ui.painter(),
                            ref_rect.center(),
                            13.5,
                            if ref_resp.hovered() {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if ref_resp
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Quét lại danh sách Mic & Camera")
                            .clicked()
                        {
                            let _ = crate::media::list_media_devices_nonblocking(true);
                            ctx.request_repaint_after(Duration::from_millis(120));
                        }
                    });
                });

            // 2. BOTTOM STATUS PILL + ACTION DOCK PANEL (never clipped at bottom edge)
            let bottom_panel_h = if has_err {
                142.0
            } else if call.is_incoming_ringing {
                132.0
            } else {
                138.0
            };
            egui::TopBottomPanel::bottom("call_vp_bottom_panel")
                .resizable(false)
                .exact_height(bottom_panel_h)
                .show_separator_line(false)
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_sidebar)
                        .inner_margin(Margin {
                            left: 20.0,
                            right: 20.0,
                            top: 4.0,
                            bottom: 16.0,
                        }),
                )
                .show(vp_ctx, |ui| {
                    let max_bot_w = (vp_w - 40.0).max(280.0);
                    ui.set_max_width(max_bot_w);
                    ui.vertical_centered(|ui| {
                        if let Some(err_msg) = &call.error_reason {
                            ui.label(
                                RichText::new("Cuộc gọi chưa kết nối được")
                                    .size(12.5)
                                    .color(pal.danger_text)
                                    .strong(),
                            );
                            ui.add_space(6.0);
                            let clean_err = err_msg
                                .strip_prefix("Lỗi khởi tạo cuộc gọi (401): ")
                                .unwrap_or(err_msg);
                            let banner_w = max_bot_w.min(440.0);
                            let (err_rect, _) =
                                ui.allocate_exact_size(Vec2::new(banner_w, 34.0), Sense::hover());
                            ui.painter().rect_filled(
                                err_rect,
                                Rounding::same(10.0),
                                pal.danger.linear_multiply(0.14),
                            );
                            ui.painter().rect_stroke(
                                err_rect,
                                Rounding::same(10.0),
                                Stroke::new(1.0_f32, pal.danger.linear_multiply(0.45)),
                            );
                            ui.painter().text(
                                err_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                truncate_chars(clean_err, 58),
                                FontId::proportional(12.0),
                                pal.danger_text,
                            );
                        } else {
                            let status_full = format!("{}  ·  {}", call.state_label, timer_str);
                            let text_w = ui.fonts(|f| {
                                f.layout_no_wrap(
                                    status_full,
                                    FontId::proportional(13.0),
                                    pal.text_primary,
                                )
                                .size()
                                .x
                            });
                            let pill_max_w = max_bot_w.max(180.0);
                            let pill_w = if text_w.is_finite() {
                                (text_w + 32.0).clamp(180.0, pill_max_w.max(180.0))
                            } else {
                                180.0
                            };
                            let (pill_rect, _) =
                                ui.allocate_exact_size(Vec2::new(pill_w, 28.0), Sense::hover());
                            ui.painter().rect_filled(
                                pill_rect,
                                Rounding::same(14.0),
                                pal.bg_elevated,
                            );
                            ui.painter().rect_stroke(
                                pill_rect,
                                Rounding::same(14.0),
                                Stroke::new(1.0_f32, pal.border),
                            );
                            let mut job = egui::text::LayoutJob::default();
                            job.append(
                                &call.state_label,
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::proportional(12.5),
                                    color: pal.text_primary,
                                    ..Default::default()
                                },
                            );
                            job.append(
                                "  ·  ",
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::proportional(12.5),
                                    color: pal.text_muted,
                                    ..Default::default()
                                },
                            );
                            let timer_col = pal.accent_online;
                            job.append(
                                &timer_str,
                                0.0,
                                egui::TextFormat {
                                    font_id: FontId::monospace(13.0),
                                    color: timer_col,
                                    ..Default::default()
                                },
                            );
                            let galley = ui.fonts(|f| f.layout_job(job));
                            ui.painter().galley(
                                Pos2::new(
                                    pill_rect.center().x - galley.size().x * 0.5,
                                    pill_rect.center().y - galley.size().y * 0.5,
                                ),
                                galley,
                                Color32::WHITE,
                            );
                        }

                        ui.add_space(10.0);

                        if has_err {
                            let dock_w = 216.0_f32;
                            let (dock_rect, _) =
                                ui.allocate_exact_size(Vec2::new(dock_w, 40.0), Sense::hover());
                            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(dock_rect), |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = 12.0;
                                    let retry_btn = egui::Button::new(semibold_text(
                                        format!("{} Gọi lại", lucide::PHONE_CALL),
                                        12.8,
                                        pal.primary_fg,
                                    ))
                                    .fill(pal.primary)
                                    .rounding(Rounding::same(18.0))
                                    .min_size(Vec2::new(104.0, 36.0));
                                    if ui
                                        .add(retry_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        retry_clicked = true;
                                    }

                                    let close_btn = egui::Button::new(semibold_text(
                                        format!("{} Đóng", lucide::X),
                                        12.8,
                                        pal.text_primary,
                                    ))
                                    .fill(pal.surface_subtle)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(18.0))
                                    .min_size(Vec2::new(100.0, 36.0));
                                    if ui
                                        .add(close_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        hangup_clicked = true;
                                    }
                                });
                            });
                        } else if call.is_incoming_ringing {
                            let can_quick_reply = !call.is_group
                                && self.settings.quick_reply_enabled
                                && !self.settings.quick_reply_items.is_empty();
                            if can_quick_reply && call.quick_reply_popover_open {
                                let mut picked_tpl: Option<String> = None;
                                floating_popup_frame(pal)
                                    .inner_margin(Margin::symmetric(10.0, 8.0))
                                    .show(ui, |ui| {
                                        ui.set_max_width(340.0);
                                        ui.label(
                                            RichText::new("Chọn tin nhắn để từ chối & gửi ngay:")
                                                .size(11.5)
                                                .color(pal.text_muted),
                                        );
                                        ui.add_space(4.0);
                                        for tpl in &self.settings.quick_reply_items {
                                            let btn = egui::Button::new(
                                                RichText::new(tpl.as_str())
                                                    .size(12.5)
                                                    .color(pal.text_primary),
                                            )
                                            .fill(pal.surface_subtle)
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::new(320.0, 28.0));
                                            if ui
                                                .add(btn)
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                picked_tpl = Some(tpl.clone());
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });
                                ui.add_space(6.0);
                                if let Some(tpl) = picked_tpl {
                                    if let Some(tx) = WORKER_TX.get() {
                                        let _ = tx.send(WorkerCmd::AnswerCall {
                                            accept: false,
                                            cam_start_off: false,
                                        });
                                        let _ = tx.send(WorkerCmd::SendMessage {
                                            to_id: call.partner_id.clone(),
                                            text: tpl,
                                            is_group: false,
                                        });
                                    }
                                    self.show_toast("Đã từ chối và gửi phản hồi nhanh");
                                    self.active_call = None;
                                }
                            }

                            let n_btns =
                                2 + usize::from(call.is_video) + usize::from(can_quick_reply);
                            let dock_w = match n_btns {
                                4 => 320.0_f32,
                                3 => 248.0_f32,
                                _ => 156.0_f32,
                            };
                            let (dock_rect, _) =
                                ui.allocate_exact_size(Vec2::new(dock_w, 74.0), Sense::hover());
                            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(dock_rect), |ui| {
                                ui.horizontal_centered(|ui| {
                                    ui.spacing_mut().item_spacing.x = match n_btns {
                                        4 => 22.0,
                                        3 => 28.0,
                                        _ => 44.0,
                                    };
                                    ui.vertical_centered(|ui| {
                                        let (dec_r, dec_resp) = ui
                                            .allocate_exact_size(Vec2::splat(52.0), Sense::click());
                                        ui.painter().circle_filled(
                                            dec_r.center(),
                                            25.0,
                                            pal.danger,
                                        );
                                        draw_lucide_icon(
                                            ui.painter(),
                                            dec_r.center(),
                                            lucide::PHONE_OFF,
                                            20.0,
                                            Color32::WHITE,
                                        );
                                        if dec_resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Từ chối cuộc gọi (Esc)")
                                            .clicked()
                                            || vp_ctx.input(|i| i.key_pressed(Key::Escape))
                                        {
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ = tx.send(WorkerCmd::AnswerCall {
                                                    accept: false,
                                                    cam_start_off: false,
                                                });
                                            }
                                            self.active_call = None;
                                        }
                                        ui.label(
                                            RichText::new("Từ chối")
                                                .size(11.0)
                                                .color(pal.text_secondary),
                                        );
                                    });

                                    if can_quick_reply {
                                        ui.vertical_centered(|ui| {
                                            let (qr_r, qr_resp) = ui.allocate_exact_size(
                                                Vec2::splat(52.0),
                                                Sense::click(),
                                            );
                                            let qr_bg = if call.quick_reply_popover_open {
                                                pal.bg_selected
                                            } else if qr_resp.hovered() {
                                                pal.bg_hover
                                            } else {
                                                pal.surface_subtle
                                            };
                                            ui.painter().circle_filled(qr_r.center(), 25.0, qr_bg);
                                            ui.painter().circle_stroke(
                                                qr_r.center(),
                                                25.0,
                                                Stroke::new(1.2_f32, pal.border),
                                            );
                                            draw_lucide_icon(
                                                ui.painter(),
                                                qr_r.center(),
                                                lucide::MESSAGE_SQUARE,
                                                19.0,
                                                pal.text_primary,
                                            );
                                            if qr_resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(
                                                    "Từ chối & gửi tin nhắn phản hồi nhanh",
                                                )
                                                .clicked()
                                            {
                                                call.quick_reply_popover_open =
                                                    !call.quick_reply_popover_open;
                                            }
                                            ui.label(
                                                RichText::new("Phản hồi")
                                                    .size(11.0)
                                                    .color(pal.text_primary),
                                            );
                                        });
                                    }

                                    if call.is_video {
                                        ui.vertical_centered(|ui| {
                                            let (nc_r, nc_resp) = ui.allocate_exact_size(
                                                Vec2::splat(52.0),
                                                Sense::click(),
                                            );
                                            ui.painter().circle_filled(
                                                nc_r.center(),
                                                25.0,
                                                if nc_resp.hovered() {
                                                    pal.bg_hover
                                                } else {
                                                    pal.surface_subtle
                                                },
                                            );
                                            ui.painter().circle_stroke(
                                                nc_r.center(),
                                                25.0,
                                                Stroke::new(1.2_f32, pal.link_text),
                                            );
                                            draw_lucide_icon(
                                                ui.painter(),
                                                nc_r.center(),
                                                lucide::VIDEO_OFF,
                                                19.5,
                                                pal.text_primary,
                                            );
                                            if nc_resp
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text("Trả lời không mở camera")
                                                .clicked()
                                            {
                                                call.is_incoming_ringing = false;
                                                call.cam_enabled = false;
                                                call.state_label = "Đang kết nối cuộc gọi…".into();
                                                if let Some(tx) = WORKER_TX.get() {
                                                    let _ = tx.send(WorkerCmd::AnswerCall {
                                                        accept: true,
                                                        cam_start_off: true,
                                                    });
                                                }
                                            }
                                            ui.label(
                                                RichText::new("Tắt sẵn cam")
                                                    .size(11.0)
                                                    .color(pal.text_primary),
                                            );
                                        });
                                    }

                                    ui.vertical_centered(|ui| {
                                        let (acc_r, acc_resp) = ui
                                            .allocate_exact_size(Vec2::splat(52.0), Sense::click());
                                        ui.painter().circle_filled(
                                            acc_r.center(),
                                            25.0,
                                            pal.accent_online,
                                        );
                                        draw_lucide_icon(
                                            ui.painter(),
                                            acc_r.center(),
                                            if call.is_video {
                                                lucide::VIDEO
                                            } else {
                                                lucide::PHONE_CALL
                                            },
                                            20.0,
                                            pal.accent_online_fg,
                                        );
                                        if acc_resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Nghe máy (Enter)")
                                            .clicked()
                                            || vp_ctx.input(|i| i.key_pressed(Key::Enter))
                                        {
                                            call.is_incoming_ringing = false;
                                            call.state_label = "Đang kết nối cuộc gọi…".into();
                                            let cam_start_off = if call.is_video {
                                                let can_cam = self
                                                    .probe_local_camera_readiness(true)
                                                    == crate::gui::CameraReadiness::Ready;
                                                call.cam_enabled = can_cam;
                                                !can_cam
                                            } else {
                                                call.cam_enabled = false;
                                                false
                                            };
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ = tx.send(WorkerCmd::AnswerCall {
                                                    accept: true,
                                                    cam_start_off,
                                                });
                                            }
                                        }
                                        ui.label(
                                            RichText::new(if call.is_video {
                                                "Bật cam"
                                            } else {
                                                "Nghe máy"
                                            })
                                            .size(11.0)
                                            .color(pal.accent_online),
                                        );
                                    });
                                });
                            });
                        } else {
                            let is_multi_dock = call.is_group
                                || self.sticker_textures.contains_key("call_remote_video_1");
                            let dock_w = if call.is_group {
                                320.0_f32
                            } else if is_multi_dock {
                                260.0_f32
                            } else {
                                196.0_f32
                            };
                            let (dock_rect, _) =
                                ui.allocate_exact_size(Vec2::new(dock_w, 58.0), Sense::hover());
                            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(dock_rect), |ui| {
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 20.0;

                                    let (mic_r, mic_resp) =
                                        ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
                                    let mic_bg = if call.mic_muted {
                                        pal.soft_tint(pal.warning)
                                    } else if mic_resp.hovered() {
                                        pal.bg_hover
                                    } else {
                                        pal.surface_subtle
                                    };
                                    ui.painter().circle_filled(mic_r.center(), 23.0, mic_bg);
                                    ui.painter().circle_stroke(
                                        mic_r.center(),
                                        23.0,
                                        Stroke::new(
                                            1.0_f32,
                                            if call.mic_muted {
                                                pal.warning
                                            } else {
                                                pal.border
                                            },
                                        ),
                                    );
                                    draw_lucide_icon(
                                        ui.painter(),
                                        mic_r.center(),
                                        if call.mic_muted {
                                            lucide::MIC_OFF
                                        } else {
                                            lucide::MIC
                                        },
                                        18.5,
                                        if call.mic_muted {
                                            pal.warning
                                        } else {
                                            pal.text_primary
                                        },
                                    );
                                    if mic_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(if call.mic_muted {
                                            "Bật Mic"
                                        } else {
                                            "Tắt Mic"
                                        })
                                        .clicked()
                                    {
                                        call.mic_muted = !call.mic_muted;
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::SetCallMediaState {
                                                is_on_mic: !call.mic_muted,
                                                is_on_cam: call.cam_enabled,
                                            });
                                        }
                                    }

                                    // 2) Prominent Circular Red Hangup Button (dead-center of window)
                                    let (end_r, end_resp) =
                                        ui.allocate_exact_size(Vec2::splat(56.0), Sense::click());
                                    ui.painter().circle_filled(
                                        end_r.center(),
                                        27.0,
                                        if end_resp.hovered() {
                                            Color32::from_rgb(220, 38, 38)
                                        } else {
                                            pal.danger
                                        },
                                    );
                                    draw_lucide_icon(
                                        ui.painter(),
                                        end_r.center(),
                                        lucide::PHONE_OFF,
                                        21.0,
                                        Color32::WHITE,
                                    );
                                    if end_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text("Kết thúc cuộc gọi")
                                        .clicked()
                                    {
                                        hangup_clicked = true;
                                    }

                                    let (cam_r, cam_resp) =
                                        ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
                                    let cam_bg = if call.cam_enabled {
                                        pal.bg_selected
                                    } else if cam_resp.hovered() {
                                        pal.bg_hover
                                    } else {
                                        pal.surface_subtle
                                    };
                                    ui.painter().circle_filled(cam_r.center(), 23.0, cam_bg);
                                    ui.painter().circle_stroke(
                                        cam_r.center(),
                                        23.0,
                                        Stroke::new(
                                            1.0_f32,
                                            if call.cam_enabled {
                                                pal.primary
                                            } else {
                                                pal.border
                                            },
                                        ),
                                    );
                                    draw_lucide_icon(
                                        ui.painter(),
                                        cam_r.center(),
                                        if call.cam_enabled {
                                            lucide::VIDEO
                                        } else {
                                            lucide::VIDEO_OFF
                                        },
                                        18.5,
                                        if call.cam_enabled {
                                            pal.link_text
                                        } else {
                                            pal.text_primary
                                        },
                                    );
                                    if cam_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(if call.cam_enabled {
                                            "Tắt Camera"
                                        } else {
                                            "Bật Camera"
                                        })
                                        .clicked()
                                    {
                                        let prev_cam = call.cam_enabled;
                                        if !call.cam_enabled {
                                            let readiness =
                                                self.probe_local_camera_readiness(false);
                                            let (next_cam, _) =
                                                crate::gui::next_camera_toggle_state(
                                                    call.cam_enabled,
                                                    readiness,
                                                );
                                            if next_cam {
                                                call.cam_enabled = true;
                                                call.is_video = true;
                                            }
                                        } else {
                                            call.cam_enabled = false;
                                            crate::gui::remove_cached_texture(
                                                &mut self.sticker_textures,
                                                &mut self.texture_lru,
                                                &mut self.last_frame_textures,
                                                "call_local_video",
                                            );
                                        }
                                        if call.cam_enabled != prev_cam {
                                            if let Some(tx) = WORKER_TX.get() {
                                                let _ = tx.send(WorkerCmd::SetCallMediaState {
                                                    is_on_mic: !call.mic_muted,
                                                    is_on_cam: call.cam_enabled,
                                                });
                                            }
                                        }
                                    }
                                    if is_multi_dock {
                                        let (lay_r, lay_resp) = ui
                                            .allocate_exact_size(Vec2::splat(42.0), Sense::click());
                                        let lay_bg = if call.speaker_view {
                                            pal.bg_selected
                                        } else if lay_resp.hovered() {
                                            pal.bg_hover
                                        } else {
                                            pal.surface_subtle
                                        };
                                        ui.painter().circle_filled(lay_r.center(), 20.0, lay_bg);
                                        ui.painter().circle_stroke(
                                            lay_r.center(),
                                            20.0,
                                            Stroke::new(
                                                1.0_f32,
                                                if call.speaker_view {
                                                    pal.primary
                                                } else {
                                                    pal.border
                                                },
                                            ),
                                        );
                                        draw_lucide_icon(
                                            ui.painter(),
                                            lay_r.center(),
                                            lucide::PANEL_RIGHT,
                                            16.5,
                                            if call.speaker_view {
                                                pal.link_text
                                            } else {
                                                pal.text_primary
                                            },
                                        );
                                        if lay_resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(if call.speaker_view {
                                                "Chế độ Người nói (Bấm để chuyển sang Lưới Gallery)"
                                            } else {
                                                "Chế độ Lưới Gallery (Bấm để chuyển sang Người nói)"
                                            })
                                            .clicked()
                                        {
                                            call.speaker_view = !call.speaker_view;
                                        }
                                    }

                                    if call.is_group {
                                        let (mem_r, mem_resp) = ui
                                            .allocate_exact_size(Vec2::splat(42.0), Sense::click());
                                        let mem_bg = if call.members_popover_open {
                                            pal.bg_selected
                                        } else if mem_resp.hovered() {
                                            pal.bg_hover
                                        } else {
                                            pal.surface_subtle
                                        };
                                        ui.painter().circle_filled(mem_r.center(), 20.0, mem_bg);
                                        ui.painter().circle_stroke(
                                            mem_r.center(),
                                            20.0,
                                            Stroke::new(
                                                1.0_f32,
                                                if call.members_popover_open {
                                                    pal.primary
                                                } else {
                                                    pal.border
                                                },
                                            ),
                                        );
                                        draw_lucide_icon(
                                            ui.painter(),
                                            mem_r.center(),
                                            lucide::USERS,
                                            16.5,
                                            if call.members_popover_open {
                                                pal.link_text
                                            } else {
                                                pal.text_primary
                                            },
                                        );
                                        let cnt_pos =
                                            Pos2::new(mem_r.right() - 6.0, mem_r.top() + 6.0);
                                        ui.painter().circle_filled(cnt_pos, 8.5, pal.primary);
                                        ui.painter().text(
                                            cnt_pos,
                                            egui::Align2::CENTER_CENTER,
                                            group_remotes.len().to_string(),
                                            FontId::proportional(9.5),
                                            pal.primary_fg,
                                        );
                                        if mem_resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(format!(
                                                "Thành viên cuộc gọi Zavi ({}) & Mời thêm",
                                                group_remotes.len()
                                            ))
                                            .clicked()
                                        {
                                            call.members_popover_open = !call.members_popover_open;
                                        }
                                    }
                                });
                            });

                            // Live Mic Level Bar + Quick Gain Slider + Stage Pagination under dock
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let lvl = (crate::media::mic_level_permille() as f32 / 1000.0)
                                    .clamp(0.0, 1.0);
                                let (bar_r, _) =
                                    ui.allocate_exact_size(Vec2::new(76.0, 5.0), Sense::hover());
                                ui.painter().rect_filled(
                                    bar_r,
                                    Rounding::same(2.5),
                                    pal.bg_input_track,
                                );
                                if !call.mic_muted && lvl > 0.005 {
                                    let fw = (bar_r.width() * lvl).max(3.0);
                                    let fcol = if lvl > 0.85 {
                                        pal.danger
                                    } else if lvl > 0.6 {
                                        pal.warning
                                    } else {
                                        pal.accent_online
                                    };
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(
                                            bar_r.min,
                                            Vec2::new(fw, bar_r.height()),
                                        ),
                                        Rounding::same(2.5),
                                        fcol,
                                    );
                                }
                                let mut g = self.settings.mic_gain_percent;
                                if ui
                                    .add_sized(
                                        [92.0, 16.0],
                                        egui::Slider::new(&mut g, 0..=200)
                                            .show_value(true)
                                            .suffix("%"),
                                    )
                                    .on_hover_text("Độ nhạy Micro (0% – 200%)")
                                    .changed()
                                {
                                    self.settings.mic_gain_percent = g;
                                    crate::media::set_mic_gain_percent(g);
                                    self.settings.save();
                                }

                                let per_page = compute_call_per_page((vp_w - 64.0).max(280.0));
                                let total_pages = group_remotes.len().div_ceil(per_page).max(1);
                                if total_pages > 1 {
                                    ui.add_space(10.0);
                                    if ui
                                        .add_enabled(
                                            call.call_page > 0,
                                            egui::Button::new(
                                                RichText::new("‹")
                                                    .size(13.0)
                                                    .color(pal.text_primary),
                                            )
                                            .min_size(Vec2::new(22.0, 18.0)),
                                        )
                                        .on_hover_text("Trang trước")
                                        .clicked()
                                    {
                                        call.call_page = call.call_page.saturating_sub(1);
                                    }
                                    ui.label(
                                        RichText::new(format!(
                                            "{}/{}",
                                            (call.call_page + 1).min(total_pages),
                                            total_pages
                                        ))
                                        .size(11.5)
                                        .color(pal.text_secondary),
                                    );
                                    if ui
                                        .add_enabled(
                                            call.call_page + 1 < total_pages,
                                            egui::Button::new(
                                                RichText::new("›")
                                                    .size(13.0)
                                                    .color(pal.text_primary),
                                            )
                                            .min_size(Vec2::new(22.0, 18.0)),
                                        )
                                        .on_hover_text("Trang sau")
                                        .clicked()
                                    {
                                        call.call_page = (call.call_page + 1).min(total_pages - 1);
                                    }
                                }
                            });
                        }
                    });
                });

            if call.is_group && call.members_popover_open {
                let mut popover_open = call.members_popover_open;
                if vp_ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
                    popover_open = false;
                }
                let mut invited_member: Option<(String, String)> = None;
                let pop_resp =
                    egui::Window::new(format!("Thành viên cuộc gọi ({})", group_remotes.len()))
                        .id(Id::new("group_call_members_popover"))
                        .open(&mut popover_open)
                        .collapsible(false)
                        .resizable(false)
                        .default_width(300.0)
                        .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-20.0, -110.0))
                        .show(vp_ctx, |ui| {
                            ui.label(
                                RichText::new("Đang trong cuộc gọi")
                                    .size(11.5)
                                    .color(pal.text_muted)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .id_salt("group_call_in_call_scroll")
                                .max_height(130.0)
                                .show(ui, |ui| {
                                    for (p_name, p_ava) in &group_remotes {
                                        ui.horizontal(|ui| {
                                            let (av_r, _) = ui.allocate_exact_size(
                                                Vec2::splat(26.0),
                                                Sense::hover(),
                                            );
                                            paint_user_avatar(
                                                ui.painter(),
                                                av_r.center(),
                                                12.0,
                                                p_name,
                                                false,
                                                p_ava.as_deref(),
                                                &self.sticker_textures,
                                                &mut self.loading_stickers,
                                            );
                                            ui.label(
                                                RichText::new(p_name.as_str())
                                                    .size(12.5)
                                                    .color(pal.text_primary),
                                            );
                                        });
                                        ui.add_space(2.0);
                                    }
                                });

                            ui.separator();
                            ui.label(
                                RichText::new("Mời thêm thành viên nhóm")
                                    .size(11.5)
                                    .color(pal.text_muted)
                                    .strong(),
                            );
                            ui.add_space(4.0);
                            ui.add(
                                egui::TextEdit::singleline(&mut call.invite_search_query)
                                    .hint_text("Tìm tên thành viên…")
                                    .desired_width(f32::INFINITY),
                            );
                            ui.add_space(4.0);

                            let q_low = call.invite_search_query.trim().to_lowercase();
                            let q_fold = super::super::fold_vn_search(&q_low);
                            let active_names: Vec<String> =
                                group_remotes.iter().map(|(n, _)| n.clone()).collect();
                            let members_list = self
                                .group_members_map
                                .get(&call.partner_id)
                                .cloned()
                                .unwrap_or_default();

                            egui::ScrollArea::vertical()
                                .id_salt("group_call_invite_scroll")
                                .max_height(160.0)
                                .show(ui, |ui| {
                                    let mut any_shown = false;
                                    for m in &members_list {
                                        if m.id == self.user_uin
                                            || active_names.iter().any(|n| n == &m.name)
                                        {
                                            continue;
                                        }
                                        if !q_low.is_empty()
                                            && !super::super::matches_vn_query(
                                                &m.name, &q_low, &q_fold,
                                            )
                                        {
                                            continue;
                                        }
                                        any_shown = true;
                                        ui.horizontal(|ui| {
                                            let (av_r, _) = ui.allocate_exact_size(
                                                Vec2::splat(26.0),
                                                Sense::hover(),
                                            );
                                            paint_user_avatar(
                                                ui.painter(),
                                                av_r.center(),
                                                12.0,
                                                &m.name,
                                                false,
                                                m.avatar.as_deref(),
                                                &self.sticker_textures,
                                                &mut self.loading_stickers,
                                            );
                                            ui.label(
                                                RichText::new(truncate_chars(&m.name, 20))
                                                    .size(12.5)
                                                    .color(pal.text_primary),
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let btn = egui::Button::new(
                                                        RichText::new("Mời gọi")
                                                            .size(11.5)
                                                            .color(pal.primary_fg),
                                                    )
                                                    .fill(pal.primary)
                                                    .rounding(Rounding::same(5.0));
                                                    if ui
                                                        .add(btn)
                                                        .on_hover_cursor(CursorIcon::PointingHand)
                                                        .clicked()
                                                    {
                                                        invited_member =
                                                            Some((m.id.clone(), m.name.clone()));
                                                    }
                                                },
                                            );
                                        });
                                        ui.add_space(2.0);
                                    }
                                    if !any_shown {
                                        ui.label(
                                            RichText::new("Không còn thành viên nào phù hợp")
                                                .size(11.5)
                                                .color(pal.text_muted),
                                        );
                                    }
                                });
                        });
                if let Some(wr) = pop_resp {
                    if vp_ctx.input(|i| i.pointer.any_click())
                        && !wr.response.hovered()
                        && vp_ctx
                            .input(|i| i.pointer.interact_pos())
                            .is_some_and(|p| !wr.response.rect.contains(p))
                    {
                        popover_open = false;
                    }
                }
                call.members_popover_open = popover_open;
                if let Some((uid, uname)) = invited_member {
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::InviteGroupCallMembers {
                            user_ids: vec![uid],
                        });
                    }
                    if !call.partner_name.contains(&uname) {
                        call.partner_name = format!("{}, {}", call.partner_name, uname);
                    }
                    self.show_toast(format!("Đã gửi lời mời gọi nhóm tới {uname}"));
                }
            }

            // 3. CENTRAL VIDEO / AVATAR STAGE PANEL (uses exact remaining height between top & bottom panels)
            egui::CentralPanel::default()
                .frame(
                    egui::Frame::none()
                        .fill(pal.bg_sidebar)
                        .inner_margin(Margin::symmetric(20.0, 8.0)),
                )
                .show(vp_ctx, |ui| {
                    let stage_avail_w = (vp_w - 40.0).max(280.0);
                    let stage_avail_h = ui.available_height().max(180.0);
                    ui.set_max_width(stage_avail_w);

                    ui.vertical_centered(|ui| {
                        if is_video_stage {
                            let (stage_rect, _) = ui.allocate_exact_size(
                                Vec2::new(stage_avail_w, stage_avail_h),
                                Sense::hover(),
                            );
                            let painter = ui.painter();
                            painter.rect_filled(
                                stage_rect,
                                Rounding::same(16.0),
                                Color32::from_rgb(15, 20, 30),
                            );
                            painter.rect_stroke(
                                stage_rect,
                                Rounding::same(16.0),
                                Stroke::new(1.0_f32, pal.border),
                            );

                            let is_multi_stage = call.is_group
                                || self.sticker_textures.contains_key("call_remote_video_1");
                            if is_multi_stage {
                                let inner = stage_rect.shrink(12.0);
                                let per_page = compute_call_per_page(inner.width());
                                let total_pages = group_remotes.len().div_ceil(per_page).max(1);
                                if call.call_page >= total_pages {
                                    call.call_page = total_pages - 1;
                                }
                                let page_start = call.call_page * per_page;
                                let page_end = (page_start + per_page).min(group_remotes.len());
                                let page_remotes = &group_remotes[page_start..page_end];
                                let n_tiles = page_remotes.len().clamp(1, 6);
                                let gap = 10.0_f32;
                                let mut aspects = Vec::with_capacity(n_tiles);
                                for idx in 0..n_tiles {
                                    let global_idx = page_start + idx;
                                    let tk = if global_idx == 0 {
                                        "call_local_video".to_string()
                                    } else if global_idx == 1 {
                                        "call_remote_video".to_string()
                                    } else {
                                        format!("call_remote_video_{}", global_idx - 1)
                                    };
                                    let a = self
                                        .sticker_textures
                                        .get(&tk)
                                        .map(|t| {
                                            let s = t.size_vec2();
                                            if s.y > 0.0 {
                                                s.x / s.y
                                            } else {
                                                16.0 / 9.0
                                            }
                                        })
                                        .unwrap_or(16.0 / 9.0);
                                    aspects.push(a);
                                }
                                let tile_rects: Vec<Rect> = if call.speaker_view && n_tiles >= 2 {
                                    let (main_r, strip_rs) = compute_call_speaker_layout(
                                        n_tiles - 1,
                                        inner,
                                        gap,
                                        16.0 / 9.0,
                                    );
                                    let pinned = call.pinned_tile_idx.min(n_tiles - 1);
                                    let mut out = vec![Rect::NOTHING; n_tiles];
                                    out[pinned] = main_r;
                                    let mut s_i = 0;
                                    for (i, out_slot) in out.iter_mut().enumerate() {
                                        if i == pinned {
                                            continue;
                                        }
                                        if let Some(sr) = strip_rs.get(s_i).copied() {
                                            *out_slot = sr;
                                        }
                                        s_i += 1;
                                    }
                                    out
                                } else if n_tiles <= 2 {
                                    compute_call_fit_aspects(&aspects, inner, gap)
                                } else {
                                    compute_call_gallery_tiles(n_tiles, inner, gap, 16.0 / 9.0)
                                };
                                let remote_speaking = crate::media::is_remote_speaking();
                                let local_speaking =
                                    !call.mic_muted && crate::media::mic_level_permille() > 45;

                                for (idx, tile_rect) in
                                    tile_rects.iter().copied().enumerate().take(n_tiles)
                                {
                                    if tile_rect == Rect::NOTHING || !tile_rect.is_positive() {
                                        continue;
                                    }
                                    let global_idx = page_start + idx;
                                    let is_self_tile = global_idx == 0;
                                    let tile_resp = ui.interact(
                                        tile_rect,
                                        Id::new(("call_group_tile", global_idx)),
                                        Sense::click(),
                                    );
                                    if tile_resp
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(
                                            "Bấm để ghim người này lên khung chính (Speaker View)",
                                        )
                                        .clicked()
                                    {
                                        call.pinned_tile_idx = idx;
                                        call.speaker_view = true;
                                    }
                                    painter.rect_filled(
                                        tile_rect,
                                        Rounding::same(14.0),
                                        Color32::from_rgb(10, 14, 22),
                                    );
                                    let is_active_speaker = if is_self_tile {
                                        local_speaking
                                    } else {
                                        global_idx == 1 && remote_speaking
                                    };
                                    painter.rect_stroke(
                                        tile_rect,
                                        Rounding::same(14.0),
                                        Stroke::new(
                                            if is_active_speaker { 2.4_f32 } else { 1.0_f32 },
                                            if is_active_speaker {
                                                pal.accent_online
                                            } else {
                                                pal.border
                                            },
                                        ),
                                    );

                                    let tex_key = if is_self_tile {
                                        "call_local_video".to_string()
                                    } else if global_idx == 1 {
                                        "call_remote_video".to_string()
                                    } else {
                                        format!("call_remote_video_{}", global_idx - 1)
                                    };
                                    let (ref p_name, ref p_ava) = page_remotes[idx];
                                    let show_tex = (!is_self_tile || call.cam_enabled)
                                        && self.sticker_textures.contains_key(&tex_key);
                                    let has_vid = if show_tex {
                                        if let Some(vtex) = self.sticker_textures.get(&tex_key) {
                                            crate::gui::mark_texture_used(&tex_key);
                                            let t_inner = tile_rect.shrink(6.0);
                                            let tex_size = vtex.size_vec2();
                                            let tex_aspect = if tex_size.y > 0.0 {
                                                tex_size.x / tex_size.y
                                            } else {
                                                4.0 / 3.0
                                            };
                                            let box_aspect =
                                                t_inner.width() / t_inner.height().max(1.0);
                                            let draw_size = if box_aspect > tex_aspect {
                                                Vec2::new(
                                                    t_inner.height() * tex_aspect,
                                                    t_inner.height(),
                                                )
                                            } else {
                                                Vec2::new(
                                                    t_inner.width(),
                                                    t_inner.width() / tex_aspect,
                                                )
                                            };
                                            let draw_rect =
                                                Rect::from_center_size(t_inner.center(), draw_size);
                                            painter.image(
                                                vtex.id(),
                                                draw_rect,
                                                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                                Color32::WHITE,
                                            );
                                            true
                                        } else {
                                            false
                                        }
                                    } else {
                                        let center = Pos2::new(
                                            tile_rect.center().x,
                                            tile_rect.center().y - 16.0,
                                        );
                                        let pulse = ((elapsed_f * 2.6 + idx as f32).sin() * 0.5
                                            + 0.5)
                                            .clamp(0.0, 1.0);
                                        painter.circle_filled(
                                            center,
                                            40.0 + pulse * 5.0,
                                            pal.primary.linear_multiply(0.12),
                                        );
                                        painter.circle_stroke(
                                            center,
                                            37.0,
                                            Stroke::new(
                                                1.6_f32,
                                                pal.primary_hover.linear_multiply(0.8),
                                            ),
                                        );
                                        paint_user_avatar(
                                            painter,
                                            center,
                                            34.0,
                                            p_name,
                                            false,
                                            p_ava.as_deref(),
                                            &self.sticker_textures,
                                            &mut self.loading_stickers,
                                        );
                                        painter.text(
                                            Pos2::new(tile_rect.center().x, center.y + 52.0),
                                            egui::Align2::CENTER_CENTER,
                                            p_name,
                                            FontId::proportional(15.5),
                                            pal.text_primary,
                                        );
                                        let sub_status = if is_self_tile {
                                            "Trong cuộc gọi"
                                        } else {
                                            &call.state_label
                                        };
                                        painter.text(
                                            Pos2::new(tile_rect.center().x, center.y + 72.0),
                                            egui::Align2::CENTER_CENTER,
                                            sub_status,
                                            FontId::proportional(11.5),
                                            if is_self_tile {
                                                pal.accent_online
                                            } else {
                                                pal.text_muted
                                            },
                                        );
                                        false
                                    };

                                    // Participant Name Badge in bottom-left of tile
                                    let lbl_w = (p_name.chars().count() as f32 * 7.2 + 34.0)
                                        .clamp(76.0, (tile_rect.width() - 20.0).max(76.0));
                                    let tag_rect = Rect::from_min_size(
                                        Pos2::new(
                                            tile_rect.left() + 10.0,
                                            tile_rect.bottom() - 30.0,
                                        ),
                                        Vec2::new(lbl_w, 22.0),
                                    );
                                    painter.rect_filled(
                                        tag_rect,
                                        Rounding::same(11.0),
                                        Color32::from_rgba_unmultiplied(8, 11, 18, 195),
                                    );
                                    painter.circle_filled(
                                        Pos2::new(tag_rect.left() + 11.0, tag_rect.center().y),
                                        3.8,
                                        if has_vid {
                                            pal.accent_online
                                        } else {
                                            pal.warning
                                        },
                                    );
                                    painter.text(
                                        Pos2::new(tag_rect.left() + 20.0, tag_rect.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        truncate_chars(p_name, 18),
                                        FontId::proportional(11.5),
                                        Color32::WHITE,
                                    );
                                }
                            } else if let Some(vtex) =
                                self.sticker_textures.get("call_remote_video")
                            {
                                crate::gui::mark_texture_used("call_remote_video");
                                let inner = stage_rect.shrink(10.0);
                                let tex_size = vtex.size_vec2();
                                let tex_aspect = if tex_size.y > 0.0 {
                                    tex_size.x / tex_size.y
                                } else {
                                    4.0 / 3.0
                                };
                                let box_aspect = inner.width() / inner.height().max(1.0);
                                let draw_size = if box_aspect > tex_aspect {
                                    Vec2::new(inner.height() * tex_aspect, inner.height())
                                } else {
                                    Vec2::new(inner.width(), inner.width() / tex_aspect)
                                };
                                let draw_rect = Rect::from_center_size(inner.center(), draw_size);
                                painter.rect_filled(
                                    draw_rect.expand(2.0),
                                    Rounding::same(12.0),
                                    Color32::from_rgb(8, 11, 18),
                                );
                                painter.image(
                                    vtex.id(),
                                    draw_rect,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                                painter.rect_stroke(
                                    draw_rect.expand(1.0),
                                    Rounding::same(12.0),
                                    Stroke::new(
                                        1.2_f32,
                                        Color32::from_rgba_unmultiplied(148, 163, 184, 70),
                                    ),
                                );
                            } else {
                                let center =
                                    Pos2::new(stage_rect.center().x, stage_rect.center().y - 16.0);
                                let pulse = ((elapsed_f * 2.6).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                                painter.circle_filled(
                                    center,
                                    46.0 + pulse * 6.0,
                                    pal.primary.linear_multiply(0.12),
                                );
                                painter.circle_stroke(
                                    center,
                                    43.0,
                                    Stroke::new(1.8_f32, pal.primary_hover.linear_multiply(0.8)),
                                );
                                paint_user_avatar(
                                    painter,
                                    center,
                                    40.0,
                                    &call.partner_name,
                                    call.is_group,
                                    call_ava.as_deref(),
                                    &self.sticker_textures,
                                    &mut self.loading_stickers,
                                );
                                painter.text(
                                    Pos2::new(stage_rect.center().x, center.y + 58.0),
                                    egui::Align2::CENTER_CENTER,
                                    &call.partner_name,
                                    FontId::proportional(17.5),
                                    pal.text_primary,
                                );
                            }

                            // Local Camera Picture-in-Picture (PIP) preview in bottom-right corner (1:1 calls only; multi-stage renders self tile inside grid)
                            if !is_multi_stage {
                                let pip_w = 184.0_f32;
                                let pip_h = 138.0_f32;
                                let pip_rect = Rect::from_min_size(
                                    Pos2::new(
                                        stage_rect.right() - pip_w - 16.0,
                                        stage_rect.bottom() - pip_h - 16.0,
                                    ),
                                    Vec2::new(pip_w, pip_h),
                                );
                                painter.rect_filled(
                                    pip_rect,
                                    Rounding::same(12.0),
                                    pal.bg_elevated,
                                );
                                if call.cam_enabled {
                                    if let Some(ltex) =
                                        self.sticker_textures.get("call_local_video")
                                    {
                                        crate::gui::mark_texture_used("call_local_video");
                                        let inner_pip = pip_rect.shrink(2.0);
                                        let lsize = ltex.size_vec2();
                                        let laspect = if lsize.y > 0.0 {
                                            lsize.x / lsize.y
                                        } else {
                                            4.0 / 3.0
                                        };
                                        let paspect =
                                            inner_pip.width() / inner_pip.height().max(1.0);
                                        let uv = if laspect > paspect {
                                            let frac = paspect / laspect;
                                            let m = (1.0 - frac) * 0.5;
                                            Rect::from_min_max(
                                                Pos2::new(m, 0.0),
                                                Pos2::new(1.0 - m, 1.0),
                                            )
                                        } else {
                                            let frac = laspect / paspect;
                                            let m = (1.0 - frac) * 0.5;
                                            Rect::from_min_max(
                                                Pos2::new(0.0, m),
                                                Pos2::new(1.0, 1.0 - m),
                                            )
                                        };
                                        painter.image(ltex.id(), inner_pip, uv, Color32::WHITE);
                                    } else {
                                        let self_disp = if self.user_name.is_empty() {
                                            "Tôi"
                                        } else {
                                            &self.user_name
                                        };
                                        paint_user_avatar(
                                            painter,
                                            Pos2::new(
                                                pip_rect.center().x,
                                                pip_rect.center().y - 10.0,
                                            ),
                                            20.0,
                                            self_disp,
                                            false,
                                            self.user_avatar.as_deref(),
                                            &self.sticker_textures,
                                            &mut self.loading_stickers,
                                        );
                                    }
                                } else {
                                    let self_disp = if self.user_name.is_empty() {
                                        "Tôi"
                                    } else {
                                        &self.user_name
                                    };
                                    paint_user_avatar(
                                        painter,
                                        Pos2::new(pip_rect.center().x, pip_rect.center().y - 10.0),
                                        20.0,
                                        self_disp,
                                        false,
                                        self.user_avatar.as_deref(),
                                        &self.sticker_textures,
                                        &mut self.loading_stickers,
                                    );
                                }
                                let pip_badge_rect = Rect::from_center_size(
                                    Pos2::new(pip_rect.center().x, pip_rect.bottom() - 14.0),
                                    Vec2::new(124.0, 20.0),
                                );
                                painter.rect_filled(
                                    pip_badge_rect,
                                    Rounding::same(10.0),
                                    Color32::from_rgba_unmultiplied(8, 11, 18, 185),
                                );
                                let pip_status = if call.cam_enabled {
                                    format!("{} Camera đang bật", lucide::VIDEO)
                                } else {
                                    format!("{} Camera đã tắt", lucide::VIDEO_OFF)
                                };
                                painter.text(
                                    pip_badge_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    pip_status,
                                    FontId::proportional(10.5),
                                    if call.cam_enabled {
                                        pal.accent_online
                                    } else {
                                        pal.text_muted
                                    },
                                );
                                painter.rect_stroke(
                                    pip_rect,
                                    Rounding::same(12.0),
                                    Stroke::new(
                                        1.4_f32,
                                        if call.cam_enabled {
                                            pal.primary_hover
                                        } else {
                                            pal.border
                                        },
                                    ),
                                );
                            }
                        } else {
                            let top_pad = ((stage_avail_h - 150.0) * 0.45).max(16.0);
                            ui.add_space(top_pad);
                            let (av_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(96.0), Sense::hover());
                            let center = av_rect.center();
                            let ring_col = if has_err {
                                pal.danger
                            } else if call.is_incoming_ringing {
                                pal.accent_online
                            } else {
                                pal.primary_hover
                            };
                            let pulse = ((elapsed_f * 2.6).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                            ui.painter().circle_filled(
                                center,
                                44.0 + pulse * 5.0,
                                ring_col.linear_multiply(0.10),
                            );
                            ui.painter().circle_stroke(
                                center,
                                42.0,
                                Stroke::new(1.8_f32, ring_col.linear_multiply(0.75)),
                            );
                            paint_user_avatar(
                                ui.painter(),
                                center,
                                38.0,
                                &call.partner_name,
                                call.is_group,
                                call_ava.as_deref(),
                                &self.sticker_textures,
                                &mut self.loading_stickers,
                            );

                            ui.add_space(12.0);
                            ui.label(
                                RichText::new(&call.partner_name)
                                    .size(18.5)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                        }
                    });
                });
        });

        if retry_clicked {
            crate::gui::clear_call_video_textures(
                &mut self.sticker_textures,
                &mut self.texture_lru,
                &mut self.last_frame_textures,
                false,
            );
            call.error_code = None;
            call.error_reason = None;
            call.started_at = std::time::Instant::now();
            call.cam_enabled = if call.is_video {
                self.probe_local_camera_readiness(true) == crate::gui::CameraReadiness::Ready
            } else {
                false
            };
            call.state_label = if call.is_video {
                "Đang kết nối cuộc gọi video…".into()
            } else {
                "Đang kết nối cuộc gọi thoại…".into()
            };
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::StartCall {
                    partner_id: call.partner_id.clone(),
                    partner_name: call.partner_name.clone(),
                    partner_avatar: None,
                    is_video: call.is_video,
                    is_group: call.is_group,
                });
            }
            self.active_call = Some(call);
        } else if hangup_clicked {
            self.active_call = None;
            crate::gui::clear_call_video_textures(
                &mut self.sticker_textures,
                &mut self.texture_lru,
                &mut self.last_frame_textures,
                true,
            );
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::EndCall);
            }
        } else if self.active_call.is_some() {
            self.active_call = Some(call);
        }
    }
}
