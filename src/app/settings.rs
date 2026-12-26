#[cfg(test)]
use crate::app::design::setup_fonts;
use crate::app::state::{AssistantApp, UpdateStatus};
use crate::app::transport::format_speed_label;
use crate::domain::playback::SPEED_PRESETS;
use crate::domain::score::midi_data;
#[cfg(test)]
use crate::infra::storage::ini::IniFile;
use crate::infra::windows as win;
use crate::meta;
use crate::services::update;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Stroke};

use crate::app::design::{
    draw_button, draw_segmented_themed, draw_switch_themed, draw_window_button_themed,
    instrument_short_label, lerp_color, paint_card, paint_icon_scaled, palette, rgb, setup_style,
    t_primary, t_secondary, title_font, truncate_galley, Icon, Palette, UiTheme, WIN_RADIUS,
    WIN_SHADOW_PAD,
};

mod about;
mod actions;
mod import;
mod pages;
mod widgets;
use self::{about::*, import::*, pages::*, widgets::*};
pub(in crate::app) use about::LicenseTab;
/// Resolve the active theme after closing the settings modal. Cancelling
/// restores the theme from before the modal was opened; saving (or continuing
/// to preview) keeps the chosen theme.
pub(in crate::app) fn resolve_setup_theme(
    initial: UiTheme,
    preview: UiTheme,
    cancel: bool,
) -> UiTheme {
    if cancel {
        initial
    } else {
        preview
    }
}

/// Theme-aware version of `modal_card`: dims the window body with the theme
/// overlay, paints a rounded card in the active palette and runs `add` inside.
pub(in crate::app) fn themed_modal_card<R>(
    ctx: &egui::Context,
    id: &str,
    size: egui::Vec2,
    t: &Palette,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let screen = ctx.screen_rect();
    let body = screen.shrink(WIN_SHADOW_PAD);
    let mut result: Option<R> = None;
    egui::Area::new(egui::Id::new(id))
        .order(egui::Order::Foreground)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let _ = ui.allocate_exact_size(screen.size(), Sense::click());
            let card = Rect::from_center_size(body.center(), size);
            {
                let p = ui.painter();
                p.rect_filled(body, Rounding::same(WIN_RADIUS), t.overlay);
                paint_card(p, card, 14.0, t.card, Some((t.border, 1.0)), true);
            }
            let inner = card.shrink2(egui::vec2(24.0, 20.0));
            let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| add(ui));
            result = Some(resp.inner);
        });
    result.expect("themed_modal_card closure must run")
}

const SCROLL_GUTTER: f32 = 12.;
const PAGES: [(&str, &str, &str); 8] = [
    (
        "外观与窗口",
        "主题 · 置顶 · 托盘",
        "主题可以即时预览，取消后恢复原来的外观。",
    ),
    (
        "演奏跟谱",
        "谱面 · 琴键 · 定位",
        "设置跟谱视图、和弦排版和播放时的交互。",
    ),
    (
        "按键预测",
        "下一组 · 长按提示",
        "根据谱面起音时间预告下一组按键，不改变实际演奏。",
    ),
    (
        "演奏与试听",
        "速度 · 循环 · 音色",
        "练习参数适用于自动演奏和本地试听。",
    ),
    (
        "乐谱库",
        "列表 · 打开方式",
        "选择启动时的曲目和列表显示方式，可用 Ctrl+F 搜索。",
    ),
    (
        "MIDI 导入",
        "轨道 · 节奏 · 转调",
        "下次打开导入窗口时使用这些默认值，导入前仍可单独调整。",
    ),
    (
        "更新与日志",
        "版本 · 线路 · 日志",
        "手动检查使用当前选择的线路，无需先保存设置。",
    ),
    (
        "关于",
        "应用信息 · 快捷键",
        "应用信息、开源协议与常用快捷键。",
    ),
];

#[derive(Default)]
struct SetupContext<'a> {
    error: Option<&'a str>,
    icon: Option<egui::TextureId>,
    update: UpdateStatus,
}

#[derive(PartialEq, Eq, Debug)]
enum SetupAction {
    None,
    Save,
    Cancel,
    Reset,
    CheckUpdate,
    GitHub,
    License,
}

fn setup_panel(
    ui: &mut egui::Ui,
    form: &mut SetupForm,
    cat: &mut usize,
    context: SetupContext<'_>,
    t: &Palette,
) -> SetupAction {
    let error = context.error;
    let r = ui.max_rect();
    let p = ui.painter().clone();
    let mut action = SetupAction::None;
    let left = r.left();
    let right = r.right();
    let top = r.top();
    let bottom = r.bottom();
    let header = top + 46.;
    let footer = bottom - 50.;
    paint_icon_scaled(
        &p,
        Icon::Gear,
        egui::pos2(left + 15., top + 16.),
        1.,
        t.accent,
    );
    p.text(
        egui::pos2(left + 34., top + 16.),
        Align2::LEFT_CENTER,
        "设置",
        title_font(22.),
        t.text,
    );
    p.text(
        egui::pos2(right - 52., top + 16.),
        Align2::RIGHT_CENTER,
        "Ctrl+S  保存全部     Esc  取消",
        FontId::proportional(12.),
        t.muted,
    );
    let close = Rect::from_center_size(egui::pos2(right - 14., top + 15.), egui::vec2(28., 28.));
    if draw_window_button_themed(ui, close, "setup_close_x", true, t).clicked() {
        action = SetupAction::Cancel;
    }
    let rail = Rect::from_min_max(
        egui::pos2(left, header),
        egui::pos2(left + 180., footer - 14.),
    );
    p.rect_filled(rail, Rounding::same(12.), t.sidebar);
    let step = (rail.height() - 12.) / PAGES.len() as f32;
    for (i, (title, summary, _)) in PAGES.iter().enumerate() {
        let item = Rect::from_min_size(
            rail.min + egui::vec2(6., 7. + step * i as f32),
            egui::vec2(rail.width() - 12., step - 2.),
        );
        let resp = ui
            .interact(item, egui::Id::new(("setup_category", i)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if resp.clicked() {
            *cat = i;
        }
        let active = i == *cat;
        if active || resp.hovered() {
            p.rect_filled(
                item,
                Rounding::same(8.),
                if active { t.accent_soft } else { t.inset },
            );
        }
        let center = item.left_center();
        if active {
            p.rect_filled(
                Rect::from_center_size(center + egui::vec2(2., 0.), egui::vec2(3., 22.)),
                Rounding::same(2.),
                t.accent,
            );
        }
        paint_nav_cat_icon(
            &p,
            i,
            center + egui::vec2(22., 0.),
            if active { t.accent } else { t.muted },
        );
        p.text(
            center + egui::vec2(41., -9.),
            Align2::LEFT_CENTER,
            *title,
            FontId::proportional(13.),
            if active { t.accent } else { t.text },
        );
        p.text(
            center + egui::vec2(41., 10.),
            Align2::LEFT_CENTER,
            *summary,
            FontId::proportional(11.),
            t.muted,
        );
    }
    let rx = rail.right() + 22.;
    let cfg = &form.config;
    let status = match *cat {
        0 => if form.ui_theme == UiTheme::ManorDark {
            "深色主题"
        } else {
            "浅色主题"
        }
        .to_owned(),
        1 => crate::domain::notation::FOLLOW_MODE_LABELS[form.follow_text_mode].to_owned(),
        2 => match (cfg.cues.predict, cfg.cues.lead_ms) {
            (false, _) => "预测已关闭".to_owned(),
            (true, 0) => "始终提示".to_owned(),
            (_, ms) => format!("提前 {ms} ms"),
        },
        3 => format!(
            "默认 {}",
            format_speed_label(SPEED_PRESETS[cfg.view.speed_index])
        ),
        4 => ["全部", "收藏", "最近打开"][cfg.view.library_filter].to_owned(),
        5 => format!("1/{} 网格", cfg.import.grid),
        6 => update::mirror_host_hint(cfg.mirror).to_owned(),
        _ => format!("v{}", meta::VERSION),
    };
    let (title, _, desc) = PAGES[*cat];
    paint_pane_header(
        &p,
        rx,
        right - SCROLL_GUTTER,
        header,
        title,
        desc,
        &status,
        *cat != 2 || cfg.cues.predict,
        t,
    );
    let content = Rect::from_min_max(
        egui::pos2(rx, header + 71.),
        egui::pos2(right, footer - 12.),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
        ui.set_clip_rect(content.expand(1.));
        egui::ScrollArea::vertical()
            .id_salt(("settings_scroll", *cat))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let page_action = paint_setup_page(ui, form, *cat, t, &context);
                if page_action != SetupAction::None {
                    action = page_action;
                }
            });
    });
    paint_row_divider(&p, left, right, footer, t);
    let button = |x, w| Rect::from_min_size(egui::pos2(x, bottom - 36.), egui::vec2(w, 32.));
    if *cat != 7
        && draw_button(
            ui,
            egui::Id::new("setup_reset"),
            button(left, 144.),
            "恢复本页默认值",
            Some(Icon::Reset),
            t_secondary(t),
            true,
            12.,
            8.,
        )
        .clicked()
    {
        action = SetupAction::Reset;
    }
    if draw_button(
        ui,
        egui::Id::new("setup_cancel"),
        button(right - 194., 80.),
        "取消",
        None,
        t_secondary(t),
        true,
        12.5,
        8.,
    )
    .clicked()
    {
        action = SetupAction::Cancel;
    }
    if draw_button(
        ui,
        egui::Id::new("setup_save"),
        button(right - 104., 104.),
        "保存设置",
        None,
        t_primary(t),
        true,
        12.5,
        8.,
    )
    .clicked()
    {
        action = SetupAction::Save;
    }
    let color = if error.is_some() { t.warn } else { t.muted };
    let cfg = &form.config;
    let missing_target =
        *cat == 2 && cfg.cues.predict && !cfg.cues.ruler && !form.default_show_keys;
    let msg = error.unwrap_or(if missing_target {
        "请开启顶部按键提示或展开底部琴键查看预测"
    } else {
        match *cat {
            0 => "主题即时预览，取消后恢复",
            1 => "跟谱模式也可直接在谱面上切换",
            3 => "试听优先使用曲目指定的音色",
            5 => "下次打开 MIDI 导入时使用这些设置",
            7 => "按 Esc 返回乐谱",
            _ => "按 Ctrl+S 保存全部设置",
        }
    });
    let line = truncate_galley(&p, msg, FontId::proportional(11.), color, r.width() - 386.);
    let tip = Rect::from_min_size(
        egui::pos2(left + 162., bottom - 20. - line.size().y * 0.5),
        line.size(),
    );
    p.galley(tip.min, line, color);
    if let Some(error) = error {
        ui.interact(tip, egui::Id::new("setup_error"), Sense::hover())
            .on_hover_text(error);
    }
    action
}

impl AssistantApp {
    pub(in crate::app) fn ui_setup(&mut self, ctx: &egui::Context) {
        if !self.preferences.setup_open {
            return;
        }
        self.preferences.setup_category = self.preferences.setup_category.min(PAGES.len() - 1);
        let t = palette(self.preferences.setup_form.ui_theme);
        let action = themed_modal_card(ctx, "setup_modal", egui::vec2(824., 624.), &t, |ui| {
            setup_panel(
                ui,
                &mut self.preferences.setup_form,
                &mut self.preferences.setup_category,
                SetupContext {
                    error: self.preferences.setup_error.as_deref(),
                    icon: self.shell.icon_tex.as_ref().map(|tex| tex.id()),
                    update: self.shell.update_status,
                },
                &t,
            )
        });
        if let Some(tab) = &mut self.preferences.license_tab {
            let close = themed_modal_card(ctx, "license_modal", egui::vec2(716., 562.), &t, |ui| {
                license_panel(ui, tab, &t)
            });
            if self.shell.dialog.is_none()
                && (close || ctx.input(|i| i.key_pressed(egui::Key::Escape)))
            {
                self.preferences.license_tab = None;
            }
            return;
        }
        // 上层确认对话框优先处理快捷键。
        let focused = self.shell.dialog.is_none() && !self.shell.midi_form.open;
        let cancel = action == SetupAction::Cancel
            || (focused && ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        let shortcut = focused && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        match action {
            SetupAction::Reset => {
                self.preferences
                    .setup_form
                    .reset_page(self.preferences.setup_category);
                self.preferences.setup_error = None;
            }
            SetupAction::CheckUpdate if self.shell.update_status.can_check() => {
                self.shell.update_status = UpdateStatus::Checking;
                update::check_in_background(
                    self.preferences.setup_form.config.mirror,
                    self.shell.update_tx.clone(),
                );
            }
            SetupAction::GitHub => win::open_url(meta::GITHUB_PAGE),
            SetupAction::License => {
                self.preferences.license_tab = Some(LicenseTab::App);
                return;
            }
            _ => {}
        }
        let theme = resolve_setup_theme(
            self.preferences.setup_initial_ui_theme,
            self.preferences.setup_form.ui_theme,
            cancel,
        );
        if self.preferences.ui_theme != theme {
            self.preferences.ui_theme = theme;
            setup_style(ctx, theme);
        }
        if cancel {
            self.preferences.setup_open = false;
        } else if action == SetupAction::Save || shortcut {
            self.save_setup(ctx);
        }
    }
}
pub(in crate::app) fn p_text_title(ui: &mut egui::Ui, title: &str, t: &Palette) {
    let r = ui.max_rect();
    let g = truncate_galley(ui.painter(), title, title_font(22.), t.text, r.width());
    ui.painter().galley(r.left_top(), g, t.text);
}

#[cfg(test)]
mod modal_tests;

mod state;
pub(super) use state::{PreferencesState, SetupForm};
