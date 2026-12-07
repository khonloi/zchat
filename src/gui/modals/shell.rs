use super::*;

/// Declarative configuration for a unified centered modal dialog.
#[derive(Clone, Copy)]
#[doc(hidden)]
pub struct ModalConfig<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub icon: Option<&'a str>,
    pub max_width: f32,
    pub max_height: Option<f32>,
    pub dismissible: bool,
    pub scrollable: bool,
    pub padding: Margin,
}

impl<'a> ModalConfig<'a> {
    /// Standard dismissible, scrollable modal configuration (`Margin::symmetric(20.0, 18.0)`).
    #[doc(hidden)]
    pub fn standard(id: &'a str, title: &'a str, max_width: f32) -> Self {
        Self {
            id,
            title,
            icon: None,
            max_width,
            max_height: None,
            dismissible: true,
            scrollable: true,
            padding: Margin::symmetric(SPACE_XL, 18.0),
        }
    }
}

/// Result returned by [`show_modal`].
#[derive(Clone, Copy, Debug)]
#[doc(hidden)]
pub struct ModalOutcome {
    pub closed: bool,
    pub card_rect: Rect,
}

/// Render a unified centered modal dialog with themed scrim, consuming `Esc` dismissal,
/// click-outside backdrop dismissal, consistent header close button, and `480×360` clamping.
#[doc(hidden)]
pub fn show_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    cfg: ModalConfig<'_>,
    add_contents: impl FnOnce(&mut egui::Ui, f32),
) -> ModalOutcome {
    let mut closed = false;
    if cfg.dismissible && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        closed = true;
    }

    let screen = ctx.screen_rect();
    let scrim_id = Id::new((cfg.id, "scrim"));
    let scrim_resp = egui::Area::new(scrim_id)
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter().rect_filled(rect, Rounding::ZERO, pal.scrim_bg);
            if cfg.dismissible && resp.clicked() {
                closed = true;
            }
        })
        .response;
    ctx.move_to_top(scrim_resp.layer_id);

    let max_w = (screen.width() - 32.0).min(cfg.max_width).max(240.0);
    let max_h_limit = cfg
        .max_height
        .unwrap_or_else(|| (screen.height() - 32.0).max(160.0));
    let max_h = (screen.height() - 32.0).min(max_h_limit).max(160.0);
    let inner_w = (max_w - cfg.padding.left - cfg.padding.right).max(160.0);

    let card_id = Id::new((cfg.id, "card"));
    let area_resp = egui::Area::new(card_id)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            egui::Frame::none()
                .fill(pal.bg_elevated)
                .stroke(Stroke::new(1.0_f32, pal.border))
                .rounding(Rounding::same(RADIUS_MODAL))
                .shadow(pal.modal_shadow())
                .inner_margin(cfg.padding)
                .show(ui, |ui| {
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.set_max_height(max_h - cfg.padding.top - cfg.padding.bottom);

                    ui.horizontal(|ui| {
                        if let Some(ic) = cfg.icon {
                            let (ir, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                            draw_lucide_icon(ui.painter(), ir.center(), ic, 16.0, pal.link_text);
                            ui.add_space(2.0);
                        }
                        let title_max_w = (inner_w - 40.0).max(100.0);
                        ui.add_sized(
                            [title_max_w, 24.0],
                            egui::Label::new(semibold_text_ui(
                                ui,
                                cfg.title,
                                FONT_H2,
                                pal.text_primary,
                            ))
                            .truncate(),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if cfg.dismissible
                                && icon_button(
                                    ui,
                                    pal,
                                    lucide::X,
                                    IconBtnOpts {
                                        size: Vec2::splat(ICON_BTN_SM),
                                        rounding: RADIUS_SM,
                                        icon_size: 14.0,
                                        active: false,
                                        danger: false,
                                        tooltip: Some("Đóng (Esc)"),
                                    },
                                )
                                .clicked()
                            {
                                closed = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(10.0);

                    if cfg.scrollable {
                        let body_max_h = (max_h - 92.0).max(100.0);
                        egui::ScrollArea::vertical()
                            .id_salt((cfg.id, "scroll"))
                            .max_height(body_max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_min_width(inner_w);
                                ui.set_max_width(inner_w);
                                add_contents(ui, inner_w);
                            });
                    } else {
                        add_contents(ui, inner_w);
                    }
                });
        });
    ctx.move_to_top(area_resp.response.layer_id);

    ModalOutcome {
        closed,
        card_rect: area_resp.response.rect,
    }
}

/// Render a standardized right-aligned modal footer: `[Cancel]` to the left of `[Primary/Danger]`.
/// Returns `(cancelled, confirmed)`.
pub(in crate::gui) fn modal_footer_right(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    cancel_label: &str,
    confirm_label: &str,
    confirm_tone: BtnTone,
    confirm_enabled: bool,
) -> (bool, bool) {
    let mut cancelled = false;
    let mut confirmed = false;
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), BTN_HEIGHT_MD),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.add_enabled_ui(confirm_enabled, |ui| {
                if themed_button(ui, confirm_label, confirm_tone, BTN_HEIGHT_MD, pal).clicked() {
                    confirmed = true;
                }
            });
            ui.add_space(SPACE_SM);
            if btn_secondary(ui, cancel_label, pal).clicked() {
                cancelled = true;
            }
        },
    );
    (cancelled, confirmed)
}

/// Render a standardized confirmation modal.
/// Returns `Some(true)` on confirm, `Some(false)` on cancel/Esc/backdrop, or `None` while open.
pub(in crate::gui) fn show_confirm_modal(
    ctx: &egui::Context,
    pal: &ThemePalette,
    id: &str,
    title: &str,
    message: &str,
    confirm_label: &str,
    danger_solid: bool,
) -> Option<bool> {
    let mut result = None;
    let out = show_modal(
        ctx,
        pal,
        ModalConfig {
            id,
            title,
            icon: Some(lucide::ALERT_TRIANGLE),
            max_width: 400.0,
            max_height: None,
            dismissible: true,
            scrollable: false,
            padding: Margin::symmetric(SPACE_XL, 18.0),
        },
        |ui, _iw| {
            ui.label(
                RichText::new(message)
                    .size(FONT_MD)
                    .color(pal.text_secondary),
            );
            ui.add_space(SPACE_LG);
            let tone = if danger_solid {
                BtnTone::DangerSolid
            } else {
                BtnTone::DangerSoft
            };
            let (cancelled, confirmed) =
                modal_footer_right(ui, pal, "Huỷ", confirm_label, tone, true);
            if confirmed {
                result = Some(true);
            } else if cancelled {
                result = Some(false);
            }
        },
    );
    if result.is_none() && out.closed {
        result = Some(false);
    }
    result
}
