//! Global Search & Command Palette (`Ctrl+K` / `Cmd+K`) overlay.

use super::components::{search_input, SearchInputOpts};
use super::theme::*;
use super::*;

#[derive(Clone)]
enum PaletteEntryKind {
    Thread(usize),
    ToggleContacts,
    ToggleFeed,
    OpenSettings,
    ToggleTheme,
    ToggleSidebar,
    ToggleMaximize,
    LockApp,
}

#[derive(Clone)]
struct PaletteEntry {
    title: String,
    subtitle: String,
    badge: Option<String>,
    kind: PaletteEntryKind,
}

impl ZaloGuiApp {
    /// Renders the global Command Palette (`Ctrl+K`) when open, allowing instant jumps across
    /// conversations and core desktop workspace actions.
    pub(in crate::gui) fn render_command_palette(
        &mut self,
        ctx: &egui::Context,
        pal: &ThemePalette,
    ) {
        if self.app_locked || !self.is_logged_in {
            self.command_palette_open = false;
            return;
        }

        let toggle_shortcut = ctx.input_mut(|i| {
            let cmd = i.modifiers.ctrl || (cfg!(target_os = "macos") && i.modifiers.command);
            if cmd && !i.modifiers.shift && !i.modifiers.alt && i.key_pressed(Key::K) {
                i.consume_key(i.modifiers, Key::K);
                true
            } else {
                false
            }
        });
        if toggle_shortcut {
            self.command_palette_open = !self.command_palette_open;
            if self.command_palette_open {
                self.command_palette_query.clear();
                self.command_palette_selected = 0;
                self.command_palette_focus_pending = true;
            }
        }

        if !self.command_palette_open {
            return;
        }

        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.command_palette_open = false;
            return;
        }

        let q_low = self.command_palette_query.trim().to_lowercase();
        let q_fold = fold_vn_search(&q_low);

        let mut entries: Vec<PaletteEntry> = Vec::new();
        for (idx, t) in self.threads.iter().enumerate() {
            let matches = q_low.is_empty()
                || t.name.to_lowercase().contains(&q_low)
                || fold_vn_search(&t.name).contains(&q_fold)
                || t.id.contains(&q_low);
            if !matches {
                continue;
            }
            let unread = self.unread_counts.get(&t.id).copied().unwrap_or(0);
            let badge = if unread > 0 {
                Some(format!("{unread} chưa đọc"))
            } else if t.is_group {
                Some("Nhóm".to_string())
            } else {
                None
            };
            entries.push(PaletteEntry {
                title: t.name.clone(),
                subtitle: if t.preview.is_empty() {
                    "Mở cuộc trò chuyện".to_string()
                } else {
                    truncate_chars(&t.preview, 54).into_owned()
                },
                badge,
                kind: PaletteEntryKind::Thread(idx),
            });
            if entries.len() >= 10 {
                break;
            }
        }

        let static_actions = [
            (
                "Mở Danh bạ",
                "Xem bạn bè, nhóm và lời mời kết bạn",
                PaletteEntryKind::ToggleContacts,
            ),
            (
                "Mở Nhật ký / Bảng tin",
                "Xem bài đăng và hồ sơ cá nhân",
                PaletteEntryKind::ToggleFeed,
            ),
            (
                "Mở Cài đặt ctdozlite",
                "Giao diện, khoá ứng dụng, âm thanh và lưu trữ",
                PaletteEntryKind::OpenSettings,
            ),
            (
                if self.dark_mode {
                    "Chuyển sang giao diện Sáng"
                } else {
                    "Chuyển sang giao diện Tối"
                },
                "Đổi chủ đề hiển thị ngay lập tức",
                PaletteEntryKind::ToggleTheme,
            ),
            (
                if self.sidebar_collapsed {
                    "Mở rộng danh sách hội thoại"
                } else {
                    "Thu gọn danh sách hội thoại"
                },
                "Chuyển đổi thanh danh sách bên trái",
                PaletteEntryKind::ToggleSidebar,
            ),
            (
                "Phóng to / Khôi phục cửa sổ",
                "Điều chỉnh kích thước toàn vùng làm việc",
                PaletteEntryKind::ToggleMaximize,
            ),
        ];
        for (title, sub, kind) in static_actions {
            if q_low.is_empty()
                || title.to_lowercase().contains(&q_low)
                || fold_vn_search(title).contains(&q_fold)
            {
                entries.push(PaletteEntry {
                    title: title.to_string(),
                    subtitle: sub.to_string(),
                    badge: Some("Lệnh".to_string()),
                    kind,
                });
            }
        }
        if self.app_lock_config.enabled
            && (q_low.is_empty() || "khoá ứng dụng".contains(&q_low) || "lock".contains(&q_low))
        {
            entries.push(PaletteEntry {
                title: "Khoá ứng dụng ngay".to_string(),
                subtitle: "Ctrl+L".to_string(),
                badge: Some("Bảo mật".to_string()),
                kind: PaletteEntryKind::LockApp,
            });
        }

        if entries.is_empty() {
            self.command_palette_selected = 0;
        } else if self.command_palette_selected >= entries.len() {
            self.command_palette_selected = entries.len() - 1;
        }

        let ime_busy = self.ime_is_cjk && (self.ime_active || self.ime_just_committed);
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.command_palette_open = false;
            return;
        }
        let mut key_navigated = false;
        if !entries.is_empty() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)) {
                self.command_palette_selected = (self.command_palette_selected + 1) % entries.len();
                key_navigated = true;
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)) {
                self.command_palette_selected =
                    (self.command_palette_selected + entries.len() - 1) % entries.len();
                key_navigated = true;
            }
        }
        let trigger_selected = !entries.is_empty()
            && !ime_busy
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));

        let screen = ctx.screen_rect();
        let scrim_resp = egui::Area::new(Id::new("command_palette_scrim"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                ui.painter().rect_filled(rect, Rounding::ZERO, pal.scrim_bg);
                if resp.clicked() {
                    self.command_palette_open = false;
                }
            })
            .response;
        ctx.move_to_top(scrim_resp.layer_id);

        let card_w = (screen.width() - 32.0).clamp(260.0, 560.0);
        let max_list_h = (screen.height() - 140.0).clamp(120.0, 340.0);
        let top_offset = (screen.height() * 0.12).clamp(48.0, 96.0);
        let mut chosen: Option<PaletteEntryKind> = None;

        let card_resp = egui::Area::new(Id::new("command_palette_card"))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(
                screen.center().x - card_w * 0.5,
                screen.top() + top_offset,
            ))
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(RADIUS_MODAL))
                    .shadow(pal.modal_shadow())
                    .inner_margin(Margin::same(SPACE_MD))
                    .show(ui, |ui| {
                        ui.set_min_width(card_w - SPACE_MD * 2.0);
                        ui.set_max_width(card_w - SPACE_MD * 2.0);
                        let inner_w = card_w - SPACE_MD * 2.0;

                        let out = search_input(
                            ui,
                            &mut self.command_palette_query,
                            pal,
                            SearchInputOpts {
                                id: Id::new("command_palette_search_input"),
                                width: inner_w,
                                height: 34.0,
                                hint: "Nhập tên hội thoại hoặc lệnh nhanh…",
                                tooltip: None,
                                clear_tooltip: "Xoá tìm kiếm",
                                is_ime_busy: self.ime_is_cjk
                                    && (self.ime_active || self.ime_just_committed),
                            },
                        );
                        if self.command_palette_focus_pending {
                            out.response.request_focus();
                            self.command_palette_focus_pending = false;
                        }
                        if out.response.changed() || out.cleared {
                            self.command_palette_selected = 0;
                        }

                        ui.add_space(SPACE_SM);

                        egui::ScrollArea::vertical()
                            .id_salt("command_palette_scroll")
                            .max_height(max_list_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                if entries.is_empty() {
                                    ui.add_space(SPACE_MD);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            RichText::new("Không tìm thấy kết quả phù hợp")
                                                .size(FONT_SM)
                                                .color(pal.text_muted),
                                        );
                                    });
                                    ui.add_space(SPACE_MD);
                                } else {
                                    for (idx, entry) in entries.iter().enumerate() {
                                        let selected = idx == self.command_palette_selected;
                                        let (row_r, row_resp) = ui.allocate_exact_size(
                                            Vec2::new(inner_w, 44.0),
                                            Sense::click(),
                                        );
                                        if selected || row_resp.hovered() {
                                            ui.painter().rect_filled(
                                                row_r,
                                                Rounding::same(RADIUS_MD),
                                                if selected {
                                                    pal.bg_selected
                                                } else {
                                                    pal.bg_hover
                                                },
                                            );
                                        }
                                        if selected && key_navigated {
                                            row_resp.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        let icon_str = match entry.kind {
                                            PaletteEntryKind::Thread(_) => {
                                                super::theme::lucide::MESSAGE_SQUARE
                                            }
                                            _ => super::theme::lucide::SPARKLES,
                                        };
                                        ui.painter().text(
                                            Pos2::new(row_r.left() + 18.0, row_r.center().y),
                                            egui::Align2::CENTER_CENTER,
                                            icon_str,
                                            FontId::proportional(13.5),
                                            if selected {
                                                pal.primary
                                            } else {
                                                pal.text_muted
                                            },
                                        );
                                        let badge_reserve = entry
                                            .badge
                                            .as_ref()
                                            .map(|b| (b.chars().count() as f32 * 6.8) + 20.0)
                                            .unwrap_or(12.0);
                                        let tx = row_r.left() + 34.0;
                                        let text_clip = Rect::from_min_max(
                                            Pos2::new(tx, row_r.top()),
                                            Pos2::new(
                                                (row_r.right() - badge_reserve).max(tx + 40.0),
                                                row_r.bottom(),
                                            ),
                                        );
                                        ui.painter().with_clip_rect(text_clip).text(
                                            Pos2::new(tx, row_r.top() + 14.0),
                                            egui::Align2::LEFT_CENTER,
                                            &entry.title,
                                            FontId::new(FONT_MD, semibold_family_for(ui)),
                                            pal.text_primary,
                                        );
                                        ui.painter().with_clip_rect(text_clip).text(
                                            Pos2::new(tx, row_r.bottom() - 12.0),
                                            egui::Align2::LEFT_CENTER,
                                            &entry.subtitle,
                                            FontId::proportional(FONT_XS),
                                            pal.text_muted,
                                        );
                                        if let Some(ref b) = entry.badge {
                                            ui.painter().text(
                                                Pos2::new(row_r.right() - 12.0, row_r.center().y),
                                                egui::Align2::RIGHT_CENTER,
                                                b,
                                                FontId::proportional(FONT_XS),
                                                if selected {
                                                    pal.link_text
                                                } else {
                                                    pal.text_secondary
                                                },
                                            );
                                        }
                                        if row_resp
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            chosen = Some(entry.kind.clone());
                                        }
                                    }
                                }
                            });
                        ui.add_space(6.0);
                        ui.painter().hline(
                            ui.available_rect_before_wrap().x_range(),
                            ui.cursor().top(),
                            Stroke::new(1.0_f32, pal.border),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("↑↓ Chọn  ·  Enter Mở  ·  Esc Đóng")
                                    .size(FONT_XS)
                                    .color(pal.text_muted),
                            );
                        });
                    });
            })
            .response;
        ctx.move_to_top(card_resp.layer_id);

        if trigger_selected && chosen.is_none() {
            if let Some(entry) = entries.get(self.command_palette_selected) {
                chosen = Some(entry.kind.clone());
            }
        }

        if let Some(action) = chosen {
            self.command_palette_open = false;
            match action {
                PaletteEntryKind::Thread(idx) => {
                    self.contacts_view_open = false;
                    self.feed_modal_open = false;
                    self.switch_thread_with_draft(idx);
                    self.composer_focus_pending = true;
                }
                PaletteEntryKind::ToggleContacts => {
                    self.feed_modal_open = false;
                    self.contacts_view_open = !self.contacts_view_open;
                }
                PaletteEntryKind::ToggleFeed => {
                    self.contacts_view_open = false;
                    self.feed_modal_open = !self.feed_modal_open;
                }
                PaletteEntryKind::OpenSettings => {
                    self.settings_modal_open = true;
                }
                PaletteEntryKind::ToggleTheme => {
                    self.dark_mode = !self.dark_mode;
                    self.settings.theme_mode = if self.dark_mode {
                        "dark".to_string()
                    } else {
                        "light".to_string()
                    };
                    self.settings.save();
                    self.theme_dirty = true;
                }
                PaletteEntryKind::ToggleSidebar => {
                    self.sidebar_collapsed = !self.sidebar_collapsed;
                }
                PaletteEntryKind::ToggleMaximize => {
                    self.toggle_maximize(ctx);
                }
                PaletteEntryKind::LockApp => {
                    self.lock_now(ctx);
                }
            }
        }
    }
}
