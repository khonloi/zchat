use super::*;

impl crate::gui::ZaloGuiApp {
    pub(in crate::gui) fn render_doc_viewer_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let Some((msg_id, file_name, text)) = self.doc_viewer.clone() else {
            return;
        };
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.doc_viewer = None;
            return;
        }
        let ext = file_name
            .rsplit('.')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let is_sheet = crate::doc_preview::is_spreadsheet_ext(&ext);
        let search_id = egui::Id::new("doc_viewer_search").with(&msg_id);
        let sheet_id = egui::Id::new("doc_viewer_sheet").with(&msg_id);
        let mut query = ctx
            .data(|d| d.get_temp::<String>(search_id))
            .unwrap_or_default();
        let mut active_sheet = ctx.data(|d| d.get_temp::<usize>(sheet_id)).unwrap_or(0);

        let sheets = is_sheet.then(|| crate::doc_preview::parse_sheets_from_text(&text, &ext));
        if let Some(ref s) = sheets {
            active_sheet = active_sheet.min(s.len().saturating_sub(1));
        }

        let mut open = true;
        let mut close = false;
        let title = format!("📄 {}", truncate_chars(&file_name, 52));
        egui::Window::new(title)
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width((ctx.screen_rect().width() * 0.72).clamp(420.0, 780.0))
            .default_height((ctx.screen_rect().height() * 0.76).clamp(340.0, 680.0))
            .frame(
                egui::Frame::window(&ctx.style())
                    .fill(pal.bg_elevated)
                    .rounding(Rounding::same(14.0))
                    .stroke(Stroke::new(1.2_f32, pal.primary))
                    .inner_margin(Margin::symmetric(16.0, 12.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let meta = if let Some(ref s) = sheets {
                        let rows = s.get(active_sheet).map(|sh| sh.rows.len()).unwrap_or(0);
                        format!(
                            "{} sheet · {} dòng · {} ký tự",
                            s.len(),
                            rows,
                            text.chars().count()
                        )
                    } else {
                        format!(
                            "{} dòng · {} ký tự",
                            text.lines().count(),
                            text.chars().count()
                        )
                    };
                    ui.label(RichText::new(meta).size(11.5).color(pal.text_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Sao chép").size(12.5).color(pal.primary),
                                )
                                .min_size(Vec2::new(88.0, 28.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            ui.ctx().copy_text(text.clone());
                            self.show_toast("Đã sao chép nội dung xem trước.");
                        }
                        if !query.is_empty()
                            && ui
                                .add(egui::Button::new(
                                    RichText::new("✕").size(11.5).color(pal.text_muted),
                                ))
                                .on_hover_text("Xoá tìm kiếm")
                                .clicked()
                        {
                            query.clear();
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut query)
                                .hint_text("🔍 Tìm trong tài liệu…")
                                .desired_width(185.0),
                        );
                    });
                });

                if let Some(ref s) = sheets {
                    if s.len() > 1 {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for (idx, sheet) in s.iter().enumerate() {
                                let selected = idx == active_sheet;
                                if ui
                                    .selectable_label(
                                        selected,
                                        RichText::new(&sheet.name).size(12.0).color(if selected {
                                            pal.primary
                                        } else {
                                            pal.text_secondary
                                        }),
                                    )
                                    .clicked()
                                {
                                    active_sheet = idx;
                                }
                            }
                        });
                    }
                }

                ui.add_space(6.0);
                let body_max_h = (ui.available_height() - 42.0).max(160.0);
                let q_lower = query.trim().to_ascii_lowercase();

                if let Some(ref s) = sheets {
                    if let Some(sheet) = s.get(active_sheet) {
                        let col_count = sheet
                            .rows
                            .iter()
                            .map(|r| r.len())
                            .max()
                            .unwrap_or(0)
                            .min(crate::doc_preview::MAX_SHEET_COLS);
                        let matched: Vec<(usize, &Vec<String>)> = sheet
                            .rows
                            .iter()
                            .enumerate()
                            .filter(|(_, row)| {
                                q_lower.is_empty()
                                    || row
                                        .iter()
                                        .any(|c| c.to_ascii_lowercase().contains(&q_lower))
                            })
                            .collect();

                        egui::ScrollArea::both()
                            .max_height(body_max_h)
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                if matched.is_empty() {
                                    ui.label(
                                        RichText::new("Không có dòng nào khớp từ khoá.")
                                            .size(12.5)
                                            .color(pal.text_muted),
                                    );
                                    return;
                                }
                                egui::Grid::new(("doc_sheet_grid", &msg_id, active_sheet))
                                    .striped(true)
                                    .spacing([12.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("#")
                                                .size(11.5)
                                                .strong()
                                                .color(pal.text_muted),
                                        );
                                        for col in 0..col_count {
                                            ui.label(
                                                RichText::new(Self::excel_col_label(col))
                                                    .size(11.5)
                                                    .strong()
                                                    .color(pal.primary),
                                            );
                                        }
                                        ui.end_row();

                                        for (row_idx, row) in matched {
                                            ui.label(
                                                RichText::new((row_idx + 1).to_string())
                                                    .size(11.5)
                                                    .color(pal.text_muted),
                                            );
                                            for col in 0..col_count {
                                                let cell =
                                                    row.get(col).map(String::as_str).unwrap_or("");
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(cell)
                                                            .size(12.5)
                                                            .color(pal.text_primary),
                                                    )
                                                    .selectable(true),
                                                );
                                            }
                                            ui.end_row();
                                        }
                                    });
                            });
                    } else {
                        ui.label(
                            RichText::new("Bảng tính không có dữ liệu.")
                                .size(12.5)
                                .color(pal.text_muted),
                        );
                    }
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(body_max_h)
                        .auto_shrink([false; 2])
                        .show(ui, |ui| {
                            if q_lower.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&text).size(13.0).color(pal.text_primary),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                            } else {
                                let matches: Vec<(usize, &str)> = text
                                    .lines()
                                    .enumerate()
                                    .filter(|(_, line)| {
                                        line.to_ascii_lowercase().contains(&q_lower)
                                    })
                                    .collect();
                                ui.label(
                                    RichText::new(format!("Tìm thấy {} dòng khớp:", matches.len()))
                                        .size(11.5)
                                        .color(pal.primary),
                                );
                                ui.add_space(4.0);
                                for (idx, line) in matches {
                                    ui.horizontal_top(|ui| {
                                        ui.label(
                                            RichText::new(format!("L{}", idx + 1))
                                                .size(11.5)
                                                .monospace()
                                                .color(pal.text_muted),
                                        );
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(line)
                                                    .size(13.0)
                                                    .color(pal.text_primary),
                                            )
                                            .wrap()
                                            .selectable(true),
                                        );
                                    });
                                }
                            }
                        });
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Đóng").size(12.5).color(pal.text_secondary),
                                )
                                .min_size(Vec2::new(92.0, 30.0)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
            });

        ctx.data_mut(|d| {
            d.insert_temp(search_id, query);
            d.insert_temp(sheet_id, active_sheet);
        });
        if !open || close {
            self.doc_viewer = None;
        }
    }

    fn excel_col_label(mut idx: usize) -> String {
        let mut out = Vec::new();
        loop {
            out.push((b'A' + (idx % 26) as u8) as char);
            if idx < 26 {
                break;
            }
            idx = idx / 26 - 1;
        }
        out.into_iter().rev().collect()
    }

    pub(in crate::gui) fn render_image_viewer_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let Some(mut viewer) = self.image_viewer.clone() else {
            return;
        };

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if let Some(ref hk) = viewer.hd_tex_key {
                self.sticker_textures.remove(hk);
                self.texture_lru.remove(hk);
            }
            self.image_viewer = None;
            return;
        }

        // First frame: collect the conversation's photos so the user can browse them.
        if viewer.gallery.is_empty() {
            let gallery = self.build_photo_gallery();
            match gallery.iter().position(|g| g.tex_key == viewer.tex_key) {
                Some(i) => {
                    viewer.gallery = gallery;
                    viewer.gallery_index = i;
                    self.prefetch_gallery_neighbours(&viewer);
                }
                // Opened from elsewhere (feed, media drawer…): browse just this photo.
                None => {
                    viewer.gallery = vec![GalleryPhoto {
                        tex_key: viewer.tex_key.clone(),
                        thumb_url: String::new(),
                        full_url: viewer.full_url.clone(),
                        title: viewer.title.clone(),
                        sender: viewer.sender.clone(),
                        time: viewer.time.clone(),
                    }];
                    viewer.gallery_index = 0;
                }
            }
        }
        let gallery_len = viewer.gallery.len();
        let mut go_to: Option<usize> = None;
        if gallery_len > 1 {
            let (left, right) = ctx.input(|i| {
                (
                    i.key_pressed(Key::ArrowLeft),
                    i.key_pressed(Key::ArrowRight),
                )
            });
            if left && viewer.gallery_index > 0 {
                go_to = Some(viewer.gallery_index - 1);
            } else if right && viewer.gallery_index + 1 < gallery_len {
                go_to = Some(viewer.gallery_index + 1);
            }
        }
        // Thumbnail strip: up to 11 photos centred on the current one.
        let strip: Vec<(usize, Option<egui::TextureHandle>)> = if gallery_len > 1 {
            let half = 5usize;
            let start = viewer
                .gallery_index
                .saturating_sub(half)
                .min(gallery_len.saturating_sub(half * 2 + 1));
            let end = (start + half * 2 + 1).min(gallery_len);
            (start..end)
                .map(|i| {
                    (
                        i,
                        self.sticker_textures
                            .get(&viewer.gallery[i].tex_key)
                            .cloned(),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let strip_missing: Vec<(String, String)> = strip
            .iter()
            .filter(|(_, t)| t.is_none())
            .map(|(i, _)| &viewer.gallery[*i])
            .filter(|g| !g.thumb_url.is_empty())
            .map(|g| (g.tex_key.clone(), g.thumb_url.clone()))
            .collect();
        for (key, url) in strip_missing {
            self.request_sticker_image(key, url);
        }

        let screen_rect = ctx.screen_rect();
        // Start below the 32px custom frameless title bar so window controls stay accessible
        let viewer_top = (screen_rect.top() + 32.0).min(screen_rect.bottom());
        let toolbar_h = 46.0_f32;
        let toolbar_rect = Rect::from_min_max(
            Pos2::new(screen_rect.left(), viewer_top),
            Pos2::new(
                screen_rect.right(),
                (viewer_top + toolbar_h).min(screen_rect.bottom()),
            ),
        );
        let stage_area_rect = Rect::from_min_max(
            Pos2::new(screen_rect.left(), toolbar_rect.bottom()),
            screen_rect.max,
        );
        let mut should_close = false;

        let active_tex = if let Some(tex) = viewer
            .hd_tex_key
            .as_ref()
            .and_then(|hk| self.sticker_textures.get(hk).map(|t| (hk.as_str(), t)))
        {
            crate::gui::mark_texture_used(tex.0);
            Some(tex.1.clone())
        } else if let Some(tex) = self.sticker_textures.get(&viewer.tex_key) {
            crate::gui::mark_texture_used(&viewer.tex_key);
            Some(tex.clone())
        } else {
            None
        };

        let max_stage_w = (stage_area_rect.width() - 48.0).max(160.0);
        let max_stage_h = (stage_area_rect.height() - 36.0).max(120.0);

        let (base_w, base_h, natural_dims) = if let Some(ref tex) = active_tex {
            let [tw, th] = tex.size();
            let tw_f = (tw.max(1)) as f32;
            let th_f = (th.max(1)) as f32;
            let fit_scale = (max_stage_w / tw_f).min(max_stage_h / th_f).min(1.5);
            (tw_f * fit_scale, th_f * fit_scale, Some((tw, th)))
        } else {
            (340.0_f32.min(max_stage_w), 220.0_f32.min(max_stage_h), None)
        };

        // Mouse-wheel zoom (zooms smoothly around cursor without clamping disp_w/disp_h to max_stage)
        let scroll_y = ctx.input(|i| {
            if i.raw_scroll_delta.y.abs() > 0.1 {
                i.raw_scroll_delta.y
            } else {
                i.smooth_scroll_delta.y
            }
        });
        if scroll_y.abs() > 0.1 {
            let old_zoom = viewer.zoom;
            let factor = if scroll_y > 0.0 { 1.15 } else { 1.0 / 1.15 };
            let new_zoom = (old_zoom * factor).clamp(0.25, 8.0);
            if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
                if stage_area_rect.contains(ptr) {
                    let rel = ptr - (stage_area_rect.center() + viewer.pan);
                    viewer.pan -= rel * (new_zoom / old_zoom - 1.0);
                }
            }
            viewer.zoom = new_zoom;
        }

        let disp_w = (base_w * viewer.zoom).max(48.0);
        let disp_h = (base_h * viewer.zoom).max(48.0);

        // Clamp pan so the image stays centered when <= stage size, and pans within bounds when enlarged
        let max_pan_x = ((disp_w - stage_area_rect.width() + 40.0) * 0.5).max(0.0);
        let max_pan_y = ((disp_h - stage_area_rect.height() + 40.0) * 0.5).max(0.0);
        viewer.pan.x = viewer.pan.x.clamp(-max_pan_x, max_pan_x);
        viewer.pan.y = viewer.pan.y.clamp(-max_pan_y, max_pan_y);

        // 1. Unified Clipped Stage Canvas (never uses a floating Area at img_pos so it NEVER shifts left!)
        egui::Area::new(Id::new("image_viewer_backdrop"))
            .order(egui::Order::Foreground)
            .constrain(false)
            .fixed_pos(stage_area_rect.min)
            .show(ctx, |ui| {
                let (bg_rect, bg_resp) =
                    ui.allocate_exact_size(stage_area_rect.size(), Sense::click_and_drag());
                let painter = ui.painter().with_clip_rect(bg_rect);
                let bg_col = if pal.is_dark {
                    Color32::from_rgba_unmultiplied(24, 26, 31, 244)
                } else {
                    Color32::from_rgba_unmultiplied(24, 28, 36, 228)
                };
                painter.rect_filled(bg_rect, Rounding::ZERO, bg_col);

                let img_center = bg_rect.center() + viewer.pan;
                let img_rect = Rect::from_center_size(img_center, Vec2::new(disp_w, disp_h));

                if let Some(ref tex) = active_tex {
                    painter.image(
                        tex.id(),
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.rect_stroke(img_rect, Rounding::ZERO, Stroke::new(1.0_f32, pal.border));

                    if bg_resp.dragged_by(egui::PointerButton::Primary) {
                        viewer.pan += bg_resp.drag_delta();
                        viewer.pan.x = viewer.pan.x.clamp(-max_pan_x, max_pan_x);
                        viewer.pan.y = viewer.pan.y.clamp(-max_pan_y, max_pan_y);
                        ctx.set_cursor_icon(CursorIcon::Grabbing);
                    } else if let Some(ptr) = bg_resp.hover_pos() {
                        if img_rect.contains(ptr) && (max_pan_x > 1.0 || max_pan_y > 1.0) {
                            ctx.set_cursor_icon(CursorIcon::Grab);
                        }
                    }

                    if bg_resp.double_clicked() {
                        if (viewer.zoom - 1.0).abs() < 0.05 {
                            viewer.zoom = 2.0;
                        } else {
                            viewer.zoom = 1.0;
                            viewer.pan = Vec2::ZERO;
                        }
                    } else if bg_resp.clicked() {
                        let ptr = bg_resp
                            .interact_pointer_pos()
                            .or_else(|| ctx.input(|i| i.pointer.latest_pos()));
                        if ptr.map(|p| !img_rect.contains(p)).unwrap_or(false) {
                            should_close = true;
                        }
                    }
                } else {
                    painter.rect_filled(img_rect, Rounding::same(8.0), pal.bg_elevated);
                    painter.rect_stroke(
                        img_rect,
                        Rounding::same(8.0),
                        Stroke::new(1.0_f32, pal.border),
                    );
                    painter.text(
                        img_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Đang tải hình ảnh…",
                        FontId::proportional(13.0),
                        pal.text_primary,
                    );
                    if bg_resp.clicked() {
                        should_close = true;
                    }
                }

                // Floating close button (top-right of the stage), always visible.
                let close_r = Rect::from_center_size(
                    Pos2::new(bg_rect.right() - 30.0, bg_rect.top() + 30.0),
                    Vec2::splat(36.0),
                );
                let close_resp = ui
                    .interact(close_r, Id::new("img_viewer_float_close"), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Đóng (Esc)");
                painter.circle_filled(
                    close_r.center(),
                    18.0,
                    Color32::from_black_alpha(if close_resp.hovered() { 200 } else { 130 }),
                );
                draw_lucide_icon(&painter, close_r.center(), lucide::X, 16.0, Color32::WHITE);
                if close_resp.clicked() {
                    should_close = true;
                }

                if gallery_len > 1 {
                    // Counter pill (top centre).
                    let counter = format!("{} / {}", viewer.gallery_index + 1, gallery_len);
                    let pill = Rect::from_center_size(
                        Pos2::new(bg_rect.center().x, bg_rect.top() + 26.0),
                        Vec2::new(72.0, 26.0),
                    );
                    painter.rect_filled(pill, Rounding::same(13.0), Color32::from_black_alpha(150));
                    painter.text(
                        pill.center(),
                        egui::Align2::CENTER_CENTER,
                        counter,
                        FontId::proportional(12.5),
                        Color32::WHITE,
                    );

                    // Prev / next arrows (vertically centred on the stage).
                    let strip_h = 72.0;
                    let mid_y = (bg_rect.top() + bg_rect.bottom() - strip_h) * 0.5;
                    for (dir, x, icon, tip) in [
                        (
                            -1i32,
                            bg_rect.left() + 40.0,
                            lucide::CHEVRON_LEFT,
                            "Ảnh trước (←)",
                        ),
                        (
                            1i32,
                            bg_rect.right() - 40.0,
                            lucide::CHEVRON_RIGHT,
                            "Ảnh sau (→)",
                        ),
                    ] {
                        let target = viewer.gallery_index as i64 + dir as i64;
                        if target < 0 || target >= gallery_len as i64 {
                            continue;
                        }
                        let r = Rect::from_center_size(Pos2::new(x, mid_y), Vec2::splat(46.0));
                        let resp = ui
                            .interact(r, Id::new(("img_viewer_nav", dir)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tip);
                        painter.circle_filled(
                            r.center(),
                            23.0,
                            Color32::from_black_alpha(if resp.hovered() { 200 } else { 120 }),
                        );
                        draw_lucide_icon(&painter, r.center(), icon, 22.0, Color32::WHITE);
                        if resp.clicked() {
                            go_to = Some(target as usize);
                        }
                    }

                    // Thumbnail strip (bottom centre).
                    let cell = 52.0_f32;
                    let gap = 6.0_f32;
                    let total_w = strip.len() as f32 * (cell + gap) - gap;
                    let strip_rect = Rect::from_center_size(
                        Pos2::new(bg_rect.center().x, bg_rect.bottom() - strip_h * 0.5),
                        Vec2::new(total_w + 16.0, cell + 12.0),
                    );
                    painter.rect_filled(
                        strip_rect,
                        Rounding::same(10.0),
                        Color32::from_black_alpha(140),
                    );
                    let mut x = strip_rect.left() + 8.0;
                    for (i, tex) in &strip {
                        let r = Rect::from_min_size(
                            Pos2::new(x, strip_rect.top() + 6.0),
                            Vec2::splat(cell),
                        );
                        x += cell + gap;
                        let resp = ui
                            .interact(r, Id::new(("img_viewer_thumb", *i)), Sense::click())
                            .on_hover_cursor(CursorIcon::PointingHand);
                        match tex {
                            Some(t) => {
                                // Centre-crop to a square.
                                let [tw, th] = t.size();
                                let (tw, th) = (tw.max(1) as f32, th.max(1) as f32);
                                let uv = if tw > th {
                                    let d = (1.0 - th / tw) * 0.5;
                                    Rect::from_min_max(Pos2::new(d, 0.0), Pos2::new(1.0 - d, 1.0))
                                } else {
                                    let d = (1.0 - tw / th) * 0.5;
                                    Rect::from_min_max(Pos2::new(0.0, d), Pos2::new(1.0, 1.0 - d))
                                };
                                painter.image(t.id(), r, uv, Color32::WHITE);
                            }
                            None => {
                                painter.rect_filled(r, Rounding::same(4.0), pal.bg_elevated);
                            }
                        }
                        let current = *i == viewer.gallery_index;
                        painter.rect_stroke(
                            r,
                            Rounding::same(4.0),
                            if current {
                                Stroke::new(2.5_f32, pal.primary)
                            } else if resp.hovered() {
                                Stroke::new(1.5_f32, Color32::WHITE)
                            } else {
                                Stroke::new(1.0_f32, Color32::from_white_alpha(40))
                            },
                        );
                        if !current {
                            painter.rect_filled(
                                r,
                                Rounding::same(4.0),
                                Color32::from_black_alpha(70),
                            );
                        }
                        if resp.clicked() && !current {
                            go_to = Some(*i);
                        }
                    }
                }
            });
        // 3. Clean Unified Top Toolbar Bar (docked under custom title bar, matching Atom One Dark pal.bg_sidebar)
        let clean_title = {
            let mut t = viewer.title.trim().trim_start_matches(lucide::IMAGE).trim();
            if let Some(paren_idx) = t.rfind(" (") {
                if t[paren_idx..].contains('×')
                    || t[paren_idx..].contains("KB")
                    || t[paren_idx..].contains("MB")
                {
                    t = t[..paren_idx].trim();
                }
            }
            if t.is_empty() {
                "Hình ảnh đính kèm"
            } else {
                t
            }
        };

        egui::Area::new(Id::new("image_viewer_top_bar"))
            .order(egui::Order::Tooltip)
            .fixed_pos(toolbar_rect.min)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_sidebar)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .inner_margin(Margin::symmetric(16.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(
                            (toolbar_rect.width() - 32.0).max(200.0),
                            toolbar_h - 12.0,
                        ));
                        ui.set_max_size(Vec2::new(
                            (toolbar_rect.width() - 32.0).max(200.0),
                            toolbar_h - 12.0,
                        ));
                        ui.horizontal_centered(|ui| {
                            // Left: Subtle icon badge + filename + sender/time/dimensions
                            let (badge_r, _) =
                                ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                            ui.painter()
                                .rect_filled(badge_r, Rounding::same(6.0), pal.bg_elevated);
                            draw_icon_image(
                                ui.painter(),
                                badge_r.center(),
                                15.0,
                                pal.primary_hover,
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(truncate_chars(clean_title, 44))
                                        .size(13.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                let dim_str = match natural_dims {
                                    Some((tw, th)) => format!(" · {tw}×{th} px"),
                                    None => String::new(),
                                };
                                let sub = if viewer.time.is_empty() {
                                    format!("{}{dim_str}", viewer.sender)
                                } else {
                                    format!(
                                        "Gửi bởi {} lúc {}{dim_str}",
                                        viewer.sender, viewer.time
                                    )
                                };
                                ui.label(RichText::new(sub).size(11.0).color(pal.text_muted));
                            });

                            // Right: Unified Zoom + Actions + Close
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // Close button (30x28, Atom One Dark style)
                                let (close_r, close_resp) =
                                    ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
                                ui.painter().rect_filled(
                                    close_r,
                                    Rounding::same(6.0),
                                    if close_resp.hovered() {
                                        pal.danger
                                    } else {
                                        pal.bg_elevated
                                    },
                                );
                                ui.painter().rect_stroke(
                                    close_r,
                                    Rounding::same(6.0),
                                    Stroke::new(1.0_f32, pal.border),
                                );
                                draw_lucide_icon(
                                    ui.painter(),
                                    close_r.center(),
                                    lucide::X,
                                    14.5,
                                    if close_resp.hovered() {
                                        Color32::WHITE
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                                if close_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng xem ảnh (Esc)")
                                    .clicked()
                                {
                                    should_close = true;
                                }

                                if !viewer.full_url.is_empty() {
                                    let save_btn = egui::Button::new(
                                        RichText::new(format!("{} Tải về", lucide::DOWNLOAD))
                                            .size(11.8)
                                            .color(pal.text_primary),
                                    )
                                    .fill(pal.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(72.0, 28.0));
                                    if ui
                                        .add(save_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text("Tải ảnh về máy (thư mục Downloads)")
                                        .clicked()
                                    {
                                        self.save_media(
                                            viewer.full_url.clone(),
                                            viewer.title.clone(),
                                        );
                                    }

                                    let ext_btn = egui::Button::new(
                                        RichText::new(format!("{} Mở gốc", lucide::EXTERNAL_LINK))
                                            .size(11.8)
                                            .color(pal.text_primary),
                                    )
                                    .fill(pal.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(72.0, 28.0));
                                    if ui
                                        .add(ext_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .on_hover_text(&viewer.full_url)
                                        .clicked()
                                    {
                                        if let Err(e) = open_external_url(&viewer.full_url) {
                                            self.show_toast(format!("⚠️ {e}"));
                                        }
                                    }

                                    let copy_btn = egui::Button::new(
                                        RichText::new(format!("{} Sao chép", lucide::COPY))
                                            .size(11.8)
                                            .color(pal.text_secondary),
                                    )
                                    .fill(pal.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(78.0, 28.0));
                                    if ui
                                        .add(copy_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(viewer.full_url.clone());
                                        self.show_toast("Đã sao chép đường dẫn ảnh vào bộ nhớ tạm");
                                    }
                                }

                                let zin_btn = egui::Button::new(
                                    RichText::new(lucide::PLUS)
                                        .size(12.5)
                                        .color(pal.text_secondary),
                                )
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(28.0, 28.0));
                                if ui
                                    .add(zin_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Phóng to (+25%)")
                                    .clicked()
                                {
                                    viewer.zoom = (viewer.zoom + 0.25).min(8.0);
                                }

                                let zoom_pct = format!("{:.0}%", viewer.zoom * 100.0);
                                let zreset_btn = egui::Button::new(
                                    RichText::new(zoom_pct)
                                        .size(11.8)
                                        .color(pal.primary_hover)
                                        .strong(),
                                )
                                .fill(pal.bg_input)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(50.0, 28.0));
                                if ui
                                    .add(zreset_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đặt lại 100% (hoặc nhấp đúp vào ảnh)")
                                    .clicked()
                                {
                                    viewer.zoom = 1.0;
                                    viewer.pan = Vec2::ZERO;
                                }

                                let zout_btn = egui::Button::new(
                                    RichText::new(lucide::MINUS)
                                        .size(12.5)
                                        .color(pal.text_secondary),
                                )
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(28.0, 28.0));
                                if ui
                                    .add(zout_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Thu nhỏ (-25%)")
                                    .clicked()
                                {
                                    viewer.zoom = (viewer.zoom - 0.25).max(0.25);
                                    if viewer.zoom <= 1.0 {
                                        viewer.pan = Vec2::ZERO;
                                    }
                                }
                            });
                        });
                    });
            });

        if let Some(idx) = go_to.filter(|_| !should_close) {
            self.show_gallery_photo(&mut viewer, idx);
        }
        if should_close {
            if let Some(ref hk) = viewer.hd_tex_key {
                self.sticker_textures.remove(hk);
                self.texture_lru.remove(hk);
            }
            self.image_viewer = None;
        } else {
            self.image_viewer = Some(viewer);
        }
    }

    /// Photos of the open conversation in display order, as gallery entries.
    fn build_photo_gallery(&self) -> Vec<GalleryPhoto> {
        let Some(thread) = self.threads.get(self.selected_thread_index) else {
            return Vec::new();
        };
        thread
            .messages
            .iter()
            .filter(|m| m.text.trim() != crate::chat::VANISH_EXPIRED_TEXT)
            .filter(|m| is_zalo_photo_message(m))
            .filter_map(|m| {
                let thumb = photo_primary_url(m)?;
                Some(GalleryPhoto {
                    tex_key: crate::gui::thumb_cache_key(thumb),
                    thumb_url: thumb.to_string(),
                    full_url: photo_open_target(m, thumb),
                    title: m
                        .link_title
                        .clone()
                        .unwrap_or_else(|| "Hình ảnh".to_string()),
                    sender: if m.is_outgoing {
                        "Bạn".to_string()
                    } else {
                        m.sender.clone()
                    },
                    time: m.time.clone(),
                })
            })
            .collect()
    }

    /// Switch the viewer to gallery entry `idx` (reset zoom, load HD, prefetch neighbours).
    fn show_gallery_photo(&mut self, viewer: &mut ImageViewerModal, idx: usize) {
        let Some(photo) = viewer.gallery.get(idx).cloned() else {
            return;
        };
        viewer.gallery_index = idx;
        viewer.tex_key = photo.tex_key.clone();
        viewer.full_url = photo.full_url.clone();
        viewer.title = photo.title;
        viewer.sender = photo.sender;
        viewer.time = photo.time;
        viewer.zoom = 1.0;
        viewer.pan = Vec2::ZERO;
        if !photo.thumb_url.is_empty() {
            self.request_sticker_image(photo.tex_key, photo.thumb_url);
        }
        viewer.hd_tex_key = self.request_hd_texture(&photo.full_url);
        self.prefetch_gallery_neighbours(viewer);
    }

    /// Start loading the previous and next photos so stepping feels instant.
    fn prefetch_gallery_neighbours(&mut self, viewer: &ImageViewerModal) {
        let i = viewer.gallery_index;
        for n in [i.checked_sub(1), i.checked_add(1)].into_iter().flatten() {
            if let Some(g) = viewer.gallery.get(n) {
                if !g.thumb_url.is_empty() {
                    self.request_sticker_image(g.tex_key.clone(), g.thumb_url.clone());
                }
            }
        }
    }

    pub(in crate::gui) fn render_video_player_modal(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        let Some(mut viewer) = self.video_player.clone() else {
            return;
        };

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.video_player = None;
            return;
        }

        let screen_rect = ctx.screen_rect();
        // Start below the 32px custom frameless title bar so window controls stay accessible
        let viewer_top = (screen_rect.top() + 32.0).min(screen_rect.bottom());
        let toolbar_h = 46.0_f32;
        let toolbar_rect = Rect::from_min_max(
            Pos2::new(screen_rect.left(), viewer_top),
            Pos2::new(
                screen_rect.right(),
                (viewer_top + toolbar_h).min(screen_rect.bottom()),
            ),
        );
        let stage_area_rect = Rect::from_min_max(
            Pos2::new(screen_rect.left(), toolbar_rect.bottom()),
            screen_rect.max,
        );
        let mut should_close = false;
        let mut trigger_play =
            ctx.input(|i| i.key_pressed(Key::Space) || i.key_pressed(Key::Enter));

        let active_tex = viewer
            .thumb_key
            .as_ref()
            .and_then(|k| self.sticker_textures.get(k))
            .cloned();

        let max_stage_w = (stage_area_rect.width() - 48.0).max(160.0);
        let max_stage_h = (stage_area_rect.height() - 96.0).max(120.0);

        let (disp_w, disp_h) = if let Some(ref tex) = active_tex {
            let [tw, th] = tex.size();
            let tw_f = (tw.max(1)) as f32;
            let th_f = (th.max(1)) as f32;
            let fit_scale = (max_stage_w / tw_f).min(max_stage_h / th_f).min(2.0);
            (tw_f * fit_scale, th_f * fit_scale)
        } else {
            (480.0_f32.min(max_stage_w), 270.0_f32.min(max_stage_h))
        };

        egui::Area::new(Id::new("video_player_backdrop"))
            .order(egui::Order::Foreground)
            .constrain(false)
            .fixed_pos(stage_area_rect.min)
            .show(ctx, |ui| {
                let (bg_rect, bg_resp) =
                    ui.allocate_exact_size(stage_area_rect.size(), Sense::click());
                let painter = ui.painter().with_clip_rect(bg_rect);
                let bg_col = Color32::from_rgba_unmultiplied(12, 14, 18, 248);
                painter.rect_filled(bg_rect, Rounding::ZERO, bg_col);

                let video_center = Pos2::new(bg_rect.center().x, bg_rect.center().y - 28.0);
                let video_rect = Rect::from_center_size(video_center, Vec2::new(disp_w, disp_h));

                if let Some(ref tex) = active_tex {
                    painter.image(
                        tex.id(),
                        video_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.rect_stroke(
                        video_rect,
                        Rounding::same(8.0),
                        Stroke::new(1.0_f32, pal.border),
                    );

                    let center_btn_r =
                        Rect::from_center_size(video_rect.center(), Vec2::splat(68.0));
                    let is_hovered = bg_resp
                        .hover_pos()
                        .map(|p| video_rect.contains(p))
                        .unwrap_or(false);

                    let btn_col = if is_hovered {
                        pal.primary
                    } else {
                        Color32::from_black_alpha(150)
                    };
                    painter.circle_filled(center_btn_r.center(), 34.0, btn_col);
                    painter.circle_stroke(
                        center_btn_r.center(),
                        34.0,
                        Stroke::new(1.5_f32, Color32::WHITE),
                    );
                    draw_icon_play(
                        &painter,
                        center_btn_r.center() + Vec2::new(3.0, 0.0),
                        28.0,
                        Color32::WHITE,
                    );

                    let hint_pos = center_btn_r.center() + Vec2::new(0.0, 48.0);
                    painter.text(
                        hint_pos,
                        egui::Align2::CENTER_CENTER,
                        if viewer.is_downloading {
                            "⏳ Đang tải video…"
                        } else {
                            "▶ Bấm để phát video"
                        },
                        FontId::proportional(13.0),
                        Color32::WHITE,
                    );

                    if bg_resp.clicked() {
                        let ptr = bg_resp
                            .interact_pointer_pos()
                            .or_else(|| ctx.input(|i| i.pointer.latest_pos()));
                        if let Some(p) = ptr {
                            if video_rect.contains(p) {
                                trigger_play = true;
                            } else {
                                should_close = true;
                            }
                        }
                    }
                } else {
                    painter.rect_filled(video_rect, Rounding::same(8.0), pal.bg_elevated);
                    painter.rect_stroke(
                        video_rect,
                        Rounding::same(8.0),
                        Stroke::new(1.0_f32, pal.border),
                    );
                    painter.text(
                        video_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        if viewer.is_downloading {
                            "⏳ Đang tải video…"
                        } else {
                            "▶ Bấm để phát video"
                        },
                        FontId::proportional(14.0),
                        pal.text_primary,
                    );
                    if bg_resp.clicked() {
                        trigger_play = true;
                    }
                }
            });

        let controls_w = (stage_area_rect.width() - 48.0).clamp(320.0, 520.0);
        let controls_h = 48.0_f32;
        let controls_pos = Pos2::new(
            stage_area_rect.center().x - controls_w * 0.5,
            (stage_area_rect.bottom() - controls_h - 20.0).max(stage_area_rect.top() + 60.0),
        );

        egui::Area::new(Id::new("video_player_controls"))
            .order(egui::Order::Tooltip)
            .fixed_pos(controls_pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(Color32::from_rgba_unmultiplied(26, 29, 36, 240))
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(24.0))
                    .inner_margin(Margin::symmetric(14.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(controls_w - 28.0, controls_h - 12.0));
                        ui.set_max_size(Vec2::new(controls_w - 28.0, controls_h - 12.0));
                        ui.horizontal_centered(|ui| {
                            let play_label = if viewer.is_downloading {
                                "⏳ Đang tải video…"
                            } else {
                                "▶  Phát video"
                            };
                            let play_btn = egui::Button::new(
                                RichText::new(play_label)
                                    .size(13.0)
                                    .color(pal.primary_fg)
                                    .strong(),
                            )
                            .fill(pal.primary)
                            .stroke(Stroke::new(1.0_f32, pal.primary_hover))
                            .rounding(Rounding::same(16.0))
                            .min_size(Vec2::new(130.0, 32.0));
                            if ui
                                .add(play_btn)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(
                                    "Phát video đầy đủ âm thanh và hình ảnh (Windows Media Player)",
                                )
                                .clicked()
                            {
                                trigger_play = true;
                            }

                            ui.add_space(8.0);

                            let status_text = if viewer.is_downloaded {
                                "✅ Đã tải về bộ nhớ đệm"
                            } else {
                                "⏳ Đang kết nối máy chủ…"
                            };
                            ui.label(RichText::new(status_text).size(12.0).color(pal.text_muted));

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // Close button [Esc]
                                let close_dock_btn = egui::Button::new(
                                    RichText::new("✕ Đóng").size(11.8).color(pal.text_secondary),
                                )
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(14.0))
                                .min_size(Vec2::new(64.0, 28.0));
                                if ui
                                    .add(close_dock_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng xem video (Esc)")
                                    .clicked()
                                {
                                    should_close = true;
                                }

                                let os_btn = egui::Button::new(
                                    RichText::new(format!(
                                        "{} Mở trình phát máy",
                                        lucide::EXTERNAL_LINK
                                    ))
                                    .size(11.8)
                                    .color(pal.text_primary),
                                )
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(14.0))
                                .min_size(Vec2::new(130.0, 28.0));
                                if ui
                                    .add(os_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    trigger_play = true;
                                }
                            });
                        });
                    });
            });

        // Handle Play request (from click, space, enter, dock)
        if trigger_play {
            if let Some(ref cp) = viewer.cached_path {
                let _ = super::messages::open_local_media_file(cp);
                self.show_toast("🎬 Đang phát video bằng Windows Media Player…");
            } else {
                viewer.play_on_download = true;
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::DownloadVideoToCache {
                        uin: self.user_uin.clone(),
                        url: viewer.url.clone(),
                    });
                }
                self.show_toast("⏳ Đang tải video để phát… Vui lòng đợi trong giây lát");
            }
        }

        let clean_title = if viewer.title.trim().is_empty() || viewer.title == "Video" {
            "Xem Video".to_string()
        } else {
            truncate_chars(&viewer.title, 40).to_string()
        };

        egui::Area::new(Id::new("video_player_top_bar"))
            .order(egui::Order::Tooltip)
            .fixed_pos(toolbar_rect.min)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_sidebar)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .inner_margin(Margin::symmetric(16.0, 6.0))
                    .show(ui, |ui| {
                        ui.set_min_size(Vec2::new(
                            (toolbar_rect.width() - 32.0).max(200.0),
                            toolbar_h - 12.0,
                        ));
                        ui.set_max_size(Vec2::new(
                            (toolbar_rect.width() - 32.0).max(200.0),
                            toolbar_h - 12.0,
                        ));
                        ui.horizontal_centered(|ui| {
                            let (badge_r, _) =
                                ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                            ui.painter()
                                .rect_filled(badge_r, Rounding::same(6.0), pal.bg_elevated);
                            draw_lucide_icon(
                                ui.painter(),
                                badge_r.center(),
                                lucide::FILM,
                                15.0,
                                pal.primary_hover,
                            );
                            ui.add_space(4.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(
                                    RichText::new(&clean_title)
                                        .size(13.0)
                                        .color(pal.text_primary)
                                        .strong(),
                                );
                                let sub = if viewer.time.is_empty() {
                                    viewer.sender.clone()
                                } else {
                                    format!("Gửi bởi {} lúc {}", viewer.sender, viewer.time)
                                };
                                ui.label(RichText::new(sub).size(11.0).color(pal.text_muted));
                            });

                            // Right controls: Save to disk + Copy link + Close
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;

                                // Close button [X]
                                let (close_r, close_resp) =
                                    ui.allocate_exact_size(Vec2::new(30.0, 28.0), Sense::click());
                                ui.painter().rect_filled(
                                    close_r,
                                    Rounding::same(6.0),
                                    if close_resp.hovered() {
                                        pal.danger
                                    } else {
                                        pal.bg_elevated
                                    },
                                );
                                ui.painter().rect_stroke(
                                    close_r,
                                    Rounding::same(6.0),
                                    Stroke::new(1.0_f32, pal.border),
                                );
                                draw_lucide_icon(
                                    ui.painter(),
                                    close_r.center(),
                                    lucide::X,
                                    14.5,
                                    if close_resp.hovered() {
                                        Color32::WHITE
                                    } else {
                                        pal.text_secondary
                                    },
                                );
                                if close_resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Đóng xem video (Esc)")
                                    .clicked()
                                {
                                    should_close = true;
                                }

                                let save_btn = egui::Button::new(
                                    RichText::new("📥 Lưu về máy")
                                        .size(11.8)
                                        .color(pal.text_primary),
                                )
                                .fill(pal.bg_elevated)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(6.0))
                                .min_size(Vec2::new(88.0, 28.0));
                                if ui
                                    .add(save_btn)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Lưu video vào thư mục Downloads")
                                    .clicked()
                                {
                                    let dest_name = if viewer.title.ends_with(".mp4") {
                                        viewer.title.clone()
                                    } else {
                                        format!("zlite_video_{}.mp4", crate::login::unix_now())
                                    };
                                    if let Some(ref cp) = viewer.cached_path {
                                        if let Some(tx) = WORKER_TX.get() {
                                            let _ = tx.send(WorkerCmd::CopyFileToDownloads {
                                                src_path: cp.clone(),
                                                dest_name,
                                            });
                                        }
                                    } else {
                                        self.save_media(viewer.url.clone(), viewer.title.clone());
                                    }
                                }

                                if !viewer.url.is_empty() {
                                    let copy_btn = egui::Button::new(
                                        RichText::new(format!("{} Sao chép", lucide::COPY))
                                            .size(11.8)
                                            .color(pal.text_secondary),
                                    )
                                    .fill(pal.bg_elevated)
                                    .stroke(Stroke::new(1.0_f32, pal.border))
                                    .rounding(Rounding::same(6.0))
                                    .min_size(Vec2::new(78.0, 28.0));
                                    if ui
                                        .add(copy_btn)
                                        .on_hover_cursor(CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(viewer.url.clone());
                                        self.show_toast(
                                            "Đã sao chép liên kết video vào bộ nhớ tạm",
                                        );
                                    }
                                }
                            });
                        });
                    });
            });

        if should_close {
            self.video_player = None;
        } else {
            self.video_player = Some(viewer);
        }
    }

    /// Detect an `http://` or `https://` URL in `self.input_message` and asynchronously fetch its
    /// OpenGraph / Zalo `parselink` metadata (`title`, `desc`, `thumb`, `src`).
    pub(in crate::gui) fn resolve_composer_link_preview(
        &mut self,
        ctx: &egui::Context,
    ) -> Option<crate::chat::LinkMetadata> {
        let Some(url) = crate::chat::extract_first_url(&self.input_message) else {
            self.dismissed_link_preview_for.clear();
            return None;
        };
        if self.dismissed_link_preview_for == url {
            return None;
        }
        let elapsed = self.last_composer_edit_at.elapsed();
        let debounce = Duration::from_millis(200);
        if elapsed < debounce {
            ctx.request_repaint_after(debounce - elapsed + Duration::from_millis(15));
            return self.link_metadata_cache.get(&url).cloned();
        }
        if let Some(cached) = self.link_metadata_cache.get(&url).cloned() {
            return Some(cached);
        }
        if self.loading_link_previews.insert(url.clone()) {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ParseLinkPreview { url: url.clone() });
            }
        }
        let domain = url
            .split("://")
            .nth(1)
            .and_then(|r| r.split('/').next())
            .unwrap_or("Liên kết")
            .to_string();
        Some(crate::chat::LinkMetadata {
            url,
            title: "Đang tải thông tin liên kết…".into(),
            desc: String::new(),
            thumb: String::new(),
            src: domain,
        })
    }

    /// Render a floating Link Preview card (`egui::Area`) anchored directly above `composer_rect`
    /// when the user types or pastes a URL into the composer input.
    pub(in crate::gui) fn render_composer_link_preview_popover(
        &mut self,
        ctx: &egui::Context,
        composer_rect: Rect,
        meta: &crate::chat::LinkMetadata,
        pal: &ThemePalette,
    ) {
        let strip_h = 72.0_f32;
        let strip_w = composer_rect.width().max(220.0);
        let pos = Pos2::new(
            composer_rect.left(),
            (composer_rect.top() - strip_h).max(48.0),
        );
        let mut dismiss_clicked = false;

        egui::Area::new(Id::new("zalo_composer_link_preview_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(if pal.is_dark {
                        Color32::from_rgba_unmultiplied(33, 37, 43, 248)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 250)
                    })
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding {
                        nw: 12.0,
                        ne: 12.0,
                        sw: 0.0,
                        se: 0.0,
                    })
                    .shadow(egui::epaint::Shadow {
                        offset: Vec2::new(0.0, -3.0),
                        blur: 12.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(if pal.is_dark { 85 } else { 24 }),
                    })
                    .inner_margin(Margin::symmetric(14.0, 8.0))
                    .show(ui, |ui| {
                        let inner_w = (strip_w - 28.0).max(160.0);
                        ui.set_min_width(inner_w);
                        ui.set_max_width(inner_w);
                        ui.set_max_height(54.0);
                        ui.horizontal(|ui| {
                            let thumb_key = if !meta.thumb.is_empty() {
                                Some(crate::gui::thumb_cache_key(&meta.thumb))
                            } else {
                                None
                            };
                            if let Some(tkey) = thumb_key.as_deref() {
                                if let Some(tex) = self.sticker_textures.get(tkey) {
                                    ui.add(
                                        egui::Image::new(tex)
                                            .fit_to_exact_size(Vec2::new(48.0, 48.0))
                                            .rounding(Rounding::same(7.0)),
                                    );
                                    ui.add_space(6.0);
                                }
                            }
                            let text_w = (inner_w - 94.0).max(100.0);
                            ui.vertical(|ui| {
                                ui.set_max_width(text_w);
                                ui.label(
                                    RichText::new(format!(
                                        "{} {}",
                                        lucide::GLOBE,
                                        truncate_chars(&meta.title, 54)
                                    ))
                                    .size(12.5)
                                    .color(pal.primary_hover)
                                    .strong(),
                                );
                                let sub = if !meta.desc.is_empty() {
                                    truncate_chars(&meta.desc, 68).into_owned()
                                } else {
                                    clean_display_url(&meta.url, 48)
                                };
                                ui.label(RichText::new(sub).size(11.3).color(pal.text_secondary));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui
                                    .small_button(lucide::X)
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text("Ẩn xem trước liên kết")
                                    .clicked()
                                {
                                    dismiss_clicked = true;
                                }
                            });
                        });
                    });
            });

        if dismiss_clicked {
            self.dismissed_link_preview_for = meta.url.clone();
        }
    }
}
