use super::*;

impl crate::gui::ZaloGuiApp {
    /// Tab Scripts trong drawer hội thoại: list script + editor + panel log/output.
    pub(super) fn render_script_tab(
        &mut self,
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        thread_id: &str,
    ) {
        let tid = thread_id.to_string();
        ui.horizontal(|ui| {
            ui.label(semibold_text(
                format!("{} Scripts", lucide::SLIDERS),
                FONT_MD,
                pal.text_primary,
            ));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // 2 tab nhỏ: Danh sách / Soạn thảo.
                let list_btn = egui::Button::new(RichText::new("Danh sách").size(FONT_XS).color(
                    if self.script_tab == 0 {
                        pal.link_text
                    } else {
                        pal.text_muted
                    },
                ))
                .fill(Color32::TRANSPARENT)
                .frame(false);
                if ui
                    .add(list_btn)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    self.script_tab = 0;
                    self.script_editing_id = None;
                }
                ui.label(RichText::new("·").size(FONT_XS).color(pal.text_muted));
                let edit_btn = egui::Button::new(
                    RichText::new(format!("{} Mới", lucide::PLUS))
                        .size(FONT_XS)
                        .color(if self.script_tab == 1 {
                            pal.link_text
                        } else {
                            pal.text_muted
                        }),
                )
                .fill(Color32::TRANSPARENT)
                .frame(false);
                if ui
                    .add(edit_btn)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text("Soạn script mới")
                    .clicked()
                {
                    self.script_tab = 1;
                    self.script_editing_id = None;
                    self.script_name_draft.clear();
                    self.script_trigger_draft = "manual".to_string();
                    self.script_arg_draft.clear();
                    self.script_code_draft.clear();
                }
            });
        });
        ui.add_space(4.0);
        if self.script_tab == 1 {
            self.render_script_editor(ui, pal, &tid);
            return;
        }
        // ── List scripts của thread (nạp off-UI-thread qua GuiEvent, cache theo thread) ──
        if !self.script_list_cache.contains_key(&tid) && !self.script_loading_threads.contains(&tid)
        {
            self.script_loading_threads.insert(tid.clone());
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ThreadScriptOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::ThreadScriptAction::Load {
                        thread_id: tid.clone(),
                    },
                });
            }
        }
        let scripts = self
            .script_list_cache
            .get(&tid)
            .cloned()
            .unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("{} script", scripts.len()))
                    .size(11.0)
                    .color(pal.text_muted),
            );
            for (tpl_id, tpl_label, _, _) in crate::thread_script::builtin_templates() {
                let b =
                    egui::Button::new(RichText::new(tpl_label).size(FONT_XS).color(pal.link_text))
                        .fill(pal.soft_tint(pal.primary))
                        .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                        .rounding(Rounding::same(RADIUS_SM));
                if ui
                    .add(b)
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(format!("Tạo script từ mẫu {tpl_id}"))
                    .clicked()
                {
                    if let Some((code, trig)) = crate::thread_script::builtin_template_code(tpl_id)
                    {
                        let (trig_main, trig_arg) =
                            if let Some(mins) = trig.strip_prefix("on_interval_") {
                                ("on_interval".to_string(), mins.to_string())
                            } else {
                                (trig.to_string(), String::new())
                            };
                        if let Some(tx) = WORKER_TX.get() {
                            let _ = tx.send(WorkerCmd::ThreadScriptOp {
                                uin: self.user_uin.clone(),
                                op: super::worker::ThreadScriptAction::CreateTemplate {
                                    thread_id: tid.clone(),
                                    name: tpl_label.to_string(),
                                    code: code.to_string(),
                                    trig_main,
                                    trig_arg,
                                    label: tpl_label.to_string(),
                                },
                            });
                        }
                    }
                }
            }
        });
        ui.add_space(4.0);
        if self.script_loading_threads.contains(&tid) && scripts.is_empty() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(
                    RichText::new("Đang tải script…")
                        .size(11.0)
                        .color(pal.text_muted),
                );
            });
        } else if scripts.is_empty() {
            ui.label(
                RichText::new(format!(
                    "Chưa có script. Bấm {} Mới hoặc chọn 1 mẫu ở trên.",
                    lucide::PLUS
                ))
                .size(FONT_XS)
                .color(pal.text_muted),
            );
        }
        let mut toggle_req: Option<(i64, bool)> = None;
        let mut edit_req: Option<crate::thread_script::ThreadScript> = None;
        let mut del_req: Option<(i64, String)> = None;
        let mut run_req: Option<crate::thread_script::ThreadScript> = None;
        for s in &scripts {
            ui.horizontal(|ui| {
                // Toggle bật/tắt.
                let mut on = s.enabled;
                if render_toggle_switch(ui, &mut on, pal).changed() {
                    toggle_req = Some((s.id, on));
                }
                let disp_name = truncate_chars(&s.name, 22);
                let name_txt = if s.enabled {
                    semibold_text(disp_name, FONT_XS, pal.text_primary)
                } else {
                    RichText::new(disp_name).size(FONT_XS).color(pal.text_muted)
                };
                ui.label(name_txt).on_hover_text(&s.name);
                ui.label(
                    RichText::new(format!("· {}", s.trigger))
                        .size(10.0)
                        .color(pal.text_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(lucide::X)
                                    .size(FONT_XS)
                                    .color(pal.danger_text),
                            )
                            .fill(Color32::TRANSPARENT)
                            .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Xoá script")
                        .clicked()
                    {
                        del_req = Some((s.id, s.name.clone()));
                    }
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(format!("{} Chạy thử", lucide::PLAY))
                                    .size(10.0)
                                    .color(pal.link_text),
                            )
                            .fill(Color32::TRANSPARENT)
                            .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text("Chạy ngay + hiện output")
                        .clicked()
                    {
                        run_req = Some(s.clone());
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("Sửa").size(10.0).color(pal.link_text))
                                .fill(Color32::TRANSPARENT)
                                .frame(false),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .clicked()
                    {
                        edit_req = Some(s.clone());
                    }
                });
            });
        }
        if let Some((id, on)) = toggle_req {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ThreadScriptOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::ThreadScriptAction::SetEnabled {
                        thread_id: tid.clone(),
                        id,
                        enabled: on,
                    },
                });
            }
        }
        if let Some(s) = edit_req {
            self.script_tab = 1;
            self.script_editing_id = Some(s.id);
            self.script_name_draft = s.name;
            self.script_trigger_draft = s.trigger;
            self.script_arg_draft = s.trigger_arg;
            self.script_code_draft = s.code;
            self.script_output.clear();
        }
        if let Some((id, name)) = del_req {
            self.pending_confirm = Some(modals::PendingConfirmAction::DeleteThreadScript {
                id,
                thread_id: tid.clone(),
                name,
            });
        }
        if let Some(s) = run_req {
            self.script_output = format!("{} Đang chạy thử script…", lucide::CLOCK);
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ThreadScriptOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::ThreadScriptAction::RunTest {
                        thread_id: tid.clone(),
                        script: s,
                        snapshot: self.threads.clone(),
                    },
                });
            }
        }
        if !self.script_output.trim().is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Output")
                    .size(11.0)
                    .color(pal.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new(self.script_output.clone())
                    .size(11.0)
                    .color(pal.text_secondary),
            );
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Log chạy")
                    .size(11.0)
                    .color(pal.text_primary)
                    .strong(),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new("Xóa log").size(10.0).color(pal.text_muted),
                        )
                        .fill(Color32::TRANSPARENT)
                        .frame(false),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    if let Some(tx) = WORKER_TX.get() {
                        let _ = tx.send(WorkerCmd::ThreadScriptOp {
                            uin: self.user_uin.clone(),
                            op: super::worker::ThreadScriptAction::ClearLogs {
                                thread_id: tid.clone(),
                            },
                        });
                    }
                }
            });
        });
        let logs = self
            .script_logs_cache
            .get(&tid)
            .cloned()
            .unwrap_or_default();
        if logs.is_empty() {
            ui.label(
                RichText::new("Chưa có log.")
                    .size(11.0)
                    .color(pal.text_muted),
            );
        } else {
            for l in logs.iter().take(30) {
                let icon = if l.level == "error" { lucide::X } else { "·" };
                let line = format!("{} [{}] {}", icon, l.name, l.msg);
                let preview: String = line.chars().take(120).collect();
                ui.label(
                    RichText::new(preview)
                        .size(10.5)
                        .color(if l.level == "error" {
                            pal.danger_text
                        } else {
                            pal.text_muted
                        }),
                );
            }
        }
    }

    /// Editor soạn script: tên + trigger + code + nút Lưu/Chạy thử/Xóa.
    fn render_script_editor(&mut self, ui: &mut egui::Ui, pal: &ThemePalette, thread_id: &str) {
        let tid = thread_id.to_string();
        ui.label(
            RichText::new(if self.script_editing_id.is_some() {
                "Sửa script"
            } else {
                "Script mới"
            })
            .size(12.0)
            .color(pal.text_primary)
            .strong(),
        );
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tên").size(11.0).color(pal.text_secondary));
            ui.add(
                egui::TextEdit::singleline(&mut self.script_name_draft)
                    .hint_text("vd. tổng-hợp-ngày")
                    .desired_width(ui.available_width())
                    .margin(Margin::symmetric(6.0, 3.0)),
            );
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Trigger")
                    .size(11.0)
                    .color(pal.text_secondary),
            );
            egui::ComboBox::from_id_salt("script_trigger_combo")
                .selected_text(self.script_trigger_draft.clone())
                .show_ui(ui, |ui| {
                    for opt in ["manual", "on_message", "on_interval", "on_keyword"] {
                        ui.selectable_value(&mut self.script_trigger_draft, opt.to_string(), opt);
                    }
                });
            if self.script_trigger_draft == "on_interval"
                || self.script_trigger_draft == "on_keyword"
            {
                ui.add(
                    egui::TextEdit::singleline(&mut self.script_arg_draft)
                        .hint_text(if self.script_trigger_draft == "on_interval" {
                            "phút (vd. 60)"
                        } else {
                            "từ khóa (vd. deadline)"
                        })
                        .desired_width(90.0)
                        .margin(Margin::symmetric(6.0, 3.0)),
                );
            }
        });
        // Gợi ý trigger đầy đủ cho on_interval_N (UX viết tay dạng rút gọn vẫn parse được).
        if self.script_trigger_draft.starts_with("on_interval_") {
            ui.label(
                RichText::new("Gợi ý: dùng Trigger = on_interval + ô phút bên cạnh.")
                    .size(10.0)
                    .color(pal.text_muted),
            );
        }
        ui.add_space(4.0);
        let code_resp = ui.add(
            egui::TextEdit::multiline(&mut self.script_code_draft)
                .hint_text("// rhai: get_messages(thread_id, 50), thread_stats(thread_id), kv_get/kv_set, send_queued(thread_id, text), toast(msg), log(msg)")
                .desired_rows(12)
                .desired_width(f32::INFINITY)
                .code_editor()
                .margin(Margin::symmetric(6.0, 4.0)),
        );
        let _ = code_resp;
        ui.add_space(4.0);
        let mut save_req = false;
        let mut test_req = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Lưu", lucide::SAVE))
                            .size(FONT_XS)
                            .color(pal.link_text),
                    )
                    .fill(pal.soft_tint(pal.primary))
                    .stroke(Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)))
                    .rounding(Rounding::same(RADIUS_SM)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                save_req = true;
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Chạy thử", lucide::PLAY))
                            .size(FONT_XS)
                            .color(pal.link_text),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::new(1.0_f32, pal.border))
                    .rounding(Rounding::same(RADIUS_SM)),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                test_req = true;
            }
            if self.script_editing_id.is_some()
                && ui
                    .add(
                        egui::Button::new(
                            RichText::new(format!("{} Xoá", lucide::X))
                                .size(FONT_XS)
                                .color(pal.danger_text),
                        )
                        .fill(Color32::TRANSPARENT)
                        .frame(false),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
            {
                if let Some(id) = self.script_editing_id {
                    self.pending_confirm = Some(modals::PendingConfirmAction::DeleteThreadScript {
                        id,
                        thread_id: tid.clone(),
                        name: self.script_name_draft.clone(),
                    });
                } else {
                    self.script_tab = 0;
                    self.script_editing_id = None;
                }
            }
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(format!("{} Danh sách", lucide::ARROW_LEFT))
                            .size(FONT_XS)
                            .color(pal.text_muted),
                    )
                    .fill(Color32::TRANSPARENT)
                    .frame(false),
                )
                .on_hover_cursor(CursorIcon::PointingHand)
                .clicked()
            {
                self.script_tab = 0;
                self.script_editing_id = None;
            }
        });
        if save_req {
            if self.script_name_draft.trim().is_empty() {
                self.show_toast(format!(
                    "{} Nhập tên script trước khi lưu",
                    lucide::ALERT_TRIANGLE
                ));
            } else if self.script_code_draft.trim().is_empty() {
                self.show_toast(format!("{} Script rỗng — chưa lưu", lucide::ALERT_TRIANGLE));
            } else if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ThreadScriptOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::ThreadScriptAction::Save {
                        thread_id: tid.clone(),
                        edit_id: self.script_editing_id,
                        name: self.script_name_draft.clone(),
                        code: self.script_code_draft.clone(),
                        trigger: self.script_trigger_draft.clone(),
                        trigger_arg: self.script_arg_draft.clone(),
                    },
                });
            }
        }
        if test_req {
            let probe = crate::thread_script::ThreadScript {
                id: self.script_editing_id.unwrap_or(0),
                thread_id: tid.clone(),
                name: if self.script_name_draft.trim().is_empty() {
                    "chạy-thử".to_string()
                } else {
                    self.script_name_draft.clone()
                },
                code: self.script_code_draft.clone(),
                trigger: self.script_trigger_draft.clone(),
                trigger_arg: self.script_arg_draft.clone(),
                enabled: true,
                created_at: 0,
                updated_at: 0,
            };
            self.script_output = "⏳ Đang chạy thử script…".to_string();
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::ThreadScriptOp {
                    uin: self.user_uin.clone(),
                    op: super::worker::ThreadScriptAction::RunTest {
                        thread_id: tid,
                        script: probe,
                        snapshot: self.threads.clone(),
                    },
                });
            }
        }
        if !self.script_output.trim().is_empty() {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Output")
                    .size(11.0)
                    .color(pal.text_primary)
                    .strong(),
            );
            ui.label(
                RichText::new(self.script_output.clone())
                    .size(11.0)
                    .color(pal.text_secondary),
            );
        }
    }
}

/// Highlight the exact resolved row and optionally center it in the message viewport.
pub(super) fn render_quote_target(
    ui: &egui::Ui,
    rect: egui::Rect,
    scroll_pending: bool,
    color: Color32,
) {
    ui.painter().rect_stroke(
        rect.expand(2.0),
        Rounding::same(8.0),
        Stroke::new(2.0_f32, color),
    );
    if scroll_pending {
        ui.scroll_to_rect(rect, Some(Align::Center));
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(100));
}

#[derive(Debug, Clone)]
pub(crate) struct MentionCandidate {
    #[allow(dead_code)]
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub role: String,
    pub is_all: bool,
}

pub(crate) fn extract_active_mention_query(text: &str) -> Option<(usize, &str)> {
    let at_idx = text.rfind('@')?;
    if at_idx > 0 {
        let prev_char = text[..at_idx].chars().next_back()?;
        if !prev_char.is_whitespace()
            && !matches!(prev_char, '(' | '[' | '{' | '"' | '\'' | '<' | '`')
        {
            return None;
        }
    }
    let after = &text[at_idx + 1..];
    if after.contains('\n') || after.contains('\r') || after.contains(';') {
        return None;
    }
    if after.split_whitespace().count() > 3 {
        return None;
    }
    Some((at_idx, after))
}

impl ZaloGuiApp {
    /// Bắt đầu thu mic (nút 🎤). Lỗi mic/quyền → toast thân thiện, không crash.
    pub(super) fn toggle_voice_recording(&mut self) {
        if self.voice_recorder.is_some() {
            return;
        }
        match crate::audio::VoiceRecorder::start() {
            Ok(rec) => {
                self.voice_recorder = Some(rec);
                self.show_toast("Đang thu âm — bấm Gửi thoại để gửi, X để hủy");
            }
            Err(e) => {
                self.show_toast(format!("Không thu được: {e}"));
            }
        }
    }

    /// Dừng thu, encode MP3 rồi gửi qua worker (nút Gửi thoại / bấm mic lần nữa).
    pub(super) fn finish_voice_recording(&mut self, thread_id: &str, is_group: bool) {
        let Some(rec) = self.voice_recorder.take() else {
            return;
        };
        match rec.stop_and_encode() {
            Ok(record) => {
                self.show_toast(format!("⏳ Đang gửi thoại ({}s)…", record.duration_secs));
                match WORKER_TX.get() {
                    Some(tx) => {
                        // Gửi thất bại (kênh đóng) → dọn ngay, không để file mồ côi.
                        if tx
                            .send(WorkerCmd::SendVoice {
                                to_id: thread_id.to_string(),
                                is_group,
                                voice_path: record.path.clone(),
                                voice_dir: record.dir.clone(),
                                mime: record.mime.clone(),
                                duration_secs: record.duration_secs,
                            })
                            .is_err()
                        {
                            record.cleanup();
                            self.show_toast("Không gửi được thoại: kênh worker đã đóng");
                        }
                    }
                    None => {
                        record.cleanup();
                        self.show_toast("Không gửi được thoại: worker chưa sẵn sàng");
                    }
                }
            }
            Err(e) => {
                self.show_toast(format!("Không gửi được thoại: {e}"));
            }
        }
    }

    pub(super) fn render_mention_suggestion_popover(
        &mut self,
        ctx: &egui::Context,
        composer_rect: Rect,
        candidates: &[MentionCandidate],
        selected_idx: usize,
        pal: &ThemePalette,
    ) -> Option<String> {
        if candidates.is_empty() {
            return None;
        }

        let max_visible = 6;
        let item_h = 36.0_f32;
        let header_h = 28.0_f32;
        let footer_h = 24.0_f32;
        let visible_items = candidates.len().min(max_visible);
        let content_h = (visible_items as f32 * item_h) + header_h + footer_h + 16.0;
        let raw_comp_w = composer_rect.width();
        let popover_w = if raw_comp_w.is_finite() {
            raw_comp_w.clamp(280.0, 380.0_f32.max(280.0))
        } else {
            320.0
        };
        let pos = Pos2::new(
            composer_rect.left() + 8.0,
            (composer_rect.top() - content_h - 4.0).max(48.0),
        );

        let mut chosen = None;

        egui::Area::new(Id::new("zalo_composer_mention_popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos)
            .show(ctx, |ui| {
                floating_popup_frame(pal).show(ui, |ui| {
                    ui.set_width(popover_w - 20.0);

                    ui.horizontal(|ui| {
                        ui.label(semibold_text(
                            format!("{}  NHẮC ĐẾN THÀNH VIÊN (@mention)", lucide::USERS),
                            FONT_XS,
                            pal.link_text,
                        ));
                    });
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);

                    let scroll_max_h = (visible_items as f32 * item_h) + 2.0;
                    egui::ScrollArea::vertical()
                        .id_salt("mention_candidates_scroll")
                        .max_height(scroll_max_h)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (idx, cand) in candidates.iter().enumerate() {
                                let is_sel = idx == selected_idx;
                                let (row_rect, row_resp) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), item_h),
                                    Sense::click(),
                                );

                                if is_sel || row_resp.hovered() {
                                    ui.painter().rect_filled(
                                        row_rect,
                                        Rounding::same(6.0),
                                        if is_sel {
                                            pal.bg_selected
                                        } else {
                                            pal.bg_hover
                                        },
                                    );
                                }

                                let ava_center =
                                    Pos2::new(row_rect.left() + 18.0, row_rect.center().y);
                                if cand.is_all {
                                    ui.painter().circle_filled(ava_center, 12.0, pal.primary);
                                    ui.painter().text(
                                        ava_center,
                                        egui::Align2::CENTER_CENTER,
                                        "@",
                                        FontId::proportional(12.0),
                                        pal.primary_fg,
                                    );
                                } else {
                                    paint_user_avatar(
                                        ui.painter(),
                                        ava_center,
                                        12.0,
                                        &cand.name,
                                        false,
                                        cand.avatar.as_deref(),
                                        &self.sticker_textures,
                                        &mut self.loading_stickers,
                                    );
                                }

                                let name_left = row_rect.left() + 38.0;
                                let name_text = if cand.is_all {
                                    "@All".to_string()
                                } else {
                                    truncate_chars(&cand.name, 24).to_string()
                                };
                                ui.painter().text(
                                    Pos2::new(name_left, row_rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    name_text,
                                    FontId::proportional(13.0),
                                    if is_sel {
                                        pal.primary
                                    } else {
                                        pal.text_primary
                                    },
                                );

                                if !cand.role.is_empty() {
                                    let role_str = match cand.role.as_str() {
                                        "creator" | "Trưởng nhóm" => "Trưởng nhóm",
                                        "admin" | "Phó nhóm" => "Phó nhóm",
                                        other => other,
                                    };
                                    let role_col = match cand.role.as_str() {
                                        "creator" | "Trưởng nhóm" => {
                                            Color32::from_rgb(234, 179, 8)
                                        }
                                        "admin" | "Phó nhóm" => pal.primary,
                                        _ => pal.text_muted,
                                    };
                                    ui.painter().text(
                                        Pos2::new(row_rect.right() - 8.0, row_rect.center().y),
                                        egui::Align2::RIGHT_CENTER,
                                        role_str,
                                        FontId::proportional(11.0),
                                        role_col,
                                    );
                                }

                                if row_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                    chosen = Some(cand.name.clone());
                                }
                            }
                        });

                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new("↑↓ duyệt · Enter/Tab chèn · Esc huỷ")
                            .size(10.5)
                            .color(pal.text_muted),
                    );
                });
            });

        chosen
    }

    pub(super) fn resolve_mention_profile(
        &self,
        thread_id: &str,
        is_group: bool,
        msg: &ChatMessage,
        mention_name: &str,
    ) -> MentionProfileSheet {
        let clean_name = mention_name.trim().trim_start_matches('@').trim();
        let mut uid = String::new();
        let mut name = clean_name.to_string();
        let mut avatar: Option<String> = None;
        let mut role_kind = String::new();

        let raw_mentions = msg.wire_ref.fields.get("mentions").or_else(|| {
            msg.history_source
                .as_ref()
                .and_then(|s| s.pointer("/meta/mentionsList"))
        });
        if let Some(raw) = raw_mentions {
            let parsed_vec: Option<Vec<serde_json::Value>> = match raw {
                serde_json::Value::Array(a) => Some(a.clone()),
                serde_json::Value::String(s) => serde_json::from_str(s).ok(),
                _ => None,
            };
            if let Some(list) = parsed_vec {
                let utf16: Vec<u16> = msg.text.encode_utf16().collect();
                for item in list {
                    let item_uid = item
                        .get("uid")
                        .or_else(|| item.get("userId"))
                        .and_then(|v| {
                            v.as_str()
                                .map(str::to_string)
                                .or_else(|| v.as_u64().map(|n| n.to_string()))
                        })
                        .unwrap_or_default();
                    if item_uid.is_empty() {
                        continue;
                    }
                    let pos = item
                        .get("pos")
                        .and_then(|v| {
                            v.as_u64()
                                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        })
                        .map(|n| n as usize);
                    let len = item
                        .get("len")
                        .and_then(|v| {
                            v.as_u64()
                                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                        })
                        .map(|n| n as usize);
                    if let (Some(p), Some(l)) = (pos, len) {
                        if let Some(slice) = utf16.get(p..p.saturating_add(l)) {
                            if let Ok(sub) = String::from_utf16(slice) {
                                let sub_clean = sub.trim().trim_start_matches('@').trim();
                                if sub_clean.eq_ignore_ascii_case(clean_name) {
                                    uid = item_uid;
                                    break;
                                }
                            }
                        }
                    }
                }
            }
        }

        if uid.is_empty() {
            for (k, v) in &msg.resolved_mention_uids {
                let k_clean = k.trim().trim_start_matches('@').trim();
                if k_clean.eq_ignore_ascii_case(clean_name) && !v.is_empty() {
                    uid = v.clone();
                    break;
                }
            }
        }

        if let Some(members) = self.group_members_map.get(thread_id) {
            let found = if !uid.is_empty() {
                members.iter().find(|m| m.id == uid)
            } else {
                members
                    .iter()
                    .find(|m| m.name.trim().eq_ignore_ascii_case(clean_name))
            };
            if let Some(gm) = found {
                if uid.is_empty() {
                    uid = gm.id.clone();
                }
                if !gm.name.trim().is_empty() {
                    name = gm.name.trim().to_string();
                }
                if avatar.is_none() {
                    avatar = gm.avatar.clone().filter(|a| !a.is_empty());
                }
                role_kind = gm.role.clone();
            }
        }

        if let Some(thread) = self.threads.iter().find(|t| t.id == thread_id) {
            let members = &thread.presentation.members;
            let found = if !uid.is_empty() {
                members.iter().find(|m| m.id == uid)
            } else {
                members
                    .iter()
                    .find(|m| m.name.trim().eq_ignore_ascii_case(clean_name))
            };
            if let Some(gm) = found {
                if uid.is_empty() {
                    uid = gm.id.clone();
                }
                if avatar.is_none() {
                    avatar = gm.avatar.clone().filter(|a| !a.is_empty());
                }
                if role_kind.is_empty() {
                    role_kind = gm.role.clone();
                }
            }

            if uid.is_empty() && msg.sender.trim().eq_ignore_ascii_case(clean_name) {
                if msg.is_outgoing {
                    uid = self.user_uin.clone();
                } else if let Some(sid) = crate::chat::sidebar_sender_id(msg) {
                    uid = sid;
                }
            }

            if uid.is_empty()
                && msg
                    .reply_to_sender
                    .as_deref()
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case(clean_name))
            {
                if let Some(rid) = msg.reply_to_id.as_deref() {
                    if let Some(q) = thread.messages.iter().find(|candidate| {
                        crate::message_navigation::message_matches_reference(candidate, rid)
                    }) {
                        if q.is_outgoing {
                            uid = self.user_uin.clone();
                        } else if let Some(sid) = crate::chat::sidebar_sender_id(q) {
                            uid = sid;
                        }
                    }
                }
            }
        }

        if let Some(th) = self.threads.iter().find(|th| {
            !th.is_group
                && ((!uid.is_empty() && th.id == uid)
                    || (uid.is_empty() && th.name.trim().eq_ignore_ascii_case(clean_name)))
        }) {
            if uid.is_empty() {
                uid = th.id.clone();
            }
            if avatar.is_none() {
                avatar = th.avatar.clone().filter(|a| !a.is_empty());
            }
        }

        if let Some(fp) = self.feed_friend_profiles.iter().find(|fp| {
            (!uid.is_empty() && fp.uid == uid)
                || (uid.is_empty()
                    && (fp.display_name.trim().eq_ignore_ascii_case(clean_name)
                        || fp.zalo_name.trim().eq_ignore_ascii_case(clean_name)))
        }) {
            if uid.is_empty() {
                uid = fp.uid.clone();
            }
            if avatar.is_none() && !fp.avatar_url.is_empty() {
                avatar = Some(fp.avatar_url.clone());
            }
        }

        if (!self.user_uin.is_empty() && uid == self.user_uin)
            || (uid.is_empty()
                && !self.user_name.is_empty()
                && self.user_name.trim().eq_ignore_ascii_case(clean_name))
        {
            if uid.is_empty() {
                uid = self.user_uin.clone();
            }
            if avatar.is_none() {
                avatar = self.user_avatar.clone();
            }
        }

        let is_friend = !uid.is_empty()
            && self
                .friend_status_map
                .get(&uid)
                .is_some_and(|st| *st == crate::chat::FriendshipStatus::Friend);

        let role_label = match role_kind.as_str() {
            "creator" | "Trưởng nhóm" => "Trưởng nhóm".to_string(),
            "admin" | "Phó nhóm" => "Phó nhóm".to_string(),
            "member" => "Thành viên nhóm".to_string(),
            _ if !uid.is_empty() && uid == self.user_uin => "Tài khoản của bạn".to_string(),
            _ if is_friend => "Bạn bè".to_string(),
            _ if is_group => "Thành viên nhóm".to_string(),
            _ => "Người dùng Zalo".to_string(),
        };

        MentionProfileSheet {
            uid,
            name,
            avatar,
            role_label,
            role_kind,
            thread_id: thread_id.to_string(),
            is_group_context: is_group,
        }
    }

    // ── Chat Folders (WaveA3) ─────────────────────────────────────
    /// `true` khi thread lọt qua rule của folder đang active ("": mọi thread).
    pub(super) fn thread_passes_active_folder(&self, t: &crate::chat::Thread) -> bool {
        let name = self.settings.active_chat_folder.trim();
        if name.is_empty() {
            return true;
        }
        let Some(f) = self.settings.chat_folders.iter().find(|f| f.name == name) else {
            return true;
        };
        self.thread_matches_folder(t, f)
    }

    /// Rule match thuần (test được): label/direct/group/unread/thread_ids.
    /// Rỗng rule (`is_empty_rule`) = mọi thread.
    pub(super) fn thread_matches_folder(
        &self,
        t: &crate::chat::Thread,
        f: &crate::gui::ChatFolder,
    ) -> bool {
        if f.is_empty_rule() {
            return true;
        }
        if !f.thread_ids.is_empty() && f.thread_ids.iter().any(|id| id == &t.id) {
            return true;
        }
        if f.only_direct && t.is_group {
            return false;
        }
        if f.only_groups && !t.is_group {
            return false;
        }
        if f.only_unread && self.unread_counts.get(&t.id).copied().unwrap_or(0) == 0 {
            return false;
        }
        if !f.matches_label(&t.id, &self.settings.thread_labels) {
            return false;
        }
        // Có ít nhất 1 rule loại trừ pass → lọt.
        f.only_direct || f.only_groups || f.only_unread || !f.labels.is_empty()
    }

    /// Tổng unread của mọi thread lọt folder (badge trên tab).
    pub(super) fn folder_unread_count(&self, f: &crate::gui::ChatFolder) -> usize {
        self.threads
            .iter()
            .filter(|t| self.thread_matches_folder(t, f))
            .map(|t| self.unread_counts.get(&t.id).copied().unwrap_or(0))
            .sum()
    }

    /// 1 chip tab folder: tên + badge unread. Trả `true` khi được bấm.
    pub(super) fn folder_tab_chip(
        ui: &mut egui::Ui,
        pal: &ThemePalette,
        name: &str,
        unread: usize,
        active: bool,
    ) -> bool {
        let label = if unread > 0 {
            format!("{name} ({unread})")
        } else {
            name.to_string()
        };
        let (rect, resp) = ui.allocate_exact_size(
            Vec2::new(
                ui.fonts(|f| {
                    f.layout_no_wrap(label.clone(), FontId::proportional(12.0), pal.text_primary)
                        .size()
                        .x
                }) + 20.0,
                24.0,
            ),
            Sense::click(),
        );
        let bg = if active {
            pal.soft_tint(pal.primary)
        } else if resp.hovered() {
            pal.bg_hover
        } else {
            pal.bg_input
        };
        ui.painter().rect_filled(rect, Rounding::same(12.0), bg);
        if active {
            ui.painter().rect_stroke(
                rect,
                Rounding::same(12.0),
                Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)),
            );
        }
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            label,
            FontId::proportional(12.0),
            if active {
                pal.primary_hover
            } else {
                pal.text_secondary
            },
        );
        resp.on_hover_cursor(CursorIcon::PointingHand).clicked()
    }
    // ── Message reminders (WaveA1) ──────────────────────────────────
    /// Mở picker nhanh sau menu "Nhắc tôi về tin này".
    pub(super) fn open_remind_picker(&mut self, thread_id: &str, m: &crate::chat::ChatMessage) {
        let preview: String = m.text.chars().take(140).collect();
        let preview = if preview.trim().is_empty() {
            "[Tin nhắn không có text]".to_string()
        } else {
            preview
        };
        self.remind_pick_msg = Some((thread_id.to_string(), m.id.clone(), preview));
        self.remind_custom_open = false;
        self.remind_custom_input.clear();
        self.remind_custom_err = None;
        self.refresh_draft_reminder_cache();
    }

    /// Lưu 1 reminder qua worker (gọi từ picker/modal). Trả `Ok(())` hoặc message lỗi.
    pub(super) fn save_reminder_at(&mut self, due_at: i64) -> Result<(), String> {
        let (thread_id, msg_id, preview) = match self.remind_pick_msg.clone() {
            Some(v) => v,
            None => return Err("Chưa chọn tin nhắn để nhắc".into()),
        };
        let now_sec = crate::login::unix_now();
        let Some(tx) = WORKER_TX.get() else {
            return Err("Worker chưa sẵn sàng".into());
        };
        let _ = tx.send(WorkerCmd::AddReminder {
            uin: self.user_uin.clone(),
            thread_id,
            msg_id,
            due_at,
            preview,
            now_sec,
        });
        self.remind_pick_msg = None;
        self.remind_custom_open = false;
        self.remind_custom_input.clear();
        self.remind_custom_err = None;
        Ok(())
    }

    /// Render picker nhanh + modal quản lý reminder. Gọi cuối `render_chat_workspace`.
    pub(super) fn render_reminder_ui(&mut self, ctx: &egui::Context, pal: &ThemePalette) {
        // Toast reminder tới giờ: banner click được → nhảy tới tin (tái dùng QuoteJump).
        if !self.reminder_due_pending.is_empty() {
            let items = self.reminder_due_pending.clone();
            let first = &items[0];
            let preview: String = first.text_preview.chars().take(90).collect();
            let extra = if items.len() > 1 {
                format!(" (+{} nhắc khác)", items.len() - 1)
            } else {
                String::new()
            };
            let screen = ctx.screen_rect();
            egui::Area::new(egui::Id::new("reminder_due_banner"))
                .order(egui::Order::Foreground)
                .fixed_pos(Pos2::new(
                    (screen.right() - 360.0).max(80.0),
                    screen.bottom() - 92.0,
                ))
                .show(ctx, |ui| {
                    floating_popup_frame(pal).show(ui, |ui| {
                        ui.set_min_width(320.0);
                        ui.label(semibold_text(
                            format!("{} Nhắc tin: {preview}{extra}", lucide::CLOCK),
                            FONT_MD,
                            pal.text_primary,
                        ));
                        ui.add_space(SPACE_XS);
                        ui.horizontal(|ui| {
                            let jump_label = if items.len() > 1 {
                                format!("Xem ngay ({} nhắc)", items.len())
                            } else {
                                "Xem ngay".to_string()
                            };
                            if btn_primary(ui, jump_label, pal).clicked() {
                                let (tid, mid) = (first.thread_id.clone(), first.msg_id.clone());
                                self.jump_to_reminder(&tid, &mid);
                            }
                            if btn_secondary(ui, "Để sau", pal).clicked() {
                                self.reminder_due_pending.clear();
                            }
                        });
                    });
                });
        }
        // Picker nhanh: +15m / +1h / tối nay 21h / mai 8h / tuỳ chọn.
        let mut save_at: Option<i64> = None;
        let now_sec = crate::login::unix_now();
        if let Some((tid, mid, preview)) = self.remind_pick_msg.clone() {
            let mut close_picker = false;
            let mut open_list = false;
            let out = modals::show_modal(
                ctx,
                pal,
                modals::ModalConfig {
                    id: "remind_picker",
                    title: "Nhắc tôi về tin này",
                    icon: Some(lucide::CLOCK),
                    max_width: 380.0,
                    max_height: None,
                    dismissible: true,
                    scrollable: true,
                    padding: Margin::symmetric(SPACE_XL, 18.0),
                },
                |ui, inner_w| {
                    ui.label(
                        RichText::new(format!(
                            "“{}”",
                            preview.chars().take(80).collect::<String>()
                        ))
                        .size(FONT_MD)
                        .color(pal.text_primary)
                        .italics(),
                    );
                    ui.add_space(SPACE_SM);
                    let quick: [(&str, i64); 4] = [
                        ("+15 phút", now_sec + 15 * 60),
                        ("+1 giờ", now_sec + 3600),
                        (
                            "Tối nay (21:00)",
                            crate::scheduler::parse_custom_schedule_input("21:00", now_sec)
                                .unwrap_or(now_sec + 3 * 3600),
                        ),
                        (
                            "Mai 8h",
                            crate::scheduler::parse_custom_schedule_input(
                                "08:00",
                                now_sec + 86_400,
                            )
                            .unwrap_or(now_sec + 12 * 3600),
                        ),
                    ];
                    for (label, ts) in quick {
                        let q_txt =
                            format!("{label} · {}", crate::scheduler::format_schedule_time(ts));
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(q_txt).size(FONT_MD).color(pal.text_primary),
                                )
                                .fill(pal.surface_subtle)
                                .stroke(Stroke::new(1.0_f32, pal.border))
                                .rounding(Rounding::same(RADIUS_MD))
                                .min_size(Vec2::new(inner_w, BTN_HEIGHT_MD)),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .clicked()
                        {
                            save_at = Some(ts);
                        }
                    }
                    ui.add_space(SPACE_SM);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Tuỳ chọn:")
                                .size(FONT_SM)
                                .color(pal.text_secondary),
                        );
                        let cid = Id::new("remind_custom_input_edit");
                        let cfocused = ui.memory(|m| m.has_focus(cid));
                        let in_w = (inner_w - 138.0).max(110.0);
                        let mut te_resp_opt: Option<egui::Response> = None;
                        styled_input_frame(pal, cfocused).show(ui, |ui| {
                            let r = ui.add_sized(
                                [in_w, 22.0],
                                egui::TextEdit::singleline(&mut self.remind_custom_input)
                                    .id(cid)
                                    .frame(false)
                                    .hint_text("08:00, +30m, 31/12 09:30…"),
                            );
                            if r.changed() {
                                self.remind_custom_err = None;
                            }
                            te_resp_opt = Some(r);
                        });
                        let commit = te_resp_opt.as_ref().is_some_and(|r| {
                            (r.lost_focus() || r.has_focus())
                                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        });
                        if btn_primary(ui, "Lưu", pal).clicked() || commit {
                            match crate::scheduler::parse_custom_schedule_input(
                                &self.remind_custom_input,
                                now_sec,
                            ) {
                                Ok(ts) => {
                                    self.remind_custom_err = None;
                                    save_at = Some(ts);
                                }
                                Err(e) => {
                                    self.remind_custom_err = Some(e);
                                }
                            }
                        }
                    });
                    if let Some(ref e) = self.remind_custom_err {
                        ui.add_space(SPACE_XS);
                        ui.label(RichText::new(e).size(FONT_SM).color(pal.danger_text));
                    }
                    ui.add_space(SPACE_MD);
                    ui.horizontal(|ui| {
                        if btn_secondary(ui, "Danh sách nhắc", pal).clicked() {
                            open_list = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_secondary(ui, "Đóng", pal).clicked() {
                                close_picker = true;
                            }
                        });
                    });
                    let _ = (&tid, &mid);
                },
            );
            if open_list {
                self.reminder_modal_open = true;
            }
            if out.closed || close_picker {
                self.remind_pick_msg = None;
                self.remind_custom_open = false;
                self.remind_custom_err = None;
            }
        }
        if let Some(ts) = save_at {
            if let Err(e) = self.save_reminder_at(ts) {
                self.show_toast(format!("{} {e}", lucide::ALERT_TRIANGLE));
            }
            let _ = ctx;
        }
        // Modal quản lý list reminder (xem/xoá/nhảy tới).
        if self.reminder_modal_open {
            let mut close = false;
            let mut jump: Option<(String, String)> = None;
            let mut del: Option<i64> = None;
            let now_lbl = crate::login::unix_now();
            let list_title = format!("Tin cần nhắc ({})", self.reminder_items.len());
            let out = modals::show_modal(
                ctx,
                pal,
                modals::ModalConfig {
                    id: "reminder_list_modal",
                    title: &list_title,
                    icon: Some(lucide::CLOCK),
                    max_width: 460.0,
                    max_height: None,
                    dismissible: true,
                    scrollable: false,
                    padding: Margin::symmetric(SPACE_XL, 18.0),
                },
                |ui, inner_w| {
                    if self.reminder_items.is_empty() {
                        ui.label(
                            RichText::new("Chưa có tin nào được nhắc. Chuột phải vào tin → “Nhắc tôi về tin này”.")
                                .size(FONT_SM)
                                .color(pal.text_secondary),
                        );
                    } else {
                        let max_list_h = (ui.ctx().screen_rect().height() * 0.45).max(120.0);
                        egui::ScrollArea::vertical()
                            .max_height(max_list_h)
                            .show(ui, |ui| {
                                for r in self.reminder_items.clone() {
                                    ui.horizontal(|ui| {
                                        let col_w = (inner_w - 135.0).max(120.0);
                                        ui.vertical(|ui| {
                                            ui.set_max_width(col_w);
                                            let pv: String =
                                                r.text_preview.chars().take(60).collect();
                                            ui.label(semibold_text(
                                                if pv.is_empty() {
                                                    "(không có text)".to_string()
                                                } else {
                                                    pv
                                                },
                                                FONT_MD,
                                                pal.text_primary,
                                            ));
                                            ui.label(
                                                RichText::new(
                                                    crate::scheduler::format_reminder_time(
                                                        r.due_at, now_lbl,
                                                    ),
                                                )
                                                .size(FONT_XS)
                                                .color(pal.text_secondary),
                                            );
                                        });
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if btn_danger_soft(
                                                    ui,
                                                    format!("{} Xoá", lucide::TRASH_2),
                                                    pal,
                                                )
                                                .clicked()
                                                {
                                                    del = Some(r.id);
                                                }
                                                if btn_secondary(ui, "Xem", pal).clicked() {
                                                    jump = Some((
                                                        r.thread_id.clone(),
                                                        r.msg_id.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    ui.separator();
                                }
                            });
                    }
                    ui.add_space(SPACE_SM);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_secondary(ui, "Đóng", pal).clicked() {
                            close = true;
                        }
                    });
                },
            );
            if let Some((tid, mid)) = jump {
                self.reminder_modal_open = false;
                self.jump_to_reminder(&tid, &mid);
            }
            if let Some(id) = del {
                if let Some(tx) = WORKER_TX.get() {
                    let _ = tx.send(WorkerCmd::DeleteReminder {
                        uin: self.user_uin.clone(),
                        id,
                    });
                }
            }
            if out.closed || close {
                self.reminder_modal_open = false;
            }
        }
    }
}
