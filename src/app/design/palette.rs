use eframe::egui;
use egui::{Color32, Rounding, Stroke};

pub(in crate::app) const WIN_W: f32 = 1280.0;
pub(in crate::app) const WIN_H: f32 = 860.0;
pub(in crate::app) const MIN_WIN_W: f32 = 920.0;
pub(in crate::app) const MIN_WIN_H: f32 = 680.0;
pub(in crate::app) const TOPBAR_H: f32 = 52.0;
pub(in crate::app) const STATUSBAR_H: f32 = 28.0;
/// Corner radius of the main window body.
pub(in crate::app) const WIN_RADIUS: f32 = 14.0;
/// Transparent margin around the window body reserved for the soft shadow.
/// Sized to contain `WIN_SHADOW_BLUR / 2 + WIN_SHADOW_OFFSET_Y`.
pub(in crate::app) const WIN_SHADOW_PAD: f32 = 12.0;
pub(in crate::app) const WIN_SHADOW_BLUR: f32 = 16.0;
pub(in crate::app) const WIN_SHADOW_OFFSET_Y: f32 = 4.0;

// ---- palette ---------------------------------------------------------------

pub(in crate::app) const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

// ---- button styling --------------------------------------------------------

// ---------------------------------------------------------------------------

pub(in crate::app) fn setup_style(ctx: &egui::Context, theme: UiTheme) {
    let t = palette(theme);
    let mut style = (*ctx.style()).clone();
    let mut v = if theme.is_dark() {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = t.card;
    v.window_fill = t.card;
    v.window_stroke = Stroke::new(1.0_f32, t.border);
    v.window_rounding = Rounding::same(14.0);
    v.menu_rounding = Rounding::same(10.0);
    v.extreme_bg_color = t.inset;
    v.faint_bg_color = t.surface;
    v.override_text_color = Some(t.body);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.body);
    v.selection.bg_fill = t.accent;
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);

    v.widgets.inactive.bg_fill = t.inset;
    v.widgets.inactive.weak_bg_fill = t.inset;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, t.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t.body);
    v.widgets.inactive.rounding = Rounding::same(7.0);
    v.widgets.inactive.expansion = 0.0;

    v.widgets.hovered.bg_fill = t.surface;
    v.widgets.hovered.weak_bg_fill = t.surface;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, t.accent_soft_border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.hovered.rounding = Rounding::same(7.0);
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.bg_fill = t.accent_soft;
    v.widgets.active.weak_bg_fill = t.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, t.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, t.text);
    v.widgets.active.rounding = Rounding::same(7.0);
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.active;
    v.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 24.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if theme.is_dark() { 110 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 4.0),
        blur: 16.0,
        spread: 0.0,
        color: Color32::from_black_alpha(if theme.is_dark() { 90 } else { 36 }),
    };
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    // Pin the theme preference explicitly so eframe never re-applies OS light
    // mode on top of our custom palette.
    ctx.set_theme(if theme.is_dark() {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|s| *s = style.clone());
}

// ---------------------------------------------------------------------------
// Themed palette ("庄园剧场" dark & "暖纸剧场" light)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::app) enum UiTheme {
    /// 深色「庄园剧场」: dark plum theatre stage with rose and bronze accents.
    ManorDark,
    /// 浅色「暖纸剧场」: warm paper cream surfaces with rose accents.
    WarmPaper,
}

impl UiTheme {
    pub(in crate::app) fn from_ini(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "dark" | "manor" | "manor_dark" => Self::ManorDark,
            _ => Self::WarmPaper,
        }
    }

    pub(in crate::app) fn ini_str(self) -> &'static str {
        match self {
            Self::ManorDark => "dark",
            Self::WarmPaper => "light",
        }
    }

    pub(in crate::app) fn is_dark(self) -> bool {
        self == Self::ManorDark
    }
}

#[derive(Clone, Copy)]
pub(in crate::app) struct Palette {
    pub(in crate::app) is_dark: bool,
    pub(in crate::app) bg_top: Color32,
    pub(in crate::app) bg_bot: Color32,
    pub(in crate::app) topbar: Color32,
    pub(in crate::app) sidebar: Color32,
    pub(in crate::app) card: Color32,
    pub(in crate::app) surface: Color32,
    pub(in crate::app) inset: Color32,
    pub(in crate::app) border: Color32,
    pub(in crate::app) border_soft: Color32,
    pub(in crate::app) text: Color32,
    pub(in crate::app) body: Color32,
    pub(in crate::app) muted: Color32,
    pub(in crate::app) accent: Color32,
    pub(in crate::app) accent_hover: Color32,
    pub(in crate::app) accent_deep: Color32,
    pub(in crate::app) accent_soft: Color32,
    pub(in crate::app) accent_soft_border: Color32,
    pub(in crate::app) gold: Color32,
    pub(in crate::app) paper: Color32,
    pub(in crate::app) paper_ink: Color32,
    pub(in crate::app) paper_muted: Color32,
    pub(in crate::app) paper_line: Color32,
    pub(in crate::app) success: Color32,
    pub(in crate::app) success_bg: Color32,
    pub(in crate::app) success_border: Color32,
    pub(in crate::app) warn: Color32,
    pub(in crate::app) warn_bg: Color32,
    pub(in crate::app) warn_border: Color32,
    pub(in crate::app) track: Color32,
    pub(in crate::app) seg_bg: Color32,
    pub(in crate::app) seg_sel_bg: Color32,
    pub(in crate::app) seg_sel_fg: Color32,
    pub(in crate::app) seg_text: Color32,
    pub(in crate::app) switch_off: Color32,
    pub(in crate::app) key_white: Color32,
    pub(in crate::app) key_white_border: Color32,
    pub(in crate::app) key_black: Color32,
    pub(in crate::app) kbd_bg: Color32,
    pub(in crate::app) kbd_fg: Color32,
    pub(in crate::app) kbd_border: Color32,
    pub(in crate::app) overlay: Color32,
    pub(in crate::app) disabled_bg: Color32,
    pub(in crate::app) disabled_fg: Color32,
}

pub(in crate::app) fn palette(theme: UiTheme) -> Palette {
    match theme {
        UiTheme::ManorDark => Palette {
            is_dark: true,
            bg_top: rgb(0x25, 0x20, 0x2E),
            bg_bot: rgb(0x16, 0x14, 0x1C),
            topbar: rgb(0x22, 0x1E, 0x2B),
            sidebar: rgb(0x1F, 0x1B, 0x27),
            card: rgb(0x27, 0x22, 0x30),
            surface: rgb(0x2D, 0x28, 0x38),
            inset: rgb(0x1A, 0x17, 0x21),
            border: rgb(0x3A, 0x33, 0x46),
            border_soft: rgb(0x33, 0x2D, 0x3E),
            text: rgb(0xF3, 0xED, 0xE3),
            body: rgb(0xD8, 0xD0, 0xDC),
            muted: rgb(0x9F, 0x95, 0xAA),
            accent: rgb(0xE2, 0x5C, 0x7E),
            accent_hover: rgb(0xEC, 0x76, 0x95),
            accent_deep: rgb(0xC7, 0x44, 0x66),
            accent_soft: rgb(0x3B, 0x25, 0x34),
            accent_soft_border: rgb(0x6E, 0x3A, 0x52),
            gold: rgb(0xC9, 0xA6, 0x6B),
            paper: rgb(0xF5, 0xF0, 0xE6),
            paper_ink: rgb(0x2F, 0x29, 0x35),
            paper_muted: rgb(0x7C, 0x72, 0x80),
            paper_line: rgb(0xE2, 0xD9, 0xC8),
            success: rgb(0x62, 0xC3, 0x92),
            success_bg: rgb(0x22, 0x35, 0x2D),
            success_border: rgb(0x35, 0x5E, 0x4B),
            warn: rgb(0xD5, 0xA3, 0x4C),
            warn_bg: rgb(0x36, 0x2C, 0x1E),
            warn_border: rgb(0x5F, 0x4B, 0x2C),
            track: rgb(0x38, 0x32, 0x44),
            seg_bg: rgb(0x1A, 0x17, 0x21),
            seg_sel_bg: rgb(0x3D, 0x32, 0x47),
            seg_sel_fg: rgb(0xF6, 0xC8, 0xD5),
            seg_text: rgb(0xA7, 0x9D, 0xB2),
            switch_off: rgb(0x4A, 0x43, 0x58),
            key_white: rgb(0xF6, 0xF1, 0xE7),
            key_white_border: rgb(0xC8, 0xBE, 0xAF),
            key_black: rgb(0x21, 0x1D, 0x29),
            kbd_bg: rgb(0x2D, 0x28, 0x38),
            kbd_fg: rgb(0xD8, 0xD0, 0xDC),
            kbd_border: rgb(0x4A, 0x41, 0x58),
            overlay: Color32::from_rgba_unmultiplied(8, 6, 12, 156),
            disabled_bg: rgb(0x2B, 0x26, 0x35),
            disabled_fg: rgb(0x6E, 0x66, 0x7B),
        },
        UiTheme::WarmPaper => Palette {
            is_dark: false,
            bg_top: rgb(0xF6, 0xF2, 0xEC),
            bg_bot: rgb(0xED, 0xE8, 0xDF),
            topbar: rgb(0xFD, 0xFB, 0xF8),
            sidebar: rgb(0xF8, 0xF5, 0xEF),
            card: rgb(0xFF, 0xFD, 0xFA),
            surface: rgb(0xF6, 0xF2, 0xEC),
            inset: rgb(0xF2, 0xED, 0xE5),
            border: rgb(0xE3, 0xDC, 0xD1),
            border_soft: rgb(0xEC, 0xE6, 0xDC),
            text: rgb(0x2C, 0x26, 0x32),
            body: rgb(0x4E, 0x45, 0x56),
            muted: rgb(0x88, 0x7E, 0x8E),
            accent: rgb(0xD9, 0x4F, 0x70),
            accent_hover: rgb(0xE3, 0x65, 0x83),
            accent_deep: rgb(0xBC, 0x3A, 0x5A),
            accent_soft: rgb(0xFB, 0xE8, 0xEE),
            accent_soft_border: rgb(0xF1, 0xC2, 0xD0),
            gold: rgb(0xB4, 0x8A, 0x46),
            paper: rgb(0xFF, 0xFD, 0xF8),
            paper_ink: rgb(0x30, 0x29, 0x36),
            paper_muted: rgb(0x8B, 0x80, 0x88),
            paper_line: rgb(0xE8, 0xE1, 0xD5),
            success: rgb(0x2D, 0x8B, 0x5E),
            success_bg: rgb(0xE8, 0xF5, 0xED),
            success_border: rgb(0xB9, 0xE0, 0xC9),
            warn: rgb(0xB7, 0x7C, 0x24),
            warn_bg: rgb(0xFD, 0xF3, 0xDF),
            warn_border: rgb(0xEE, 0xD7, 0xA8),
            track: rgb(0xE8, 0xE1, 0xD7),
            seg_bg: rgb(0xEE, 0xE8, 0xDF),
            seg_sel_bg: Color32::WHITE,
            seg_sel_fg: rgb(0xBC, 0x3A, 0x5A),
            seg_text: rgb(0x7A, 0x70, 0x80),
            switch_off: rgb(0xCF, 0xC7, 0xD6),
            key_white: Color32::WHITE,
            key_white_border: rgb(0xD8, 0xCF, 0xC4),
            key_black: rgb(0x2F, 0x29, 0x36),
            kbd_bg: rgb(0xF5, 0xF0, 0xE7),
            kbd_fg: rgb(0x5C, 0x52, 0x63),
            kbd_border: rgb(0xD9, 0xD0, 0xC4),
            overlay: Color32::from_rgba_unmultiplied(38, 28, 42, 96),
            disabled_bg: rgb(0xF3, 0xEF, 0xEA),
            disabled_fg: rgb(0xB4, 0xAC, 0xB8),
        },
    }
}

pub(in crate::app) const BORDER: Color32 = Color32::from_rgb(0xE1, 0xE5, 0xEB);
pub(in crate::app) const TEAL_DEEP: Color32 = Color32::from_rgb(0x1F, 0x86, 0x81);
