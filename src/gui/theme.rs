use super::*;

// ---------------------------------------------------------------------------
// Semantic Design System Tokens (UI/UX Pro Max — Minimalism & Swiss Style)
// ---------------------------------------------------------------------------

/// Shared UI design-scale constants (Minimalism & Swiss Style).
#[allow(dead_code)]
pub(in crate::gui) const RADIUS_XS: f32 = 4.0;
pub(in crate::gui) const RADIUS_SM: f32 = 6.0;
pub(in crate::gui) const RADIUS_MD: f32 = 8.0;
pub(in crate::gui) const RADIUS_LG: f32 = 12.0;
pub(in crate::gui) const RADIUS_MODAL: f32 = 14.0;
pub(in crate::gui) const RADIUS_PILL: f32 = 999.0;

pub(in crate::gui) const FONT_XS: f32 = 11.0;
pub(in crate::gui) const FONT_SM: f32 = 12.0;
pub(in crate::gui) const FONT_MD: f32 = 13.0;
pub(in crate::gui) const FONT_BODY: f32 = 14.0;
pub(in crate::gui) const FONT_H3: f32 = 15.0;
pub(in crate::gui) const FONT_H2: f32 = 16.0;
#[allow(dead_code)]
pub(in crate::gui) const FONT_H1: f32 = 18.0;

pub(in crate::gui) const SPACE_XS: f32 = 4.0;
pub(in crate::gui) const SPACE_SM: f32 = 8.0;
pub(in crate::gui) const SPACE_MD: f32 = 12.0;
pub(in crate::gui) const SPACE_LG: f32 = 16.0;
pub(in crate::gui) const SPACE_XL: f32 = 20.0;

pub(in crate::gui) const BTN_HEIGHT_SM: f32 = 26.0;
pub(in crate::gui) const BTN_HEIGHT_MD: f32 = 30.0;
pub(in crate::gui) const BTN_HEIGHT_LG: f32 = 36.0;
pub(in crate::gui) const ICON_BTN_SM: f32 = 28.0;
#[allow(dead_code)]
pub(in crate::gui) const ICON_BTN_MD: f32 = 34.0;
pub(in crate::gui) const NAV_BTN_SIZE: f32 = 42.0;
#[doc(hidden)]
pub const TITLEBAR_H: f32 = 36.0;
#[doc(hidden)]
pub const WORKSPACE_HEADER_H: f32 = 56.0;
pub(in crate::gui) const NAV_RAIL_W: f32 = 60.0;
pub(in crate::gui) const NAV_RAIL_COMPACT_W: f32 = 52.0;

/// Canonical thread category tag colors shared across sidebar, thread rows, and forward modal.
pub(in crate::gui) const THREAD_LABEL_COLORS: [(&str, Color32); 6] = [
    ("Khách hàng", Color32::from_rgb(239, 68, 68)),
    ("Gia đình", Color32::from_rgb(236, 72, 153)),
    ("Công việc", Color32::from_rgb(245, 158, 11)),
    ("Bạn bè", Color32::from_rgb(16, 185, 129)),
    ("Trả lời sau", Color32::from_rgb(168, 85, 247)),
    ("Đồng nghiệp", Color32::from_rgb(59, 130, 246)),
];

#[doc(hidden)]
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub(super) is_dark: bool,
    pub(super) bg_app: Color32,
    pub(super) bg_sidebar: Color32,
    pub(super) bg_chat_canvas: Color32,
    pub(super) bg_elevated: Color32,
    pub(super) bg_hover: Color32,
    pub(super) bg_selected: Color32,
    pub(super) bg_input: Color32,
    pub(super) bg_input_track: Color32,
    pub(super) surface_subtle: Color32,
    pub(super) border: Color32,
    pub(super) text_primary: Color32,
    pub(super) text_secondary: Color32,
    pub(super) text_muted: Color32,
    pub(super) primary: Color32,
    pub(super) primary_hover: Color32,
    pub(super) accent_online: Color32,
    pub(super) accent_online_fg: Color32,
    pub(super) danger: Color32,
    pub(super) danger_text: Color32,
    pub(super) warning: Color32,
    pub(super) reaction_star: Color32,
    pub(super) code_bg: Color32,
    pub(super) link_text: Color32,
    pub(super) primary_fg: Color32,
    pub(super) bubble_out_bg: Color32,
    pub(super) bubble_out_border: Color32,
    pub(super) bubble_out_text: Color32,
    pub(super) bubble_out_meta: Color32,
    pub(super) bubble_in_bg: Color32,
    pub(super) bubble_in_border: Color32,
    pub(super) bubble_in_text: Color32,
    pub(super) bubble_in_meta: Color32,
    pub(super) quote_bg_out: Color32,
    pub(super) quote_bg_in: Color32,
    pub(super) pill_bg: Color32,
    pub(super) pill_fg: Color32,
    pub(super) scrim_bg: Color32,
    pub(super) media_overlay_bg: Color32,
    pub(super) media_overlay_fg: Color32,
    pub(super) media_overlay_muted: Color32,
}

pub(crate) fn relative_luminance(c: Color32) -> f32 {
    let srgb_to_linear = |v: u8| -> f32 {
        let vf = v as f32 / 255.0;
        if vf <= 0.04045 {
            vf / 12.92
        } else {
            ((vf + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * srgb_to_linear(c.r()) + 0.7152 * srgb_to_linear(c.g()) + 0.0722 * srgb_to_linear(c.b())
}

#[doc(hidden)]
pub fn contrast_ratio(c1: Color32, c2: Color32) -> f32 {
    let l1 = relative_luminance(c1);
    let l2 = relative_luminance(c2);
    (l1.max(l2) + 0.05) / (l1.min(l2) + 0.05)
}

impl ThemePalette {
    #[doc(hidden)]
    pub fn text_primary_color(&self) -> Color32 {
        self.text_primary
    }

    #[doc(hidden)]
    pub fn surface_and_primary_tokens(&self) -> (Color32, Color32, Color32) {
        (self.bg_chat_canvas, self.bg_elevated, self.primary)
    }

    #[doc(hidden)]
    pub fn wcag_aa_contrast_pairs(&self) -> [(&'static str, Color32, Color32, f32); 15] {
        [
            (
                "text_primary on bg_app",
                self.text_primary,
                self.bg_app,
                4.5,
            ),
            (
                "text_primary on bg_elevated",
                self.text_primary,
                self.bg_elevated,
                4.5,
            ),
            (
                "text_secondary on bg_app",
                self.text_secondary,
                self.bg_app,
                4.5,
            ),
            (
                "text_secondary on bg_elevated",
                self.text_secondary,
                self.bg_elevated,
                4.5,
            ),
            ("link_text on bg_app", self.link_text, self.bg_app, 4.5),
            (
                "link_text on bg_elevated",
                self.link_text,
                self.bg_elevated,
                4.5,
            ),
            ("danger_text on bg_app", self.danger_text, self.bg_app, 4.5),
            (
                "danger_text on bg_elevated",
                self.danger_text,
                self.bg_elevated,
                4.5,
            ),
            ("primary_fg on primary", self.primary_fg, self.primary, 4.5),
            ("pill_fg on pill_bg", self.pill_fg, self.pill_bg, 4.5),
            (
                "accent_online on bg_app",
                self.accent_online,
                self.bg_app,
                4.5,
            ),
            (
                "accent_online_fg on accent_online",
                self.accent_online_fg,
                self.accent_online,
                4.5,
            ),
            (
                "bubble_in_text on bubble_in_bg",
                self.bubble_in_text,
                self.bubble_in_bg,
                4.5,
            ),
            (
                "media_overlay_fg on media_overlay_bg",
                self.media_overlay_fg,
                self.media_overlay_bg,
                4.5,
            ),
            (
                "bubble_out_text on bubble_out_bg",
                self.bubble_out_text,
                self.bubble_out_bg,
                4.5,
            ),
        ]
    }

    pub(super) fn soft_tint(&self, accent: Color32) -> Color32 {
        accent.gamma_multiply(if self.is_dark { 0.14 } else { 0.08 })
    }

    pub(super) fn soft_stroke(&self, accent: Color32) -> Color32 {
        accent.gamma_multiply(if self.is_dark { 0.42 } else { 0.30 })
    }

    pub(super) fn stranger_fg(&self) -> Color32 {
        if self.is_dark {
            Color32::from_rgb(251, 146, 60)
        } else {
            Color32::from_rgb(180, 60, 10)
        }
    }

    pub(super) fn modal_shadow(&self) -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: Vec2::new(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if self.is_dark { 160 } else { 48 }),
        }
    }

    pub(super) fn popover_shadow(&self) -> egui::epaint::Shadow {
        egui::epaint::Shadow {
            offset: Vec2::new(0.0, 6.0),
            blur: 18.0,
            spread: 0.0,
            color: Color32::from_black_alpha(if self.is_dark { 130 } else { 32 }),
        }
    }

    /// WCAG AA compliant foreground accent for file-type badges painted on `bg_elevated`.
    pub(super) fn file_badge_fg(&self, ext_or_kind: &str) -> Color32 {
        let lower = ext_or_kind.trim().to_ascii_lowercase();
        if self.is_dark {
            match lower.as_str() {
                "pdf" => Color32::from_rgb(248, 113, 113),
                "doc" | "docx" | "word" => Color32::from_rgb(96, 165, 250),
                "xls" | "xlsx" | "csv" | "excel" => Color32::from_rgb(74, 222, 128),
                "ppt" | "pptx" | "powerpoint" => Color32::from_rgb(251, 146, 60),
                "zip" | "rar" | "7z" | "tar" | "gz" | "archive" => Color32::from_rgb(251, 191, 36),
                "mp4" | "mov" | "mkv" | "webm" | "avi" | "video" => {
                    Color32::from_rgb(192, 132, 252)
                }
                _ => self.text_secondary,
            }
        } else {
            match lower.as_str() {
                "pdf" => Color32::from_rgb(195, 24, 24),
                "doc" | "docx" | "word" => Color32::from_rgb(29, 78, 216),
                "xls" | "xlsx" | "csv" | "excel" => Color32::from_rgb(4, 120, 87),
                "ppt" | "pptx" | "powerpoint" => Color32::from_rgb(194, 65, 12),
                "zip" | "rar" | "7z" | "tar" | "gz" | "archive" => Color32::from_rgb(180, 83, 9),
                "mp4" | "mov" | "mkv" | "webm" | "avi" | "video" => Color32::from_rgb(109, 40, 217),
                _ => self.text_secondary,
            }
        }
    }

    #[doc(hidden)]
    pub fn dark() -> Self {
        // Atom One Dark + WCAG 2.1 AA compliant contrast tokens (>= 4.5:1)
        Self {
            is_dark: true,
            bg_app: Color32::from_rgb(34, 38, 43),
            bg_sidebar: Color32::from_rgb(34, 38, 43),
            bg_chat_canvas: Color32::from_rgb(29, 32, 37),
            bg_elevated: Color32::from_rgb(40, 45, 51),
            bg_hover: Color32::from_rgb(46, 51, 58),
            bg_selected: Color32::from_rgb(31, 52, 77),
            bg_input: Color32::from_rgb(26, 29, 34),
            bg_input_track: Color32::from_rgb(31, 35, 41),
            surface_subtle: Color32::from_rgb(48, 54, 62),
            border: Color32::from_rgb(55, 61, 69),
            text_primary: Color32::from_rgb(230, 233, 238),
            text_secondary: Color32::from_rgb(170, 178, 190),
            text_muted: Color32::from_rgb(142, 150, 164),
            primary: Color32::from_rgb(37, 99, 235),
            primary_hover: Color32::from_rgb(96, 165, 250),
            accent_online: Color32::from_rgb(74, 222, 128),
            accent_online_fg: Color32::from_rgb(15, 23, 42),
            danger: Color32::from_rgb(220, 38, 38),
            danger_text: Color32::from_rgb(248, 113, 113),
            warning: Color32::from_rgb(251, 191, 36),
            reaction_star: Color32::from_rgb(251, 191, 36),
            code_bg: Color32::from_rgb(22, 25, 29),
            link_text: Color32::from_rgb(96, 165, 250),
            primary_fg: Color32::WHITE,
            bubble_out_bg: Color32::from_rgb(31, 52, 77),
            bubble_out_border: Color32::from_rgb(42, 68, 99),
            bubble_out_text: Color32::from_rgb(235, 240, 246),
            bubble_out_meta: Color32::from_rgb(157, 178, 204),
            bubble_in_bg: Color32::from_rgb(40, 45, 51),
            bubble_in_border: Color32::from_rgb(55, 61, 69),
            bubble_in_text: Color32::from_rgb(230, 233, 238),
            bubble_in_meta: Color32::from_rgb(150, 159, 174),
            quote_bg_out: Color32::from_rgb(24, 41, 61),
            quote_bg_in: Color32::from_rgb(33, 38, 44),
            pill_bg: Color32::from_rgb(48, 54, 63),
            pill_fg: Color32::from_rgb(215, 221, 230),
            scrim_bg: Color32::from_rgba_unmultiplied(6, 9, 16, 172),
            media_overlay_bg: Color32::from_rgba_unmultiplied(18, 22, 30, 232),
            media_overlay_fg: Color32::from_rgb(241, 245, 249),
            media_overlay_muted: Color32::from_rgb(186, 196, 212),
        }
    }

    #[doc(hidden)]
    pub fn light() -> Self {
        // Zalo PC Light + layered surface depth + WCAG 2.1 AA contrast (>= 4.5:1)
        Self {
            is_dark: false,
            bg_app: Color32::from_rgb(248, 250, 252),
            bg_sidebar: Color32::from_rgb(248, 250, 252),
            bg_chat_canvas: Color32::from_rgb(235, 240, 247),
            bg_elevated: Color32::WHITE,
            bg_hover: Color32::from_rgb(237, 242, 247),
            bg_selected: Color32::from_rgb(229, 241, 255),
            bg_input: Color32::WHITE,
            bg_input_track: Color32::from_rgb(230, 236, 245),
            surface_subtle: Color32::from_rgb(241, 245, 249),
            border: Color32::from_rgb(203, 213, 225),
            text_primary: Color32::from_rgb(15, 23, 42),
            text_secondary: Color32::from_rgb(71, 85, 105),
            text_muted: Color32::from_rgb(92, 100, 112),
            primary: Color32::from_rgb(0, 104, 255),
            primary_hover: Color32::from_rgb(0, 85, 212),
            accent_online: Color32::from_rgb(4, 120, 87),
            accent_online_fg: Color32::WHITE,
            danger: Color32::from_rgb(195, 24, 24),
            danger_text: Color32::from_rgb(195, 24, 24),
            warning: Color32::from_rgb(154, 91, 0),
            reaction_star: Color32::from_rgb(154, 91, 0),
            code_bg: Color32::from_rgb(241, 245, 249),
            link_text: Color32::from_rgb(0, 85, 212),
            primary_fg: Color32::WHITE,
            bubble_out_bg: Color32::from_rgb(229, 239, 255),
            bubble_out_border: Color32::from_rgb(199, 224, 255),
            bubble_out_text: Color32::from_rgb(15, 23, 42),
            bubble_out_meta: Color32::from_rgb(67, 88, 117),
            bubble_in_bg: Color32::WHITE,
            bubble_in_border: Color32::from_rgb(216, 224, 236),
            bubble_in_text: Color32::from_rgb(15, 23, 42),
            bubble_in_meta: Color32::from_rgb(92, 100, 112),
            quote_bg_out: Color32::from_rgb(212, 229, 252),
            quote_bg_in: Color32::from_rgb(239, 244, 251),
            pill_bg: Color32::from_rgb(226, 234, 245),
            pill_fg: Color32::from_rgb(51, 65, 85),
            scrim_bg: Color32::from_rgba_unmultiplied(15, 23, 42, 128),
            media_overlay_bg: Color32::from_rgba_unmultiplied(18, 22, 30, 232),
            media_overlay_fg: Color32::from_rgb(241, 245, 249),
            media_overlay_muted: Color32::from_rgb(186, 196, 212),
        }
    }

    pub(super) fn apply_to_ctx_with_anim(
        &self,
        ctx: &egui::Context,
        animations_enabled: bool,
        animation_speed: f32,
    ) {
        let target_theme = if self.is_dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        let mut style = (*ctx.style_of(target_theme)).clone();
        let mut visuals = if self.is_dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.dark_mode = self.is_dark;

        visuals.panel_fill = self.bg_app;
        visuals.window_fill = self.bg_elevated;
        visuals.extreme_bg_color = self.bg_input;
        visuals.faint_bg_color = self.bg_hover;
        visuals.override_text_color = Some(self.text_primary);
        visuals.widgets.noninteractive.weak_bg_fill = self.bg_app;
        visuals.selection.bg_fill = self.bg_selected;
        visuals.selection.stroke = Stroke::new(1.5_f32, self.primary);

        let r = Rounding::same(RADIUS_MD);
        visuals.widgets.noninteractive.bg_fill = self.bg_app;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.noninteractive.rounding = r;

        visuals.widgets.inactive.bg_fill = self.bg_elevated;
        visuals.widgets.inactive.weak_bg_fill = self.bg_elevated;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, self.text_primary);
        visuals.widgets.inactive.rounding = r;

        visuals.widgets.hovered.bg_fill = self.bg_hover;
        visuals.widgets.hovered.weak_bg_fill = self.bg_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, self.primary);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.2_f32, self.text_primary);
        visuals.widgets.hovered.rounding = r;

        visuals.widgets.active.bg_fill = self.bg_selected;
        visuals.widgets.active.weak_bg_fill = self.bg_selected;
        visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, self.primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, self.text_primary);
        visuals.widgets.active.rounding = r;

        visuals.widgets.open.bg_fill = self.bg_hover;
        visuals.widgets.open.weak_bg_fill = self.bg_hover;
        visuals.widgets.open.bg_stroke = Stroke::new(1.2_f32, self.primary);
        visuals.widgets.open.fg_stroke = Stroke::new(1.2_f32, self.text_primary);
        visuals.widgets.open.rounding = r;

        visuals.slider_trailing_fill = true;
        visuals.menu_rounding = Rounding::same(10.0);
        visuals.window_stroke = Stroke::new(1.0_f32, self.border);
        visuals.popup_shadow = self.popover_shadow();
        visuals.window_shadow = self.modal_shadow();

        style.spacing.item_spacing = Vec2::new(SPACE_SM, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 6.0);
        style.spacing.interact_size.y = BTN_HEIGHT_MD;
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 6.0;
        style.animation_time = if animations_enabled {
            (0.12 / animation_speed.clamp(0.5, 2.0)).clamp(0.03, 0.35)
        } else {
            0.0
        };
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(13.5));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(11.5));
        style.visuals = visuals;

        // Bind active egui::Theme, style slot, and current style so OS theme/persistence
        // never reverts widgets (Buttons, TextEdits) back to default Light visuals.
        ctx.set_theme(target_theme);
        ctx.set_style_of(target_theme, style.clone());
        ctx.set_style(style);
    }

    /// Load either the built-in dark/light palette or apply custom overrides from `theme.json` (#7).
    pub(super) fn load_with_custom_override(dark_mode: bool) -> Self {
        let mut base = if dark_mode {
            Self::dark()
        } else {
            Self::light()
        };
        if let Some(raw) = super::os_ops::read_theme_json() {
            base.apply_json_overrides(&raw);
        }
        base
    }

    /// Apply any `#RRGGBB` color overrides from a JSON string (`theme.json`) (#7).
    pub(super) fn apply_json_overrides(&mut self, json_text: &str) {
        let Ok(val) = serde_json::from_str::<serde_json::Value>(json_text) else {
            return;
        };
        let sub = if self.is_dark {
            val.get("dark").unwrap_or(&val)
        } else {
            val.get("light").unwrap_or(&val)
        };
        for (key, target) in [
            ("bg_app", &mut self.bg_app),
            ("bg_sidebar", &mut self.bg_sidebar),
            ("bg_chat_canvas", &mut self.bg_chat_canvas),
            ("bg_elevated", &mut self.bg_elevated),
            ("bg_hover", &mut self.bg_hover),
            ("bg_selected", &mut self.bg_selected),
            ("bg_input", &mut self.bg_input),
            ("bg_input_track", &mut self.bg_input_track),
            ("surface_subtle", &mut self.surface_subtle),
            ("border", &mut self.border),
            ("text_primary", &mut self.text_primary),
            ("text_secondary", &mut self.text_secondary),
            ("text_muted", &mut self.text_muted),
            ("primary", &mut self.primary),
            ("primary_hover", &mut self.primary_hover),
            ("accent_online", &mut self.accent_online),
            ("accent_online_fg", &mut self.accent_online_fg),
            ("danger", &mut self.danger),
            ("danger_text", &mut self.danger_text),
            ("warning", &mut self.warning),
            ("reaction_star", &mut self.reaction_star),
            ("code_bg", &mut self.code_bg),
            ("link_text", &mut self.link_text),
            ("bubble_out_bg", &mut self.bubble_out_bg),
            ("bubble_out_border", &mut self.bubble_out_border),
            ("bubble_out_text", &mut self.bubble_out_text),
            ("bubble_out_meta", &mut self.bubble_out_meta),
            ("bubble_in_bg", &mut self.bubble_in_bg),
            ("bubble_in_border", &mut self.bubble_in_border),
            ("bubble_in_text", &mut self.bubble_in_text),
            ("bubble_in_meta", &mut self.bubble_in_meta),
            ("quote_bg_out", &mut self.quote_bg_out),
            ("quote_bg_in", &mut self.quote_bg_in),
            ("pill_bg", &mut self.pill_bg),
            ("pill_fg", &mut self.pill_fg),
        ] {
            if let Some(hex) = sub.get(key).and_then(|v| v.as_str()) {
                if let Some(c) = parse_hex_color(hex) {
                    *target = c;
                }
            }
        }
    }

    /// Build sample `theme.json` content containing both `dark` and `light` token maps (#7).
    pub(super) fn template_json() -> String {
        let d = Self::dark();
        let l = Self::light();
        let to_map = |p: &Self| {
            serde_json::json!({
                "bg_app": format_hex_color(p.bg_app),
                "bg_sidebar": format_hex_color(p.bg_sidebar),
                "bg_chat_canvas": format_hex_color(p.bg_chat_canvas),
                "bg_elevated": format_hex_color(p.bg_elevated),
                "bg_hover": format_hex_color(p.bg_hover),
                "bg_selected": format_hex_color(p.bg_selected),
                "bg_input": format_hex_color(p.bg_input),
                "bg_input_track": format_hex_color(p.bg_input_track),
                "surface_subtle": format_hex_color(p.surface_subtle),
                "border": format_hex_color(p.border),
                "text_primary": format_hex_color(p.text_primary),
                "text_secondary": format_hex_color(p.text_secondary),
                "text_muted": format_hex_color(p.text_muted),
                "primary": format_hex_color(p.primary),
                "primary_hover": format_hex_color(p.primary_hover),
                "accent_online": format_hex_color(p.accent_online),
                "accent_online_fg": format_hex_color(p.accent_online_fg),
                "danger": format_hex_color(p.danger),
                "danger_text": format_hex_color(p.danger_text),
                "warning": format_hex_color(p.warning),
                "reaction_star": format_hex_color(p.reaction_star),
                "code_bg": format_hex_color(p.code_bg),
                "link_text": format_hex_color(p.link_text),
                "bubble_out_bg": format_hex_color(p.bubble_out_bg),
                "bubble_out_border": format_hex_color(p.bubble_out_border),
                "bubble_out_text": format_hex_color(p.bubble_out_text),
                "bubble_out_meta": format_hex_color(p.bubble_out_meta),
                "bubble_in_bg": format_hex_color(p.bubble_in_bg),
                "bubble_in_border": format_hex_color(p.bubble_in_border),
                "bubble_in_text": format_hex_color(p.bubble_in_text),
                "bubble_in_meta": format_hex_color(p.bubble_in_meta),
                "quote_bg_out": format_hex_color(p.quote_bg_out),
                "quote_bg_in": format_hex_color(p.quote_bg_in),
                "pill_bg": format_hex_color(p.pill_bg),
                "pill_fg": format_hex_color(p.pill_fg),
            })
        };
        let doc = serde_json::json!({
            "_comment": "ctdozlite custom theme file (#7). Edit hex colors (#RRGGBB) under dark/light and reload in Settings.",
            "dark": to_map(&d),
            "light": to_map(&l),
        });
        serde_json::to_string_pretty(&doc).unwrap_or_default()
    }

    /// Apply custom color overrides (primary, accent, outbound/inbound bubble backgrounds) (#7, R2).
    pub(super) fn apply_custom_colors(
        &mut self,
        primary_hex: Option<&str>,
        accent_hex: Option<&str>,
        bubble_out_hex: Option<&str>,
        bubble_in_hex: Option<&str>,
    ) {
        let blend_over = |fg: Color32, bg: Color32| -> Color32 {
            if fg.a() == u8::MAX {
                return fg;
            }
            let a = fg.a() as f32 / 255.0;
            let mix = |f: u8, b: u8| -> u8 {
                ((f as f32 * a) + (b as f32 * (1.0 - a)))
                    .round()
                    .clamp(0.0, 255.0) as u8
            };
            Color32::from_rgb(
                mix(fg.r(), bg.r()),
                mix(fg.g(), bg.g()),
                mix(fg.b(), bg.b()),
            )
        };

        if let Some(hex) = primary_hex {
            if let Some(c) = parse_hex_color(hex).filter(|c| c.a() > 0) {
                let effective = blend_over(c, self.bg_app);
                self.primary = c;
                self.primary_hover = Color32::from_rgba_unmultiplied(
                    c.r().saturating_add(25),
                    c.g().saturating_add(25),
                    c.b().saturating_add(25),
                    c.a(),
                );
                self.primary_fg = if contrast_ratio(Color32::WHITE, effective)
                    >= contrast_ratio(Color32::from_rgb(15, 23, 42), effective)
                {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(15, 23, 42)
                };
            }
        }
        if let Some(hex) = accent_hex {
            if let Some(c) = parse_hex_color(hex).filter(|c| c.a() > 0) {
                let effective = blend_over(c, self.bg_app);
                self.accent_online = c;
                self.accent_online_fg = if contrast_ratio(Color32::WHITE, effective)
                    >= contrast_ratio(Color32::from_rgb(15, 23, 42), effective)
                {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(15, 23, 42)
                };
            }
        }
        if let Some(hex) = bubble_out_hex {
            if let Some(c) = parse_hex_color(hex).filter(|c| c.a() > 0) {
                let effective = blend_over(c, self.bg_chat_canvas);
                self.bubble_out_bg = c;
                let dark_text = Color32::from_rgb(15, 23, 42);
                let light_text = Color32::from_rgb(235, 240, 246);
                self.bubble_out_text = if contrast_ratio(dark_text, effective)
                    >= contrast_ratio(light_text, effective)
                {
                    dark_text
                } else {
                    light_text
                };

                let dark_meta = Color32::from_rgb(67, 88, 117);
                let light_meta = Color32::from_rgb(157, 178, 204);
                self.bubble_out_meta = if contrast_ratio(dark_meta, effective)
                    >= contrast_ratio(light_meta, effective)
                {
                    dark_meta
                } else {
                    light_meta
                };
            }
        }
        if let Some(hex) = bubble_in_hex {
            if let Some(c) = parse_hex_color(hex).filter(|c| c.a() > 0) {
                let effective = blend_over(c, self.bg_chat_canvas);
                self.bubble_in_bg = c;
                let dark_text = Color32::from_rgb(15, 23, 42);
                let light_text = Color32::from_rgb(230, 233, 238);
                self.bubble_in_text = if contrast_ratio(dark_text, effective)
                    >= contrast_ratio(light_text, effective)
                {
                    dark_text
                } else {
                    light_text
                };

                let dark_meta = Color32::from_rgb(92, 100, 112);
                let light_meta = Color32::from_rgb(150, 159, 174);
                self.bubble_in_meta = if contrast_ratio(dark_meta, effective)
                    >= contrast_ratio(light_meta, effective)
                {
                    dark_meta
                } else {
                    light_meta
                };
            }
        }
    }
}

/// Animate a scalar `0.0..=1.0` smoothly when animations are enabled, or jump immediately when disabled.
pub(super) fn animate_value_scaled(
    ctx: &egui::Context,
    id: egui::Id,
    target: f32,
    base_secs: f32,
    animations_enabled: bool,
    animation_speed: f32,
) -> f32 {
    if !animations_enabled {
        ctx.animate_value_with_time(id, target, 0.0)
    } else {
        let speed = if animation_speed.is_finite() {
            animation_speed.clamp(0.5, 2.0)
        } else {
            1.0
        };
        let duration = (base_secs / speed).clamp(0.02, 0.45);
        ctx.animate_value_with_time(id, target, duration)
    }
}

/// Animate a boolean transition (`0.0` / `1.0`) respecting user animation settings.
pub(super) fn animate_bool_scaled(
    ctx: &egui::Context,
    id: egui::Id,
    value: bool,
    base_secs: f32,
    animations_enabled: bool,
    animation_speed: f32,
) -> f32 {
    animate_value_scaled(
        ctx,
        id,
        if value { 1.0 } else { 0.0 },
        base_secs,
        animations_enabled,
        animation_speed,
    )
}

/// Shared styled `egui::Frame` wrapper for standard text inputs (`Radius-Ladder` 8px).
pub(super) fn styled_input_frame(pal: &ThemePalette, focused: bool) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.bg_input)
        .stroke(Stroke::new(
            if focused { 1.4_f32 } else { 1.0_f32 },
            if focused { pal.primary } else { pal.border },
        ))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(10.0, 6.0))
}

/// Font family identifier for SemiBold headings/labels (backed by `BeVietnamPro-SemiBold.ttf`).
pub(super) fn font_family_semibold() -> egui::FontFamily {
    egui::FontFamily::Name("semibold".into())
}

pub(super) fn parse_hex_color(s: &str) -> Option<Color32> {
    let hex = s.trim().trim_start_matches('#');
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Color32::from_rgb(r, g, b))
    } else if hex.len() == 8 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
        Some(Color32::from_rgba_unmultiplied(r, g, b, a))
    } else {
        None
    }
}

pub(super) fn format_hex_color(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{:02X}{:02X}{:02X}", r, g, b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", r, g, b, a)
    }
}

// ---------------------------------------------------------------------------
// Zero-allocation Vector Icon Painter Primitives (Replaces Emoji Icons)
// ---------------------------------------------------------------------------

pub(super) fn avatar_color_for(name: &str, is_group: bool) -> Color32 {
    const PALETTE: &[Color32] = &[
        Color32::from_rgb(64, 120, 192), // Atom Blue (#4078C0)
        Color32::from_rgb(56, 148, 160), // Atom Cyan (#3894A0)
        Color32::from_rgb(152, 88, 178), // Atom Purple (#9858B2)
        Color32::from_rgb(190, 80, 70),  // Atom Red (#BE5046)
        Color32::from_rgb(184, 118, 62), // Atom Orange (#B8763E)
        Color32::from_rgb(98, 148, 72),  // Atom Green (#629448)
        Color32::from_rgb(82, 116, 196), // Atom Indigo
        Color32::from_rgb(72, 138, 182), // Atom Cerulean
    ];
    let mut hash: usize = if is_group { 3 } else { 0 };
    for b in name.bytes() {
        hash = hash.wrapping_mul(31).wrapping_add(b as usize);
    }
    PALETTE[hash % PALETTE.len()]
}

pub(super) fn truncate_chars<'a>(s: &'a str, max_chars: usize) -> std::borrow::Cow<'a, str> {
    if let Some((byte_idx, _)) = s.char_indices().nth(max_chars) {
        std::borrow::Cow::Owned(format!("{}…", &s[..byte_idx]))
    } else {
        std::borrow::Cow::Borrowed(s)
    }
}

/// Extract up to 2 uppercase alphanumeric initials from a display name (e.g. `"Nguyễn An"` -> `"NA"`, `"Hoang"` -> `"H"`).
pub(super) fn avatar_initials(name: &str) -> String {
    let clean_words: Vec<&str> = name
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    if clean_words.len() >= 2 {
        let c1 = clean_words[0].chars().next().unwrap_or('Z').to_uppercase();
        let c2 = clean_words[clean_words.len() - 1]
            .chars()
            .next()
            .unwrap_or('U')
            .to_uppercase();
        format!("{c1}{c2}")
    } else if let Some(first) = clean_words.first() {
        first
            .chars()
            .next()
            .unwrap_or('Z')
            .to_uppercase()
            .to_string()
    } else {
        "Z".to_string()
    }
}

/// Fold Vietnamese text to lowercase ASCII for diacritic-insensitive search
/// (e.g. `"Nguyễn Văn An"` -> `"nguyen van an"`).
pub(super) fn fold_vn_search(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for raw in s.chars() {
        for c in raw.to_lowercase() {
            let mapped = match c {
                'à' | 'á' | 'ạ' | 'ả' | 'ã' | 'â' | 'ầ' | 'ấ' | 'ậ' | 'ẩ' | 'ẫ' | 'ă' | 'ằ'
                | 'ắ' | 'ặ' | 'ẳ' | 'ẵ' => 'a',
                'è' | 'é' | 'ẹ' | 'ẻ' | 'ẽ' | 'ê' | 'ề' | 'ế' | 'ệ' | 'ể' | 'ễ' => {
                    'e'
                }
                'ì' | 'í' | 'ị' | 'ỉ' | 'ĩ' => 'i',
                'ò' | 'ó' | 'ọ' | 'ỏ' | 'õ' | 'ô' | 'ồ' | 'ố' | 'ộ' | 'ổ' | 'ỗ' | 'ơ' | 'ờ'
                | 'ớ' | 'ợ' | 'ở' | 'ỡ' => 'o',
                'ù' | 'ú' | 'ụ' | 'ủ' | 'ũ' | 'ư' | 'ừ' | 'ứ' | 'ự' | 'ử' | 'ữ' => {
                    'u'
                }
                'ỳ' | 'ý' | 'ỵ' | 'ỷ' | 'ỹ' => 'y',
                'đ' => 'd',
                other => other,
            };
            out.push(mapped);
        }
    }
    out
}

/// Check whether `haystack` matches `query_lower` (or `query_folded` without Vietnamese accents).
pub(super) fn matches_vn_query(haystack: &str, query_lower: &str, query_folded: &str) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    if haystack.to_lowercase().contains(query_lower) {
        return true;
    }
    !query_folded.is_empty() && fold_vn_search(haystack).contains(query_folded)
}

fn paint_circular_image(painter: &egui::Painter, center: Pos2, radius: f32, tex: &TextureHandle) {
    let [tw, th] = tex.size();
    let (uv_min, uv_max) = if tw == th || tw == 0 || th == 0 {
        (Pos2::ZERO, Pos2::new(1.0, 1.0))
    } else if tw > th {
        let crop = ((tw - th) as f32 / (2.0 * tw as f32)).clamp(0.0, 0.49);
        (Pos2::new(crop, 0.0), Pos2::new(1.0 - crop, 1.0))
    } else {
        let crop = ((th - tw) as f32 / (2.0 * th as f32)).clamp(0.0, 0.49);
        (Pos2::new(0.0, crop), Pos2::new(1.0, 1.0 - crop))
    };

    painter.add(egui::Shape::mesh(circular_image_mesh(
        tex.id(),
        center,
        radius,
        uv_min,
        uv_max,
        painter.ctx().pixels_per_point(),
    )));
}

/// Textured disc with a one-physical-pixel feathered rim. egui anti-aliases its own shapes
/// but not textured meshes, so without the rim the edge of every avatar is jagged.
fn circular_image_mesh(
    texture: egui::TextureId,
    center: Pos2,
    radius: f32,
    uv_min: Pos2,
    uv_max: Pos2,
    pixels_per_point: f32,
) -> egui::Mesh {
    let feather = 1.0 / pixels_per_point.max(0.5);
    let inner_r = (radius - feather * 0.5).max(0.0);
    let outer_r = radius + feather * 0.5;
    // Enough segments that the polygon stays round on large profile avatars.
    let n_pts = ((radius * pixels_per_point) as u32).clamp(32, 128);

    let mut mesh = egui::Mesh::with_texture(texture);
    mesh.vertices.push(egui::epaint::Vertex {
        pos: center,
        uv: Pos2::new((uv_min.x + uv_max.x) * 0.5, (uv_min.y + uv_max.y) * 0.5),
        color: Color32::WHITE,
    });
    for i in 0..=n_pts {
        let angle = (i as f32) / (n_pts as f32) * std::f32::consts::TAU;
        let (sin_a, cos_a) = angle.sin_cos();
        let uv = Pos2::new(
            uv_min.x + (cos_a * 0.5 + 0.5) * (uv_max.x - uv_min.x),
            uv_min.y + (sin_a * 0.5 + 0.5) * (uv_max.y - uv_min.y),
        );
        for (r, color) in [(inner_r, Color32::WHITE), (outer_r, Color32::TRANSPARENT)] {
            mesh.vertices.push(egui::epaint::Vertex {
                pos: Pos2::new(center.x + r * cos_a, center.y + r * sin_a),
                uv,
                color,
            });
        }
    }
    // Vertex layout: 0 = centre, then (inner_i, outer_i) pairs at 1 + 2i and 2 + 2i.
    for i in 0..n_pts {
        let inner = 1 + 2 * i;
        let outer = inner + 1;
        let next_inner = inner + 2;
        let next_outer = inner + 3;
        mesh.indices.extend_from_slice(&[0, inner, next_inner]);
        mesh.indices.extend_from_slice(&[inner, outer, next_outer]);
        mesh.indices
            .extend_from_slice(&[inner, next_outer, next_inner]);
    }
    mesh
}

/// Canonical `avt_<md5>` cache key for an avatar URL, memoized in thread-local storage
/// so per-frame avatar paints do zero repeated MD5 hashing.
pub(crate) fn avatar_cache_key(url: &str) -> String {
    thread_local! {
        static AVATAR_KEY_CACHE: std::cell::RefCell<HashMap<String, String>> =
            std::cell::RefCell::new(HashMap::with_capacity(256));
    }
    AVATAR_KEY_CACHE.with(|cell| {
        let mut map = cell.borrow_mut();
        if let Some(hit) = map.get(url) {
            return hit.clone();
        }
        let file_or_base = crate::chat::avatar_file_key(Some(url))
            .unwrap_or_else(|| url.split('?').next().unwrap_or(url).to_string());
        let key = format!("avt_{}", crate::crypto::md5_hex(&file_or_base));
        if map.len() >= 1024 {
            map.clear();
        }
        map.insert(url.to_string(), key.clone());
        key
    })
}

#[allow(clippy::too_many_arguments)]
fn paint_single_circle_avatar(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    is_group: bool,
    avatar_url: Option<&str>,
    textures: &HashMap<String, TextureHandle>,
    loading: &mut HashSet<String>,
) {
    if let Some(url) = avatar_url.map(str::trim).filter(|u| {
        !u.is_empty()
            && !u.ends_with("/default")
            && !u.contains("default_avatar")
            && !u.contains("avatar_default")
            && (u.starts_with("http://") || u.starts_with("https://"))
    }) {
        let key = avatar_cache_key(url);
        if let Some(tex) = textures.get(&key) {
            crate::gui::mark_texture_used(&key);
            paint_circular_image(painter, center, radius, tex);
            painter.circle_stroke(
                center,
                radius,
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 34)),
            );
            return;
        }
        if loading.insert(key.clone()) {
            if let Some(tx) = WORKER_TX.get() {
                let _ = tx.send(WorkerCmd::FetchStickerImage {
                    key,
                    url: url.to_string(),
                });
            }
        }
    }

    let av_col = avatar_color_for(name, is_group);
    painter.circle_filled(center, radius, av_col);
    let initial = if radius >= 15.5 {
        avatar_initials(name)
    } else {
        name.trim_matches(|c: char| !c.is_alphanumeric())
            .chars()
            .next()
            .unwrap_or('Z')
            .to_uppercase()
            .to_string()
    };
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        initial,
        FontId::proportional((radius * 0.76).max(8.5)),
        Color32::WHITE,
    );
}

/// Paint a circular user or group avatar:
/// - For 1-1 contacts or groups with a custom uploaded group photo (`http(s)://...`), renders the circular image.
/// - For groups without a single custom photo (`multi:...` or `None`), renders Zalo PC's `zavatar-multi`
///   composite layout (3-member triangle or 2x2 member grid with optional member count badge).
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_user_avatar(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    name: &str,
    is_group: bool,
    avatar_url: Option<&str>,
    textures: &HashMap<String, TextureHandle>,
    loading: &mut HashSet<String>,
) {
    let raw_ava = avatar_url.map(str::trim).unwrap_or("");
    let has_single_custom_photo = !raw_ava.is_empty()
        && !raw_ava.starts_with("multi:")
        && !raw_ava.ends_with("/default")
        && (raw_ava.starts_with("http://") || raw_ava.starts_with("https://"));

    if !is_group || has_single_custom_photo {
        paint_single_circle_avatar(
            painter, center, radius, name, is_group, avatar_url, textures, loading,
        );
        return;
    }

    // Parse composite group member slots (`multi:<total>;<name1>|<url1>;<name2>|<url2>;...`)
    let mut slots: Vec<(String, String)> = Vec::new();
    let mut total_members: usize = 0;
    if let Some(rest) = raw_ava.strip_prefix("multi:") {
        for (idx, part) in rest.split(';').enumerate() {
            if idx == 0 && !part.contains('|') {
                total_members = part.trim().parse::<usize>().unwrap_or(0);
                continue;
            }
            if let Some((m_name, m_url)) = part.split_once('|') {
                slots.push((m_name.trim().to_string(), m_url.trim().to_string()));
            } else if !part.trim().is_empty() {
                slots.push((part.trim().to_string(), String::new()));
            }
        }
    }

    // Nếu không có slots hoặc tất cả các slot đều không có ảnh URL:
    // Vẽ avatar nhóm chuẩn đơn với màu sắc và tên viết tắt đẹp mắt, không cắt ghép chữ li ti
    let has_any_photo = slots.iter().any(|(_, u)| !u.is_empty());
    if !has_any_photo {
        paint_single_circle_avatar(painter, center, radius, name, true, None, textures, loading);
        return;
    }

    if total_members < slots.len() {
        total_members = slots.len();
    }

    let dark_mode = painter.ctx().style().visuals.dark_mode;
    let border_col = if dark_mode {
        Color32::from_rgb(34, 38, 43)
    } else {
        Color32::from_rgb(248, 250, 252)
    };
    let ring_col = if dark_mode {
        Color32::from_rgba_unmultiplied(255, 255, 255, 24)
    } else {
        Color32::from_rgba_unmultiplied(15, 23, 42, 24)
    };
    let counter_bg = if dark_mode {
        Color32::from_rgb(48, 54, 63)
    } else {
        Color32::from_rgb(226, 234, 245)
    };
    let counter_fg = if dark_mode {
        Color32::from_rgb(215, 221, 230)
    } else {
        Color32::from_rgb(51, 65, 85)
    };
    // Paint outer circular frame matching radius R so group composite stays clipped to a circle.
    painter.circle_filled(center, radius, border_col);
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, ring_col));

    let n_slots = slots.len().min(4);
    if n_slots == 2 {
        let sub_r = radius * 0.46;
        let delta = radius * 0.25;
        let p0 = Pos2::new(center.x - delta, center.y + delta);
        let p1 = Pos2::new(center.x + delta, center.y - delta);
        for &(pos, idx) in &[(p1, 1usize), (p0, 0usize)] {
            if let Some((ref m_name, ref m_url)) = slots.get(idx) {
                painter.circle_filled(pos, sub_r + 1.2, border_col);
                paint_single_circle_avatar(
                    painter,
                    pos,
                    sub_r,
                    m_name,
                    false,
                    if m_url.is_empty() {
                        None
                    } else {
                        Some(m_url.as_str())
                    },
                    textures,
                    loading,
                );
            }
        }
    } else if n_slots == 3 && total_members <= 3 {
        // Zalo PC `zavatar-multi.zavatar-3`: 1 top-center, 1 bottom-left, 1 bottom-right
        let sub_r = radius * 0.42;
        let p_top = Pos2::new(center.x, center.y - radius * 0.40);
        let p_bl = Pos2::new(center.x - radius * 0.38, center.y + radius * 0.34);
        let p_br = Pos2::new(center.x + radius * 0.38, center.y + radius * 0.34);
        for &(pos, idx) in &[(p_br, 2usize), (p_bl, 1usize), (p_top, 0usize)] {
            if let Some((ref m_name, ref m_url)) = slots.get(idx) {
                painter.circle_filled(pos, sub_r + 1.2, border_col);
                paint_single_circle_avatar(
                    painter,
                    pos,
                    sub_r,
                    m_name,
                    false,
                    if m_url.is_empty() {
                        None
                    } else {
                        Some(m_url.as_str())
                    },
                    textures,
                    loading,
                );
            }
        }
    } else {
        // Zalo PC `zavatar-multi.zavatar-4`: 2x2 grid (với ô đếm số thành viên còn lại ở góc dưới-phải nếu > 4)
        let sub_r = radius * 0.38;
        let delta = radius * 0.38;
        let p_tl = Pos2::new(center.x - delta, center.y - delta);
        let p_tr = Pos2::new(center.x + delta, center.y - delta);
        let p_bl = Pos2::new(center.x - delta, center.y + delta);
        let p_br = Pos2::new(center.x + delta, center.y + delta);

        let show_counter = total_members > 4;
        if show_counter {
            painter.circle_filled(p_br, sub_r + 1.2, border_col);
            painter.circle_filled(p_br, sub_r, counter_bg);
            let cnt_txt = if total_members > 99 {
                "99+".to_string()
            } else {
                format!("+{}", total_members.saturating_sub(3))
            };
            painter.text(
                p_br,
                egui::Align2::CENTER_CENTER,
                cnt_txt,
                FontId::proportional((sub_r * 0.76).max(8.0)),
                counter_fg,
            );
        } else if let Some((ref m_name, ref m_url)) = slots.get(3) {
            painter.circle_filled(p_br, sub_r + 1.2, border_col);
            paint_single_circle_avatar(
                painter,
                p_br,
                sub_r,
                m_name,
                false,
                if m_url.is_empty() {
                    None
                } else {
                    Some(m_url.as_str())
                },
                textures,
                loading,
            );
        }

        for &(pos, idx) in &[(p_bl, 2usize), (p_tr, 1usize), (p_tl, 0usize)] {
            if let Some((ref m_name, ref m_url)) = slots.get(idx) {
                painter.circle_filled(pos, sub_r + 1.2, border_col);
                paint_single_circle_avatar(
                    painter,
                    pos,
                    sub_r,
                    m_name,
                    false,
                    if m_url.is_empty() {
                        None
                    } else {
                        Some(m_url.as_str())
                    },
                    textures,
                    loading,
                );
            }
        }
    }
}

pub mod lucide {
    pub const SEARCH: &str = "\u{e151}";
    pub const REFRESH: &str = "\u{e145}";
    pub const SMILE: &str = "\u{e164}";
    pub const SEND: &str = "\u{e4f2}";
    pub const SUN: &str = "\u{e178}";
    pub const MOON: &str = "\u{e11e}";
    pub const PHONE: &str = "\u{e133}";
    pub const PHONE_CALL: &str = "\u{e134}";
    pub const PHONE_OFF: &str = "\u{e138}";
    pub const VIDEO: &str = "\u{e1a5}";
    pub const VIDEO_OFF: &str = "\u{e1a6}";
    pub const CAMERA: &str = "\u{e064}";
    pub const IMAGE: &str = "\u{e0f6}";
    pub const PAPERCLIP: &str = "\u{e12d}";
    pub const CHECK: &str = "\u{e06c}";
    pub const CHECK_CHECK: &str = "\u{e38e}";
    pub const MESSAGE_SQUARE: &str = "\u{e117}";
    pub const USERS: &str = "\u{e1a4}";
    pub const USER_PLUS: &str = "\u{e1a2}";
    pub const CLOUD: &str = "\u{e088}";
    pub const SETTINGS: &str = "\u{e154}";
    pub const PANEL_RIGHT: &str = "\u{e431}";
    pub const PIN: &str = "\u{e259}";
    pub const COPY: &str = "\u{e09e}";
    pub const STAR: &str = "\u{e176}";
    pub const GLOBE: &str = "\u{e0e8}";
    pub const LINK: &str = "\u{e102}";
    pub const EXTERNAL_LINK: &str = "\u{e0b9}";
    pub const X: &str = "\u{e1b2}";
    pub const PLUS: &str = "\u{e13d}";
    pub const MINUS: &str = "\u{e11c}";
    pub const STORE: &str = "\u{e3e4}";
    pub const FLAME: &str = "\u{e0d2}";
    pub const SPARKLES: &str = "\u{e412}";
    pub const BAN: &str = "\u{e051}";
    pub const MIC: &str = "\u{e118}";
    pub const MIC_OFF: &str = "\u{e119}";
    pub const CLOCK: &str = "\u{e087}";
    pub const LOG_OUT: &str = "\u{e10e}";
    pub const FILE_TEXT: &str = "\u{e0cc}";
    pub const FILM: &str = "\u{e0d0}";
    pub const SHIELD_CHECK: &str = "\u{e1ff}";
    pub const LOCK: &str = "\u{e10b}";
    pub const BELL: &str = "\u{e059}";
    pub const PAINTBRUSH: &str = "\u{e2e7}";
    pub const SLIDERS: &str = "\u{e29a}";
    pub const FOLDER_OPEN: &str = "\u{e247}";
    pub const CHEVRON_LEFT: &str = "\u{e06e}";
    pub const CHEVRON_RIGHT: &str = "\u{e06f}";
    pub const CHEVRON_DOWN: &str = "\u{e06d}";
    pub const USER: &str = "\u{e19f}";
    pub const NEWSPAPER: &str = "\u{e124}";
    pub const QUOTE: &str = "\u{e239}";
    pub const FORWARD: &str = "\u{e229}";
    pub const SHARE_2: &str = "\u{e156}";
    pub const TRASH_2: &str = "\u{e18e}";
    pub const INFO: &str = "\u{e0f9}";
    pub const DOWNLOAD: &str = "\u{e0b2}";
    pub const ALERT_TRIANGLE: &str = "\u{e193}";
    pub const ARROW_DOWN_LEFT: &str = "\u{e043}";
    pub const ARROW_LEFT: &str = "\u{e048}";
    pub const ARROW_RIGHT: &str = "\u{e049}";
    pub const ARROW_UP_RIGHT: &str = "\u{e04d}";
    pub const BAR_CHART_2: &str = "\u{e068}";
    pub const BELL_OFF: &str = "\u{e05a}";
    pub const CHECK_CIRCLE: &str = "\u{e07c}";
    pub const ELLIPSIS: &str = "\u{e0b6}";
    pub const EYE: &str = "\u{e0ba}";
    pub const EYE_OFF: &str = "\u{e0bb}";
    pub const HEART: &str = "\u{e0f2}";
    pub const MAP_PIN: &str = "\u{e111}";
    pub const PAUSE: &str = "\u{e12e}";
    pub const PENCIL: &str = "\u{e1f9}";
    pub const PLAY: &str = "\u{e13c}";
    pub const SAVE: &str = "\u{e14d}";
}

pub(super) fn draw_lucide_icon(
    painter: &egui::Painter,
    center: Pos2,
    icon: &str,
    size: f32,
    color: Color32,
) {
    painter.text(
        center,
        egui::Align2::CENTER_CENTER,
        icon,
        FontId::proportional(size),
        color,
    );
}

pub(super) fn draw_icon_search(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::SEARCH, size, color);
}

pub(super) fn draw_icon_refresh(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::REFRESH, size, color);
}

pub(super) fn draw_icon_sticker(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::SMILE, size, color);
}

pub(super) fn draw_icon_send(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::SEND, size, color);
}

pub(super) fn draw_icon_phone(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::PHONE, size, color);
}

pub(super) fn draw_icon_video(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::VIDEO, size, color);
}

pub(super) fn draw_icon_image(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::IMAGE, size, color);
}

pub(super) fn draw_icon_camera(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::CAMERA, size, color);
}

pub(super) fn draw_icon_mic(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::MIC, size, color);
}

pub(super) fn draw_icon_attachment(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    color: Color32,
) {
    draw_lucide_icon(painter, center, lucide::PAPERCLIP, size, color);
}

pub(super) fn draw_icon_chat_nav(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::MESSAGE_SQUARE, size, color);
}

pub(super) fn draw_icon_contacts(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::USERS, size, color);
}

pub(super) fn draw_icon_cloud(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::CLOUD, size, color);
}

pub(super) fn draw_icon_settings(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::SETTINGS, size, color);
}
pub(super) fn draw_icon_feed(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::NEWSPAPER, size, color);
}

pub(super) fn draw_icon_drawer(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    // Icon ⓘ to rõ thay vì PANEL_RIGHT mờ khó thấy.
    draw_lucide_icon(painter, center, lucide::INFO, size * 1.15, color);
}

pub(super) fn draw_icon_pin(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::PIN, size, color);
}

pub(super) fn draw_icon_copy(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    draw_lucide_icon(painter, center, lucide::COPY, size, color);
}

pub(super) fn draw_icon_user_plus(
    painter: &egui::Painter,
    center: Pos2,
    size: f32,
    color: Color32,
) {
    draw_lucide_icon(painter, center, lucide::USER_PLUS, size, color);
}

/// Draw a crisp diagonal vector pencil (avoids missing `✎` glyph boxes across system fonts).
pub(super) fn draw_icon_pencil(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.38).max(3.0);
    let sw = (size * 0.13).clamp(1.2, 2.0);
    let tip = Pos2::new(center.x - r * 0.85, center.y + r * 0.85);
    let tail = Pos2::new(center.x + r * 0.78, center.y - r * 0.78);
    let body_start = Pos2::new(center.x - r * 0.35, center.y + r * 0.35);
    painter.line_segment([body_start, tail], Stroke::new(sw * 1.35, color));
    painter.line_segment([tip, body_start], Stroke::new(sw * 0.9, color));
    let cap_a = Pos2::new(center.x + r * 0.42, center.y - r * 0.95);
    let cap_b = Pos2::new(center.x + r * 0.95, center.y - r * 0.42);
    painter.line_segment([cap_a, cap_b], Stroke::new(sw * 0.95, color));
}

/// Draw a crisp filled right-pointing play triangle (avoids missing `▶` glyph boxes).
pub(super) fn draw_icon_play(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.38).max(3.5);
    let pts = vec![
        Pos2::new(center.x - r * 0.55, center.y - r * 0.85),
        Pos2::new(center.x + r * 0.95, center.y),
        Pos2::new(center.x - r * 0.55, center.y + r * 0.85),
    ];
    painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Draw a crisp vector pause icon (two vertical bars).
#[allow(dead_code)]
pub(super) fn draw_icon_pause(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let bar_w = (size * 0.18).clamp(2.0, 4.0);
    let bar_h = (size * 0.65).max(6.0);
    let gap = (size * 0.22).max(3.0);
    let b1 = Rect::from_center_size(Pos2::new(center.x - gap, center.y), Vec2::new(bar_w, bar_h));
    let b2 = Rect::from_center_size(Pos2::new(center.x + gap, center.y), Vec2::new(bar_w, bar_h));
    painter.rect_filled(b1, Rounding::same(1.0), color);
    painter.rect_filled(b2, Rounding::same(1.0), color);
}

/// Draw a crisp vector clock icon (avoids missing `🕒` glyph boxes).
pub(super) fn draw_icon_clock(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.40).max(4.5);
    let sw = (size * 0.10).clamp(1.2, 1.8);
    painter.circle_stroke(center, r, Stroke::new(sw, color));
    painter.line_segment(
        [center, Pos2::new(center.x, center.y - r * 0.52)],
        Stroke::new(sw, color),
    );
    painter.line_segment(
        [center, Pos2::new(center.x + r * 0.42, center.y + r * 0.18)],
        Stroke::new(sw, color),
    );
}

/// Draw a crisp vector warning triangle with exclamation mark (avoids missing `⚠` glyph boxes).
pub(super) fn draw_icon_warning(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let r = (size * 0.44).max(4.5);
    let sw = (size * 0.11).clamp(1.2, 1.8);
    let top = Pos2::new(center.x, center.y - r * 0.85);
    let left = Pos2::new(center.x - r * 0.92, center.y + r * 0.78);
    let right = Pos2::new(center.x + r * 0.92, center.y + r * 0.78);
    painter.line_segment([top, right], Stroke::new(sw, color));
    painter.line_segment([right, left], Stroke::new(sw, color));
    painter.line_segment([left, top], Stroke::new(sw, color));
    painter.line_segment(
        [
            Pos2::new(center.x, center.y - r * 0.25),
            Pos2::new(center.x, center.y + r * 0.26),
        ],
        Stroke::new(sw, color),
    );
    painter.circle_filled(Pos2::new(center.x, center.y + r * 0.50), sw * 0.55, color);
}

pub const REACTION_LIST: [(&str, &str, &str); 6] = [
    ("👍", "like", "Thích"),
    ("❤️", "heart", "Yêu thích"),
    ("😆", "smile", "Haha"),
    ("😮", "surprised", "Wow"),
    ("😢", "cry", "Buồn"),
    ("😠", "rage", "Phẫn nộ"),
];

pub fn emoji_to_tex_key(emoji: &str) -> &'static str {
    match emoji.trim() {
        "👍" | "/-strong" => "like",
        "❤️" | "❤" | "/-heart" => "heart",
        "😆" | ":>" => "smile",
        "😮" | ":o" => "surprised",
        "😢" | ":-((" => "cry",
        "😠" | ":-h" => "rage",
        _ => "",
    }
}

pub(super) const APP_ICON_PNG: &[u8] = include_bytes!("../assets/app_icon.png");

/// Decode the embedded 256x256 RGBA application icon for the OS window/taskbar (`ViewportBuilder::with_icon`).
pub fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

/// Render a dynamic 64x64 RGBA window/taskbar icon with a crisp anti-aliased red unread badge
/// (`1`..`99+`) using a 3x5 bitmap pixel font renderer.
pub fn load_app_icon_with_badge(unread_count: usize) -> Option<egui::IconData> {
    if unread_count == 0 {
        return load_app_icon();
    }
    let base = image::load_from_memory(APP_ICON_PNG).ok()?;
    let size: u32 = 64;
    let mut rgba = image::imageops::resize(
        &base.to_rgba8(),
        size,
        size,
        image::imageops::FilterType::Lanczos3,
    )
    .into_raw();

    let label = if unread_count > 99 {
        "99+".to_string()
    } else {
        unread_count.to_string()
    };
    let chars: Vec<char> = label.chars().collect();

    let blend_pixel = |buf: &mut [u8], x: i32, y: i32, r: u8, g: u8, b: u8, alpha: u8| {
        if x < 0 || y < 0 || x >= size as i32 || y >= size as i32 || alpha == 0 {
            return;
        }
        let idx = ((y as u32 * size + x as u32) * 4) as usize;
        let src_a = alpha as f32 / 255.0;
        let dst_a = buf[idx + 3] as f32 / 255.0;
        let out_a = src_a + dst_a * (1.0 - src_a);
        if out_a <= 0.0 {
            return;
        }
        buf[idx] = (((r as f32) * src_a + (buf[idx] as f32) * dst_a * (1.0 - src_a)) / out_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        buf[idx + 1] = (((g as f32) * src_a + (buf[idx + 1] as f32) * dst_a * (1.0 - src_a))
            / out_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        buf[idx + 2] = (((b as f32) * src_a + (buf[idx + 2] as f32) * dst_a * (1.0 - src_a))
            / out_a)
            .round()
            .clamp(0.0, 255.0) as u8;
        buf[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    let scale: f32 = 2.0;
    let badge_radius: f32 = 6.5 * scale;
    let half_span: f32 = if chars.len() >= 3 {
        4.0 * scale
    } else if chars.len() == 2 {
        2.0 * scale
    } else {
        0.0
    };
    let border_w: f32 = 1.2 * scale;
    let cx: f32 = (size as f32) - badge_radius - half_span - border_w.ceil();
    let cy: f32 = badge_radius + border_w.floor();

    let min_y = ((cy - badge_radius - border_w - 1.0).floor() as i32).max(0);
    let max_y = ((cy + badge_radius + border_w + 2.0).ceil() as i32).min(size as i32);
    let min_x = ((cx - half_span - badge_radius - border_w - 1.0).floor() as i32).max(0);
    let max_x = ((cx + half_span + badge_radius + border_w + 2.0).ceil() as i32).min(size as i32);

    for y in min_y..max_y {
        for x in min_x..max_x {
            let fx = x as f32;
            let fy = y as f32;
            let lo_x = cx - half_span;
            let hi_x = (cx + half_span).max(lo_x);
            let clamped_x = fx.clamp(lo_x, hi_x);
            let dist = (fx - clamped_x).hypot(fy - cy);
            if dist <= badge_radius + border_w + 0.6 {
                if dist <= badge_radius - 0.5 {
                    blend_pixel(&mut rgba, x, y, 239, 56, 56, 255);
                } else if dist <= badge_radius + 0.5 {
                    let t = dist - (badge_radius - 0.5);
                    let r = (239.0 * (1.0 - t) + 255.0 * t).round() as u8;
                    let g = (56.0 * (1.0 - t) + 255.0 * t).round() as u8;
                    let b = (56.0 * (1.0 - t) + 255.0 * t).round() as u8;
                    blend_pixel(&mut rgba, x, y, r, g, b, 255);
                } else if dist <= badge_radius + border_w - 0.3 {
                    blend_pixel(&mut rgba, x, y, 255, 255, 255, 255);
                } else {
                    let a = ((badge_radius + border_w + 0.6 - dist) * 255.0)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    blend_pixel(&mut rgba, x, y, 255, 255, 255, a);
                }
            }
        }
    }

    let glyph_rows = |ch: char| -> [u8; 5] {
        match ch {
            '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
            '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
            '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
            '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
            '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
            '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
            '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
            '7' => [0b111, 0b001, 0b010, 0b010, 0b010],
            '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
            '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
            '+' => [0b000, 0b010, 0b111, 0b010, 0b000],
            _ => [0; 5],
        }
    };

    let px_scale: i32 = 2;
    let glyph_w: i32 = 3 * px_scale;
    let glyph_h: i32 = 5 * px_scale;
    let gap: i32 = px_scale;
    let total_w: i32 = (chars.len() as i32) * glyph_w + ((chars.len() as i32 - 1).max(0)) * gap;
    let start_x: i32 = (cx - (total_w as f32) * 0.5).round() as i32;
    let start_y: i32 = (cy - (glyph_h as f32) * 0.5).round() as i32;

    for (idx, ch) in chars.iter().enumerate() {
        let rows = glyph_rows(*ch);
        let gx = start_x + (idx as i32) * (glyph_w + gap);
        for (r, mask) in rows.iter().enumerate() {
            for c in 0..3_i32 {
                if (mask >> (2 - c)) & 1 == 1 {
                    for dy in 0..px_scale {
                        for dx in 0..px_scale {
                            blend_pixel(
                                &mut rgba,
                                gx + c * px_scale + dx,
                                start_y + (r as i32) * px_scale + dy,
                                255,
                                255,
                                255,
                                255,
                            );
                        }
                    }
                }
            }
        }
    }

    Some(egui::IconData {
        rgba,
        width: size,
        height: size,
    })
}

pub(super) fn load_app_logo_texture(ctx: &egui::Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture("zalo_app_logo", color_img, TextureOptions::LINEAR))
}

pub(super) fn load_default_emoji_textures(ctx: &egui::Context) -> HashMap<String, TextureHandle> {
    let raw: [(&str, &[u8]); 6] = [
        ("like", include_bytes!("../assets/emojis/like.png")),
        ("heart", include_bytes!("../assets/emojis/heart.png")),
        ("smile", include_bytes!("../assets/emojis/smile.png")),
        (
            "surprised",
            include_bytes!("../assets/emojis/surprised.png"),
        ),
        ("cry", include_bytes!("../assets/emojis/cry.png")),
        ("rage", include_bytes!("../assets/emojis/rage.png")),
    ];
    let mut map = HashMap::new();
    for (name, bytes) in raw {
        if let Ok(img) = image::load_from_memory(bytes) {
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let color_img =
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
            let tex = ctx.load_texture(
                format!("zalo_emoji_{name}"),
                color_img,
                TextureOptions::LINEAR,
            );
            map.insert(name.to_string(), tex);
        }
    }
    map
}

/// Render a styled rounded Toggle Switch in pure egui.
pub(super) fn render_toggle_switch(
    ui: &mut egui::Ui,
    value: &mut bool,
    pal: &ThemePalette,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(38.0, 20.0), sense);
    if enabled && resp.clicked() {
        *value = !*value;
        resp.mark_changed();
    }
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }

    let bg = if *value {
        if enabled {
            pal.primary
        } else {
            pal.soft_stroke(pal.primary)
        }
    } else if pal.is_dark {
        pal.surface_subtle
    } else {
        pal.border
    };
    ui.painter().rect_filled(rect, Rounding::same(10.0), bg);
    if enabled && resp.hovered() {
        ui.painter().rect_stroke(
            rect,
            Rounding::same(10.0),
            Stroke::new(1.0_f32, pal.primary),
        );
    }

    let t = ui.ctx().animate_bool_with_time(resp.id, *value, 0.14);
    let knob_radius = 7.5_f32;
    let knob_x = egui::lerp((rect.left() + 10.0)..=(rect.right() - 10.0), t);
    let knob_col = if enabled {
        Color32::WHITE
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 180)
    };
    ui.painter()
        .circle_filled(Pos2::new(knob_x, rect.center().y), knob_radius, knob_col);
    resp
}

/// Returns `font_family_semibold()` if bound in `ui`'s font definitions, else `Proportional`.
pub(in crate::gui) fn semibold_family_for(ui: &egui::Ui) -> egui::FontFamily {
    let fam = font_family_semibold();
    if ui.fonts(|f| f.families().contains(&fam)) {
        fam
    } else {
        egui::FontFamily::Proportional
    }
}

/// Build a semibold `RichText` that safely falls back to `.strong()` on unconfigured test contexts.
pub(in crate::gui) fn semibold_text_ui(
    ui: &egui::Ui,
    text: impl Into<String>,
    size: f32,
    color: Color32,
) -> RichText {
    let fam = font_family_semibold();
    if ui.fonts(|f| f.families().contains(&fam)) {
        RichText::new(text.into())
            .font(FontId::new(size, fam))
            .color(color)
    } else {
        RichText::new(text.into()).size(size).color(color).strong()
    }
}

/// Build a `RichText` rendered with the bundled SemiBold font face and explicit color.
pub(in crate::gui) fn semibold_text(
    text: impl Into<String>,
    size: f32,
    color: Color32,
) -> RichText {
    RichText::new(text.into())
        .font(FontId::new(size, font_family_semibold()))
        .color(color)
}

/// Semantic button visual tone shared across modals, chat cards, and workspace panels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gui) enum BtnTone {
    Primary,
    Secondary,
    Accent,
    Success,
    DangerSoft,
    DangerSolid,
    Ghost,
}

/// Render a standardized CTA button honoring theme contrast, corner radius, and enabled cursor.
pub(in crate::gui) fn themed_button(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    tone: BtnTone,
    height: f32,
    pal: &ThemePalette,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let font_size = if height >= BTN_HEIGHT_MD {
        FONT_MD
    } else {
        FONT_SM
    };
    let (fg, bg, stroke, use_semibold) = match tone {
        BtnTone::Primary => (pal.primary_fg, pal.primary, Stroke::NONE, true),
        BtnTone::Secondary => (
            pal.text_primary,
            pal.surface_subtle,
            Stroke::new(1.0_f32, pal.border),
            false,
        ),
        BtnTone::Accent => (
            pal.primary_hover,
            pal.soft_tint(pal.primary),
            Stroke::new(1.0_f32, pal.soft_stroke(pal.primary)),
            true,
        ),
        BtnTone::Success => (pal.accent_online_fg, pal.accent_online, Stroke::NONE, true),
        BtnTone::DangerSoft => (
            pal.danger_text,
            pal.soft_tint(pal.danger),
            Stroke::new(1.0_f32, pal.soft_stroke(pal.danger)),
            true,
        ),
        BtnTone::DangerSolid => (Color32::WHITE, pal.danger, Stroke::NONE, true),
        BtnTone::Ghost => (
            pal.text_secondary,
            Color32::TRANSPARENT,
            Stroke::NONE,
            false,
        ),
    };
    let fg = if enabled { fg } else { pal.text_muted };
    let text = if use_semibold {
        semibold_text_ui(ui, label, font_size, fg)
    } else {
        RichText::new(label.into()).size(font_size).color(fg)
    };
    let btn = egui::Button::new(text)
        .fill(bg)
        .stroke(stroke)
        .rounding(Rounding::same(RADIUS_MD))
        .wrap_mode(egui::TextWrapMode::Extend)
        .min_size(Vec2::new(0.0, height));
    let resp = ui.add(btn);
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Standard filled primary CTA (`BTN_HEIGHT_MD`).
pub(in crate::gui) fn btn_primary(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    themed_button(ui, label, BtnTone::Primary, BTN_HEIGHT_MD, pal)
}

/// Standard subtle bordered secondary CTA (`BTN_HEIGHT_MD`).
pub(in crate::gui) fn btn_secondary(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    themed_button(ui, label, BtnTone::Secondary, BTN_HEIGHT_MD, pal)
}

/// Soft-tinted accent CTA (`BTN_HEIGHT_MD`).
pub(in crate::gui) fn btn_accent(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    themed_button(ui, label, BtnTone::Accent, BTN_HEIGHT_MD, pal)
}

/// Soft-tinted destructive CTA (`BTN_HEIGHT_MD`).
pub(in crate::gui) fn btn_danger_soft(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    themed_button(ui, label, BtnTone::DangerSoft, BTN_HEIGHT_MD, pal)
}

/// Solid destructive CTA (`BTN_HEIGHT_MD`).
pub(in crate::gui) fn btn_danger_solid(
    ui: &mut egui::Ui,
    label: impl Into<String>,
    pal: &ThemePalette,
) -> egui::Response {
    themed_button(ui, label, BtnTone::DangerSolid, BTN_HEIGHT_MD, pal)
}

/// Unified pill tab / filter chip (`28px` height, `RADIUS_MD`).
pub(in crate::gui) fn btn_pill_tab(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let text = if selected {
        semibold_text(label, FONT_SM, pal.link_text)
    } else {
        RichText::new(label).size(FONT_SM).color(pal.text_primary)
    };
    let btn = egui::Button::new(text)
        .fill(if selected {
            pal.bg_selected
        } else {
            pal.surface_subtle
        })
        .stroke(Stroke::new(
            if selected { 1.4_f32 } else { 1.0_f32 },
            if selected { pal.primary } else { pal.border },
        ))
        .rounding(Rounding::same(RADIUS_MD))
        .wrap_mode(egui::TextWrapMode::Extend)
        .min_size(Vec2::new(0.0, 28.0));
    let resp = ui.add(btn);
    if ui.is_enabled() {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

/// Options for [`icon_button`].
#[derive(Clone, Copy)]
pub(in crate::gui) struct IconBtnOpts<'a> {
    pub size: Vec2,
    pub rounding: f32,
    pub icon_size: f32,
    pub active: bool,
    pub danger: bool,
    pub tooltip: Option<&'a str>,
}

/// Render a vector-icon button with uniform hover, active tint, tooltip, and pointing hand cursor.
pub(in crate::gui) fn icon_button(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    icon: &str,
    opts: IconBtnOpts<'_>,
) -> egui::Response {
    let enabled = ui.is_enabled();
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(opts.size, sense);
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id, enabled && resp.hovered(), 0.10);
    if opts.active {
        ui.painter()
            .rect_filled(rect, Rounding::same(opts.rounding), pal.bg_selected);
    } else if hover_t > 0.01 {
        let hover_col = if opts.danger {
            pal.soft_tint(pal.danger)
        } else {
            pal.bg_hover
        };
        ui.painter().rect_filled(
            rect,
            Rounding::same(opts.rounding),
            hover_col.gamma_multiply(hover_t),
        );
    }
    let fg = if !enabled {
        pal.text_muted
    } else if opts.danger && resp.hovered() {
        pal.danger_text
    } else if opts.active {
        pal.link_text
    } else if resp.hovered() {
        pal.text_primary
    } else {
        pal.text_secondary
    };
    draw_lucide_icon(ui.painter(), rect.center(), icon, opts.icon_size, fg);
    if enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    if let Some(tip) = opts.tooltip.filter(|s| !s.is_empty()) {
        resp = resp.on_hover_text(tip);
    }
    resp
}

/// Shared elevated popup frame (menus, hover bars, contextual sticker/mention popovers).
pub(in crate::gui) fn floating_popup_frame(pal: &ThemePalette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.bg_elevated)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(RADIUS_LG))
        .shadow(pal.popover_shadow())
        .inner_margin(Margin::same(6.0))
}

/// Shared card frame for nested structured blocks inside chat bubbles and panels.
pub(in crate::gui) fn embedded_card_frame(pal: &ThemePalette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.bg_elevated)
        .stroke(Stroke::new(1.0_f32, pal.border))
        .rounding(Rounding::same(RADIUS_MD))
        .inner_margin(Margin::symmetric(10.0, 8.0))
}

/// Unified accordion header for the conversation info drawer with hover fill and pointer cursor.
pub(in crate::gui) fn drawer_accordion_header(
    ui: &mut egui::Ui,
    pal: &ThemePalette,
    title: &str,
    open: bool,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width.max(120.0), 34.0), Sense::click());
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(resp.id, resp.hovered(), 0.12);
    let band_rect = rect.expand2(Vec2::new(8.0, 0.0));
    ui.painter()
        .rect_filled(band_rect, Rounding::same(RADIUS_SM), pal.surface_subtle);
    if hover_t > 0.01 {
        ui.painter().rect_filled(
            band_rect,
            Rounding::same(RADIUS_SM),
            pal.bg_hover.gamma_multiply(hover_t),
        );
    }
    ui.painter().rect_stroke(
        band_rect,
        Rounding::same(RADIUS_SM),
        Stroke::new(1.0_f32, pal.border),
    );
    ui.painter().text(
        Pos2::new(rect.left(), rect.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        FontId::new(FONT_MD, semibold_family_for(ui)),
        pal.text_primary,
    );
    draw_lucide_icon(
        ui.painter(),
        Pos2::new(rect.right() - 4.0, rect.center().y),
        if open {
            lucide::CHEVRON_DOWN
        } else {
            lucide::CHEVRON_RIGHT
        },
        14.0,
        pal.text_secondary,
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

static CJK_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static ACTIVE_FONT_CHOICE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

pub(crate) fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x3040..=0x30FF | 0x3130..=0x318F | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

/// Load the CJK fallback the first time Han / Kana / Hangul text shows up. msyh.ttc alone is
/// ~20 MB held in memory for the whole run, which a Vietnamese-only user never needs.
pub(super) fn ensure_cjk_font<'a>(ctx: &egui::Context, mut texts: impl Iterator<Item = &'a str>) {
    use std::sync::atomic::Ordering;
    if CJK_LOADED.load(Ordering::Relaxed) || !texts.any(|t| t.chars().any(is_cjk)) {
        return;
    }
    CJK_LOADED.store(true, Ordering::Relaxed);
    let choice = ACTIVE_FONT_CHOICE
        .lock()
        .map(|c| c.clone())
        .unwrap_or_else(|_| "default".into());
    if let Some(tx) = super::worker::WORKER_TX.get() {
        let _ = tx.send(super::WorkerCmd::LoadFonts {
            font_choice: choice,
            with_cjk: true,
        });
    } else {
        ctx.set_fonts(build_font_definitions(&choice, true));
    }
}

pub(super) fn setup_custom_fonts_with_choice(ctx: &egui::Context, font_choice: &str) {
    if let Ok(mut active) = ACTIVE_FONT_CHOICE.lock() {
        *active = font_choice.to_string();
    }
    let with_cjk = CJK_LOADED.load(std::sync::atomic::Ordering::Relaxed);
    if let Some(tx) = super::worker::WORKER_TX.get() {
        let _ = tx.send(super::WorkerCmd::LoadFonts {
            font_choice: font_choice.to_string(),
            with_cjk,
        });
    } else {
        ctx.set_fonts(build_font_definitions(font_choice, with_cjk));
    }
}

#[allow(dead_code)]
pub(super) fn setup_custom_fonts(ctx: &egui::Context) {
    setup_custom_fonts_with_choice(ctx, "default");
}

#[doc(hidden)]
pub fn build_font_definitions(font_choice: &str, with_cjk: bool) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.remove("Ubuntu-Light");
    for list in fonts.families.values_mut() {
        list.retain(|name| name != "Ubuntu-Light");
    }

    const LUCIDE_BYTES: &[u8] = include_bytes!("../assets/fonts/lucide.ttf");
    fonts.font_data.insert(
        "lucide_font".to_owned(),
        egui::FontData::from_static(LUCIDE_BYTES),
    );

    const BUNDLED_SANS: &[u8] = include_bytes!("../assets/fonts/BeVietnamPro-Regular.ttf");
    const BUNDLED_SANS_SEMIBOLD: &[u8] =
        include_bytes!("../assets/fonts/BeVietnamPro-SemiBold.ttf");
    fonts.font_data.insert(
        "bundled_sans".to_owned(),
        egui::FontData::from_static(BUNDLED_SANS),
    );
    fonts.font_data.insert(
        "bundled_sans_semibold".to_owned(),
        egui::FontData::from_static(BUNDLED_SANS_SEMIBOLD),
    );
    use_bundled_emoji_font(&mut fonts);

    let mut selected_font_loaded = false;
    let mut selected_semibold_loaded = false;
    let choice_norm = font_choice.trim().to_lowercase();
    match choice_norm.as_str() {
        "system" | "default" | "" => {
            let sys_regular = [
                "C:\\Windows\\Fonts\\segoeui.ttf",
                "/System/Library/Fonts/SFNS.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/noto/NotoSans-Regular.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ];
            if let Some(font_data) = super::os_ops::read_first_font(&sys_regular) {
                fonts.font_data.insert(
                    "selected_font".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_font_loaded = true;
            }
            let sys_semibold = [
                "C:\\Windows\\Fonts\\seguisb.ttf",
                "C:\\Windows\\Fonts\\segoeuib.ttf",
                "/System/Library/Fonts/SFNS.ttf",
                "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
                "/usr/share/fonts/truetype/ubuntu/Ubuntu-B.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ];
            if let Some(font_data) = super::os_ops::read_first_font(&sys_semibold) {
                fonts.font_data.insert(
                    "selected_font_semibold".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_semibold_loaded = true;
            }
        }
        "bundled" | "be_vietnam_pro" => {}
        "segoe_ui" | "segoe" => {
            let candidates = [
                "C:\\Windows\\Fonts\\segoeui.ttf",
                "/usr/share/fonts/truetype/segoeui.ttf",
            ];
            if let Some(font_data) = super::os_ops::read_first_font(&candidates) {
                fonts.font_data.insert(
                    "selected_font".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_font_loaded = true;
            }
            if let Some(sb_data) = super::os_ops::read_first_font(&[
                "C:\\Windows\\Fonts\\seguisb.ttf",
                "C:\\Windows\\Fonts\\segoeuib.ttf",
            ]) {
                fonts.font_data.insert(
                    "selected_font_semibold".to_owned(),
                    egui::FontData::from_owned(sb_data),
                );
                selected_semibold_loaded = true;
            }
        }
        "arial" => {
            let candidates = [
                "C:\\Windows\\Fonts\\arial.ttf",
                "/System/Library/Fonts/Supplemental/Arial.ttf",
                "/Library/Fonts/Arial.ttf",
                "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ];
            if let Some(font_data) = super::os_ops::read_first_font(&candidates) {
                fonts.font_data.insert(
                    "selected_font".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_font_loaded = true;
            }
        }
        "tahoma" => {
            let candidates = [
                "C:\\Windows\\Fonts\\tahoma.ttf",
                "/System/Library/Fonts/Supplemental/Tahoma.ttf",
            ];
            if let Some(font_data) = super::os_ops::read_first_font(&candidates) {
                fonts.font_data.insert(
                    "selected_font".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_font_loaded = true;
            }
        }
        "open_sans" => {
            const OPEN_SANS: &[u8] = include_bytes!("../assets/fonts/OpenSans-Regular.ttf");
            const OPEN_SANS_SEMIBOLD: &[u8] =
                include_bytes!("../assets/fonts/OpenSans-SemiBold.ttf");
            fonts.font_data.insert(
                "selected_font".to_owned(),
                egui::FontData::from_static(OPEN_SANS),
            );
            fonts.font_data.insert(
                "selected_font_semibold".to_owned(),
                egui::FontData::from_static(OPEN_SANS_SEMIBOLD),
            );
            selected_font_loaded = true;
            selected_semibold_loaded = true;
        }
        _custom_path => {
            if let Some(font_data) = super::os_ops::read_first_font(&[font_choice.trim()]) {
                fonts.font_data.insert(
                    "selected_font".to_owned(),
                    egui::FontData::from_owned(font_data),
                );
                selected_font_loaded = true;
            }
        }
    }
    let _ = selected_semibold_loaded;

    let selected_covers_vietnamese = selected_font_loaded
        && matches!(
            choice_norm.as_str(),
            "system" | "default" | "" | "segoe_ui" | "segoe" | "open_sans"
        );
    if !selected_covers_vietnamese {
        let font_candidates = [
            "C:\\Windows\\Fonts\\segoeui.ttf",
            "C:\\Windows\\Fonts\\arial.ttf",
            "C:\\Windows\\Fonts\\tahoma.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Tahoma.ttf",
            "/Library/Fonts/Arial.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/ubuntu/Ubuntu-R.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ];
        if let Some(font_data) = super::os_ops::read_first_font(&font_candidates) {
            fonts.font_data.insert(
                "vietnamese_font".to_owned(),
                egui::FontData::from_owned(font_data),
            );
        }
    }

    let cjk_candidates = [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
        "C:\\Windows\\Fonts\\malgun.ttf",
        "C:\\Windows\\Fonts\\YuGothR.ttc",
        "/System/Library/Fonts/PingFang.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",
        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
        "/usr/share/fonts/wqy-zenhei/wqy-zenhei.ttc",
    ];
    if with_cjk {
        if let Some(font_data) = super::os_ops::read_first_font(&cjk_candidates) {
            fonts
                .font_data
                .insert("cjk_font".to_owned(), egui::FontData::from_owned(font_data));
        }
    }

    // If a custom or system font is selected, place it at index 0.
    // Index 1 (or 0 for default) is bundled_sans, guaranteeing full Vietnamese diacritic coverage.
    let prop = fonts
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    if selected_font_loaded {
        prop.insert(0, "selected_font".to_owned());
        prop.insert(1, "bundled_sans".to_owned());
    } else {
        prop.insert(0, "bundled_sans".to_owned());
    }
    if fonts.font_data.contains_key("vietnamese_font") && !selected_font_loaded {
        prop.push("vietnamese_font".to_owned());
    }
    if fonts.font_data.contains_key("cjk_font") {
        prop.push("cjk_font".to_owned());
    }
    prop.push("lucide_font".to_owned());

    let mono = fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default();
    mono.push("bundled_sans".to_owned());
    if fonts.font_data.contains_key("vietnamese_font") {
        mono.push("vietnamese_font".to_owned());
    }
    if fonts.font_data.contains_key("cjk_font") {
        mono.push("cjk_font".to_owned());
    }
    mono.push("lucide_font".to_owned());

    let semibold = fonts.families.entry(font_family_semibold()).or_default();
    if fonts.font_data.contains_key("selected_font_semibold") {
        semibold.push("selected_font_semibold".to_owned());
    }
    if selected_font_loaded {
        semibold.push("selected_font".to_owned());
    }
    semibold.push("bundled_sans_semibold".to_owned());
    semibold.push("bundled_sans".to_owned());
    semibold.push(EMOJI_FONT.to_owned());
    if fonts.font_data.contains_key("vietnamese_font") {
        semibold.push("vietnamese_font".to_owned());
    }
    if fonts.font_data.contains_key("cjk_font") {
        semibold.push("cjk_font".to_owned());
    }
    semibold.push("lucide_font".to_owned());

    fonts
}

const EMOJI_FONT: &str = "noto_emoji";

/// Replace egui's built-in emoji fallback with the bundled Noto Emoji 3.002.
///
/// The built-in copy stops around Unicode 8, so newer emoji such as 🤣 drew as `◻`.
/// The bundled font also maps the U+FE0F variation selector to an empty glyph;
/// before, every "❤️" sent from a phone ended in a `◻`.
fn use_bundled_emoji_font(fonts: &mut egui::FontDefinitions) {
    // Static Regular instance of google/fonts `ofl/notoemoji/NotoEmoji[wght].ttf`,
    /// with the layout tables dropped because egui does no shaping.
    const NOTO_EMOJI: &[u8] = include_bytes!("../assets/fonts/NotoEmoji-Regular.ttf");
    const BUILTIN_EMOJI: &str = "NotoEmoji-Regular";
    fonts.font_data.remove(BUILTIN_EMOJI);
    fonts.font_data.insert(
        EMOJI_FONT.to_owned(),
        egui::FontData::from_static(NOTO_EMOJI),
    );
    for family in fonts.families.values_mut() {
        for name in family.iter_mut().filter(|name| *name == BUILTIN_EMOJI) {
            *name = EMOJI_FONT.to_owned();
        }
    }
}

pub(super) fn style_context_menu(ui: &mut egui::Ui, pal: &ThemePalette, width: f32) {
    ui.set_width(width);
    ui.set_min_width(width);
    ui.set_max_width(width);
    ui.spacing_mut().item_spacing = Vec2::new(0.0, 1.0);
    ui.spacing_mut().button_padding = Vec2::new(8.0, 4.0);
    ui.spacing_mut().interact_size.y = 28.0;
    let v = ui.visuals_mut();
    let r = Rounding::same(6.0);
    v.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.hovered.weak_bg_fill = pal.bg_hover;
    v.widgets.hovered.bg_stroke = Stroke::NONE;
    v.widgets.hovered.rounding = r;
    v.widgets.open.weak_bg_fill = pal.bg_selected;
    v.widgets.open.bg_stroke = Stroke::NONE;
    v.widgets.open.rounding = r;
    v.widgets.active.weak_bg_fill = pal.bg_selected;
    v.widgets.active.bg_stroke = Stroke::NONE;
    v.widgets.active.rounding = r;
}

/// Semantic color tone for context menu rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::gui) enum MenuItemTone {
    Normal,
    Warning,
    Danger,
}

/// Options for [`context_menu_item_ex`].
#[derive(Clone, Copy)]
pub(in crate::gui) struct MenuItemOpts<'a> {
    pub icon: Option<&'a str>,
    pub trailing_icon: Option<&'a str>,
    pub tone: MenuItemTone,
    pub enabled: bool,
}

/// Render a unified context menu row supporting normal, warning, danger, and disabled states.
pub(in crate::gui) fn context_menu_item_ex(
    ui: &mut egui::Ui,
    label: &str,
    opts: MenuItemOpts<'_>,
    pal: &ThemePalette,
) -> egui::Response {
    let w = ui
        .available_width()
        .clamp(120.0, ui.max_rect().width().max(120.0));
    let sense = if opts.enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), sense);
    if opts.enabled && resp.hovered() {
        let fill = match opts.tone {
            MenuItemTone::Normal => pal.bg_hover,
            MenuItemTone::Warning => pal.soft_tint(pal.warning),
            MenuItemTone::Danger => pal.soft_tint(pal.danger),
        };
        ui.painter()
            .rect_filled(rect, Rounding::same(RADIUS_SM), fill);
    }
    let text_col = if !opts.enabled {
        pal.text_muted
    } else {
        match opts.tone {
            MenuItemTone::Normal => pal.text_primary,
            MenuItemTone::Warning => pal.stranger_fg(),
            MenuItemTone::Danger => pal.danger_text,
        }
    };
    let ic_col = if !opts.enabled {
        pal.text_muted
    } else {
        match opts.tone {
            MenuItemTone::Normal => pal.text_secondary,
            MenuItemTone::Warning => pal.stranger_fg(),
            MenuItemTone::Danger => pal.danger_text,
        }
    };
    let text_x = if let Some(ic) = opts.icon {
        draw_lucide_icon(
            ui.painter(),
            Pos2::new(rect.left() + 14.0, rect.center().y),
            ic,
            13.0,
            ic_col,
        );
        rect.left() + 29.0
    } else {
        rect.left() + 10.0
    };
    ui.painter().text(
        Pos2::new(text_x, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        text_col,
    );
    if let Some(trailing) = opts.trailing_icon {
        draw_lucide_icon(
            ui.painter(),
            Pos2::new(rect.right() - 12.0, rect.center().y),
            trailing,
            12.0,
            ic_col,
        );
    }
    if opts.enabled {
        resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    }
    resp
}

pub(in crate::gui) fn context_menu_item(
    ui: &mut egui::Ui,
    icon: Option<&str>,
    label: &str,
    pal: &ThemePalette,
    is_danger: bool,
) -> egui::Response {
    context_menu_item_ex(
        ui,
        label,
        MenuItemOpts {
            icon,
            trailing_icon: None,
            tone: if is_danger {
                MenuItemTone::Danger
            } else {
                MenuItemTone::Normal
            },
            enabled: true,
        },
        pal,
    )
}

pub(super) fn context_menu_color_dot_item(
    ui: &mut egui::Ui,
    label: &str,
    dot_col: Color32,
    checked: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let w = ui
        .available_width()
        .clamp(120.0, ui.max_rect().width().max(120.0));
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    if checked || resp.hovered() {
        let fill = if checked {
            pal.bg_selected
        } else {
            pal.bg_hover
        };
        ui.painter().rect_filled(rect, Rounding::same(6.0), fill);
    }
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 13.0, rect.center().y), 4.0, dot_col);
    ui.painter().text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(12.5),
        pal.text_primary,
    );
    if checked {
        draw_lucide_icon(
            ui.painter(),
            Pos2::new(rect.right() - 12.0, rect.center().y),
            lucide::CHECK,
            12.0,
            pal.primary,
        );
    }
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

pub(super) fn context_menu_divider(ui: &mut egui::Ui, pal: &ThemePalette) {
    let w = ui
        .available_width()
        .clamp(100.0, ui.max_rect().width().max(100.0));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 6.0), Sense::hover());
    let y = rect.center().y;
    ui.painter().line_segment(
        [
            Pos2::new(rect.left() + 6.0, y),
            Pos2::new(rect.right() - 6.0, y),
        ],
        Stroke::new(1.0_f32, pal.border),
    );
}
