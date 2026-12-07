//! Stateless atomic UI primitives enforcing the Zalo PC + Swiss Grid design system.

use super::theme::*;
use super::*;

/// Paints a single crisp `1.0px` horizontal divider along the top inner edge of `rect`.
pub(in crate::gui) fn hairline_top(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    let y = rect.top() + 0.5;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, pal.border),
    );
}

/// Paints a single crisp `1.0px` horizontal divider along the bottom inner edge of `rect`.
pub(in crate::gui) fn hairline_bottom(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    let y = rect.bottom() - 0.5;
    painter.line_segment(
        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
        Stroke::new(1.0_f32, pal.border),
    );
}

/// Paints a single crisp `1.0px` vertical divider along the right inner edge of `rect`.
pub(in crate::gui) fn hairline_right(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    let x = rect.right() - 0.5;
    painter.line_segment(
        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
        Stroke::new(1.0_f32, pal.border),
    );
}

/// Paints a single crisp `1.0px` vertical divider along the left inner edge of `rect`.
pub(in crate::gui) fn hairline_left(painter: &egui::Painter, rect: Rect, pal: &ThemePalette) {
    let x = rect.left() + 0.5;
    painter.line_segment(
        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
        Stroke::new(1.0_f32, pal.border),
    );
}

/// Computes directional corner rounding (`RADIUS_LG` outer vs `RADIUS_XS` inner turn seam)
/// for grouped chat bubbles from consecutive messages by the same sender.
pub(in crate::gui) fn grouped_bubble_rounding(
    is_outgoing: bool,
    prev_same_sender: bool,
    next_same_sender: bool,
) -> Rounding {
    let inner_top = if prev_same_sender {
        RADIUS_XS
    } else {
        RADIUS_LG
    };
    let inner_bottom = if next_same_sender {
        RADIUS_XS
    } else {
        RADIUS_LG
    };
    if is_outgoing {
        Rounding {
            nw: RADIUS_LG,
            sw: RADIUS_LG,
            ne: inner_top,
            se: inner_bottom,
        }
    } else {
        Rounding {
            nw: inner_top,
            sw: inner_bottom,
            ne: RADIUS_LG,
            se: RADIUS_LG,
        }
    }
}

/// Renders a fixed `WORKSPACE_HEADER_H` (`56.0px`) panel header with `bg_sidebar` fill,
/// consistent horizontal padding, vertical centering, and a single bottom hairline seam.
#[doc(hidden)]
pub fn panel_header(
    ui: &mut egui::Ui,
    width: f32,
    pad_x: f32,
    pal: &ThemePalette,
    add_contents: impl FnOnce(&mut egui::Ui),
) -> Rect {
    let (hdr_rect, _) = ui.allocate_exact_size(
        Vec2::new(width.max(40.0), WORKSPACE_HEADER_H),
        Sense::hover(),
    );
    ui.painter()
        .rect_filled(hdr_rect, Rounding::ZERO, pal.bg_sidebar);
    let inner_rect = hdr_rect.shrink2(Vec2::new(pad_x, 0.0));
    let mut child_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    child_ui.set_clip_rect(hdr_rect.intersect(ui.clip_rect()));
    add_contents(&mut child_ui);
    hairline_bottom(ui.painter(), hdr_rect, pal);
    hdr_rect
}

/// Configuration for [`search_input`].
pub(in crate::gui) struct SearchInputOpts<'a> {
    pub id: Id,
    pub width: f32,
    pub height: f32,
    pub hint: &'a str,
    pub tooltip: Option<&'a str>,
    pub clear_tooltip: &'a str,
    pub is_ime_busy: bool,
}

/// Interaction state returned by [`search_input`].
pub(in crate::gui) struct SearchInputOutcome {
    pub response: egui::Response,
    pub cleared: bool,
}

/// Unified search field (`RADIUS_MD = 8px`) with prefix magnifying glass, clipped singleline
/// `TextEdit`, focus border ring, and trailing clear (`X`) button when non-empty.
pub(in crate::gui) fn search_input(
    ui: &mut egui::Ui,
    query: &mut String,
    pal: &ThemePalette,
    opts: SearchInputOpts<'_>,
) -> SearchInputOutcome {
    let has_q = !query.is_empty();
    let (box_rect, _) =
        ui.allocate_exact_size(Vec2::new(opts.width.max(72.0), opts.height), Sense::hover());
    ui.painter()
        .rect_filled(box_rect, Rounding::same(RADIUS_MD), pal.bg_input);

    let edit_min_x = box_rect.left() + 30.0;
    let edit_max_x = (box_rect.right() - if has_q { 28.0 } else { 10.0 }).max(edit_min_x + 24.0);
    let edit_rect = Rect::from_min_max(
        Pos2::new(edit_min_x, box_rect.top() + 4.0),
        Pos2::new(edit_max_x, box_rect.bottom() - 4.0),
    );
    let mut edit_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(edit_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    edit_ui.set_clip_rect(edit_rect.intersect(ui.clip_rect()));
    let mut s_resp = edit_ui.add(
        egui::TextEdit::singleline(query)
            .id(opts.id)
            .frame(false)
            .clip_text(true)
            .hint_text(opts.hint)
            .desired_width(edit_rect.width()),
    );
    if let Some(tip) = opts.tooltip {
        s_resp = s_resp.on_hover_text(tip);
    }
    if opts.is_ime_busy && s_resp.lost_focus() {
        s_resp.request_focus();
    }

    let active = s_resp.has_focus() || has_q;
    ui.painter().rect_stroke(
        box_rect,
        Rounding::same(RADIUS_MD),
        Stroke::new(
            if s_resp.has_focus() { 1.3_f32 } else { 1.0_f32 },
            if s_resp.has_focus() {
                pal.primary
            } else if has_q {
                pal.soft_stroke(pal.primary)
            } else {
                pal.border
            },
        ),
    );
    draw_icon_search(
        ui.painter(),
        Pos2::new(box_rect.left() + 15.0, box_rect.center().y),
        13.5,
        if active {
            pal.primary_hover
        } else {
            pal.text_muted
        },
    );

    let mut cleared = false;
    if has_q {
        let clr_rect = Rect::from_center_size(
            Pos2::new(box_rect.right() - 14.0, box_rect.center().y),
            Vec2::splat(18.0),
        );
        let clr_resp = ui.interact(clr_rect, opts.id.with("clear"), Sense::click());
        if clr_resp.hovered() {
            ui.painter()
                .circle_filled(clr_rect.center(), 8.5, pal.bg_hover);
        }
        draw_lucide_icon(
            ui.painter(),
            clr_rect.center(),
            lucide::X,
            10.5,
            if clr_resp.hovered() {
                pal.text_primary
            } else {
                pal.text_muted
            },
        );
        if clr_resp
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(opts.clear_tooltip)
            .clicked()
        {
            query.clear();
            cleared = true;
            s_resp.request_focus();
        }
    }

    SearchInputOutcome {
        response: s_resp,
        cleared,
    }
}

/// Full-width secondary button with centered label even inside `top_down(Align::Min)` panels.
pub(in crate::gui) fn full_width_secondary_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    height: f32,
    pal: &ThemePalette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(40.0), height), Sense::click());
    let bg = if resp.hovered() {
        pal.bg_hover
    } else {
        pal.bg_elevated
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_MD), bg);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(RADIUS_MD),
        Stroke::new(1.0_f32, pal.border),
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::new(FONT_SM, semibold_family_for(ui)),
        pal.text_primary,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Centered Slack/Discord/Linear-style global search & command palette trigger inside the `36px` TitleBar.
pub(in crate::gui) fn titlebar_search_pill(
    ui: &mut egui::Ui,
    rect: Rect,
    id: Id,
    pal: &ThemePalette,
    is_compact: bool,
) -> egui::Response {
    let resp = ui.interact(rect, id, Sense::click());
    let hovered = resp.hovered();
    let fill = if hovered { pal.bg_hover } else { pal.bg_input };
    let border_col = if hovered {
        pal.soft_stroke(pal.primary)
    } else {
        pal.border
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_MD), fill);
    ui.painter().rect_stroke(
        rect,
        Rounding::same(RADIUS_MD),
        Stroke::new(1.0_f32, border_col),
    );

    let shortcut_txt = if cfg!(target_os = "macos") {
        "Cmd+K"
    } else {
        "Ctrl+K"
    };

    if is_compact {
        draw_icon_search(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            12.5,
            if hovered {
                pal.text_primary
            } else {
                pal.text_muted
            },
        );
        ui.painter().text(
            Pos2::new(rect.left() + 26.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            shortcut_txt,
            FontId::proportional(FONT_XS),
            pal.text_muted,
        );
    } else if rect.width() < 110.0 {
        draw_icon_search(
            ui.painter(),
            rect.center(),
            13.0,
            if hovered {
                pal.primary_hover
            } else {
                pal.text_muted
            },
        );
    } else {
        draw_icon_search(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            13.0,
            if hovered {
                pal.primary_hover
            } else {
                pal.text_muted
            },
        );
        let kbd_w = 48.0;
        let kbd_rect = Rect::from_min_max(
            Pos2::new(rect.right() - kbd_w - 6.0, rect.center().y - 9.0),
            Pos2::new(rect.right() - 6.0, rect.center().y + 9.0),
        );
        let label_clip = Rect::from_min_max(
            Pos2::new(rect.left() + 26.0, rect.top()),
            Pos2::new(
                (kbd_rect.left() - 8.0).max(rect.left() + 28.0),
                rect.bottom(),
            ),
        );
        let label_txt = if rect.width() < 300.0 {
            "Tìm kiếm…"
        } else {
            "Tìm hội thoại, liên hệ hoặc lệnh…"
        };
        ui.painter().with_clip_rect(label_clip).text(
            Pos2::new(rect.left() + 28.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            label_txt,
            FontId::proportional(FONT_SM),
            if hovered {
                pal.text_secondary
            } else {
                pal.text_muted
            },
        );
        ui.painter()
            .rect_filled(kbd_rect, Rounding::same(RADIUS_XS), pal.surface_subtle);
        ui.painter().rect_stroke(
            kbd_rect,
            Rounding::same(RADIUS_XS),
            Stroke::new(1.0_f32, pal.border),
        );
        ui.painter().text(
            kbd_rect.center(),
            egui::Align2::CENTER_CENTER,
            shortcut_txt,
            FontId::proportional(10.5),
            pal.text_secondary,
        );
    }

    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            Rounding::same(RADIUS_MD + 1.0),
            Stroke::new(1.5_f32, pal.primary),
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text("Tìm kiếm nhanh & chuyển hội thoại (Ctrl+K)")
}

/// High-contrast composer Send CTA respecting accessible disabled state (`surface_subtle` + `border` + `text_muted`).
pub(in crate::gui) fn composer_send_button(
    ui: &mut egui::Ui,
    width: f32,
    height: f32,
    can_send: bool,
    compact: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    let (bg, fg, stroke) = if !can_send {
        (
            pal.surface_subtle,
            pal.text_muted,
            Stroke::new(1.0_f32, pal.border),
        )
    } else if resp.hovered() {
        (pal.primary_hover, pal.primary_fg, Stroke::NONE)
    } else {
        (pal.primary, pal.primary_fg, Stroke::NONE)
    };
    ui.painter()
        .rect_filled(rect, Rounding::same(RADIUS_PILL), bg);
    if stroke != Stroke::NONE {
        ui.painter()
            .rect_stroke(rect, Rounding::same(RADIUS_PILL), stroke);
    }
    if !compact {
        ui.painter().text(
            Pos2::new(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Gửi",
            FontId::new(FONT_MD, semibold_family_for(ui)),
            fg,
        );
        draw_icon_send(
            ui.painter(),
            Pos2::new(rect.right() - 16.0, rect.center().y),
            13.5,
            fg,
        );
    } else {
        draw_icon_send(ui.painter(), rect.center(), 15.5, fg);
    }
    if resp.has_focus() {
        ui.painter().rect_stroke(
            rect.expand(1.0),
            Rounding::same(RADIUS_PILL),
            Stroke::new(1.5_f32, pal.primary),
        );
    }
    resp.on_hover_cursor(if can_send {
        CursorIcon::PointingHand
    } else {
        CursorIcon::Default
    })
}
