use super::*;

mod call_overlay;
mod media_viewers;
mod settings;
mod social_and_dev;

pub(in crate::gui) fn settings_btn_fill_secondary(pal: &ThemePalette) -> Color32 {
    if pal.is_dark {
        pal.bg_hover
    } else {
        Color32::from_rgb(241, 245, 249)
    }
}

pub(in crate::gui) fn settings_btn_primary(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label.into())
            .size(12.5)
            .color(pal.primary_fg)
            .strong(),
    )
    .fill(pal.primary)
    .stroke(Stroke::NONE)
    .rounding(Rounding::same(7.0))
    .wrap_mode(egui::TextWrapMode::Extend)
    .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub(in crate::gui) fn settings_btn_secondary(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label.into())
            .size(12.5)
            .color(pal.text_primary),
    )
    .fill(settings_btn_fill_secondary(pal))
    .stroke(Stroke::new(1.0_f32, pal.border))
    .rounding(Rounding::same(7.0))
    .wrap_mode(egui::TextWrapMode::Extend)
    .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub(in crate::gui) fn settings_btn_accent(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label.into())
            .size(12.2)
            .color(pal.primary_hover)
            .strong(),
    )
    .fill(pal.soft_tint(pal.primary))
    .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
    .rounding(Rounding::same(7.0))
    .wrap_mode(egui::TextWrapMode::Extend)
    .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub(in crate::gui) fn settings_btn_danger(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    let btn = egui::Button::new(
        RichText::new(label.into())
            .size(12.5)
            .color(pal.danger_text)
            .strong(),
    )
    .fill(pal.soft_tint(pal.danger))
    .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.danger)))
    .rounding(Rounding::same(7.0))
    .wrap_mode(egui::TextWrapMode::Extend)
    .min_size(Vec2::new(0.0, 30.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub(in crate::gui) fn settings_pill_btn(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let text = if selected {
        RichText::new(label)
            .size(12.2)
            .color(pal.primary_hover)
            .strong()
    } else {
        RichText::new(label).size(12.2).color(pal.text_primary)
    };
    let btn = egui::Button::new(text)
        .fill(if selected {
            pal.bg_selected
        } else {
            settings_btn_fill_secondary(pal)
        })
        .stroke(Stroke::new(
            if selected { 1.5_f32 } else { 1.0_f32 },
            if selected { pal.primary } else { pal.border },
        ))
        .rounding(Rounding::same(7.0))
        .wrap_mode(egui::TextWrapMode::Extend)
        .min_size(Vec2::new(0.0, 28.0));
    ui.add(btn).on_hover_cursor(CursorIcon::PointingHand)
}

pub(in crate::gui) fn settings_card_frame(pal: &ThemePalette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.bg_elevated)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 12.0))
}

/// Compute corner popup height: full interactive card (`164.0`) vs locked compact card (`118.0`).
pub(in crate::gui) fn popup_layout_height(allow_interact: bool) -> f32 {
    if allow_interact {
        164.0_f32
    } else {
        118.0_f32
    }
}

/// Compute optimal Zoom-style gallery tile rectangles so each tile (`aspect` width/height)
/// has maximum area and the bottom row is horizontally centered.
pub(crate) fn compute_call_gallery_tiles(
    count: usize,
    rect: Rect,
    gap: f32,
    aspect: f32,
) -> Vec<Rect> {
    let total_w = rect.width();
    let total_h = rect.height();
    if count == 0 || total_w <= 0.0 || total_h <= 0.0 {
        return Vec::new();
    }
    let aspect = if aspect > 0.05 { aspect } else { 16.0 / 9.0 };
    let mut best: Option<(usize, usize, f32, f32, f32, usize)> = None;
    for cols in 1..=count {
        let rows = count.div_ceil(cols);
        let cell_w = (total_w - ((cols - 1) as f32) * gap) / (cols as f32);
        let cell_h = (total_h - ((rows - 1) as f32) * gap) / (rows as f32);
        if cell_w <= 0.0 || cell_h <= 0.0 {
            continue;
        }
        let w = cell_w.min(cell_h * aspect);
        let h = w / aspect;
        let area = w * h;
        let waste = rows * cols - count;
        let take = match best {
            None => true,
            Some((_, _, _, _, best_area, best_waste)) => {
                area > best_area + 0.5 || ((area - best_area).abs() <= 0.5 && waste < best_waste)
            }
        };
        if take {
            best = Some((cols, rows, w.floor(), h.floor(), area, waste));
        }
    }
    let Some((cols, rows, tw, th, _, _)) = best else {
        return Vec::new();
    };
    let grid_h = (rows as f32) * th + ((rows - 1) as f32) * gap;
    let y0 = rect.top() + ((total_h - grid_h) * 0.5).max(0.0).floor();
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let row = i / cols;
        let col = i % cols;
        let in_row = if row + 1 == rows {
            count - cols * (rows - 1)
        } else {
            cols
        };
        let row_w = (in_row as f32) * tw + ((in_row - 1) as f32) * gap;
        let x0 = rect.left() + ((total_w - row_w) * 0.5).max(0.0).floor();
        out.push(Rect::from_min_size(
            Pos2::new(
                x0 + (col as f32) * (tw + gap),
                y0 + (row as f32) * (th + gap),
            ),
            Vec2::new(tw, th),
        ));
    }
    out
}

/// Compute per-stream aspect-preserving tile rectangles (e.g. mobile portrait `9:16` next to PC landscape `16:9`).
pub(crate) fn compute_call_fit_aspects(aspects: &[f32], rect: Rect, gap: f32) -> Vec<Rect> {
    let box_w = rect.width();
    let box_h = rect.height();
    if aspects.is_empty() || box_w <= 0.0 || box_h <= 0.0 {
        return Vec::new();
    }
    let clean: Vec<f32> = aspects
        .iter()
        .map(|&a| if a > 0.05 { a } else { 16.0 / 9.0 })
        .collect();
    if clean.len() == 1 {
        let a = clean[0];
        let mut w = box_w.min(box_h * a);
        let mut h = w / a;
        if h > box_h {
            h = box_h;
            w = h * a;
        }
        return vec![Rect::from_center_size(
            rect.center(),
            Vec2::new(w.floor(), h.floor()),
        )];
    }
    if clean.len() == 2 {
        let (a0, a1) = (clean[0], clean[1]);
        if box_h * (a0 + a1) + gap <= box_w {
            let w0 = (box_h * a0).floor();
            let w1 = (box_h * a1).floor();
            let total_w = w0 + w1 + gap;
            let x0 = rect.left() + ((box_w - total_w) * 0.5).floor();
            return vec![
                Rect::from_min_size(Pos2::new(x0, rect.top()), Vec2::new(w0, box_h)),
                Rect::from_min_size(Pos2::new(x0 + w0 + gap, rect.top()), Vec2::new(w1, box_h)),
            ];
        }
        if box_w / a0 + box_w / a1 + gap <= box_h {
            let h0 = (box_w / a0).floor();
            let h1 = (box_w / a1).floor();
            let total_h = h0 + h1 + gap;
            let y0 = rect.top() + ((box_h - total_h) * 0.5).floor();
            return vec![
                Rect::from_min_size(Pos2::new(rect.left(), y0), Vec2::new(box_w, h0)),
                Rect::from_min_size(Pos2::new(rect.left(), y0 + h0 + gap), Vec2::new(box_w, h1)),
            ];
        }
        let sum_a = a0 + a1;
        let hh = ((box_w - gap) / sum_a).floor();
        let ww0 = (hh * a0).floor();
        let ww1 = (hh * a1).floor();
        let tw = ww0 + ww1 + gap;
        let xx = rect.left() + ((box_w - tw) * 0.5).max(0.0).floor();
        let yy = rect.top() + ((box_h - hh) * 0.5).max(0.0).floor();
        return vec![
            Rect::from_min_size(Pos2::new(xx, yy), Vec2::new(ww0, hh)),
            Rect::from_min_size(Pos2::new(xx + ww0 + gap, yy), Vec2::new(ww1, hh)),
        ];
    }
    let avg = clean.iter().sum::<f32>() / (clean.len() as f32);
    compute_call_gallery_tiles(clean.len(), rect, gap, avg)
}

/// Compute Speaker View layout: `(main_stage_rect, thumbnail_strip_rects)`.
pub(crate) fn compute_call_speaker_layout(
    strip_count: usize,
    rect: Rect,
    gap: f32,
    aspect: f32,
) -> (Rect, Vec<Rect>) {
    let box_w = rect.width();
    let box_h = rect.height();
    if strip_count == 0 || box_w <= 0.0 || box_h <= 0.0 {
        return (rect, Vec::new());
    }
    let aspect = if aspect > 0.05 { aspect } else { 16.0 / 9.0 };
    let wide = box_w >= box_h * 1.15;
    if wide {
        let strip_w = (box_w * 0.22).floor().clamp(140.0, 210.0);
        let tile_w = strip_w;
        let tile_h = (tile_w / aspect).floor();
        let fit = (((box_h + gap) / (tile_h + gap)).floor() as usize).max(1);
        let vis = strip_count.min(fit);
        let total_h = (vis as f32) * tile_h + ((vis.saturating_sub(1)) as f32) * gap;
        let y0 = rect.top() + ((box_h - total_h) * 0.5).max(0.0).floor();
        let mut strip = Vec::with_capacity(vis);
        for i in 0..vis {
            strip.push(Rect::from_min_size(
                Pos2::new(rect.right() - strip_w, y0 + (i as f32) * (tile_h + gap)),
                Vec2::new(tile_w, tile_h),
            ));
        }
        let main = Rect::from_min_size(
            rect.min,
            Vec2::new((box_w - strip_w - gap).max(120.0), box_h),
        );
        (main, strip)
    } else {
        let strip_h = (box_h * 0.20).floor().clamp(84.0, 128.0);
        let tile_h = strip_h;
        let tile_w = (tile_h * aspect).floor();
        let fit = (((box_w + gap) / (tile_w + gap)).floor() as usize).max(1);
        let vis = strip_count.min(fit);
        let total_w = (vis as f32) * tile_w + ((vis.saturating_sub(1)) as f32) * gap;
        let x0 = rect.left() + ((box_w - total_w) * 0.5).max(0.0).floor();
        let mut strip = Vec::with_capacity(vis);
        for i in 0..vis {
            strip.push(Rect::from_min_size(
                Pos2::new(x0 + (i as f32) * (tile_w + gap), rect.bottom() - strip_h),
                Vec2::new(tile_w, tile_h),
            ));
        }
        let main = Rect::from_min_size(
            rect.min,
            Vec2::new(box_w, (box_h - strip_h - gap).max(120.0)),
        );
        (main, strip)
    }
}

/// Compute maximum remote tiles per page in Gallery View based on minimum readable tile width (`170px`).
pub(crate) fn compute_call_per_page(stage_w: f32) -> usize {
    let min_tile_w = 170.0_f32;
    let cols = (stage_w / min_tile_w).floor().clamp(1.0, 4.0) as usize;
    (cols * 2).max(2)
}

impl crate::gui::ZaloGuiApp {
    pub(super) fn render_profile_popover(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.profile_menu_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.profile_menu_open = false;
            return;
        }

        let mut close_menu = false;
        let mut do_logout = false;
        let mut do_wipe = false;
        let mut switch_target: Option<String> = None;
        let mut add_account = false;
        let accounts = self.account_menu_accounts.clone();
        let area_resp = egui::Area::new(Id::new("left_rail_profile_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(68.0, 44.0))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(10.0))
                    .show(ui, |ui| {
                        ui.set_width(220.0);
                        let display_user = if self.user_name.is_empty() {
                            "Người dùng Zalo"
                        } else {
                            &self.user_name
                        };
                        ui.label(
                            RichText::new(display_user)
                                .size(14.0)
                                .color(pal.text_primary)
                                .strong(),
                        );
                        ui.horizontal(|ui| {
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dr.center(), 3.8, pal.accent_online);
                            ui.label(
                                RichText::new("Đang hoạt động")
                                    .size(11.5)
                                    .color(pal.text_secondary),
                            );
                        });
                        if !self.user_uin.is_empty() {
                            ui.label(
                                RichText::new(format!("UIN: {}", self.user_uin))
                                    .size(10.5)
                                    .color(pal.text_muted),
                            );
                        }

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("Tài khoản đã đăng nhập")
                                .size(10.5)
                                .color(pal.text_muted),
                        );
                        ui.add_space(2.0);
                        for acc in &accounts {
                            let is_current = acc.uin == self.user_uin;
                            let (row, resp) =
                                ui.allocate_exact_size(Vec2::new(200.0, 38.0), Sense::click());
                            if is_current {
                                ui.painter()
                                    .rect_filled(row, Rounding::same(8.0), pal.bg_selected);
                            } else if resp.hovered() {
                                ui.painter()
                                    .rect_filled(row, Rounding::same(8.0), pal.bg_input);
                            }
                            let name = acc.display_name.as_str();
                            let avatar = acc
                                .avatar
                                .as_deref()
                                .map(str::trim)
                                .filter(|s| !s.is_empty());
                            paint_user_avatar(
                                ui.painter(),
                                Pos2::new(row.left() + 19.0, row.center().y),
                                13.0,
                                name,
                                false,
                                avatar,
                                &self.sticker_textures,
                                &mut self.loading_stickers,
                            );
                            ui.painter().text(
                                Pos2::new(row.left() + 40.0, row.center().y),
                                egui::Align2::LEFT_CENTER,
                                truncate_chars(name, 17),
                                FontId::proportional(12.5),
                                pal.text_primary,
                            );
                            let unread = self.background_unread.get(&acc.uin).copied().unwrap_or(0);
                            if is_current {
                                ui.painter().text(
                                    Pos2::new(row.right() - 10.0, row.center().y),
                                    egui::Align2::RIGHT_CENTER,
                                    lucide::CHECK,
                                    FontId::proportional(13.0),
                                    pal.accent_online,
                                );
                            } else if unread > 0 {
                                let label = if unread > 99 {
                                    "99+".to_string()
                                } else {
                                    unread.to_string()
                                };
                                let badge_w = if label.len() > 2 { 28.0 } else { 20.0 };
                                let badge = Rect::from_center_size(
                                    Pos2::new(row.right() - 8.0 - badge_w / 2.0, row.center().y),
                                    Vec2::new(badge_w, 18.0),
                                );
                                ui.painter()
                                    .rect_filled(badge, Rounding::same(9.0), pal.danger);
                                ui.painter().text(
                                    badge.center(),
                                    egui::Align2::CENTER_CENTER,
                                    label,
                                    FontId::proportional(10.5),
                                    Color32::WHITE,
                                );
                            }
                            if !is_current
                                && resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Chuyển sang tài khoản này")
                                    .clicked()
                            {
                                switch_target = Some(acc.uin.clone());
                            }
                        }
                        {
                            let (row, resp) =
                                ui.allocate_exact_size(Vec2::new(200.0, 36.0), Sense::click());
                            if resp.hovered() {
                                ui.painter()
                                    .rect_filled(row, Rounding::same(8.0), pal.bg_input);
                            }
                            let icon_center = Pos2::new(row.left() + 19.0, row.center().y);
                            ui.painter().circle_filled(
                                icon_center,
                                13.0,
                                pal.primary.linear_multiply(0.16),
                            );
                            ui.painter().text(
                                icon_center,
                                egui::Align2::CENTER_CENTER,
                                lucide::PLUS,
                                FontId::proportional(14.0),
                                pal.primary_hover,
                            );
                            ui.painter().text(
                                Pos2::new(row.left() + 40.0, row.center().y),
                                egui::Align2::LEFT_CENTER,
                                "Thêm tài khoản",
                                FontId::proportional(12.5),
                                pal.primary_hover,
                            );
                            if resp
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Đăng nhập thêm tài khoản bằng mã QR hoặc số điện thoại")
                                .clicked()
                            {
                                add_account = true;
                            }
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);
                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(format!("{}  Quản lý tài khoản", lucide::USER))
                                        .size(12.2)
                                        .color(pal.text_primary),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.settings_modal_open = true;
                            self.settings_tab = SettingsTab::Account;
                            close_menu = true;
                        }

                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(format!("{}  Nhật ký & Hồ sơ Social", lucide::NEWSPAPER))
                                        .size(12.2)
                                        .color(pal.text_primary),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.feed_modal_open = true;
                            self.trigger_feed_timeline_load();
                            close_menu = true;
                        }

                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(format!("{}  Làm mới hội thoại", lucide::REFRESH))
                                        .size(12.2)
                                        .color(pal.text_primary),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text("Làm mới danh bạ, nhóm và tin nhắn mới từ máy chủ Zalo")
                            .clicked()
                        {
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::RefreshThreadsManual);
                            }
                            self.status_msg = "⏳ Đang làm mới danh sách hội thoại…".into();
                            close_menu = true;
                        }

                        let theme_lbl = if self.dark_mode {
                            format!("{}  Chuyển giao diện Sáng", lucide::SUN)
                        } else {
                            format!("{}  Chuyển giao diện Tối", lucide::MOON)
                        };
                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(theme_lbl).size(12.2).color(pal.text_primary),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.dark_mode = !self.dark_mode;
                            self.theme_dirty = true;
                            close_menu = true;
                        }
                        let has_upd = self
                            .update_info
                            .as_ref()
                            .map(|u| u.has_update)
                            .unwrap_or(false);
                        let upd_lbl = if has_upd {
                            format!(
                                "{}  Cập nhật mới (v{})",
                                lucide::SPARKLES,
                                self.update_info
                                    .as_ref()
                                    .map(|u| u.latest_version.as_str())
                                    .unwrap_or("")
                            )
                        } else {
                            format!(
                                "{}  Kiểm tra cập nhật (v{})",
                                lucide::REFRESH,
                                env!("CARGO_PKG_VERSION")
                            )
                        };
                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(upd_lbl).size(12.2).color(if has_upd {
                                        pal.accent_online
                                    } else {
                                        pal.text_primary
                                    }),
                                )
                                .fill(Color32::TRANSPARENT),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            self.settings_modal_open = true;
                            self.settings_tab = SettingsTab::Update;
                            self.update_checking = true;
                            self.update_status =
                                "⏳ Đang kiểm tra bản cập nhật mới trên GitHub Releases…".into();
                            if let Some(tx) = WORKER_TX.get() {
                                let _ = tx.send(WorkerCmd::CheckForUpdates { silent: false });
                            }
                            close_menu = true;
                        }

                        if self.dev_mode {
                            let dev_lbl = if self.dev_panel_open {
                                "Đóng Dev Inspector"
                            } else {
                                "Mở Dev Inspector"
                            };
                            if ui
                                .add_sized(
                                    [200.0, 28.0],
                                    egui::Button::new(
                                        RichText::new(dev_lbl).size(12.2).color(pal.warning),
                                    )
                                    .fill(Color32::TRANSPARENT),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.dev_panel_open = !self.dev_panel_open;
                                if self.dev_panel_open {
                                    self.scanner_findings = logger::scan_logs();
                                }
                                close_menu = true;
                            }
                        }

                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);

                        if ui
                            .add_sized(
                                [200.0, 30.0],
                                egui::Button::new(
                                    RichText::new("Xoá dữ liệu tin nhắn cục bộ")
                                        .size(12.0)
                                        .color(pal.text_secondary),
                                )
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(7.0)),
                            )
                            .on_hover_text(
                                "Xoá zalo_history.db và threads_cache.json. Phiên đăng nhập giữ nguyên.",
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            do_wipe = true;
                            close_menu = true;
                        }
                        ui.add_space(4.0);
                        ui.separator();
                        ui.add_space(4.0);

                        if ui
                            .add_sized(
                                [200.0, 30.0],
                                egui::Button::new(
                                    RichText::new("Đăng xuất tài khoản")
                                        .size(12.5)
                                        .color(pal.danger_text)
                                        .strong(),
                                )
                                .fill(pal.soft_tint(pal.danger))
                                .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.danger)))
                                .rounding(Rounding::same(7.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            do_logout = true;
                            close_menu = true;
                        }
                        ui.add_space(4.0);
                        if ui
                            .add_sized(
                                [200.0, 28.0],
                                egui::Button::new(
                                    RichText::new(format!(
                                        "{}  Thoát hoàn toàn (Ctrl+Q)",
                                        lucide::X
                                    ))
                                    .size(12.0)
                                    .color(pal.text_secondary),
                                )
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(7.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            #[cfg(windows)]
                            self.begin_windows_quit(ctx);
                            #[cfg(not(windows))]
                            {
                                self.allow_quit = true;
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                std::process::exit(0);
                            }
                        }
                    });
            });

        if ctx.input(|i| i.pointer.any_click())
            && !area_resp.response.hovered()
            && ctx
                .input(|i| i.pointer.interact_pos())
                .map(|p| p.x > 64.0 || p.y > 60.0)
                .unwrap_or(false)
        {
            close_menu = true;
        }

        if do_logout {
            // Issue #130: Ask for confirmation before logging out.
            self.logout_confirm_open = true;
        }
        if do_wipe {
            // Destructive and irreversible, so it asks first.
            self.wipe_confirm_open = true;
        }
        if let Some(target_uin) = switch_target {
            self.switch_to_saved_account(target_uin);
            close_menu = true;
        }
        if add_account {
            self.begin_add_account();
            close_menu = true;
        }
        if close_menu {
            self.profile_menu_open = false;
        }
    }

    pub(super) fn render_toast_overlay(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let is_locked = self.app_locked;
        let mask_avatar = self.should_mask_notifications();
        let allow_interact = crate::app_lock::popup_allows_interaction(is_locked);
        fn get_desktop_bottom_right_pos(ctx: &egui::Context, popup_w: f32, popup_h: f32) -> Pos2 {
            #[cfg(target_os = "windows")]
            if let Some(work) = super::win32_frameless::active_window_work_area() {
                let scale = ctx.pixels_per_point().max(1.0);
                let left_pt = work.left as f32 / scale;
                let top_pt = work.top as f32 / scale;
                let right_pt = work.right as f32 / scale;
                let bottom_pt = work.bottom as f32 / scale;
                return Pos2::new(
                    (right_pt - popup_w - 14.0).max(left_pt + 14.0),
                    (bottom_pt - popup_h - 14.0).max(top_pt + 14.0),
                );
            }
            if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                if mon.x > popup_w && mon.y > popup_h {
                    return Pos2::new(
                        (mon.x - popup_w - 14.0).max(14.0),
                        (mon.y - popup_h - 48.0).max(14.0),
                    );
                }
            }
            Pos2::new(1120.0, 680.0)
        }
        let screen = ctx.screen_rect();

        // 1. Native desktop corner mini popup (`show_viewport_immediate`, zero PowerShell latency)
        let mut jump_to_tid: Option<String> = None;
        let mut quick_reply_send: Option<(String, bool, String)> = None;
        let mut close_popup = false;

        if let Some(ref mut popup) = self.incoming_popup {
            let bubble_mode = self.settings.tray_bubble_mode;
            let popup_duration_ms: u64 = if bubble_mode == super::TrayBubbleMode::Simple {
                5000
            } else {
                6500
            };
            let elapsed_ms = popup.created_at.elapsed().as_millis() as u64;
            // Linux/macOS already get an OS banner (os_notify); the extra window lags on Wayland.
            if elapsed_ms >= popup_duration_ms
                || !self.settings.enable_notifications
                || bubble_mode == super::TrayBubbleMode::Off
                || cfg!(not(target_os = "windows"))
            {
                close_popup = true;
            } else if bubble_mode == super::TrayBubbleMode::Simple {
                const POPUP_TITLE: &str = "ctdozlite — Tin nhắn mới";
                ctx.request_repaint_after(Duration::from_millis(40));
                let popup_w = 244.0_f32;
                let popup_h = 44.0_f32;
                let corner_pos = get_desktop_bottom_right_pos(ctx, popup_w, popup_h);
                let vp_id = egui::ViewportId::from_hash_of("zalo_corner_notification_popup");
                let builder = egui::ViewportBuilder::default()
                    .with_title(POPUP_TITLE)
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_resizable(false)
                    .with_active(false)
                    .with_position(corner_pos)
                    .with_inner_size([popup_w, popup_h]);

                let tid_cl = popup.thread_id.clone();
                let simple_text = super::format_simple_tray_notification(
                    self.unread_counts
                        .values()
                        .sum::<usize>()
                        .max(popup.unread_total),
                );
                let mut paused = false;
                let anim_enabled = self.settings.animations_enabled;
                let anim_speed = self.settings.normalized_animation_speed();

                ctx.show_viewport_immediate(vp_id, builder, |vp_ctx, _class| {
                    #[cfg(target_os = "windows")]
                    if super::win32_frameless::sync_frameless_window_by_title(POPUP_TITLE, true) {
                        vp_ctx.request_repaint();
                    }
                    pal.apply_to_ctx_with_anim(vp_ctx, anim_enabled, anim_speed);
                    vp_ctx.request_repaint_after(Duration::from_millis(40));
                    if vp_ctx.input(|i| i.pointer.has_pointer()) {
                        paused = true;
                    }
                    if vp_ctx.input(|i| i.key_pressed(Key::Escape)) {
                        close_popup = true;
                    }
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::none()
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.primary))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(Margin::symmetric(12.0, 8.0)),
                        )
                        .show(vp_ctx, |ui| {
                            let full_rect = ui.max_rect();
                            ui.horizontal_centered(|ui| {
                                ui.label(
                                    RichText::new(lucide::BELL)
                                        .size(14.0)
                                        .color(pal.primary_hover),
                                );
                                ui.add_space(4.0);
                                let label_sense = if allow_interact {
                                    Sense::click()
                                } else {
                                    Sense::hover()
                                };
                                let mut text_resp = ui.add(
                                    egui::Label::new(
                                        RichText::new(&simple_text)
                                            .size(13.0)
                                            .strong()
                                            .color(pal.text_primary),
                                    )
                                    .sense(label_sense),
                                );
                                if allow_interact {
                                    text_resp = text_resp.on_hover_cursor(CursorIcon::PointingHand);
                                }
                                if allow_interact && text_resp.clicked() {
                                    jump_to_tid = Some(tid_cl.clone());
                                    close_popup = true;
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let dismiss_btn = ui
                                        .add(
                                            egui::Button::new(
                                                RichText::new(lucide::X)
                                                    .size(11.0)
                                                    .color(pal.text_muted),
                                            )
                                            .frame(false),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if dismiss_btn.clicked() {
                                        close_popup = true;
                                    }
                                });
                            });
                            if allow_interact
                                && !close_popup
                                && vp_ctx.input(|i| i.pointer.primary_clicked())
                                && vp_ctx
                                    .input(|i| i.pointer.interact_pos())
                                    .map(|p| full_rect.contains(p))
                                    .unwrap_or(false)
                            {
                                jump_to_tid = Some(tid_cl.clone());
                                close_popup = true;
                            }
                        });
                });

                if paused {
                    popup.created_at = std::time::Instant::now();
                }
            } else {
                const POPUP_DURATION_MS: u64 = 6500;
                const POPUP_TITLE: &str = "ctdozlite — Tin nhắn mới";
                ctx.request_repaint_after(Duration::from_millis(40));
                let popup_w = 376.0_f32;
                // Fits header + one-line name + two-line preview + quick reply; the preview is
                // capped at two lines below so long messages cannot push the reply bar out.
                let popup_h = popup_layout_height(allow_interact);
                let corner_pos = get_desktop_bottom_right_pos(ctx, popup_w, popup_h);
                let vp_id = egui::ViewportId::from_hash_of("zalo_corner_notification_popup");
                let builder = egui::ViewportBuilder::default()
                    .with_title(POPUP_TITLE)
                    .with_decorations(false)
                    .with_always_on_top()
                    .with_taskbar(false)
                    .with_resizable(false)
                    .with_position(corner_pos)
                    .with_inner_size([popup_w, popup_h]);

                let tid_cl = popup.thread_id.clone();
                let s_name = popup.sender_name.clone();
                let p_text = popup.preview_text.clone();
                let is_grp = popup.is_group;
                let unread_cnt = popup.unread_total;
                let avt_tex = popup
                    .avatar_url
                    .as_ref()
                    .map(|u| crate::gui::thumb_cache_key(u))
                    .and_then(|k| self.sticker_textures.get(&k).cloned());
                let logo_tex = self.app_logo_texture.clone();
                let mut draft_local = popup.reply_draft.clone();
                let mut paused = !draft_local.trim().is_empty();
                let anim_enabled = self.settings.animations_enabled;
                let anim_speed = self.settings.normalized_animation_speed();

                ctx.show_viewport_immediate(vp_id, builder, |vp_ctx, _class| {
                    #[cfg(target_os = "windows")]
                    if super::win32_frameless::sync_frameless_window_by_title(POPUP_TITLE, true) {
                        vp_ctx.request_repaint();
                    }
                    pal.apply_to_ctx_with_anim(vp_ctx, anim_enabled, anim_speed);
                    vp_ctx.request_repaint_after(Duration::from_millis(40));
                    if vp_ctx.input(|i| i.pointer.has_pointer()) {
                        paused = true;
                    }
                    if vp_ctx.input(|i| i.key_pressed(Key::Escape)) {
                        close_popup = true;
                    }

                    let card_bg = pal.bg_elevated;
                    egui::CentralPanel::default()
                        .frame(
                            egui::Frame::none()
                                .fill(card_bg)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(12.0))
                                .inner_margin(Margin::symmetric(14.0, 10.0)),
                        )
                        .show(vp_ctx, |ui| {
                            let full_rect = ui.max_rect();

                            ui.horizontal(|ui| {
                                if let Some(ref ltex) = logo_tex {
                                    ui.add(
                                        egui::Image::from_texture((ltex.id(), Vec2::splat(15.0)))
                                            .rounding(Rounding::same(6.0)),
                                    );
                                } else {
                                    let (dr, _) =
                                        ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 4.0, pal.primary);
                                }
                                ui.label(
                                    RichText::new("ctdozlite · Tin nhắn mới")
                                        .size(11.5)
                                        .color(pal.text_secondary)
                                        .strong(),
                                );
                                if unread_cnt > 1 {
                                    egui::Frame::none()
                                        .fill(pal.primary)
                                        .rounding(Rounding::same(11.0))
                                        .inner_margin(Margin::symmetric(6.0, 1.5))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!("{unread_cnt} chưa đọc"))
                                                    .size(10.5)
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            );
                                        });
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let close_btn = egui::Button::new(
                                            RichText::new(lucide::X)
                                                .size(12.5)
                                                .color(pal.text_muted),
                                        )
                                        .frame(false);
                                        if ui
                                            .add(close_btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Đóng thông báo (Esc)")
                                            .clicked()
                                        {
                                            close_popup = true;
                                        }
                                        if allow_interact {
                                            ui.add_space(4.0);
                                            let open_fg = if pal.is_dark {
                                                Color32::from_rgb(147, 197, 253)
                                            } else {
                                                pal.primary
                                            };
                                            let open_bg = if pal.is_dark {
                                                Color32::from_rgb(30, 58, 95)
                                            } else {
                                                Color32::from_rgb(232, 241, 255)
                                            };
                                            let open_btn = egui::Button::new(
                                                RichText::new("Mở chat")
                                                    .size(11.5)
                                                    .color(open_fg)
                                                    .strong(),
                                            )
                                            .fill(open_bg)
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(6.0))
                                            .min_size(Vec2::new(62.0, 24.0));
                                            if ui
                                                .add(open_btn)
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                jump_to_tid = Some(tid_cl.clone());
                                                close_popup = true;
                                            }
                                        }
                                    },
                                );
                            });

                            ui.add_space(6.0);

                            // Body row: Avatar + Sender + Message Preview (clickable to jump to chat)
                            let body_resp = ui
                                .horizontal(|ui| {
                                    let (av_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                                    if mask_avatar {
                                        ui.painter().circle_filled(
                                            av_rect.center(),
                                            21.0,
                                            pal.bg_hover,
                                        );
                                        ui.painter().text(
                                            av_rect.center(),
                                            egui::Align2::CENTER_CENTER,
                                            lucide::LOCK,
                                            FontId::proportional(16.0),
                                            pal.text_secondary,
                                        );
                                    } else {
                                        if let Some(ref tex) = avt_tex {
                                            let mut mesh = egui::Mesh::with_texture(tex.id());
                                            let center = av_rect.center();
                                            let r = 21.0_f32;
                                            let segs = 28usize;
                                            mesh.vertices.push(egui::epaint::Vertex {
                                                pos: center,
                                                uv: Pos2::new(0.5, 0.5),
                                                color: Color32::WHITE,
                                            });
                                            for i in 0..=segs {
                                                let a = (i as f32 / segs as f32)
                                                    * std::f32::consts::TAU;
                                                let (s, c) = a.sin_cos();
                                                mesh.vertices.push(egui::epaint::Vertex {
                                                    pos: Pos2::new(
                                                        center.x + c * r,
                                                        center.y + s * r,
                                                    ),
                                                    uv: Pos2::new(0.5 + c * 0.5, 0.5 + s * 0.5),
                                                    color: Color32::WHITE,
                                                });
                                            }
                                            for i in 1..=segs {
                                                mesh.indices.extend_from_slice(&[
                                                    0,
                                                    i as u32,
                                                    (i + 1) as u32,
                                                ]);
                                            }
                                            ui.painter().add(egui::Shape::mesh(mesh));
                                        } else {
                                            ui.painter().circle_filled(
                                                av_rect.center(),
                                                21.0,
                                                avatar_color_for(&s_name, is_grp),
                                            );
                                            let ch = s_name
                                                .chars()
                                                .find(|c| c.is_alphanumeric())
                                                .unwrap_or('Z')
                                                .to_uppercase()
                                                .to_string();
                                            ui.painter().text(
                                                av_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                ch,
                                                FontId::proportional(16.0),
                                                Color32::WHITE,
                                            );
                                        }
                                        let dot_pos = Pos2::new(
                                            av_rect.right() - 4.0,
                                            av_rect.bottom() - 4.0,
                                        );
                                        ui.painter().circle_filled(dot_pos, 5.5, card_bg);
                                        ui.painter().circle_filled(dot_pos, 4.0, pal.accent_online);
                                    }

                                    ui.add_space(8.0);
                                    ui.vertical(|ui| {
                                        ui.set_max_width(popup_w - 86.0);
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&s_name)
                                                    .size(13.5)
                                                    .color(pal.text_primary)
                                                    .strong(),
                                            )
                                            .truncate(),
                                        );
                                        ui.add_space(2.0);
                                        // At most two lines, ending in "…" when longer.
                                        let mut job = egui::text::LayoutJob::simple(
                                            p_text.clone(),
                                            FontId::proportional(12.0),
                                            pal.text_secondary,
                                            ui.available_width(),
                                        );
                                        job.wrap.max_rows = 2;
                                        ui.add(egui::Label::new(job).selectable(false));
                                    });
                                })
                                .response;

                            if allow_interact {
                                let body_click = ui.interact(
                                    body_resp.rect,
                                    Id::new("popup_body_jump_click"),
                                    Sense::click(),
                                );
                                if body_click.hovered() {
                                    vp_ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                                }
                                if body_click.clicked() {
                                    jump_to_tid = Some(tid_cl.clone());
                                    close_popup = true;
                                }

                                ui.add_space(6.0);

                                // Quick Reply bar right inside the corner popup
                                ui.horizontal(|ui| {
                                    let input_w = (ui.available_width() - 58.0).max(160.0);
                                    let te_resp = ui.add_sized(
                                        [input_w, 29.0],
                                        egui::TextEdit::singleline(&mut draft_local)
                                            .hint_text(
                                                RichText::new("Trả lời nhanh… (Enter để gửi)")
                                                    .color(pal.text_muted),
                                            )
                                            .margin(Margin::symmetric(8.0, 5.0))
                                            .font(FontId::proportional(12.0)),
                                    );
                                    if te_resp.has_focus() {
                                        paused = true;
                                    }
                                    let enter_send = te_resp.lost_focus()
                                        && vp_ctx.input(|i| i.key_pressed(Key::Enter));
                                    let btn_send = ui
                                        .add_sized(
                                            [50.0, 29.0],
                                            egui::Button::new(
                                                RichText::new("Gửi")
                                                    .size(12.0)
                                                    .color(pal.primary_fg)
                                                    .strong(),
                                            )
                                            .fill(pal.primary)
                                            .stroke(Stroke::NONE)
                                            .rounding(Rounding::same(6.0)),
                                        )
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked();
                                    if (enter_send || btn_send) && !draft_local.trim().is_empty() {
                                        quick_reply_send = Some((
                                            tid_cl.clone(),
                                            is_grp,
                                            draft_local.trim().to_string(),
                                        ));
                                        draft_local.clear();
                                        close_popup = true;
                                    }
                                });
                            }

                            let frac = if paused {
                                1.0_f32
                            } else {
                                (1.0 - (elapsed_ms as f32 / POPUP_DURATION_MS as f32))
                                    .clamp(0.0, 1.0)
                            };
                            let bar_y = full_rect.bottom() + 5.0;
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(full_rect.left(), bar_y),
                                    Vec2::new(full_rect.width() * frac, 2.5),
                                ),
                                Rounding::same(1.25),
                                pal.primary,
                            );
                        });
                });

                popup.reply_draft = draft_local;
                if paused {
                    popup.created_at = std::time::Instant::now();
                }
            }
        }
        if close_popup {
            self.incoming_popup = None;
            ctx.request_repaint();
        }
        if allow_interact {
            if let Some((tid, is_group, text)) = quick_reply_send {
                let now_ts = crate::login::unix_now();
                let now_time = crate::ui::clock();
                if let Some(t) = self.threads.iter_mut().find(|t| t.id == tid) {
                    t.preview = format!("Bạn: {text}");
                    t.time = now_time.clone();
                    t.messages.push(ChatMessage {
                        id: format!("local_{now_ts}"),
                        sender: "Bạn".into(),
                        text: text.clone(),
                        time: now_time,
                        is_outgoing: true,
                        ts: now_ts,
                        ..Default::default()
                    });
                }
                self.unread_counts.remove(&tid);
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::SendMessage {
                        to_id: tid,
                        text,
                        is_group,
                    });
                }
                self.show_toast(format!("{} Đã gửi trả lời nhanh", lucide::CHECK));
            }
            if let Some(tid) = jump_to_tid {
                if let Some(idx) = self.threads.iter().position(|t| t.id == tid) {
                    self.selected_thread_index = idx;
                    self.unread_counts.remove(&tid);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }

        if screen.width() < 64.0 || screen.height() < 64.0 {
            return;
        }

        if !super::toast_overlay_allows_standard_toast(is_locked) {
            return;
        }
        let Some((ref text, ts)) = self.toast_notice else {
            return;
        };
        let text = text.clone();
        let reveal_path = if allow_interact {
            self.toast_reveal_path.clone()
        } else {
            None
        };
        // A toast with a button stays longer so there is time to reach it.
        let lifetime = if reveal_path.is_some() { 6000 } else { 2500 };
        if ts.elapsed() > Duration::from_millis(lifetime) {
            self.toast_notice = None;
            self.toast_reveal_path = None;
            return;
        }
        let slide = if self.settings.animations_enabled {
            let dur = (0.18 / self.settings.normalized_animation_speed()).max(0.05);
            let raw = (ts.elapsed().as_secs_f32() / dur).clamp(0.0, 1.0);
            if raw < 1.0 {
                ctx.request_repaint();
            }
            self.anim_value(ctx, Id::new("floating_toast_slide"), raw, 0.08)
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
            1.0
        };
        let toast_w = (screen.width() - 28.0).clamp(180.0, 340.0);
        let slide_y = (1.0 - slide) * 14.0;
        // The button row makes the toast taller; lift it so it stays on screen.
        let bottom_gap = if reveal_path.is_some() { 92.0 } else { 54.0 };
        let mut reveal_clicked = false;
        let area = egui::Area::new(Id::new("floating_toast_notice"))
            .order(egui::Order::Tooltip)
            .fixed_pos(Pos2::new(
                (screen.right() - toast_w - 14.0).max(screen.left() + 14.0),
                (screen.bottom() - bottom_gap + slide_y).max(screen.top() + 14.0),
            ))
            .interactable(reveal_path.is_some())
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(10.0))
                    .inner_margin(Margin::symmetric(14.0, 9.0))
                    .show(ui, |ui| {
                        ui.set_max_width((toast_w - 28.0).max(120.0));
                        let max_r = ui.max_rect();
                        ui.painter().rect_filled(
                            Rect::from_min_size(
                                Pos2::new(max_r.left() - 14.0, max_r.top() - 9.0),
                                Vec2::new(2.0, 32.0),
                            ),
                            Rounding {
                                nw: 10.0,
                                sw: 10.0,
                                ne: 0.0,
                                se: 0.0,
                            },
                            pal.primary,
                        );
                        ui.horizontal(|ui| {
                            let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dr.center(), 4.0, pal.accent_online);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&text)
                                        .size(12.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                )
                                .wrap(),
                            );
                        });
                        if reveal_path.is_some() {
                            ui.add_space(6.0);
                            let btn = egui::Button::new(
                                RichText::new(format!("{} Mở thư mục", lucide::FOLDER_OPEN))
                                    .size(11.8)
                                    .color(pal.text_primary),
                            )
                            .fill(pal.bg_app)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(6.0))
                            .min_size(Vec2::new(96.0, 26.0));
                            reveal_clicked = ui
                                .add(btn)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("Mở thư mục chứa tập tin vừa lưu")
                                .clicked();
                        }
                    });
            });
        if let Some(path) = reveal_path {
            if reveal_clicked {
                super::reveal_in_file_manager(&path);
                self.toast_notice = None;
                self.toast_reveal_path = None;
            } else if ctx
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| area.response.rect.contains(p))
            {
                // Hold the toast while the pointer is on it; restart the countdown with the
                // slide-in already finished.
                if let Some((_, ts)) = self.toast_notice.as_mut() {
                    *ts = std::time::Instant::now() - Duration::from_millis(1000);
                }
            }
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    pub(super) fn render_phone_lookup_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.phone_modal_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.phone_modal_open = false;
            return;
        }

        let mut open = true;
        let mut trigger_lookup: Option<String> = None;
        let mut open_chat_user: Option<crate::chat::PhoneLookupResult> = None;
        let mut add_friend_user: Option<(String, String)> = None;

        egui::Window::new("Tìm kiếm Số điện thoại & Kết bạn Zalo")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width((ctx.screen_rect().width() * 0.78).clamp(280.0, 390.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(14.0))
                    .stroke(Stroke::new(1.2_f32, pal.primary))
                    .inner_margin(Margin::symmetric(20.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Nhập số điện thoại để tìm tài khoản Zalo (VD: 0912345678 hoặc +84...):",
                    )
                    .size(12.2)
                    .color(pal.text_secondary),
                );
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    let te = egui::TextEdit::singleline(&mut self.phone_modal_input)
                        .hint_text("Số điện thoại Zalo...")
                        .margin(Margin::symmetric(10.0, 7.0))
                        .desired_width(250.0);
                    let resp = ui.add(te);
                    let enter = (resp.lost_focus() || resp.has_focus())
                        && ui.input(|i| i.key_pressed(Key::Enter));

                    let search_btn = egui::Button::new(
                        RichText::new("Tìm kiếm")
                            .size(12.8)
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(pal.primary)
                    .rounding(Rounding::same(8.0))
                    .min_size(Vec2::new(88.0, 32.0));

                    if (ui
                        .add(search_btn)
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                        || enter)
                        && !self.phone_modal_input.trim().is_empty()
                    {
                        trigger_lookup = Some(self.phone_modal_input.trim().to_string());
                    }
                });

                ui.add_space(12.0);

                if self.phone_lookup_loading {
                    ui.vertical_centered(|ui| {
                        ui.add_space(16.0);
                        ui.spinner();
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Đang tra cứu hồ sơ Zalo theo số điện thoại…")
                                .size(12.5)
                                .color(pal.text_secondary),
                        );
                        ui.add_space(12.0);
                    });
                } else if let Some(ref err) = self.phone_lookup_error {
                    egui::Frame::none()
                        .fill(pal.danger.linear_multiply(0.14))
                        .stroke(Stroke::new(1.0_f32, pal.danger))
                        .rounding(Rounding::same(10.0))
                        .inner_margin(Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("Không tìm thấy: {err}"))
                                    .size(12.5)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                        });
                } else if let Some(ref prof) = self.phone_lookup_result {
                    egui::Frame::none()
                        .fill(pal.bg_input)
                        .stroke(Stroke::new(1.0_f32, pal.border))
                        .rounding(Rounding::same(12.0))
                        .inner_margin(Margin::symmetric(14.0, 12.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (av_rect, _) =
                                    ui.allocate_exact_size(Vec2::splat(54.0), Sense::hover());
                                paint_user_avatar(
                                    ui.painter(),
                                    av_rect.center(),
                                    27.0,
                                    &prof.display_name,
                                    false,
                                    Some(prof.avatar.as_str()),
                                    &self.sticker_textures,
                                    &mut self.loading_stickers,
                                );

                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(&prof.display_name)
                                                .size(15.0)
                                                .color(pal.text_primary)
                                                .strong(),
                                        );
                                        let (f_lbl, f_col) = match prof.friendship {
                                            crate::chat::FriendshipStatus::Friend => (
                                                format!("{} Bạn bè", lucide::CHECK),
                                                pal.accent_online,
                                            ),
                                            crate::chat::FriendshipStatus::IncomingPending => {
                                                ("Chờ bạn đồng ý".to_string(), pal.primary_hover)
                                            }
                                            crate::chat::FriendshipStatus::OutgoingPending => {
                                                ("Đã gửi lời mời".to_string(), pal.warning)
                                            }
                                            crate::chat::FriendshipStatus::Stranger => {
                                                ("Chưa kết bạn".to_string(), pal.stranger_fg())
                                            }
                                            crate::chat::FriendshipStatus::Unknown => {
                                                ("Đang kiểm tra…".to_string(), pal.text_muted)
                                            }
                                        };
                                        egui::Frame::none()
                                            .fill(pal.soft_tint(f_col))
                                            .stroke(Stroke::new(1.0_f32, pal.soft_stroke(f_col)))
                                            .rounding(Rounding::same(5.0))
                                            .inner_margin(Margin::symmetric(6.0, 2.0))
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(f_lbl)
                                                        .size(10.5)
                                                        .color(f_col)
                                                        .strong(),
                                                );
                                            });
                                    });
                                    ui.label(
                                        RichText::new(format!(
                                            "SĐT: {} · UID: {}",
                                            prof.phone, prof.user_id
                                        ))
                                        .size(11.5)
                                        .color(pal.text_secondary),
                                    );
                                    if !prof.status.is_empty() {
                                        ui.label(
                                            RichText::new(&prof.status)
                                                .size(11.5)
                                                .color(pal.text_muted),
                                        );
                                    }
                                });
                            });

                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                let chat_btn = egui::Button::new(
                                    RichText::new("Nhắn tin ngay")
                                        .size(12.5)
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(pal.primary)
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(155.0, 32.0));
                                if ui
                                    .add(chat_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    open_chat_user = Some(prof.clone());
                                }

                                match prof.friendship {
                                    crate::chat::FriendshipStatus::Friend => {
                                        let badge_btn = egui::Button::new(
                                            RichText::new(format!(
                                                "{} Đã là bạn bè",
                                                lucide::CHECK
                                            ))
                                            .size(12.2)
                                            .color(pal.accent_online)
                                            .strong(),
                                        )
                                        .fill(pal.soft_tint(pal.accent_online))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            pal.soft_stroke(pal.accent_online),
                                        ))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(155.0, 32.0));
                                        ui.add_enabled(false, badge_btn);
                                    }
                                    crate::chat::FriendshipStatus::OutgoingPending => {
                                        let pending_btn = egui::Button::new(
                                            RichText::new("Đã gửi lời mời")
                                                .size(12.2)
                                                .color(pal.warning)
                                                .strong(),
                                        )
                                        .fill(pal.soft_tint(pal.warning))
                                        .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.warning)))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(155.0, 32.0));
                                        ui.add_enabled(false, pending_btn);
                                    }
                                    crate::chat::FriendshipStatus::IncomingPending => {
                                        let accept_btn = egui::Button::new(
                                            RichText::new(format!(
                                                "{} Đồng ý kết bạn",
                                                lucide::CHECK
                                            ))
                                            .size(12.5)
                                            .color(Color32::WHITE)
                                            .strong(),
                                        )
                                        .fill(pal.accent_online)
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(155.0, 32.0));
                                        if ui
                                            .add(accept_btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            add_friend_user = Some((
                                                prof.user_id.clone(),
                                                prof.display_name.clone(),
                                            ));
                                        }
                                    }
                                    _ => {
                                        let friend_btn = egui::Button::new(
                                            RichText::new(format!(
                                                "{} Kết bạn Zalo",
                                                lucide::USER_PLUS
                                            ))
                                            .size(12.5)
                                            .color(pal.accent_online)
                                            .strong(),
                                        )
                                        .fill(pal.soft_tint(pal.accent_online))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            pal.soft_stroke(pal.accent_online),
                                        ))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(155.0, 32.0));
                                        if ui
                                            .add(friend_btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            add_friend_user = Some((
                                                prof.user_id.clone(),
                                                prof.display_name.clone(),
                                            ));
                                        }
                                    }
                                }
                            });
                        });
                }
            });

        if let Some(phone_q) = trigger_lookup {
            self.phone_lookup_loading = true;
            self.phone_lookup_error = None;
            self.phone_lookup_result = None;
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::LookupPhone { phone: phone_q });
            }
        }

        if let Some(prof) = open_chat_user {
            if let Some(idx) = self.threads.iter().position(|t| t.id == prof.user_id) {
                self.selected_thread_index = idx;
            } else {
                let opened = Thread {
                    presentation: Default::default(),
                    unread: Default::default(),
                    id: prof.user_id.clone(),
                    name: prof.display_name.clone(),
                    preview: format!("SĐT: {}", prof.phone),
                    time: crate::ui::clock(),
                    avatar: if prof.avatar.is_empty() {
                        None
                    } else {
                        Some(prof.avatar)
                    },
                    is_group: false,
                    messages: Vec::new(),
                    // Vanish policy is loaded asynchronously by worker right after insert.
                    vanish: None,
                };
                let vanish_tid = opened.id.clone();
                // Đăng ký watch trước persist để sweep tick 2s không bỏ lỡ (#1260).
                if opened.vanish.as_ref().is_some_and(|v| v.enabled()) {
                    if let Ok(mut watch) = VANISH_THREADS.lock() {
                        if !watch.contains(&opened.id) {
                            watch.push(opened.id.clone());
                        }
                    }
                }
                self.threads.insert(0, opened);
                self.selected_thread_index = 0;
                self.persist_threads_async();
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::LoadThreadVanish {
                        uin: self.user_uin.clone(),
                        thread_id: vanish_tid,
                    });
                }
            }
            self.search_query.clear();
            self.phone_modal_open = false;
            self.show_toast(format!("Đã mở cuộc trò chuyện với {}", prof.display_name));
        }

        if let Some((uid, uname)) = add_friend_user {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::AddFriend {
                    user_id: uid,
                    user_name: uname.clone(),
                });
            }
            self.show_toast(format!("Đang gửi lời mời kết bạn tới {uname}…"));
        }

        if !open {
            self.phone_modal_open = false;
        }
    }

    pub(super) fn render_hidden_pin_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(mut st) = self.hidden_pin_modal.take() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }

        let mut close = false;
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("hidden_pin_modal_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    Color32::from_black_alpha(if pal.is_dark { 170 } else { 110 }),
                );
                if resp.clicked() {
                    close = true;
                }
            });

        let sanitize_pin4 = |buf: &mut String| {
            buf.retain(|c| c.is_ascii_digit());
            if buf.len() > 4 {
                buf.truncate(4);
            }
        };

        let title = match &st.action {
            HiddenPinAction::Setup => "Thiết lập mã PIN ẩn trò chuyện",
            HiddenPinAction::Change => "Đổi mã PIN ẩn trò chuyện",
            HiddenPinAction::Disable => "Tắt mã PIN ẩn trò chuyện",
            HiddenPinAction::ResetAll => "Quên mã PIN ẩn trò chuyện?",
            HiddenPinAction::UnlockThread { .. } => "Mở khoá cuộc trò chuyện ẩn",
            HiddenPinAction::UnhideThread { .. } => "Bỏ ẩn cuộc trò chuyện",
        };

        let mw = (screen.width() - 32.0).clamp(260.0, 360.0);
        egui::Window::new("hidden_pin_modal_win")
            .id(Id::new("hidden_pin_modal_win"))
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(mw, 0.0))
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.2_f32, pal.border))
                    .rounding(Rounding::same(12.0))
                    .inner_margin(Margin::same(18.0)),
            )
            .show(ctx, |ui| {
                let iw = (mw - 36.0).max(200.0);
                ui.set_min_width(iw);
                ui.set_max_width(iw);

                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).size(15.0).color(pal.text_primary).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, c_resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
                        if c_resp.hovered() {
                            ui.painter().rect_filled(cr, Rounding::same(6.0), pal.bg_hover);
                        }
                        draw_lucide_icon(ui.painter(), cr.center(), lucide::X, 14.0, pal.text_secondary);
                        if c_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);

                let subtitle = match &st.action {
                    HiddenPinAction::Setup => {
                        "Nhập mã PIN gồm 4 chữ số để khoá riêng các cuộc trò chuyện đã ẩn."
                    }
                    HiddenPinAction::Change => {
                        "Xác nhận mã PIN hiện tại rồi nhập mã PIN 4 chữ số mới."
                    }
                    HiddenPinAction::Disable => {
                        "Nhập mã PIN hiện tại để tắt bảo vệ mã PIN cho các cuộc trò chuyện ẩn."
                    }
                    HiddenPinAction::ResetAll => {
                        "Thao tác này sẽ xoá mã PIN hiện tại và bỏ ẩn toàn bộ các cuộc trò chuyện đang ẩn trên thiết bị. Lịch sử tin nhắn vẫn được giữ nguyên."
                    }
                    HiddenPinAction::UnlockThread { .. } => {
                        "Nhập mã PIN 4 số để xem nội dung cuộc trò chuyện này."
                    }
                    HiddenPinAction::UnhideThread { .. } => {
                        "Nhập mã PIN 4 số để xác nhận bỏ ẩn cuộc trò chuyện này."
                    }
                };
                ui.label(RichText::new(subtitle).size(12.2).color(pal.text_secondary));
                ui.add_space(10.0);

                let mut enter_pressed = false;
                let need_current = matches!(
                    st.action,
                    HiddenPinAction::Change
                        | HiddenPinAction::Disable
                        | HiddenPinAction::UnlockThread { .. }
                        | HiddenPinAction::UnhideThread { .. }
                );
                let need_new = matches!(st.action, HiddenPinAction::Setup | HiddenPinAction::Change);

                if need_current {
                    let cur_lbl = match st.action {
                        HiddenPinAction::UnlockThread { .. } | HiddenPinAction::UnhideThread { .. } => {
                            "Mã PIN (4 chữ số)"
                        }
                        _ => "Mã PIN hiện tại",
                    };
                    ui.label(RichText::new(cur_lbl).size(12.0).color(pal.text_primary));
                    let resp = ui.add_sized(
                        [iw, 30.0],
                        egui::TextEdit::singleline(&mut st.current_pin)
                            .password(true)
                            .vertical_align(Align::Center)
                            .hint_text("••••"),
                    );
                    if st.focus_pending {
                        resp.request_focus();
                        st.focus_pending = false;
                    }
                    if resp.changed() {
                        sanitize_pin4(&mut st.current_pin);
                        st.error = None;
                    }
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter_pressed = true;
                    }
                    ui.add_space(8.0);
                }

                if need_new {
                    ui.label(RichText::new("Mã PIN mới (4 chữ số)").size(12.0).color(pal.text_primary));
                    let resp_new = ui.add_sized(
                        [iw, 30.0],
                        egui::TextEdit::singleline(&mut st.new_pin)
                            .password(true)
                            .vertical_align(Align::Center)
                            .hint_text("••••"),
                    );
                    if st.focus_pending {
                        resp_new.request_focus();
                        st.focus_pending = false;
                    }
                    if resp_new.changed() {
                        sanitize_pin4(&mut st.new_pin);
                        st.error = None;
                    }
                    ui.add_space(8.0);

                    ui.label(RichText::new("Xác nhận mã PIN").size(12.0).color(pal.text_primary));
                    let resp_cfm = ui.add_sized(
                        [iw, 30.0],
                        egui::TextEdit::singleline(&mut st.confirm_pin)
                            .password(true)
                            .vertical_align(Align::Center)
                            .hint_text("••••"),
                    );
                    if resp_cfm.changed() {
                        sanitize_pin4(&mut st.confirm_pin);
                        st.error = None;
                    }
                    if resp_cfm.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        enter_pressed = true;
                    }
                    ui.add_space(8.0);
                }

                if let Some(ref err) = st.error {
                    ui.label(RichText::new(err).size(12.0).color(pal.danger_text));
                    ui.add_space(6.0);
                }

                let mut submit = enter_pressed;
                ui.horizontal(|ui| {
                    let confirm_btn = match st.action {
                        HiddenPinAction::Setup => settings_btn_primary(ui, "Lưu mã PIN", pal),
                        HiddenPinAction::Change => settings_btn_primary(ui, "Đổi mã PIN", pal),
                        HiddenPinAction::Disable => settings_btn_danger(ui, "Tắt mã PIN", pal),
                        HiddenPinAction::ResetAll => {
                            settings_btn_danger(ui, "Xoá PIN & bỏ ẩn tất cả", pal)
                        }
                        HiddenPinAction::UnlockThread { .. } => settings_btn_primary(ui, "Mở khoá", pal),
                        HiddenPinAction::UnhideThread { .. } => settings_btn_primary(ui, "Bỏ ẩn", pal),
                    };
                    if confirm_btn.clicked() {
                        submit = true;
                    }
                    if settings_btn_secondary(ui, "Huỷ", pal).clicked() {
                        close = true;
                    }
                    if matches!(
                        st.action,
                        HiddenPinAction::UnlockThread { .. } | HiddenPinAction::UnhideThread { .. }
                    ) {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new("Quên mã PIN?").size(11.8).color(pal.link_text),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                st.action = HiddenPinAction::ResetAll;
                                st.current_pin.clear();
                                st.error = None;
                            }
                        });
                    }
                });

                if submit && !close && !self.app_lock_busy {
                    match st.action.clone() {
                        HiddenPinAction::Setup => {
                            if let Err(msg) = crate::app_lock::validate_passcode(
                                crate::app_lock::PasscodeMode::Pin4,
                                &st.new_pin,
                            ) {
                                st.error = Some(msg.to_string());
                            } else if st.new_pin != st.confirm_pin {
                                st.error = Some("Mã PIN xác nhận không khớp".to_string());
                            } else if let Some(tx) = WORKER_TX.get() {
                                self.app_lock_busy = true;
                                st.error = None;
                                let _ = tx.send(WorkerCmd::AppLockOp {
                                    op: super::worker::AppLockWorkerOp::HiddenPinSetup {
                                        new_pin: st.new_pin.clone(),
                                    },
                                });
                            }
                        }
                        HiddenPinAction::Change => {
                            if let Err(msg) = crate::app_lock::validate_passcode(
                                crate::app_lock::PasscodeMode::Pin4,
                                &st.new_pin,
                            ) {
                                st.error = Some(msg.to_string());
                            } else if st.new_pin != st.confirm_pin {
                                st.error = Some("Mã PIN mới xác nhận không khớp".to_string());
                            } else if let Some(tx) = WORKER_TX.get() {
                                self.app_lock_busy = true;
                                st.error = None;
                                let _ = tx.send(WorkerCmd::AppLockOp {
                                    op: super::worker::AppLockWorkerOp::HiddenPinChange {
                                        current_pin: st.current_pin.clone(),
                                        salt: self.settings.hidden_chat_pin_salt.clone(),
                                        hash: self.settings.hidden_chat_pin_hash.clone(),
                                        new_pin: st.new_pin.clone(),
                                    },
                                });
                            }
                        }
                        HiddenPinAction::Disable => {
                            if let Some(tx) = WORKER_TX.get() {
                                self.app_lock_busy = true;
                                st.error = None;
                                let _ = tx.send(WorkerCmd::AppLockOp {
                                    op: super::worker::AppLockWorkerOp::HiddenPinDisable {
                                        current_pin: st.current_pin.clone(),
                                        salt: self.settings.hidden_chat_pin_salt.clone(),
                                        hash: self.settings.hidden_chat_pin_hash.clone(),
                                    },
                                });
                            }
                        }
                        HiddenPinAction::ResetAll => {
                            let hidden_ids: Vec<(String, bool)> = self
                                .threads
                                .iter()
                                .filter(|t| self.is_thread_hidden(&t.id, t.presentation.hidden))
                                .map(|t| (t.id.clone(), t.is_group))
                                .collect();
                            self.settings.hidden_chat_pin_enabled = false;
                            self.settings.hidden_chat_pin_salt.clear();
                            self.settings.hidden_chat_pin_hash.clear();
                            self.settings.hidden_threads.clear();
                            self.unlocked_hidden_threads.clear();
                            self.hidden_pin_search_cache = (String::new(), false);
                            for t in &mut self.threads {
                                t.presentation.hidden = false;
                            }
                            self.thread_list_cache = None;
                            self.settings.save();
                            self.persist_threads_async();
                            if let Some(tx) = WORKER_TX.get() {
                                for (tid, is_group) in hidden_ids {
                                    let _ = tx.send(WorkerCmd::HideThread {
                                        thread_id: tid,
                                        is_group,
                                        hide: false,
                                    });
                                }
                            }
                            self.show_toast("Đã xoá mã PIN và bỏ ẩn tất cả cuộc trò chuyện");
                            close = true;
                        }
                        HiddenPinAction::UnlockThread {
                            idx,
                            thread_id,
                            is_group,
                        } => {
                            if let Some(tx) = WORKER_TX.get() {
                                self.app_lock_busy = true;
                                st.error = None;
                                let _ = tx.send(WorkerCmd::AppLockOp {
                                    op: super::worker::AppLockWorkerOp::HiddenPinUnlockThread {
                                        current_pin: st.current_pin.clone(),
                                        salt: self.settings.hidden_chat_pin_salt.clone(),
                                        hash: self.settings.hidden_chat_pin_hash.clone(),
                                        idx,
                                        thread_id,
                                        is_group,
                                        unhide_only: false,
                                    },
                                });
                            }
                        }
                        HiddenPinAction::UnhideThread {
                            thread_id,
                            is_group,
                        } => {
                            if let Some(tx) = WORKER_TX.get() {
                                self.app_lock_busy = true;
                                st.error = None;
                                let _ = tx.send(WorkerCmd::AppLockOp {
                                    op: super::worker::AppLockWorkerOp::HiddenPinUnlockThread {
                                        current_pin: st.current_pin.clone(),
                                        salt: self.settings.hidden_chat_pin_salt.clone(),
                                        hash: self.settings.hidden_chat_pin_hash.clone(),
                                        idx: 0,
                                        thread_id,
                                        is_group,
                                        unhide_only: true,
                                    },
                                });
                            }
                        }
                    }
                }
            });

        if !close {
            self.hidden_pin_modal = Some(st);
        }
    }

    /// Apply hidden-chat PIN digest/verification outcome computed on the background worker.
    pub(super) fn handle_hidden_pin_worker_result(
        &mut self,
        res: super::worker::HiddenPinWorkerResult,
    ) {
        use super::worker::HiddenPinWorkerResult;
        match res {
            HiddenPinWorkerResult::Setup(Ok((salt, hash))) => {
                self.settings.hidden_chat_pin_enabled = true;
                self.settings.hidden_chat_pin_salt = salt;
                self.settings.hidden_chat_pin_hash = hash;
                self.unlocked_hidden_threads.clear();
                self.hidden_pin_search_cache = (String::new(), false);
                self.thread_list_cache = None;
                self.settings.save();
                self.hidden_pin_modal = None;
                self.show_toast("🔒 Đã bật mã PIN bảo vệ cuộc trò chuyện ẩn");
            }
            HiddenPinWorkerResult::Change(Ok((salt, hash))) => {
                self.settings.hidden_chat_pin_enabled = true;
                self.settings.hidden_chat_pin_salt = salt;
                self.settings.hidden_chat_pin_hash = hash;
                self.unlocked_hidden_threads.clear();
                self.hidden_pin_search_cache = (String::new(), false);
                self.thread_list_cache = None;
                self.settings.save();
                self.hidden_pin_modal = None;
                self.show_toast("✅ Đã đổi mã PIN ẩn trò chuyện");
            }
            HiddenPinWorkerResult::Disable(Ok(())) => {
                self.settings.hidden_chat_pin_enabled = false;
                self.settings.hidden_chat_pin_salt.clear();
                self.settings.hidden_chat_pin_hash.clear();
                self.unlocked_hidden_threads.clear();
                self.hidden_pin_search_cache = (String::new(), false);
                self.thread_list_cache = None;
                self.settings.save();
                self.hidden_pin_modal = None;
                self.show_toast("Đã tắt mã PIN bảo vệ trò chuyện ẩn");
            }
            HiddenPinWorkerResult::Setup(Err(msg))
            | HiddenPinWorkerResult::Change(Err(msg))
            | HiddenPinWorkerResult::Disable(Err(msg)) => {
                if let Some(ref mut st) = self.hidden_pin_modal {
                    st.error = Some(msg);
                }
            }
            HiddenPinWorkerResult::UnlockThread {
                ok,
                idx,
                thread_id,
                is_group,
                unhide_only,
            } => {
                if !ok {
                    if let Some(ref mut st) = self.hidden_pin_modal {
                        st.error = Some("Mã PIN không đúng".to_string());
                    }
                    return;
                }
                self.hidden_pin_modal = None;
                if unhide_only {
                    self.apply_hide_thread(thread_id, is_group, false);
                    return;
                }
                self.unlocked_hidden_threads.insert(thread_id.clone());
                let resolved_idx = self
                    .threads
                    .iter()
                    .position(|t| t.id == thread_id)
                    .unwrap_or(idx);
                if self.selected_thread_index != resolved_idx {
                    self.switch_thread_with_draft(resolved_idx);
                }
                self.unread_counts.remove(&thread_id);
                self.reaction_unread_counts.remove(&thread_id);
                if let Some(t) = self.threads.get_mut(resolved_idx) {
                    if (is_group || t.name.contains("Cloud của tôi")) && t.messages.is_empty() {
                        if let Some(tx) = WORKER_TX.get() {
                            let _ = tx.send(WorkerCmd::LoadGroupHistory {
                                group_id: thread_id,
                                is_group,
                                have: 0,
                                user_initiated: false,
                            });
                        }
                    }
                }
                self.thread_list_cache = None;
            }
            HiddenPinWorkerResult::SearchMatch { query, matched } => {
                if self.hidden_pin_search_pending.as_deref() == Some(query.as_str()) {
                    self.hidden_pin_search_pending = None;
                }
                self.hidden_pin_search_cache = (query, matched);
                self.thread_list_cache = None;
            }
        }
    }

    pub(super) fn render_update_notification_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        if !self.update_modal_open {
            return;
        }
        let Some(info) = self.update_info.clone().filter(|u| u.has_update) else {
            self.update_modal_open = false;
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !self.update_downloading {
            self.update_modal_open = false;
            return;
        }

        let mut open = true;
        let mut trigger_download = false;
        let mut skip_this_version = false;
        let mut remind_later = false;

        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("update_modal_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 155 } else { 95 }),
                );
                if resp.clicked() && !self.update_downloading {
                    open = false;
                }
            });

        let card_w = (screen.width() - 48.0).clamp(420.0, 560.0);
        egui::Area::new(Id::new("update_modal_card"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(14.0))
                    .stroke(Stroke::new(1.2_f32, pal.border))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 12.0),
                        blur: 32.0,
                        spread: 0.0,
                        color: Color32::from_rgba_unmultiplied(0, 0, 0, 130),
                    })
                    .inner_margin(Margin::symmetric(22.0, 18.0))
                    .show(ui, |ui| {
                        let inner_w = card_w - 44.0;
                        ui.set_width(inner_w);

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{}  Có bản cập nhật mới từ GitHub Releases",
                                    lucide::SPARKLES
                                ))
                                .size(15.5)
                                .color(pal.text_primary)
                                .strong(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (x_r, x_resp) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                                if x_resp.hovered() {
                                    ui.painter().rect_filled(
                                        x_r,
                                        Rounding::same(6.0),
                                        pal.bg_hover,
                                    );
                                }
                                draw_lucide_icon(
                                    ui.painter(),
                                    x_r.center(),
                                    lucide::X,
                                    15.0,
                                    if x_resp.hovered() {
                                        pal.text_primary
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                                if x_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng (Esc)")
                                    .clicked()
                                    && !self.update_downloading
                                {
                                    open = false;
                                }
                            });
                        });

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(10.0);

                        // 2. App Logo + Release Title + Version Transition Pill + Metadata
                        ui.horizontal(|ui| {
                            let (icon_r, _) =
                                ui.allocate_exact_size(Vec2::splat(46.0), Sense::hover());
                            if let Some(ref logo) = self.app_logo_texture {
                                ui.painter().image(
                                    logo.id(),
                                    icon_r,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            } else {
                                ui.painter().rect_filled(
                                    icon_r,
                                    Rounding::same(11.0),
                                    pal.primary.linear_multiply(0.20),
                                );
                            }
                            ui.add_space(8.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((inner_w - 62.0).max(200.0));
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&info.release_title)
                                            .size(14.2)
                                            .color(pal.text_primary)
                                            .strong(),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(5.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    egui::Frame::none()
                                        .fill(pal.primary.linear_multiply(0.18))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            pal.primary.linear_multiply(0.45),
                                        ))
                                        .rounding(Rounding::same(6.0))
                                        .inner_margin(Margin::symmetric(8.0, 2.0))
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "v{}  ->  v{}",
                                                    info.current_version, info.latest_version
                                                ))
                                                .size(11.5)
                                                .color(pal.primary_hover)
                                                .strong(),
                                            );
                                        });

                                    let mut meta_parts = Vec::new();
                                    if !info.published_at.is_empty() {
                                        meta_parts.push(format!("Phát hành: {}", info.published_at));
                                    }
                                    if info.asset_size > 0 {
                                        let mb = (info.asset_size as f64) / (1024.0 * 1024.0);
                                        meta_parts.push(format!("Dung lượng: {mb:.1} MB"));
                                    }
                                    if info.expected_sha256.is_some() {
                                        meta_parts.push(format!(
                                            "{} Đã xác thực SHA-256",
                                            lucide::SHIELD_CHECK
                                        ));
                                    } else {
                                        meta_parts.push(
                                            "⚠️ Thiếu mã SHA-256 (không thể tự cập nhật)".to_string(),
                                        );
                                    }
                                    if !meta_parts.is_empty() {
                                        ui.label(
                                            RichText::new(meta_parts.join("  ·  "))
                                                .size(11.5)
                                                .color(pal.text_secondary),
                                        );
                                    }
                                });
                            });
                        });

                        // 3. Scrollable Release Notes Box (padded top & bottom so text is never clipped)
                        let bullets = extract_concise_changelog(&info.release_notes);
                        if !bullets.is_empty() {
                            ui.add_space(12.0);
                            egui::Frame::none()
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(10.0))
                                .inner_margin(Margin::symmetric(14.0, 12.0))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w - 28.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "Chi tiết cập nhật & sửa lỗi trong v{} (từ GitHub Releases API):",
                                            info.latest_version
                                        ))
                                        .size(12.2)
                                        .color(pal.text_primary)
                                        .strong(),
                                    );
                                    ui.add_space(8.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("update_modal_notes_scroll")
                                        .max_height(215.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            ui.add_space(2.0);
                                            for b in bullets.iter().take(20) {
                                                if let Some(e) = render_markdown_bullet_line(
                                                    ui,
                                                    b,
                                                    12.2,
                                                    pal.accent_online,
                                                    pal.text_secondary,
                                                    pal,
                                                ) {
                                                    self.show_toast(format!("⚠️ {e}"));
                                                }
                                                ui.add_space(6.0);
                                            }
                                            ui.add_space(2.0);
                                        });
                                });
                        }

                        if self.update_downloading {
                            ui.add_space(12.0);
                            let (dl_bytes, tot_bytes) = self.update_progress.unwrap_or((0, 0));
                            let frac = if tot_bytes > 0 {
                                (dl_bytes as f32 / tot_bytes as f32).clamp(0.0, 1.0)
                            } else {
                                0.35
                            };
                            let dl_mb = dl_bytes as f64 / (1024.0 * 1024.0);
                            let tot_mb = tot_bytes as f64 / (1024.0 * 1024.0);
                            let p_txt = if tot_bytes > 0 {
                                format!(
                                    "Đang tải bản cập nhật: {dl_mb:.1} / {tot_mb:.1} MB ({:.0}%)",
                                    frac * 100.0
                                )
                            } else {
                                format!("Đang tải bản cập nhật: {dl_mb:.1} MB…")
                            };
                            ui.add(egui::ProgressBar::new(frac).text(p_txt).animate(true));
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(
                                    "Ứng dụng sẽ tự động xác thực SHA-256 và khởi động lại ngay khi tải xong.",
                                )
                                .size(11.2)
                                .color(pal.text_muted),
                            );
                        } else if self.update_status.starts_with("Lỗi")
                            || self.update_status.starts_with("⚠️")
                        {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(&self.update_status)
                                    .size(12.0)
                                    .color(pal.danger),
                            );
                        }

                        // 4. Bottom Action Bar (Crisp high-contrast emerald primary button)
                        ui.add_space(14.0);
                        ui.horizontal(|ui| {
                            if info.download_url.is_some() && info.asset_name.is_some() {
                                let btn_lbl = if self.update_downloading {
                                    "Đang cập nhật…".to_string()
                                } else {
                                    format!("Cập nhật ngay (v{})", info.latest_version)
                                };
                                let upd_btn = egui::Button::new(
                                    RichText::new(btn_lbl)
                                        .size(12.8)
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(Color32::from_rgb(22, 163, 74))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(34, 197, 94)))
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(168.0, 36.0));
                                if ui
                                    .add_enabled(!self.update_downloading, upd_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    trigger_download = true;
                                }
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("{}  Xem trên GitHub", lucide::GLOBE))
                                            .size(12.2)
                                            .color(pal.text_primary),
                                    )
                                    .fill(pal.bg_input)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(8.0))
                                    .min_size(Vec2::new(134.0, 36.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                if let Err(e) = open_external_url(&info.html_url) {
                                    self.show_toast(format!("⚠️ {e}"));
                                }
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        !self.update_downloading,
                                        egui::Button::new(
                                            RichText::new("Để sau")
                                                .size(12.2)
                                                .color(pal.text_primary),
                                        )
                                        .fill(pal.bg_input)
                                        .stroke(Stroke::new(1.0_f32, pal.border))
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(68.0, 34.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    remind_later = true;
                                }
                                if ui
                                    .add_enabled(
                                        !self.update_downloading,
                                        egui::Button::new(
                                            RichText::new("Bỏ qua bản này")
                                                .size(11.8)
                                                .color(pal.text_secondary),
                                        )
                                        .fill(Color32::TRANSPARENT)
                                        .rounding(Rounding::same(8.0))
                                        .min_size(Vec2::new(104.0, 34.0)),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    skip_this_version = true;
                                }
                            });
                        });
                    });
            });
        if trigger_download {
            if let (Some(dl_url), Some(asset_name)) =
                (info.download_url.clone(), info.asset_name.clone())
            {
                self.update_downloading = true;
                self.update_progress = Some((0, info.asset_size));
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::DownloadAndApplyUpdate {
                        download_url: dl_url,
                        asset_name,
                        target_version: info.latest_version.clone(),
                        expected_sha256: info.expected_sha256.clone(),
                    });
                }
            }
        }
        if skip_this_version {
            self.settings.skipped_update_version = info.latest_version;
            self.settings.save();
            self.update_modal_open = false;
            self.update_banner_dismissed = true;
        }
        if remind_later || !open {
            self.update_modal_open = false;
        }
    }

    pub(super) fn render_schedule_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.schedule_modal_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.schedule_modal_open = false;
            self.schedule_editing_id = None;
            return;
        }

        let mut open = true;
        let cur_thread = self
            .threads
            .get(self.selected_thread_index)
            .map(|t| (t.id.clone(), t.name.clone(), t.is_group));
        let now_ts = crate::login::unix_now();
        let mut schedule_at: Option<i64> = None;
        let mut action_send_now: Option<crate::scheduler::ScheduledMessage> = None;
        let mut action_cancel: Option<i64> = None;
        let mut action_edit: Option<crate::scheduler::ScheduledMessage> = None;

        let screen = ctx.screen_rect();
        let mut backdrop_clicked_pos: Option<Pos2> = None;
        egui::Area::new(Id::new("schedule_modal_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    r,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if pal.is_dark { 155 } else { 95 }),
                );
                if resp.clicked() {
                    backdrop_clicked_pos = resp.interact_pointer_pos();
                }
            });

        let card_w = (screen.width() - 48.0).clamp(380.0, 520.0);
        let card_area = egui::Area::new(Id::new("schedule_modal_card"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(14.0))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 8.0),
                        blur: 24.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(if pal.is_dark { 120 } else { 40 }),
                    })
                    .inner_margin(Margin::symmetric(20.0, 16.0))
                    .show(ui, |ui| {
                        let inner_w = card_w - 40.0;
                        ui.set_width(inner_w);

                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("🕒 Hẹn giờ gửi tin nhắn & Nhắc hẹn")
                                    .size(15.5)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let (close_r, close_resp) =
                                    ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                                if close_resp.hovered() {
                                    ui.painter().rect_filled(
                                        close_r,
                                        Rounding::same(7.0),
                                        pal.bg_hover,
                                    );
                                }
                                draw_lucide_icon(
                                    ui.painter(),
                                    close_r.center(),
                                    lucide::X,
                                    14.0,
                                    if close_resp.hovered() {
                                        pal.text_primary
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                                if close_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng (Esc)")
                                    .clicked()
                                {
                                    open = false;
                                }
                            });
                        });

                        ui.add_space(6.0);
                        ui.separator();
                        ui.add_space(8.0);

                        // Notice Banner: Client-side scheduling only (no remote server)
                        let (warn_bg, warn_border, warn_fg) = if pal.is_dark {
                            (
                                Color32::from_rgb(52, 41, 22),
                                Color32::from_rgb(245, 158, 11),
                                Color32::from_rgb(254, 243, 199),
                            )
                        } else {
                            (
                                Color32::from_rgb(255, 251, 235),
                                Color32::from_rgb(217, 119, 6),
                                Color32::from_rgb(146, 64, 14),
                            )
                        };
                        egui::Frame::none()
                            .fill(warn_bg)
                            .stroke(Stroke::new(1.2_f32, warn_border))
                            .rounding(Rounding::same(8.0))
                            .inner_margin(Margin::symmetric(12.0, 9.0))
                            .show(ui, |ui| {
                                ui.set_width(inner_w - 24.0);
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(
                                            "⚠ Lưu ý: Hiện tại ứng dụng không sử dụng máy chủ trung gian, nên chức năng hẹn giờ gửi tin nhắn chỉ khả dụng khi đang chạy ctdozlite.",
                                        )
                                        .size(12.5)
                                        .color(warn_fg)
                                        .strong(),
                                    )
                                    .wrap(),
                                );
                            });
                        ui.add_space(8.0);

                        if let Some((_, ref tname, is_grp)) = cur_thread {
                            egui::Frame::none()
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(8.0))
                                .inner_margin(Margin::symmetric(12.0, 7.0))
                                .show(ui, |ui| {
                                    ui.set_width(inner_w - 24.0);
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(if is_grp {
                                                "👥 Nhóm đích:"
                                            } else {
                                                "👤 Người nhận:"
                                            })
                                            .size(12.0)
                                            .color(pal.text_secondary),
                                        );
                                        ui.label(
                                            RichText::new(truncate_chars(tname, 38))
                                                .size(12.8)
                                                .color(pal.primary_hover)
                                                .strong(),
                                        );
                                    });
                                });
                            ui.add_space(10.0);
                        }

                        ui.label(
                            RichText::new("Nội dung tin nhắn sẽ gửi:")
                                .size(12.2)
                                .color(pal.text_secondary)
                                .strong(),
                        );
                        ui.add_space(4.0);
                        egui::Frame::none()
                            .fill(pal.bg_input)
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .rounding(Rounding::same(9.0))
                            .inner_margin(Margin::symmetric(10.0, 8.0))
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.input_message)
                                        .desired_rows(3)
                                        .frame(false)
                                        .desired_width(inner_w - 20.0)
                                        .hint_text(
                                            "Nhập nội dung tin nhắn hẹn giờ hoặc lời nhắc...",
                                        ),
                                );
                            });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Chọn mốc thời gian nhanh:")
                                .size(12.2)
                                .color(pal.text_secondary)
                                .strong(),
                        );
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let btn_w = (inner_w - 18.0) / 4.0;
                            for (preset, short_lbl) in [
                                (crate::scheduler::SchedulePreset::In15Minutes, "⚡ +15 phút"),
                                (crate::scheduler::SchedulePreset::In1Hour, "⏱ +1 giờ"),
                                (
                                    crate::scheduler::SchedulePreset::Today18h,
                                    "🌆 Tối nay 18:00",
                                ),
                                (
                                    crate::scheduler::SchedulePreset::Tomorrow08h,
                                    "🌅 Mai 08:00",
                                ),
                            ] {
                                let btn = egui::Button::new(
                                    RichText::new(short_lbl)
                                        .size(12.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                )
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(8.0))
                                .min_size(Vec2::new(btn_w, 32.0));
                                if ui
                                    .add(btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(preset.label())
                                    .clicked()
                                {
                                    schedule_at = Some(preset.resolve_unix_ts(now_ts));
                                }
                            }
                        });

                        ui.add_space(12.0);
                        ui.label(
                            RichText::new("Hoặc nhập giờ tùy chỉnh:")
                                .size(12.2)
                                .color(pal.text_secondary)
                                .strong(),
                        );
                        ui.add_space(5.0);
                        ui.horizontal(|ui| {
                            let action_btn_w = 114.0_f32;
                            let custom_w = (inner_w - action_btn_w - 8.0).max(160.0);
                            let te_resp = ui.add_sized(
                                [custom_w, 34.0],
                                egui::TextEdit::singleline(&mut self.schedule_custom_input)
                                    .hint_text("VD: +30m, 18:30, 25/12/2026 09:00")
                                    .margin(Margin::symmetric(10.0, 7.0)),
                            );
                            let enter_custom = te_resp.lost_focus()
                                && ui.input(|i| i.key_pressed(Key::Enter));
                            let sub_btn = egui::Button::new(
                                RichText::new(if self.schedule_editing_id.is_some() {
                                    "Cập nhật lịch"
                                } else {
                                    "🕒 Đặt lịch"
                                })
                                .size(12.5)
                                .color(Color32::WHITE)
                                .strong(),
                            )
                            .fill(pal.primary)
                            .rounding(Rounding::same(8.0))
                            .min_size(Vec2::new(action_btn_w, 34.0));
                            if ui
                                .add(sub_btn)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                                || enter_custom
                            {
                                match crate::scheduler::parse_custom_schedule_input(
                                    &self.schedule_custom_input,
                                    now_ts,
                                ) {
                                    Ok(ts) => schedule_at = Some(ts),
                                    Err(e) => self.show_toast(format!("⚠️ {e}")),
                                }
                            }
                        });

                        if !self.scheduled_items.is_empty() {
                            ui.add_space(12.0);
                            ui.separator();
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "Danh sách tin nhắn đang chờ gửi ({})",
                                    self.scheduled_items.len()
                                ))
                                .size(12.5)
                                .color(pal.text_primary)
                                .strong(),
                            );
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .max_height(150.0)
                                .show(ui, |ui| {
                                    for item in &self.scheduled_items {
                                        egui::Frame::none()
                                            .fill(pal.bg_input)
                                            .stroke(Stroke::new(1.0_f32, pal.border))
                                            .rounding(Rounding::same(8.0))
                                            .inner_margin(Margin::symmetric(10.0, 7.0))
                                            .show(ui, |ui| {
                                                ui.set_width(inner_w - 20.0);
                                                ui.horizontal(|ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} · 🕒 {}",
                                                                truncate_chars(
                                                                    &item.thread_name,
                                                                    24
                                                                ),
                                                                crate::scheduler::format_schedule_time(
                                                                    item.deliver_at
                                                                )
                                                            ))
                                                            .size(11.5)
                                                            .color(pal.primary_hover)
                                                            .strong(),
                                                        );
                                                        ui.label(
                                                            RichText::new(truncate_chars(
                                                                &item.text, 42,
                                                            ))
                                                            .size(12.0)
                                                            .color(pal.text_primary),
                                                        );
                                                    });
                                                    ui.with_layout(
                                                        Layout::right_to_left(Align::Center),
                                                        |ui| {
                                                            if ui.small_button("Hủy").clicked() {
                                                                action_cancel = Some(item.id);
                                                            }
                                                            if ui.small_button("Sửa").clicked() {
                                                                action_edit = Some(item.clone());
                                                            }
                                                            if ui.small_button("Gửi ngay").clicked()
                                                            {
                                                                action_send_now =
                                                                    Some(item.clone());
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(4.0);
                                    }
                                });
                        }
                    });
            });
        if let Some(pos) = backdrop_clicked_pos {
            if !card_area.response.rect.contains(pos) {
                open = false;
            }
        }
        if let Some(target_ts) = schedule_at {
            let text = self.input_message.trim().to_string();
            if text.is_empty() {
                self.show_toast("Vui lòng nhập nội dung tin nhắn trước khi hẹn giờ");
            } else if let Some((tid, tname, is_group)) = cur_thread {
                if let Some(edit_id) = self.schedule_editing_id.take() {
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::SchedulerOp {
                            uin: self.user_uin.clone(),
                            op: super::worker::SchedulerAction::Update {
                                id: edit_id,
                                text,
                                target_ts,
                            },
                        });
                    }
                } else if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::SchedulerOp {
                        uin: self.user_uin.clone(),
                        op: super::worker::SchedulerAction::Schedule {
                            thread_id: tid,
                            thread_name: tname,
                            is_group,
                            text,
                            target_ts,
                            now_ts,
                        },
                    });
                }
            }
        }
        if let Some(id) = action_cancel {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::SchedulerOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::SchedulerAction::Cancel { id },
                });
            }
        }
        if let Some(item) = action_edit {
            self.input_message = item.text;
            self.schedule_editing_id = Some(item.id);
            self.schedule_custom_input = crate::scheduler::format_schedule_time(item.deliver_at);
        }
        if let Some(item) = action_send_now {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::SchedulerOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::SchedulerAction::Cancel { id: item.id },
                });
                let _ = tx.send(WorkerCmd::SendMessage {
                    to_id: item.thread_id,
                    text: item.text,
                    is_group: item.is_group,
                });
            }
            self.show_toast("Đang gửi ngay tin nhắn hẹn giờ…");
        }
        if !open {
            self.schedule_modal_open = false;
            self.schedule_editing_id = None;
        }
    }
    /// Lịch sử sửa tin (WaveA3): các bản text cũ theo thời gian + bản hiện tại.
    pub(super) fn render_edit_history_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some((msg_id, current)) = self.edit_history_open.clone() else {
            return;
        };
        let screen = ctx.screen_rect();
        let mut open = true;
        egui::Window::new("Lịch sử sửa")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([
                (screen.width() - 24.0).clamp(260.0, 420.0),
                (screen.height() - 32.0).clamp(220.0, 320.0),
            ])
            .show(ctx, |ui| {
                let items = self
                    .edit_history_cache
                    .get(&msg_id)
                    .cloned()
                    .unwrap_or_default();
                if items.is_empty() {
                    ui.label(
                        egui::RichText::new("Không tìm thấy bản cũ (có thể DB đã xóa).")
                            .size(12.5)
                            .color(pal.text_muted),
                    );
                } else {
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for (i, rec) in items.iter().enumerate() {
                            let when = crate::clock::message_time(rec.edited_at * 1000);
                            ui.label(
                                egui::RichText::new(format!("Bản {} · {}", i + 1, when))
                                    .size(11.5)
                                    .color(pal.text_muted)
                                    .strong(),
                            );
                            ui.label(
                                egui::RichText::new(&rec.old_text)
                                    .size(13.0)
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(6.0);
                        }
                    });
                }
                ui.separator();
                ui.label(
                    egui::RichText::new("Bản hiện tại:")
                        .size(11.5)
                        .color(pal.text_muted)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new(&current)
                        .size(13.0)
                        .color(pal.text_primary),
                );
            });
        if !open {
            self.edit_history_open = None;
        }
    }

    /// Quản lý Chat Folders (WaveA3): thêm/xóa/đổi tên + rule lọc.
    pub(super) fn render_folder_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.folder_modal_open {
            return;
        }
        let mut open = true;
        let mut changed = false;
        let mut delete_idx: Option<usize> = None;
        let screen = ctx.screen_rect();
        egui::Window::new("Quản lý thư mục chat")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([
                (screen.width() - 24.0).clamp(260.0, 440.0),
                (screen.height() - 32.0).clamp(240.0, 480.0),
            ])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Nhóm hội thoại thành tab lọc kiểu Telegram.")
                        .size(11.5)
                        .color(pal.text_secondary),
                );
                ui.add_space(6.0);
                // Thêm folder mới.
                ui.horizontal(|ui| {
                    // Dùng buffer cục bộ qua egui memory để giữ text giữa các frame.
                    let mut name = ui
                        .ctx()
                        .data_mut(|d| d.get_temp::<String>("folder_new_name".into()))
                        .unwrap_or_default();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut name)
                            .desired_width(220.0)
                            .hint_text("Tên thư mục mới…"),
                    );
                    ui.ctx()
                        .data_mut(|d| d.insert_temp("folder_new_name".into(), name.clone()));
                    let name_trim = name.trim().to_string();
                    let dup = self
                        .settings
                        .chat_folders
                        .iter()
                        .any(|f| f.name == name_trim);
                    if ui
                        .add_enabled(!name_trim.is_empty() && !dup, egui::Button::new("＋ Thêm"))
                        .clicked()
                    {
                        self.settings.chat_folders.push(ChatFolder {
                            name: name_trim,
                            ..Default::default()
                        });
                        ui.ctx()
                            .data_mut(|d| d.insert_temp("folder_new_name".into(), String::new()));
                        changed = true;
                    }
                    let _ = resp;
                });
                ui.add_space(4.0);
                ui.separator();
                if self.settings.chat_folders.is_empty() {
                    ui.add_space(20.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new("Chưa có thư mục nào.")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    });
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let folders = self.settings.chat_folders.clone();
                    for (i, f) in folders.iter().enumerate() {
                        egui::Frame::none()
                            .fill(pal.bg_input)
                            .stroke(egui::Stroke::new(1.0_f32, pal.border))
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                            .outer_margin(egui::Margin::symmetric(2.0, 4.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("📁 {}", f.name))
                                            .size(13.0)
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("🗑 Xóa").clicked() {
                                                delete_idx = Some(i);
                                            }
                                        },
                                    );
                                });
                                ui.add_space(2.0);
                                // Rule editors.
                                let mut fo = f.clone();
                                let mut fo_changed = false;
                                ui.horizontal(|ui| {
                                    if ui.checkbox(&mut fo.only_direct, "Chỉ 1-1").changed() {
                                        fo_changed = true;
                                    }
                                    if ui.checkbox(&mut fo.only_groups, "Chỉ nhóm").changed() {
                                        fo_changed = true;
                                    }
                                    if ui.checkbox(&mut fo.only_unread, "Chỉ chưa đọc").changed()
                                    {
                                        fo_changed = true;
                                    }
                                });
                                // Nhãn (cách nhau bởi dấu phẩy).
                                let mut labels_str = fo.labels.join(", ");
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("Nhãn:")
                                            .size(11.5)
                                            .color(pal.text_secondary),
                                    );
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut labels_str)
                                                .desired_width(260.0)
                                                .hint_text("vd: cong-viec, gia-dinh"),
                                        )
                                        .changed()
                                    {
                                        fo.labels = labels_str
                                            .split(',')
                                            .map(|s| s.trim().to_string())
                                            .filter(|s| !s.is_empty())
                                            .collect();
                                        fo_changed = true;
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} thread gán tay · rule rỗng = hiện tất cả",
                                        fo.thread_ids.len()
                                    ))
                                    .size(11.0)
                                    .color(pal.text_muted),
                                );
                                if fo_changed {
                                    if let Some(dst) = self.settings.chat_folders.get_mut(i) {
                                        *dst = fo;
                                        changed = true;
                                    }
                                }
                            });
                    }
                });
            });
        if delete_idx.is_some() {
            if let Some(i) = delete_idx {
                if i < self.settings.chat_folders.len() {
                    let gone = self.settings.chat_folders.remove(i);
                    if self.settings.active_chat_folder == gone.name {
                        self.settings.active_chat_folder.clear();
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.settings.save();
        }
        if !open {
            self.folder_modal_open = false;
        }
    }

    pub(super) fn render_saved_modal(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.saved_modal_open {
            return;
        }
        let mut open = true;
        let mut jump_to: Option<(usize, String)> = None;
        let mut unsave: Option<String> = None;
        let mut save_note: Option<(String, String, String, i64)> = None;
        let screen = ctx.screen_rect();
        egui::Window::new("Đã lưu")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([
                (screen.width() - 24.0).clamp(260.0, 460.0),
                (screen.height() - 32.0).clamp(240.0, 520.0),
            ])
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Tin đã lưu (mọi hội thoại). Star = lưu, đồng bộ 2 chiều.")
                        .size(11.5)
                        .color(pal.text_secondary),
                );
                ui.add_space(6.0);
                if self.saved_items.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(30.0);
                        ui.label(
                            egui::RichText::new(
                                "Chưa có tin nào. Bấm ⋯ trên tin nhắn → Lưu tin nhắn.",
                            )
                            .size(13.0)
                            .color(pal.text_muted),
                        );
                    });
                    return;
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for item in self.saved_items.clone() {
                        egui::Frame::none()
                            .fill(pal.bg_input)
                            .stroke(egui::Stroke::new(1.0_f32, pal.border))
                            .rounding(egui::Rounding::same(8.0))
                            .inner_margin(egui::Margin::symmetric(10.0, 8.0))
                            .outer_margin(egui::Margin::symmetric(2.0, 4.0))
                            .show(ui, |ui| {
                                let title = if item.thread_name.is_empty() {
                                    item.thread_id.clone()
                                } else {
                                    item.thread_name.clone()
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("★ {}", title))
                                            .size(12.5)
                                            .strong()
                                            .color(pal.text_primary),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if ui.small_button("Bỏ lưu").clicked() {
                                                unsave = Some(item.msg_id.clone());
                                            }
                                            if ui.small_button("Nhảy tới ➜").clicked() {
                                                if let Some(idx) = self
                                                    .threads
                                                    .iter()
                                                    .position(|t| t.id == item.thread_id)
                                                {
                                                    jump_to = Some((idx, item.msg_id.clone()));
                                                } else {
                                                    self.show_toast("Hội thoại chưa tải trong RAM");
                                                }
                                            }
                                        },
                                    );
                                });
                                let snippet = if item.text.chars().count() > 140 {
                                    format!("{}…", item.text.chars().take(140).collect::<String>())
                                } else {
                                    item.text.clone()
                                };
                                ui.label(
                                    egui::RichText::new(snippet)
                                        .size(12.5)
                                        .color(pal.text_primary),
                                );
                                if !item.sender_name.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!("— {}", item.sender_name))
                                            .size(10.5)
                                            .color(pal.text_muted),
                                    );
                                }
                                if !item.note.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!("📝 {}", item.note))
                                            .size(11.5)
                                            .color(pal.text_secondary),
                                    );
                                }
                                if item.due_at > 0 {
                                    let now = chrono::Local::now().timestamp();
                                    let late = item.due_at <= now;
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "⏰ {} {}",
                                            if late { "TỚI HẠN" } else { "Hạn" },
                                            crate::scheduler::format_schedule_time(item.due_at)
                                        ))
                                        .size(11.0)
                                        .color(if late {
                                            egui::Color32::RED
                                        } else {
                                            pal.primary_hover
                                        }),
                                    );
                                }
                                ui.horizontal(|ui| {
                                    let mut draft = self
                                        .saved_note_drafts
                                        .get(&item.msg_id)
                                        .cloned()
                                        .unwrap_or_else(|| item.note.clone());
                                    let te = ui.add(
                                        egui::TextEdit::singleline(&mut draft)
                                            .hint_text("Ghi chú…")
                                            .desired_width(200.0),
                                    );
                                    if te.changed() {
                                        self.saved_note_drafts
                                            .insert(item.msg_id.clone(), draft.clone());
                                    }
                                    let mut due_s = self
                                        .saved_due_drafts
                                        .get(&item.msg_id)
                                        .cloned()
                                        .unwrap_or_default();
                                    let due_te = ui.add(
                                        egui::TextEdit::singleline(&mut due_s)
                                            .hint_text("Hạn YYYY-MM-DD HH:MM")
                                            .desired_width(150.0),
                                    );
                                    if due_te.changed() {
                                        self.saved_due_drafts
                                            .insert(item.msg_id.clone(), due_s.clone());
                                    }
                                    if ui.small_button("Lưu").clicked() {
                                        let note = self
                                            .saved_note_drafts
                                            .get(&item.msg_id)
                                            .cloned()
                                            .unwrap_or_else(|| item.note.clone());
                                        let due_raw = self
                                            .saved_due_drafts
                                            .get(&item.msg_id)
                                            .cloned()
                                            .unwrap_or_default();
                                        let due_at = if due_raw.trim().is_empty() {
                                            item.due_at
                                        } else {
                                            crate::scheduler::parse_custom_schedule_input(
                                                &due_raw,
                                                chrono::Local::now().timestamp(),
                                            )
                                            .unwrap_or(item.due_at)
                                        };
                                        save_note = Some((
                                            item.msg_id.clone(),
                                            item.thread_id.clone(),
                                            note,
                                            due_at,
                                        ));
                                    }
                                });
                            });
                    }
                });
            });
        if let Some(mid) = unsave {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::SetSavedItem {
                    uin: self.user_uin.clone(),
                    thread_id: String::new(),
                    msg_id: mid.clone(),
                    starred: false,
                    note_and_due: None,
                    now_sec: crate::login::unix_now(),
                });
            }
            // Đồng bộ star RAM: bỏ star tin tương ứng.
            for t in self.threads.iter_mut() {
                if let Some(m) = t.messages.iter_mut().find(|m| m.id == mid) {
                    m.is_starred = false;
                }
            }
            self.persist_threads_async();
            self.show_toast("Đã bỏ lưu tin nhắn");
        }
        if let Some((mid, tid, note, due_at)) = save_note {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::SetSavedItem {
                    uin: self.user_uin.clone(),
                    thread_id: tid,
                    msg_id: mid.clone(),
                    starred: true,
                    note_and_due: Some((note, due_at)),
                    now_sec: crate::login::unix_now(),
                });
            }
            self.saved_note_drafts.remove(&mid);
            self.saved_due_drafts.remove(&mid);
            self.show_toast("Đã lưu ghi chú");
        }
        if let Some((idx, mid)) = jump_to {
            self.selected_thread_index = idx;
            self.filter_starred_only = false;
            self.in_chat_search_open = false;
            self.in_chat_search_query.clear();
            self.quote_jump = Some(crate::gui::QuoteJump {
                thread_id: self
                    .threads
                    .get(idx)
                    .map(|t| t.id.clone())
                    .unwrap_or_default(),
                reference: mid,
                highlight_until: std::time::Instant::now() + std::time::Duration::from_secs(3),
                scroll_pending: true,
            });
            self.saved_modal_open = false;
            ctx.request_repaint();
        }
        if !open {
            self.saved_modal_open = false;
        }
    }

    pub(super) fn render_wipe_confirm(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.wipe_confirm_open {
            return;
        }
        let screen = ctx.screen_rect();
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("Xoá dữ liệu tin nhắn cục bộ")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(
                (screen.width() - 24.0).clamp(260.0, 380.0),
                (screen.height() - 32.0).clamp(150.0, 210.0),
            ))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Xoá zalo_history.db và threads_cache.json trên máy này. \
                                     Không thể hoàn tác, và tin nhắn cũ chỉ tải lại được từ đám mây Zalo.",
                                )
                                .size(12.5)
                                .color(pal.text_secondary),
                            )
                            .wrap(),
                        );
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new("Phiên đăng nhập trong session.json giữ nguyên.")
                                    .size(12.0)
                                    .color(pal.text_muted),
                            )
                            .wrap(),
                        );
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_sized(
                                    [140.0, 30.0],
                                    egui::Button::new(
                                        RichText::new("Xoá dữ liệu")
                                            .size(12.5)
                                            .color(pal.danger_text)
                                            .strong(),
                                    )
                                    .fill(pal.danger.linear_multiply(0.12))
                                    .rounding(Rounding::same(7.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                confirm = true;
                            }
                            if ui
                                .add_sized(
                                    [100.0, 30.0],
                                    egui::Button::new(
                                        RichText::new("Huỷ").size(12.5).color(pal.text_secondary),
                                    )
                                    .fill(pal.bg_input)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(7.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });
            });
        if confirm {
            self.wipe_confirm_open = false;
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::WipeLocalData);
            }
        } else if cancel || !open {
            self.wipe_confirm_open = false;
        }
    }

    pub(super) fn render_logout_confirm(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        if !self.logout_confirm_open {
            return;
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.logout_confirm_open = false;
            return;
        }
        let screen = ctx.screen_rect();
        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        egui::Window::new("Xác nhận đăng xuất")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(
                (screen.width() - 24.0).clamp(260.0, 390.0),
                (screen.height() - 32.0).clamp(165.0, 220.0),
            ))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let acc_label = if self.user_name.trim().is_empty() {
                            "tài khoản hiện tại".to_string()
                        } else {
                            format!("tài khoản \"{}\"", self.user_name)
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("Bạn có chắc chắn muốn đăng xuất khỏi {acc_label}?"))
                                    .size(13.0)
                                    .color(pal.text_primary)
                                    .strong(),
                            )
                            .wrap(),
                        );
                        ui.add_space(6.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(
                                    "Phiên đăng nhập và lịch sử trò chuyện vẫn được lưu trong danh sách tài khoản trên thiết bị để bạn có thể đăng nhập lại chỉ với 1 cú nhấp mà không cần quét lại mã QR.",
                                )
                                .size(12.0)
                                .color(pal.text_secondary),
                            )
                            .wrap(),
                        );
                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_sized(
                                    [140.0, 32.0],
                                    egui::Button::new(
                                        RichText::new("Đăng xuất")
                                            .size(12.5)
                                            .color(pal.danger_text)
                                            .strong(),
                                    )
                                    .fill(pal.danger.linear_multiply(0.14))
                                    .stroke(Stroke::new(1.0_f32, pal.danger.linear_multiply(0.45)))
                                    .rounding(Rounding::same(7.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                confirm = true;
                            }
                            if ui
                                .add_sized(
                                    [105.0, 32.0],
                                    egui::Button::new(
                                        RichText::new("Hủy").size(12.5).color(pal.text_secondary),
                                    )
                                    .fill(pal.bg_input)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(7.0)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                cancel = true;
                            }
                        });
                    });
            });
        if confirm {
            self.logout_confirm_open = false;
            self.settings_modal_open = false;
            self.profile_menu_open = false;
            // Lưu note pending và snapshot tài khoản hiện tại trước khi xóa session gốc (#80, #130)
            // để màn hình đăng nhập có thể đăng nhập lại 1-click mà không cần quét lại QR.
            self.flush_group_note_pending();
            if !self.user_uin.is_empty() {
                let _ = crate::account_manager::save_current_account_snapshot(&self.user_uin);
            }
            self.is_logged_in = false;
            self.user_name.clear();
            self.user_uin.clear();
            self.threads.clear();
            self.selected_thread_index = 0;
            self.qr_texture = None;
            self.login_status_msg.clear();
            self.qr_status = "Đang xin mã QR mới…".into();
            self.status_msg = "Đã đăng xuất".into();
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::Logout);
                let _ = tx.send(WorkerCmd::RequestQr);
            }
        } else if cancel || !open {
            self.logout_confirm_open = false;
        }
    }

    pub(super) fn render_saved_accounts_on_login(&mut self, ui: &mut egui::Ui, pal: &ThemePalette) {
        let saved = crate::account_manager::list_saved_accounts(&self.user_uin);
        if saved.is_empty() {
            return;
        }

        ui.add_space(16.0);
        let mut switch_to_uin: Option<String> = None;
        let mut delete_uin: Option<String> = None;

        egui::Frame::none()
            .fill(pal.bg_elevated)
            .rounding(Rounding::same(14.0))
            .stroke(Stroke::new(1.0_f32, pal.border))
            .inner_margin(Margin::symmetric(20.0, 16.0))
            .show(ui, |ui| {
                ui.set_width(376.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.label(
                        RichText::new("Tài khoản đã lưu trên thiết bị")
                            .size(13.2)
                            .color(pal.text_primary)
                            .strong(),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("Chọn để đăng nhập nhanh không cần quét lại mã QR")
                            .size(11.5)
                            .color(pal.text_secondary),
                    );
                    ui.add_space(10.0);

                    for acc in &saved {
                        egui::Frame::none()
                            .fill(pal.bg_input)
                            .rounding(Rounding::same(10.0))
                            .stroke(Stroke::new(1.0_f32, pal.border))
                            .inner_margin(Margin::symmetric(10.0, 8.0))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let (av_r, _) =
                                        ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                                    let disp_name = &acc.display_name;
                                    let av_opt = acc
                                        .avatar
                                        .as_deref()
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty());
                                    paint_user_avatar(
                                        ui.painter(),
                                        av_r.center(),
                                        18.0,
                                        disp_name,
                                        false,
                                        av_opt,
                                        &self.sticker_textures,
                                        &mut self.loading_stickers,
                                    );
                                    ui.add_space(6.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(truncate_chars(disp_name, 22))
                                                .size(13.0)
                                                .color(pal.text_primary)
                                                .strong(),
                                        );
                                        ui.label(
                                            RichText::new(acc.subtitle())
                                                .size(11.0)
                                                .color(pal.text_muted),
                                        );
                                    });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let del_btn = egui::Button::new(
                                            RichText::new("🗑").size(12.0).color(pal.danger_text),
                                        )
                                        .fill(pal.soft_tint(pal.danger))
                                        .stroke(Stroke::new(0.8_f32, pal.soft_stroke(pal.danger)))
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(28.0, 28.0));
                                        if ui
                                            .add(del_btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Xóa tài khoản này khỏi thiết bị")
                                            .clicked()
                                        {
                                            delete_uin = Some(acc.uin.clone());
                                        }

                                        let login_btn = egui::Button::new(
                                            RichText::new("Đăng nhập")
                                                .size(12.0)
                                                .color(pal.primary_fg)
                                                .strong(),
                                        )
                                        .fill(pal.primary)
                                        .rounding(Rounding::same(6.0))
                                        .min_size(Vec2::new(82.0, 28.0));
                                        if ui
                                            .add(login_btn)
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text("Đăng nhập ngay bằng phiên đã lưu")
                                            .clicked()
                                        {
                                            switch_to_uin = Some(acc.uin.clone());
                                        }
                                    });
                                });
                            });
                        ui.add_space(6.0);
                    }
                });
            });

        if let Some(target_uin) = switch_to_uin {
            self.pending_add_account_uin = None;
            self.status_msg = "Đang khôi phục phiên đăng nhập đã lưu…".into();
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::SwitchAccount { target_uin });
            }
        }
        if let Some(uin) = delete_uin {
            match crate::account_manager::delete_saved_account(&uin) {
                Ok(()) => self.show_toast("Đã xóa tài khoản đã lưu khỏi thiết bị"),
                Err(e) => self.show_toast(format!("⚠️ {e}")),
            }
            self.refresh_saved_credentials_cache();
        }
    }

    pub(super) fn render_forward_dialog(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(ref fwd_msg) = self.forward_msg else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.forward_msg = None;
            self.forward_selected_ids.clear();
            self.forward_note.clear();
            self.forward_filter.clear();
            self.forward_category = None;
            return;
        }

        let is_photo_msg = fwd_msg.kind == crate::message_model::MessageKind::Photo
            || fwd_msg.text.trim().starts_with("[Hình ảnh]");
        let is_file_msg = fwd_msg.kind == crate::message_model::MessageKind::File
            || fwd_msg.text.trim().starts_with("[Tập tin]");
        let is_sticker_msg = fwd_msg.sticker_id.is_some()
            || fwd_msg.kind == crate::message_model::MessageKind::Sticker;
        let photo_tkey = if is_photo_msg {
            photo_primary_url(fwd_msg).map(crate::gui::thumb_cache_key)
        } else {
            None
        };
        let preview_title = if is_photo_msg {
            "Chia sẻ hình ảnh".to_string()
        } else if is_sticker_msg {
            "Chia sẻ nhãn dán".to_string()
        } else if is_file_msg {
            "Chia sẻ tập tin".to_string()
        } else {
            truncate_chars(fwd_msg.text.trim(), 72).into_owned()
        };
        let preview_sub = if is_photo_msg {
            fwd_msg
                .text
                .trim()
                .strip_prefix("[Hình ảnh]")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| truncate_chars(s, 64).into_owned())
        } else if is_file_msg {
            fwd_msg
                .text
                .trim()
                .strip_prefix("[Tập tin]")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| truncate_chars(s, 64).into_owned())
        } else {
            None
        };

        let q_trim = self.forward_filter.trim();
        let q_lower = q_trim.to_lowercase();
        let q_folded = fold_vn_search(q_trim);

        struct FwdCandidate {
            id: String,
            name: String,
            avatar: Option<String>,
            is_group: bool,
            is_cloud: bool,
            has_activity: bool,
            is_placeholder: bool,
            last_ts_ms: i64,
            cat_dot: Option<Color32>,
        }

        let mut candidates: Vec<FwdCandidate> = self
            .threads
            .iter()
            .filter_map(|t| {
                let hidden_locked = self.is_thread_hidden(&t.id, t.presentation.hidden)
                    && !self.unlocked_hidden_threads.contains(&t.id);
                if hidden_locked {
                    return None;
                }
                let is_cloud = t.name.contains("Cloud của tôi");
                let has_activity =
                    !t.messages.is_empty() || !t.preview.trim().is_empty() || is_cloud;
                let is_placeholder = crate::chat::is_placeholder_thread_name(&t.name, &t.id);
                if is_placeholder && !has_activity {
                    return None;
                }
                match self.forward_tab {
                    1 if !t.is_group => return None,
                    2 if t.is_group || is_cloud || t.presentation.is_oa == Some(true) => {
                        return None;
                    }
                    _ => {}
                }
                let label_opt = self.settings.thread_labels.get(&t.id).map(String::as_str);
                if let Some(ref cat) = self.forward_category {
                    if label_opt != Some(cat.as_str()) {
                        return None;
                    }
                }
                if !q_lower.is_empty()
                    && !matches_vn_query(&t.name, &q_lower, &q_folded)
                    && !t.id.to_lowercase().contains(&q_lower)
                {
                    return None;
                }
                let cat_dot = label_opt.map(|lbl| match lbl {
                    "Khách hàng" => Color32::from_rgb(239, 68, 68),
                    "Gia đình" => Color32::from_rgb(34, 197, 94),
                    "Công việc" => Color32::from_rgb(249, 115, 22),
                    "Bạn bè" => Color32::from_rgb(168, 85, 247),
                    "Trả lời sau" => Color32::from_rgb(234, 179, 8),
                    _ => Color32::from_rgb(59, 130, 246),
                });
                let last_ts_ms = t
                    .messages
                    .last()
                    .map(|m| normalize_ts_ms(m.ts))
                    .unwrap_or(0);
                Some(FwdCandidate {
                    id: t.id.clone(),
                    name: t.name.clone(),
                    avatar: t.avatar.clone(),
                    is_group: t.is_group,
                    is_cloud,
                    has_activity,
                    is_placeholder,
                    last_ts_ms,
                    cat_dot,
                })
            })
            .collect();

        candidates.sort_by(|a, b| {
            b.is_cloud
                .cmp(&a.is_cloud)
                .then_with(|| b.has_activity.cmp(&a.has_activity))
                .then_with(|| a.is_placeholder.cmp(&b.is_placeholder))
                .then_with(|| b.last_ts_ms.cmp(&a.last_ts_ms))
                .then_with(|| a.name.cmp(&b.name))
        });

        let screen = ctx.screen_rect();
        let mut close_modal = false;
        let mut submit_share = false;

        egui::Area::new(Id::new("forward_share_modal_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (bg_r, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    bg_r,
                    Rounding::ZERO,
                    Color32::from_black_alpha(if pal.is_dark { 170 } else { 115 }),
                );
                if bg_resp.clicked() {
                    close_modal = true;
                }
            });

        let win_w = (screen.width() - 24.0).clamp(320.0, 470.0);
        let win_h = (screen.height() - 32.0).clamp(400.0, 590.0);
        egui::Window::new("forward_share_modal_win")
            .order(egui::Order::Foreground)
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(win_w, win_h))
            .frame(
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(12.0))
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 14.0),
                        blur: 36.0,
                        spread: 4.0,
                        color: Color32::from_black_alpha(if pal.is_dark { 160 } else { 45 }),
                    })
                    .inner_margin(Margin::symmetric(18.0, 16.0)),
            )
            .show(ctx, |ui| {
                let inner_w = (win_w - 36.0).max(240.0);
                ui.set_min_width(inner_w);
                ui.set_max_width(inner_w);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Chia sẻ")
                            .size(16.0)
                            .color(pal.text_primary)
                            .strong(),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (cr, c_resp) =
                            ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                        if c_resp.hovered() {
                            ui.painter()
                                .rect_filled(cr, Rounding::same(6.0), pal.bg_hover);
                        }
                        draw_lucide_icon(
                            ui.painter(),
                            cr.center(),
                            lucide::X,
                            14.5,
                            if c_resp.hovered() {
                                pal.text_primary
                            } else {
                                pal.text_secondary
                            },
                        );
                        if c_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            close_modal = true;
                        }
                    });
                });
                ui.add_space(6.0);
                context_menu_divider(ui, pal);
                ui.add_space(6.0);

                egui::Frame::none()
                    .fill(pal.bg_input)
                    .stroke(Stroke::new(1.2_f32, pal.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(10.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_width((inner_w - 20.0).max(160.0));
                        ui.horizontal(|ui| {
                            let (sr, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                            draw_lucide_icon(
                                ui.painter(),
                                sr.center(),
                                lucide::SEARCH,
                                13.5,
                                pal.text_muted,
                            );
                            ui.add(
                                egui::TextEdit::singleline(&mut self.forward_filter)
                                    .frame(false)
                                    .desired_width((inner_w - 48.0).max(120.0))
                                    .hint_text("Tìm kiếm…"),
                            );
                        });
                    });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for (tab_idx, tab_lbl) in [
                        (0_u8, "Gần đây"),
                        (1_u8, "Nhóm trò chuyện"),
                        (2_u8, "Bạn bè"),
                    ] {
                        let active = self.forward_tab == tab_idx;
                        let txt_col = if active {
                            pal.primary
                        } else {
                            pal.text_secondary
                        };
                        let galley = ui.fonts(|f| {
                            f.layout_no_wrap(
                                tab_lbl.to_string(),
                                FontId::proportional(13.0),
                                txt_col,
                            )
                        });
                        let (tr, tresp) = ui.allocate_exact_size(
                            Vec2::new(galley.size().x + 4.0, 26.0),
                            Sense::click(),
                        );
                        ui.painter().text(
                            Pos2::new(tr.center().x, tr.top() + 10.0),
                            egui::Align2::CENTER_CENTER,
                            tab_lbl,
                            FontId::proportional(13.0),
                            if tresp.hovered() && !active {
                                pal.text_primary
                            } else {
                                txt_col
                            },
                        );
                        if active {
                            let bar = Rect::from_min_max(
                                Pos2::new(tr.left(), tr.bottom() - 2.5),
                                Pos2::new(tr.right(), tr.bottom()),
                            );
                            ui.painter()
                                .rect_filled(bar, Rounding::same(1.5), pal.primary);
                        }
                        if tresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.forward_tab = tab_idx;
                        }
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let sel_cat = self.forward_category.as_deref().unwrap_or("Phân loại");
                        egui::ComboBox::from_id_salt("forward_category_filter_combo")
                            .selected_text(sel_cat)
                            .width(116.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(self.forward_category.is_none(), "Tất cả")
                                    .clicked()
                                {
                                    self.forward_category = None;
                                }
                                for cat in [
                                    "Khách hàng",
                                    "Gia đình",
                                    "Công việc",
                                    "Bạn bè",
                                    "Trả lời sau",
                                    "Đồng nghiệp",
                                ] {
                                    let is_cur = self.forward_category.as_deref() == Some(cat);
                                    if ui.selectable_label(is_cur, cat).clicked() {
                                        self.forward_category = Some(cat.to_string());
                                    }
                                }
                            });
                    });
                });
                context_menu_divider(ui, pal);

                let list_h = (win_h - 292.0).max(130.0);
                egui::ScrollArea::vertical()
                    .id_salt("forward_share_candidates_scroll")
                    .max_height(list_h)
                    .min_scrolled_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(inner_w - 8.0);
                        if candidates.is_empty() {
                            ui.add_space((list_h * 0.32).max(20.0));
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Không tìm thấy người dùng hoặc nhóm phù hợp")
                                        .size(12.8)
                                        .color(pal.text_muted),
                                );
                            });
                        } else {
                            let row_w = (ui.available_width() - 4.0).max(200.0);
                            for c in &candidates {
                                let selected = self.forward_selected_ids.iter().any(|s| s == &c.id);
                                let (row_r, row_resp) =
                                    ui.allocate_exact_size(Vec2::new(row_w, 48.0), Sense::click());
                                if selected || row_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_r,
                                        Rounding::same(8.0),
                                        if selected {
                                            pal.bg_selected
                                        } else {
                                            pal.bg_hover
                                        },
                                    );
                                }

                                let cb_r = Rect::from_center_size(
                                    Pos2::new(row_r.left() + 14.0, row_r.center().y),
                                    Vec2::splat(17.0),
                                );
                                if selected {
                                    ui.painter().rect_filled(
                                        cb_r,
                                        Rounding::same(4.0),
                                        pal.primary,
                                    );
                                    draw_lucide_icon(
                                        ui.painter(),
                                        cb_r.center(),
                                        lucide::CHECK,
                                        11.0,
                                        pal.primary_fg,
                                    );
                                } else {
                                    ui.painter().rect_stroke(
                                        cb_r,
                                        Rounding::same(4.0),
                                        Stroke::new(1.2_f32, pal.border),
                                    );
                                }

                                let av_c = Pos2::new(row_r.left() + 48.0, row_r.center().y);
                                if c.is_cloud {
                                    ui.painter().circle_filled(av_c, 17.0, pal.primary);
                                    draw_lucide_icon(
                                        ui.painter(),
                                        av_c,
                                        lucide::FOLDER_OPEN,
                                        15.5,
                                        pal.primary_fg,
                                    );
                                } else {
                                    paint_user_avatar(
                                        ui.painter(),
                                        av_c,
                                        17.0,
                                        &c.name,
                                        c.is_group,
                                        c.avatar.as_deref(),
                                        &self.sticker_textures,
                                        &mut self.loading_stickers,
                                    );
                                }

                                let mut right_reserve = 12.0_f32;
                                if let Some(dot_col) = c.cat_dot {
                                    ui.painter().circle_filled(
                                        Pos2::new(row_r.right() - 12.0, row_r.center().y),
                                        4.5,
                                        dot_col,
                                    );
                                    right_reserve += 16.0;
                                }
                                if c.is_group {
                                    right_reserve += 42.0;
                                    ui.painter().text(
                                        Pos2::new(
                                            row_r.right() - right_reserve + 32.0,
                                            row_r.center().y,
                                        ),
                                        egui::Align2::RIGHT_CENTER,
                                        "Nhóm",
                                        FontId::proportional(11.0),
                                        pal.text_muted,
                                    );
                                }

                                let name_x = row_r.left() + 76.0;
                                let name_avail = (row_r.right() - name_x - right_reserve).max(40.0);
                                let name_font = FontId::proportional(13.5);
                                let disp_name = super::workspace::fit_text_to_width(
                                    ui, &c.name, &name_font, name_avail,
                                );
                                ui.painter().text(
                                    Pos2::new(name_x, row_r.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    disp_name,
                                    name_font,
                                    pal.text_primary,
                                );

                                if row_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    if let Some(pos) =
                                        self.forward_selected_ids.iter().position(|s| s == &c.id)
                                    {
                                        self.forward_selected_ids.remove(pos);
                                    } else {
                                        self.forward_selected_ids.push(c.id.clone());
                                    }
                                }
                            }
                        }
                    });

                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(settings_btn_fill_secondary(pal))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(8.0))
                    .inner_margin(Margin::symmetric(12.0, 9.0))
                    .show(ui, |ui| {
                        ui.set_min_width((inner_w - 24.0).max(160.0));
                        ui.horizontal(|ui| {
                            let (thumb_r, _) =
                                ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                            let rendered_thumb = photo_tkey
                                .as_ref()
                                .and_then(|k| self.sticker_textures.get(k))
                                .is_some_and(|tex| {
                                    ui.painter().image(
                                        tex.id(),
                                        thumb_r,
                                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                        Color32::WHITE,
                                    );
                                    true
                                });
                            if !rendered_thumb {
                                ui.painter().rect_filled(
                                    thumb_r,
                                    Rounding::same(6.0),
                                    pal.soft_tint(pal.primary),
                                );
                                let ic = if is_photo_msg {
                                    lucide::IMAGE
                                } else if is_sticker_msg {
                                    lucide::SMILE
                                } else if is_file_msg {
                                    lucide::FILE_TEXT
                                } else {
                                    lucide::FORWARD
                                };
                                draw_lucide_icon(
                                    ui.painter(),
                                    thumb_r.center(),
                                    ic,
                                    16.0,
                                    pal.primary_hover,
                                );
                            }
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.set_max_width((inner_w - 86.0).max(120.0));
                                ui.label(
                                    RichText::new(&preview_title)
                                        .size(13.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                if let Some(ref sub) = preview_sub {
                                    ui.label(
                                        RichText::new(sub).size(11.8).color(pal.text_secondary),
                                    );
                                }
                            });
                        });
                    });

                ui.add_space(8.0);
                ui.add_sized(
                    [inner_w, 34.0],
                    egui::TextEdit::singleline(&mut self.forward_note)
                        .vertical_align(Align::Center)
                        .hint_text("Nhập tin nhắn…"),
                );

                ui.add_space(8.0);
                context_menu_divider(ui, pal);
                ui.add_space(6.0);

                let sel_cnt = self.forward_selected_ids.len();
                let share_lbl = if sel_cnt > 0 {
                    format!("Chia sẻ ({sel_cnt})")
                } else {
                    "Chia sẻ".to_string()
                };
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(sel_cnt > 0, |ui| {
                            if settings_btn_primary(ui, share_lbl, pal).clicked() {
                                submit_share = true;
                            }
                        });
                        if settings_btn_secondary(ui, "Huỷ", pal).clicked() {
                            close_modal = true;
                        }
                    });
                });
            });

        if submit_share {
            let selected_targets: Vec<(String, bool, String)> = self
                .forward_selected_ids
                .iter()
                .filter_map(|sid| {
                    self.threads
                        .iter()
                        .find(|t| &t.id == sid)
                        .map(|t| (t.id.clone(), t.is_group, t.name.clone()))
                })
                .collect();
            let note_text = self.forward_note.trim().to_string();
            if let (Some(msg), Some(tx)) = (self.forward_msg.take(), WORKER_TX.get()) {
                let count = selected_targets.len();
                let single_name = selected_targets.first().map(|(_, _, n)| n.clone());
                for (target_id, target_is_group, target_name) in selected_targets {
                    let _ = tx.send(WorkerCmd::Forward {
                        target_id: target_id.clone(),
                        target_is_group,
                        msg: msg.clone(),
                        target_name,
                    });
                    if !note_text.is_empty() {
                        let _ = tx.send(WorkerCmd::SendMessage {
                            to_id: target_id,
                            text: note_text.clone(),
                            is_group: target_is_group,
                        });
                    }
                }
                let toast_txt = if count == 1 {
                    format!(
                        "Đang chuyển tiếp tới {}…",
                        single_name.unwrap_or_else(|| "hội thoại".to_string())
                    )
                } else {
                    format!("Đang chuyển tiếp tới {count} hội thoại…")
                };
                self.show_toast(toast_txt.clone());
                self.status_msg = toast_txt;
                self.forward_selected_ids.clear();
                self.forward_note.clear();
                self.forward_filter.clear();
                self.forward_category = None;
                ctx.request_repaint();
            }
        } else if close_modal {
            self.forward_msg = None;
            self.forward_selected_ids.clear();
            self.forward_note.clear();
            self.forward_filter.clear();
            self.forward_category = None;
        }
    }

    pub(super) fn render_mention_profile_sheet(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        let Some(sheet) = self.mention_profile_sheet.clone() else {
            return;
        };

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.mention_profile_sheet = None;
            return;
        }

        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("mention_profile_sheet_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (_, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(
                    screen,
                    Rounding::ZERO,
                    Color32::from_rgba_unmultiplied(0, 0, 0, 125),
                );
                if bg_resp.clicked() {
                    self.mention_profile_sheet = None;
                }
            });

        let mut close_sheet = false;
        let mut action_view_profile = false;
        let mut action_open_dm = false;
        let mut action_call_free = false;
        let mut action_insert_mention = false;
        let card_w = 312.0_f32.min((screen.width() - 32.0).max(240.0));
        let is_self_account = !sheet.uid.is_empty() && sheet.uid == self.user_uin;
        let can_view_profile = !sheet.uid.is_empty();
        let can_dm_or_call = !sheet.uid.is_empty() && !is_self_account;
        let can_tag = sheet.is_group_context && !sheet.name.is_empty();

        let sheet_shadow = egui::epaint::Shadow {
            offset: Vec2::new(0.0, 12.0),
            blur: 32.0,
            spread: 2.0,
            color: Color32::from_black_alpha(if pal.is_dark { 150 } else { 42 }),
        };

        egui::Area::new(Id::new("mention_profile_sheet_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(card_w);
                ui.spacing_mut().item_spacing = Vec2::ZERO;

                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(16.0))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .shadow(sheet_shadow)
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        ui.set_width(card_w);
                        ui.vertical_centered(|ui| {
                            ui.add_space(18.0);
                            let (av_rect, _) =
                                ui.allocate_exact_size(Vec2::splat(60.0), Sense::hover());
                            paint_user_avatar(
                                ui.painter(),
                                av_rect.center(),
                                28.0,
                                &sheet.name,
                                false,
                                sheet.avatar.as_deref(),
                                &self.sticker_textures,
                                &mut self.loading_stickers,
                            );
                            if matches!(sheet.role_kind.as_str(), "creator" | "admin") {
                                let badge_c = av_rect.center() + Vec2::new(19.0, 19.0);
                                let badge_col = if sheet.role_kind == "creator" {
                                    Color32::from_rgb(245, 158, 11)
                                } else {
                                    Color32::from_rgb(148, 163, 184)
                                };
                                ui.painter().circle_filled(badge_c, 10.0, pal.bg_elevated);
                                ui.painter().circle_filled(
                                    badge_c,
                                    8.5,
                                    Color32::from_rgb(71, 85, 105),
                                );
                                draw_lucide_icon(
                                    ui.painter(),
                                    badge_c,
                                    lucide::SHIELD_CHECK,
                                    9.5,
                                    badge_col,
                                );
                            }
                            ui.add_space(10.0);
                            ui.label(
                                RichText::new(&sheet.name)
                                    .size(16.5)
                                    .color(pal.text_primary)
                                    .strong(),
                            );
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(&sheet.role_label)
                                    .size(12.5)
                                    .color(pal.text_secondary),
                            );
                            ui.add_space(16.0);
                        });

                        let mut draw_row = |label: &str| -> bool {
                            let (r, resp) =
                                ui.allocate_exact_size(Vec2::new(card_w, 44.0), Sense::click());
                            ui.painter().line_segment(
                                [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
                                Stroke::new(1.0_f32, pal.border),
                            );
                            if resp.hovered() {
                                ui.painter().rect_filled(r, Rounding::ZERO, pal.bg_hover);
                            }
                            ui.painter().text(
                                r.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                FontId::proportional(14.5),
                                pal.link_text,
                            );
                            resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
                        };

                        if can_view_profile && draw_row("Xem trang cá nhân") {
                            action_view_profile = true;
                        }
                        if can_dm_or_call && draw_row("Nhắn tin riêng") {
                            action_open_dm = true;
                        }
                        if can_dm_or_call && draw_row("Gọi Zalo miễn phí") {
                            action_call_free = true;
                        }
                        if can_tag && draw_row("Nhắc tên trong nhóm") {
                            action_insert_mention = true;
                        }
                    });

                ui.add_space(8.0);
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(14.0))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .shadow(sheet_shadow)
                    .inner_margin(Margin::ZERO)
                    .show(ui, |ui| {
                        let (r, resp) =
                            ui.allocate_exact_size(Vec2::new(card_w, 44.0), Sense::click());
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(r, Rounding::same(14.0), pal.bg_hover);
                        }
                        ui.painter().text(
                            r.center(),
                            egui::Align2::CENTER_CENTER,
                            "Hủy",
                            FontId::proportional(14.5),
                            pal.primary,
                        );
                        if resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            close_sheet = true;
                        }
                    });
            });

        if action_view_profile {
            let uid = sheet.uid.clone();
            self.feed_modal_open = true;
            self.feed_modal_tab = FeedModalTab::Profile;
            self.feed_target_uid = uid.clone();
            self.feed_loading_profile = true;
            self.feed_profile_error = None;
            self.trigger_feed_timeline_load();
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::FetchSocialProfile { target_uid: uid });
            }
            close_sheet = true;
        } else if action_open_dm {
            let uid = sheet.uid.clone();
            if let Some(idx) = self.threads.iter().position(|t| t.id == uid && !t.is_group) {
                self.selected_thread_index = idx;
            } else {
                self.threads.insert(
                    0,
                    Thread {
                        presentation: Default::default(),
                        unread: Default::default(),
                        id: uid,
                        name: sheet.name.clone(),
                        preview: "Bắt đầu cuộc trò chuyện".to_string(),
                        time: crate::ui::clock(),
                        avatar: sheet.avatar.clone(),
                        is_group: false,
                        messages: Vec::new(),
                        vanish: None,
                    },
                );
                self.selected_thread_index = 0;
                self.persist_threads_async();
            }
            self.show_toast(format!("Đã mở cuộc trò chuyện với {}", sheet.name));
            close_sheet = true;
        } else if action_call_free {
            self.start_outgoing_call(
                sheet.uid.clone(),
                sheet.name.clone(),
                false,
                false,
                "Đang kết nối cuộc gọi thoại…".into(),
            );
            close_sheet = true;
        } else if action_insert_mention {
            let tag = format!("@{} ", sheet.name);
            if !self.input_message.contains(&format!("@{}", sheet.name)) {
                if !self.input_message.is_empty() && !self.input_message.ends_with(' ') {
                    self.input_message.push(' ');
                }
                self.input_message.push_str(&tag);
            }
            self.composer_focus_pending = true;
            close_sheet = true;
        }

        if close_sheet {
            self.mention_profile_sheet = None;
            ctx.request_repaint();
        }
    }
}

/// Extract up to 6 concise changelog bullet lines from a GitHub Release body,
/// skipping images (`![...]`), tables (`|...|`), code blocks (` ``` `), and OS install instructions.
pub(super) fn extract_concise_changelog(markdown: &str) -> Vec<String> {
    let mut bullets: Vec<String> = Vec::new();
    let mut in_code = false;
    let mut in_install_section = false;

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            let h_low = trimmed.to_lowercase();
            in_install_section = h_low.contains("bản cài đặt")
                || h_low.contains("hướng dẫn cài")
                || h_low.contains("installation");
            continue;
        }
        if in_install_section {
            continue;
        }
        if let Some(b) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            let b_clean = b.trim();
            let b_low = b_clean.to_lowercase();
            if b_clean.is_empty()
                || b_low.starts_with("bộ cài đặt:")
                || b_low.starts_with("bản chạy ngay")
                || b_low.contains("sudo apt")
                || b_low.contains("sudo dnf")
                || b_low.contains(".deb")
                || b_low.contains(".rpm")
                || b_low.contains(".dmg")
                || b_low.contains(".appimage")
            {
                continue;
            }
            bullets.push(b_clean.to_string());
        }
    }
    bullets
}

/// Render a single bullet item containing `**bold**`, `` `code` ``, and `[label](url)` links
/// into one unified wrapped `LayoutJob` so the bullet `• ` and text never collide or clip.
pub(super) fn render_markdown_bullet_line(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    bullet_color: Color32,
    base_color: Color32,
    pal: &ThemePalette,
) -> Option<String> {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        "•  ",
        0.0,
        egui::TextFormat {
            font_id: FontId::proportional(size + 0.5),
            color: bullet_color,
            ..Default::default()
        },
    );
    let first_link = append_markdown_inline_to_job(&mut job, text, size, base_color, pal);
    if let Some(url) = first_link {
        let resp = ui.add(egui::Label::new(job).wrap().sense(Sense::click()));
        if resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(&url)
            .clicked()
        {
            if let Err(e) = open_external_url(&url) {
                return Some(e);
            }
        }
        None
    } else {
        ui.add(egui::Label::new(job).wrap());
        None
    }
}

pub(super) fn find_next_markdown_link(s: &str) -> Option<(usize, usize, usize)> {
    let mut search_from = 0;
    while let Some(rel_lb) = s[search_from..].find('[') {
        let lb = search_from + rel_lb;
        let after_lb = &s[lb + 1..];
        if let Some(rb) = after_lb.find("](") {
            let label_part = &after_lb[..rb];
            if !label_part.contains('[') && !label_part.contains('\n') {
                let after_rb = &after_lb[rb + 2..];
                if let Some(rp) = after_rb.find(')') {
                    let url_part = &after_rb[..rp];
                    if !url_part.contains(' ') && !url_part.contains('\n') {
                        return Some((lb, lb + 1 + rb, lb + 1 + rb + 2 + rp));
                    }
                }
            }
        }
        search_from = lb + 1;
    }
    None
}

pub(super) fn append_markdown_inline_to_job(
    job: &mut egui::text::LayoutJob,
    text: &str,
    size: f32,
    base_color: Color32,
    pal: &ThemePalette,
) -> Option<String> {
    let mut first_link: Option<String> = None;
    let mut rest = text;

    while !rest.is_empty() {
        let next_bold = rest.find("**");
        let next_code = rest.find('`');
        let next_link = find_next_markdown_link(rest);

        let min_pos = [next_bold, next_code, next_link.map(|(lb, _, _)| lb)]
            .into_iter()
            .flatten()
            .min();

        let Some(pos) = min_pos else {
            job.append(
                rest,
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color: base_color,
                    ..Default::default()
                },
            );
            break;
        };

        if pos > 0 {
            job.append(
                &rest[..pos],
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color: base_color,
                    ..Default::default()
                },
            );
            rest = &rest[pos..];
            continue;
        }

        if let Some((0, rb_idx, rp_idx)) = next_link {
            let label = &rest[1..rb_idx];
            let url = &rest[rb_idx + 2..rp_idx];
            if first_link.is_none() && (url.starts_with("http://") || url.starts_with("https://")) {
                first_link = Some(url.to_string());
            }
            let clean_lbl = label.trim_matches('*').trim_matches('`');
            job.append(
                clean_lbl,
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color: pal.primary_hover,
                    underline: Stroke::new(1.0_f32, pal.primary_hover),
                    ..Default::default()
                },
            );
            rest = &rest[rp_idx + 1..];
            continue;
        }

        if rest.starts_with("**") {
            let after = &rest[2..];
            if let Some(end_b) = after.find("**") {
                let bold_txt = &after[..end_b];
                let clean_bold = extract_markdown_links_inline(bold_txt);
                job.append(
                    &clean_bold,
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::proportional(size + 0.3),
                        color: pal.text_primary,
                        ..Default::default()
                    },
                );
                rest = &after[end_b + 2..];
                continue;
            }
        }

        if rest.starts_with('`') {
            let after = &rest[1..];
            if let Some(end_c) = after.find('`') {
                let code_txt = &after[..end_c];
                job.append(
                    code_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::monospace((size - 0.6).max(10.5)),
                        color: pal.primary_hover,
                        background: pal.bg_input,
                        ..Default::default()
                    },
                );
                rest = &after[end_c + 1..];
                continue;
            }
        }

        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            let mut buf = [0u8; 4];
            job.append(
                ch.encode_utf8(&mut buf),
                0.0,
                egui::TextFormat {
                    font_id: FontId::proportional(size),
                    color: base_color,
                    ..Default::default()
                },
            );
            rest = chars.as_str();
        } else {
            break;
        }
    }

    first_link
}

/// Collapse `[label](url)` inside a bold segment into `label` so raw URLs never leak.
pub(super) fn extract_markdown_links_inline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while !rest.is_empty() {
        if let Some((lb, rb, rp)) = find_next_markdown_link(rest) {
            out.push_str(&rest[..lb]);
            out.push_str(&rest[lb + 1..rb]);
            rest = &rest[rp + 1..];
        } else {
            out.push_str(rest);
            break;
        }
    }
    out
}
