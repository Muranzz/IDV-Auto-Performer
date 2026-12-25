//! Settings modal (left category navigation + right detail pane) and themed dialogs.

use super::*;

/// Resolve the active theme after closing the settings modal. Cancelling
/// restores the theme from before the modal was opened; saving (or continuing
/// to preview) keeps the chosen theme.
pub(super) fn resolve_setup_theme(initial: UiTheme, preview: UiTheme, cancel: bool) -> UiTheme {
    if cancel {
        initial
    } else {
        preview
    }
}

/// Theme-aware version of `modal_card`: dims the window body with the theme
/// overlay, paints a rounded card in the active palette and runs `add` inside.
pub(super) fn themed_modal_card<R>(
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

#[allow(clippy::too_many_arguments)]
fn setup_group_bg(t: &Palette) -> Color32 {
    if t.is_dark {
        t.surface
    } else {
        t.card
    }
}

fn paint_group_card(p: &egui::Painter, rect: Rect, t: &Palette) {
    paint_card(
        p,
        rect,
        10.0,
        setup_group_bg(t),
        Some((t.border_soft, 1.0)),
        false,
    );
}

fn paint_row_divider(p: &egui::Painter, x0: f32, x1: f32, y: f32, t: &Palette) {
    p.line_segment(
        [egui::pos2(x0, y), egui::pos2(x1, y)],
        Stroke::new(1.0_f32, t.border_soft),
    );
}

/// One row inside a grouped settings card (no outer card border of its own).
#[allow(clippy::too_many_arguments)]
fn grouped_switch_row(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id: &str,
    row: Rect,
    title: &str,
    desc: &str,
    value: &mut bool,
    divider_below: bool,
    t: &Palette,
) -> bool {
    let resp = ui
        .interact(row, egui::Id::new(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let clicked = resp.clicked();
    if clicked {
        *value = !*value;
    }
    if resp.hovered() {
        p.rect_filled(
            row.shrink2(egui::vec2(3.0, 1.0)),
            Rounding::same(7.0),
            Color32::from_white_alpha(if t.is_dark { 6 } else { 10 }),
        );
    }
    let on = *value;
    let hovered = resp.hovered();
    let pad = 16.0;
    let max_text_w = (row.width() - 2.0 * pad - 48.0).max(60.0);
    let tg = truncate_galley(
        p,
        title,
        FontId::new(12.5, FontFamily::Proportional),
        t.text,
        max_text_w,
    );
    p.galley(egui::pos2(row.left() + pad, row.top() + 7.0), tg, t.text);
    let dg = truncate_galley(
        p,
        desc,
        FontId::new(10.5, FontFamily::Proportional),
        t.muted,
        max_text_w,
    );
    p.galley(egui::pos2(row.left() + pad, row.top() + 27.0), dg, t.muted);
    let sw = Rect::from_min_size(
        egui::pos2(row.right() - pad - 36.0, row.center().y - 10.0),
        egui::vec2(36.0, 20.0),
    );
    draw_switch_themed(p, sw, on, true, hovered, t);
    if divider_below {
        paint_row_divider(p, row.left() + pad, row.right() - pad, row.bottom(), t);
    }
    clicked
}

/// Semantic vector icons for the left category rail badges.
fn paint_nav_cat_icon(p: &egui::Painter, cat: usize, c: egui::Pos2, color: Color32) {
    match cat {
        0 => {
            // Half-filled contrast circle: appearance & theme.
            p.circle_stroke(c, 7.2, Stroke::new(1.5_f32, color));
            let r = 5.9;
            let mut left_half = vec![c];
            for i in 0..=16 {
                let a = std::f32::consts::FRAC_PI_2 + (i as f32 / 16.0) * std::f32::consts::PI;
                left_half.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
            }
            p.add(egui::Shape::convex_polygon(left_half, color, Stroke::NONE));
        }
        1 => {
            // Double eighth-note: performance / musical settings.
            p.circle_filled(egui::pos2(c.x - 4.2, c.y + 4.2), 2.5, color);
            p.circle_filled(egui::pos2(c.x + 4.0, c.y + 5.4), 2.5, color);
            let st = Stroke::new(1.7_f32, color);
            p.line_segment(
                [
                    egui::pos2(c.x - 1.9, c.y + 4.2),
                    egui::pos2(c.x - 1.9, c.y - 6.2),
                ],
                st,
            );
            p.line_segment(
                [
                    egui::pos2(c.x + 6.3, c.y + 5.4),
                    egui::pos2(c.x + 6.3, c.y - 4.8),
                ],
                st,
            );
            p.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(c.x - 2.6, c.y - 6.8),
                    egui::pos2(c.x + 7.0, c.y - 5.0),
                    egui::pos2(c.x + 7.0, c.y - 1.4),
                    egui::pos2(c.x - 2.6, c.y - 3.2),
                ],
                color,
                Stroke::NONE,
            ));
        }
        2 => paint_icon_scaled(p, Icon::Grid, c, 0.80, color),
        3 => paint_icon_scaled(p, Icon::Sound, c, 0.80, color),
        4 => paint_icon_scaled(p, Icon::Folder, c, 0.80, color),
        5 => paint_icon_scaled(p, Icon::Import, c, 0.80, color),
        6 => paint_icon_scaled(p, Icon::Gear, c, 0.80, color),
        _ => paint_icon_scaled(p, Icon::Info, c, 0.84, color),
    }
}

/// Physical-style keycap for the hotkey cheat-sheet card.
fn paint_keycap(p: &egui::Painter, rect: Rect, label: &str, t: &Palette) {
    let lip = Rect::from_min_max(
        rect.min + egui::vec2(0.0, 2.0),
        rect.max + egui::vec2(0.0, 2.0),
    );
    p.rect_filled(lip, Rounding::same(5.0), t.inset);
    p.rect_filled(rect, Rounding::same(5.0), t.kbd_bg);
    p.rect_stroke(
        rect,
        Rounding::same(5.0),
        Stroke::new(1.0_f32, t.kbd_border),
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(11.0, FontFamily::Monospace),
        t.kbd_fg,
    );
}

/// Pane header with large title, contextual status pill, subtitle and gold accent hairline.
fn paint_pane_header(
    p: &egui::Painter,
    rx: f32,
    rr: f32,
    top: f32,
    title: &str,
    subtitle: &str,
    pill_text: &str,
    pill_accent: bool,
    t: &Palette,
) {
    let prop = FontFamily::Proportional;
    p.text(
        egui::pos2(rx, top + 18.0),
        Align2::LEFT_CENTER,
        title,
        FontId::new(16.5, prop.clone()),
        t.text,
    );

    // Right-aligned contextual status pill.
    let pill_font = FontId::new(10.0, prop.clone());
    let galley = p.layout_no_wrap(pill_text.to_owned(), pill_font.clone(), t.muted);
    let pw = (galley.size().x + 20.0).max(64.0);
    let pill_rect = Rect::from_min_size(egui::pos2(rr - pw, top + 6.0), egui::vec2(pw, 24.0));
    p.rect_filled(
        pill_rect,
        Rounding::same(7.0),
        if pill_accent { t.accent_soft } else { t.inset },
    );
    p.rect_stroke(
        pill_rect,
        Rounding::same(7.0),
        Stroke::new(
            1.0_f32,
            if pill_accent {
                t.accent_soft_border
            } else {
                t.border_soft
            },
        ),
    );
    p.galley(
        egui::pos2(
            pill_rect.center().x - galley.size().x * 0.5,
            pill_rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        if pill_accent { t.accent } else { t.body },
    );

    p.text(
        egui::pos2(rx, top + 41.0),
        Align2::LEFT_CENTER,
        subtitle,
        FontId::new(10.5, prop),
        t.muted,
    );
    paint_row_divider(p, rx, rr, top + 57.0, t);
    p.rect_filled(
        Rect::from_min_size(egui::pos2(rx, top + 56.0), egui::vec2(26.0, 2.0)),
        Rounding::same(1.0),
        t.gold,
    );
}

/// Selectable theme card with a miniature of the app's paper sheet + 36-key stage.
#[allow(clippy::too_many_arguments)]
fn paint_theme_option_card(
    ui: &mut egui::Ui,
    p: &egui::Painter,
    id: &str,
    rect: Rect,
    label: &str,
    selected: bool,
    card_theme: UiTheme,
    t: &Palette,
) -> bool {
    let resp = ui
        .interact(rect, egui::Id::new(id), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let ct = palette(card_theme);
    let prop = FontFamily::Proportional;

    p.rect_filled(
        rect,
        Rounding::same(10.0),
        if selected {
            t.accent_soft
        } else {
            setup_group_bg(t)
        },
    );
    p.rect_stroke(
        rect,
        Rounding::same(10.0),
        Stroke::new(
            if selected { 1.6_f32 } else { 1.0_f32 },
            if selected {
                t.accent
            } else if hovered {
                t.accent_soft_border
            } else {
                t.border_soft
            },
        ),
    );

    // Miniature stage thumbnail: top bar + warm paper score + mini piano keys.
    let thumb = Rect::from_min_max(
        egui::pos2(rect.left() + 10.0, rect.top() + 9.0),
        egui::pos2(rect.right() - 10.0, rect.top() + 115.0),
    );
    p.rect_filled(thumb, Rounding::same(7.0), ct.inset);
    let mini_bar = Rect::from_min_max(
        egui::pos2(thumb.left() + 1.0, thumb.top() + 1.0),
        egui::pos2(thumb.right() - 1.0, thumb.top() + 13.0),
    );
    p.rect_filled(mini_bar, Rounding::same(5.0), ct.topbar);
    p.rect_filled(
        Rect::from_min_size(
            egui::pos2(mini_bar.left() + 7.0, mini_bar.center().y - 2.5),
            egui::vec2(5.0, 5.0),
        ),
        Rounding::same(1.5),
        ct.accent,
    );
    p.rect_filled(
        Rect::from_min_size(
            egui::pos2(mini_bar.left() + 16.0, mini_bar.center().y - 1.5),
            egui::vec2(34.0, 3.0),
        ),
        Rounding::same(1.5),
        ct.border,
    );
    p.circle_filled(
        egui::pos2(mini_bar.right() - 10.0, mini_bar.center().y),
        2.0,
        ct.gold,
    );

    // Paper sheet miniature.
    let paper = Rect::from_min_max(
        egui::pos2(thumb.left() + 8.0, thumb.top() + 19.0),
        egui::pos2(thumb.right() - 8.0, thumb.bottom() - 28.0),
    );
    p.rect_filled(paper, Rounding::same(4.0), ct.paper);
    for k in 0..3 {
        let ly = paper.top() + 14.0 + k as f32 * 14.0;
        p.line_segment(
            [
                egui::pos2(paper.left() + 8.0, ly),
                egui::pos2(paper.right() - 8.0, ly),
            ],
            Stroke::new(1.0_f32, ct.paper_line),
        );
    }
    let note_xs = [0.16_f32, 0.28, 0.43, 0.58, 0.72, 0.84];
    for (idx, fx) in note_xs.iter().enumerate() {
        let nx = paper.left() + paper.width() * fx;
        let ny = paper.top()
            + if idx % 3 == 0 {
                14.0
            } else if idx % 3 == 1 {
                28.0
            } else {
                42.0
            };
        p.circle_filled(
            egui::pos2(nx, ny),
            2.2,
            if idx == 2 || idx == 3 {
                ct.accent
            } else {
                ct.paper_muted
            },
        );
    }

    // Mini 36-key strip with one highlighted white key and black keys on top.
    let kw = thumb.width() - 16.0;
    let kx0 = thumb.left() + 8.0;
    let ky0 = thumb.bottom() - 24.0;
    let key_h = 19.0_f32;
    // Dark piano chassis behind white keys so light-theme thumbnails keep crisp contrast.
    p.rect_filled(
        Rect::from_min_max(
            egui::pos2(thumb.left(), ky0 - 2.0),
            egui::pos2(thumb.right(), thumb.bottom()),
        ),
        Rounding::same(0.0),
        ct.key_black,
    );
    let n_white = 10;
    let each = kw / n_white as f32;
    for i in 0..n_white {
        let kr = Rect::from_min_size(
            egui::pos2(kx0 + i as f32 * each, ky0),
            egui::vec2(each - 1.0, key_h),
        );
        p.rect_filled(
            kr,
            Rounding::same(1.5),
            if i == 6 { ct.accent } else { ct.key_white },
        );
    }
    for i in [0usize, 1, 3, 4, 5, 7, 8].iter() {
        let bx = kx0 + (*i as f32 + 1.0) * each - each * 0.29;
        p.rect_filled(
            Rect::from_min_size(egui::pos2(bx, ky0), egui::vec2(each * 0.58, key_h * 0.62)),
            Rounding::same(1.0),
            ct.key_black,
        );
    }
    p.rect_stroke(
        thumb,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, t.border_soft),
    );

    // Label row + check badge / status row.
    p.text(
        egui::pos2(rect.left() + 12.0, rect.top() + 134.0),
        Align2::LEFT_CENTER,
        label,
        FontId::new(13.0, prop.clone()),
        if selected { t.accent } else { t.text },
    );
    if selected {
        let chk_c = egui::pos2(rect.right() - 19.0, rect.top() + 134.0);
        p.circle_filled(chk_c, 8.0, t.accent);
        p.line_segment(
            [
                egui::pos2(chk_c.x - 3.5, chk_c.y),
                egui::pos2(chk_c.x - 0.8, chk_c.y + 2.8),
            ],
            Stroke::new(1.6_f32, Color32::WHITE),
        );
        p.line_segment(
            [
                egui::pos2(chk_c.x - 0.8, chk_c.y + 2.8),
                egui::pos2(chk_c.x + 4.0, chk_c.y - 2.6),
            ],
            Stroke::new(1.6_f32, Color32::WHITE),
        );
        p.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 158.0),
            Align2::LEFT_CENTER,
            "● 当前预览",
            FontId::new(10.0, prop),
            t.accent,
        );
    } else {
        p.text(
            egui::pos2(rect.left() + 12.0, rect.top() + 158.0),
            Align2::LEFT_CENTER,
            "点击切换此主题",
            FontId::new(10.0, prop),
            t.muted,
        );
    }
    resp.clicked()
}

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
        "更新源 · 代理 · 日志",
        "自定义地址仅用于自动线路。请仅填写可信的更新源。",
    ),
    (
        "关于与快捷键",
        "版本 · 操作速查",
        "查看版本信息及演奏、编辑时的常用快捷键。",
    ),
];

fn block(ui: &mut egui::Ui, height: f32) -> Rect {
    ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover())
        .0
}

struct Rows<'a> {
    ui: &'a mut egui::Ui,
    t: &'a Palette,
    first: bool,
}

fn group(ui: &mut egui::Ui, t: &Palette, title: &str, add: impl FnOnce(&mut Rows<'_>)) {
    let head = block(ui, 29.);
    ui.painter().text(
        head.left_center() + egui::vec2(1., 2.),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(12.),
        t.accent,
    );
    egui::Frame::none()
        .fill(setup_group_bg(t))
        .stroke(Stroke::new(1.0_f32, t.border_soft))
        .rounding(10.)
        .show(ui, |ui| {
            add(&mut Rows { ui, t, first: true });
        });
}

impl Rows<'_> {
    fn row(&mut self) -> Rect {
        let rect = block(self.ui, 48.);
        if !self.first {
            paint_row_divider(
                self.ui.painter(),
                rect.left() + 16.,
                rect.right() - 16.,
                rect.top(),
                self.t,
            );
        }
        self.first = false;
        rect
    }

    fn switch(&mut self, title: &str, desc: &str, value: &mut bool) {
        let row = self.row();
        let p = self.ui.painter().clone();
        grouped_switch_row(self.ui, &p, title, row, title, desc, value, false, self.t);
    }

    fn field(&mut self, title: &str, desc: &str) -> Rect {
        let row = self.row();
        let p = self.ui.painter();
        let width = (row.width() * 0.51).min(290.);
        let ctrl = Rect::from_center_size(
            row.right_center() - egui::vec2(width / 2. + 16., 0.),
            egui::vec2(width, 30.),
        );
        for (text, dy, size, color) in [
            (title, 7., 12.5, self.t.text),
            (desc, 27., 10.5, self.t.muted),
        ] {
            let galley = truncate_galley(
                p,
                text,
                FontId::proportional(size),
                color,
                ctrl.left() - row.left() - 26.,
            );
            p.galley(row.min + egui::vec2(16., dy), galley, color);
        }
        ctrl
    }

    fn choice(&mut self, title: &str, desc: &str, labels: &[&str], value: &mut usize) {
        let ctrl = self.field(title, desc);
        let p = self.ui.painter().clone();
        if let Some(i) =
            draw_segmented_themed(self.ui, &p, title, ctrl, labels, Some(*value), self.t)
        {
            *value = i;
        }
    }

    fn pair(&mut self, title: &str, desc: &str, labels: [&str; 2], value: &mut bool) {
        let mut i = usize::from(*value);
        self.choice(title, desc, &labels, &mut i);
        *value = i == 1;
    }

    fn preset(
        &mut self,
        title: &str,
        desc: &str,
        labels: &[&str],
        values: &[i32],
        value: &mut i32,
    ) {
        let mut i = values.iter().position(|v| v == value).unwrap_or_default();
        self.choice(title, desc, labels, &mut i);
        *value = values[i];
    }

    fn combo(&mut self, title: &str, desc: &str, current: &str, add: impl FnOnce(&mut egui::Ui)) {
        let ctrl = self.field(title, desc);
        self.ui
            .scope_builder(egui::UiBuilder::new().max_rect(ctrl), |ui| {
                ui.style_mut().spacing.interact_size.y = 28.;
                ui.style_mut().spacing.item_spacing.y = 3.;
                ui.style_mut().override_font_id = Some(FontId::proportional(12.));
                egui::ComboBox::from_id_salt(title)
                    .width(ctrl.width())
                    .selected_text(current)
                    .show_ui(ui, add);
            });
    }

    fn edit(&mut self, title: &str, desc: &str, hint: &str, value: &mut String) {
        let ctrl = self.field(title, desc);
        self.ui
            .scope_builder(egui::UiBuilder::new().max_rect(ctrl), |ui| {
                ui.add_sized(
                    ctrl.size(),
                    egui::TextEdit::singleline(value)
                        .id_salt(title)
                        .font(FontId::proportional(12.))
                        .hint_text(hint),
                );
            });
    }
}

fn cue_legend(ui: &mut egui::Ui, c: &crate::settings::CueOptions, t: &Palette) {
    let r = block(ui, 48.);
    let p = ui.painter();
    p.rect_filled(r, Rounding::same(9.), t.inset);
    let press = (t.accent, t.accent_deep, Color32::WHITE);
    let hold = if c.split_held {
        (
            lerp_color(Color32::WHITE, t.accent, 0.32),
            t.accent,
            rgb(0x34, 0x21, 0x31),
        )
    } else {
        press
    };
    let next = if c.predict {
        (
            lerp_color(Color32::WHITE, t.gold, 0.28),
            t.gold,
            rgb(0x47, 0x36, 0x22),
        )
    } else {
        (t.kbd_bg, t.kbd_border, t.muted)
    };
    for (i, (key, label, (bg, stroke, fg))) in [
        ("A", "新按", press),
        (
            "S",
            if c.split_held {
                "持续按住"
            } else {
                "保持实色"
            },
            hold,
        ),
        (
            "D",
            if c.predict {
                "下一组"
            } else {
                "预测已关"
            },
            next,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let center = r.left_center() + egui::vec2(36. + i as f32 * r.width() / 3., 0.);
        let cap = Rect::from_center_size(center, egui::vec2(32., 28.));
        p.rect_filled(cap, Rounding::same(6.), bg);
        p.rect_stroke(cap, Rounding::same(6.), Stroke::new(1.2_f32, stroke));
        p.text(
            center,
            Align2::CENTER_CENTER,
            key,
            FontId::monospace(14.),
            fg,
        );
        p.text(
            center + egui::vec2(26., 0.),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(12.),
            t.body,
        );
    }
}

fn paint_setup_page(ui: &mut egui::Ui, form: &mut SetupForm, cat: usize, t: &Palette) {
    ui.spacing_mut().item_spacing.y = 0.;
    let cfg = &mut form.config;
    let view = &mut cfg.view;
    match cat {
        0 => {
            let area = block(ui, 178.);
            let size = egui::vec2((area.width() - 14.) * 0.5, area.height());
            let p = ui.painter().clone();
            for (offset, label, theme) in [
                (0., "深色庄园剧场", UiTheme::ManorDark),
                (size.x + 14., "浅色暖纸剧场", UiTheme::WarmPaper),
            ] {
                let r = Rect::from_min_size(area.min + egui::vec2(offset, 0.), size);
                if paint_theme_option_card(
                    ui,
                    &p,
                    label,
                    r,
                    label,
                    form.ui_theme == theme,
                    theme,
                    t,
                ) {
                    form.ui_theme = theme;
                }
            }
            group(ui, t, "窗口行为", |g| {
                g.switch(
                    "启动时置顶",
                    "让主窗口保持在其他窗口上方，可在标题栏临时切换",
                    &mut view.topmost,
                );
                g.pair(
                    "关闭主窗口时",
                    "托盘不可用时将直接退出",
                    ["直接退出", "隐藏到托盘"],
                    &mut cfg.close_to_tray,
                );
            });
        }
        1 => {
            group(ui, t, "默认视图", |g| {
                g.pair(
                    "启动时显示",
                    "选择启动后的谱面区域",
                    ["原谱文本", "演奏跟谱"],
                    &mut view.follow_on_start,
                );
                g.choice(
                    "跟谱显示模式",
                    crate::score_view::FollowTextMode::from_index(form.follow_text_mode).hint(),
                    &crate::score_view::FOLLOW_MODE_LABELS,
                    &mut form.follow_text_mode,
                );
                g.pair(
                    "简谱和弦",
                    "同一拍的多个音符如何排列",
                    ["横排", "纵排"],
                    &mut form.stack_chords,
                );
                g.switch(
                    "展开 36 键琴键",
                    "在谱面下方显示琴键、实时高亮和预测提示",
                    &mut form.default_show_keys,
                );
            });
            group(ui, t, "跟随播放", |g| {
                g.switch(
                    "自动滚动",
                    "播放时自动滚动到当前小节，关闭后可自由浏览",
                    &mut view.auto_scroll,
                );
                g.switch(
                    "点击谱面定位",
                    "点击音符、和弦或休止符，跳转到相应时间",
                    &mut view.click_seek,
                );
            });
        }
        2 => {
            let c = &mut cfg.cues;
            cue_legend(ui, c, t);
            group(ui, t, "下一组按键", |g| {
                g.switch(
                    "开启按键预测",
                    "提前标记下一组按键，关闭后仍会高亮当前按键",
                    &mut c.predict,
                );
                if c.predict {
                    g.choice(
                        "提示位置",
                        "仅控制淡金色标记，文字提示单独设置",
                        &["两处都显示", "按键映射", "底部琴键"],
                        &mut c.position,
                    );
                    g.preset(
                        "提前时间",
                        "按实际播放速度计算，单位为毫秒",
                        &["始终", "250", "500", "1000"],
                        &crate::settings::LEAD_TIMES,
                        &mut c.lead_ms,
                    );
                }
            });
            group(ui, t, "当前按键与文字提示", |g| {
                g.switch(
                    "区分新按与持续",
                    "长按转为浅色，方便识别需要再次按下的键",
                    &mut c.split_held,
                );
                if c.split_held {
                    g.preset(
                        "新按高亮时长",
                        "按谱面时间计算，单位为毫秒",
                        &["100", "160", "250", "400"],
                        &crate::settings::ATTACK_TIMES,
                        &mut c.attack_ms,
                    );
                }
                g.switch(
                    "显示顶部按键提示",
                    "在跟谱标尺显示当前按键，开启预测时也显示下一组",
                    &mut c.ruler,
                );
            });
        }
        3 => {
            group(ui, t, "自动演奏", |g| {
                g.switch(
                    "全局模式",
                    "F9 启动后，切换到其他窗口仍继续演奏",
                    &mut cfg.global_mode,
                );
                g.switch(
                    "非管理员模式",
                    "重启后不请求管理员权限，仅可编辑与试听，无法自动演奏",
                    &mut cfg.non_admin,
                );
            });
            group(ui, t, "练习默认值", |g| {
                g.combo(
                    "默认速度",
                    "主界面仍可临时调速",
                    &format_speed_label(SPEED_PRESETS[view.speed_index]),
                    |ui| {
                        for (i, speed) in SPEED_PRESETS.iter().enumerate() {
                            ui.selectable_value(
                                &mut view.speed_index,
                                i,
                                format_speed_label(*speed),
                            );
                        }
                    },
                );
                g.switch(
                    "默认循环播放",
                    "循环整首乐谱或选中的练习段落",
                    &mut view.loop_enabled,
                );
            });
            group(ui, t, "声音", |g| {
                let current = stage_ui::instrument_short_label(
                    &midi_data().instruments[cfg.instrument as usize],
                );
                g.combo(
                    "试听音色",
                    "从下一次试听开始使用",
                    &current,
                    |ui| {
                        for (idx, name) in crate::sheet::selectable_instruments() {
                            ui.selectable_value(
                                &mut cfg.instrument,
                                idx as i32,
                                stage_ui::instrument_short_label(&name),
                            );
                        }
                    },
                );
                g.switch(
                    "启动音效",
                    "启动时播放一个短促的提示音",
                    &mut cfg.startup_music,
                );
            });
        }
        4 => {
            group(ui, t, "启动与打开", |g| {
                g.choice(
                    "默认列表",
                    "最近打开的乐谱按时间排序",
                    &["全部", "收藏", "最近打开"],
                    &mut view.library_filter,
                );
                g.switch(
                    "恢复上次打开的乐谱",
                    "下次启动时自动选中上次浏览的曲目",
                    &mut view.remember_last,
                );
                g.switch(
                    "双击试听",
                    "双击曲目开始试听，单击仍仅选中曲目",
                    &mut view.double_listen,
                );
            });
            group(ui, t, "列表信息", |g| {
                g.switch(
                    "显示格式标签",
                    "在曲名旁显示 DMS、TXT 等文件格式",
                    &mut view.show_format,
                );
                g.switch(
                    "显示悬停详情",
                    "指针停留在曲目上时显示乐谱详细信息",
                    &mut view.show_tip,
                );
            });
        }
        5 => paint_import_defaults(ui, &mut cfg.import, t),
        6 => {
            group(ui, t, "版本更新", |g| {
                g.switch(
                    "自动检查更新",
                    "启动时按检查周期获取新版本信息",
                    &mut cfg.auto_update,
                );
                g.combo(
                    "更新线路",
                    update::mirror_host_hint(cfg.mirror),
                    update::mirror_label(cfg.mirror),
                    |ui| {
                        for (id, label, _) in update::MIRROR_OPTIONS {
                            ui.selectable_value(&mut cfg.mirror, id, label);
                        }
                    },
                );
            });
            let hint = if cfg.mirror == 0 && !cfg.update_feed.trim().is_empty() {
                "已启用自定义更新源，优先于 GitHub 线路"
            } else {
                update::mirror_route_hint(cfg.mirror)
            };
            let r = block(ui, 24.);
            ui.painter().text(
                r.left_center(),
                Align2::LEFT_CENTER,
                hint,
                FontId::proportional(11.),
                t.muted,
            );
            group(
                ui,
                t,
                "自定义地址 · 多个地址用英文分号隔开",
                |g| {
                    g.edit(
                        "更新源",
                        "留空使用默认更新源",
                        "https://…",
                        &mut cfg.update_feed,
                    );
                    g.edit(
                        "下载代理",
                        "留空使用内置 GitHub 代理列表",
                        "https://…",
                        &mut cfg.update_proxy,
                    );
                },
            );
            group(ui, t, "诊断", |g| {
                let mut level = cfg.log_level as usize;
                g.choice(
                    "日志级别",
                    "记录到 idv_assistant.log",
                    &["精简", "标准", "详细", "全部"],
                    &mut level,
                );
                cfg.log_level = level as i32;
            });
        }
        _ => {
            let info = block(ui, 84.);
            let p = ui.painter().clone();
            paint_group_card(&p, info, t);
            for (dy, text, size, col) in [
                (18., meta::NAME_ZH, 15., t.text),
                (43., meta::NAME_EN, 11., t.body),
                (
                    66.,
                    "开发者  慕然     ·     MIT License     ·     第五人格 36 键自动演奏",
                    11.,
                    t.muted,
                ),
            ] {
                p.text(
                    info.min + egui::vec2(16., dy),
                    Align2::LEFT_CENTER,
                    text,
                    FontId::proportional(size),
                    col,
                );
            }
            group(ui, t, "快捷键", |g| {
                for (key, label) in [
                    ("F9", "开始自动演奏"),
                    ("F10", "暂停或继续"),
                    ("F8", "停止演奏"),
                    ("Ctrl+F", "搜索乐谱库"),
                    ("Ctrl+S", "保存当前乐谱，在设置页中保存设置"),
                    ("Esc", "取消设置"),
                ] {
                    let row = g.row();
                    paint_keycap(
                        &p,
                        Rect::from_center_size(
                            row.left_center() + egui::vec2(50., 0.),
                            egui::vec2(68., 24.),
                        ),
                        key,
                        t,
                    );
                    p.text(
                        row.left_center() + egui::vec2(102., 0.),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(12.),
                        t.body,
                    );
                }
            });
        }
    }
}

fn paint_import_defaults(ui: &mut egui::Ui, m: &mut crate::settings::ImportDefaults, t: &Palette) {
    use crate::midi_import::KEY_NAMES;
    group(ui, t, "选轨与声部", |g| {
        g.pair(
            "默认轨道",
            "可在导入时指定单一轨道",
            ["智能选轨", "全部轨道"],
            &mut m.all_tracks,
        );
        let channel_name = |i| match i {
            0 => "全部通道".to_owned(),
            1 => "跳过鼓轨".to_owned(),
            _ => format!("通道 {}", i - 1),
        };
        g.combo(
            "通道",
            "鼓轨通常使用通道 10",
            &channel_name(m.channel),
            |ui| {
                for i in 0..=17 {
                    ui.selectable_value(&mut m.channel, i, channel_name(i));
                }
            },
        );
        g.choice(
            "转换模式",
            "决定如何处理同时发声的音符",
            &["简化和弦", "单旋律", "多声部"],
            &mut m.mode,
        );
    });
    group(ui, t, "速度与节奏", |g| {
        g.edit("默认 BPM", "可填写 31 至 599", "自动识别", &mut m.bpm);
        let mut grid = usize::from(m.grid == 8);
        g.choice(
            "量化网格",
            "网格越细，保留的节奏细节越多",
            &["1/16", "1/8"],
            &mut grid,
        );
        m.grid = [16, 8][grid];
        g.switch("识别三连音", "保留适合三等分节奏的音符组", &mut m.triplets);
        g.switch("应用延音踏板", "根据 MIDI 踏板事件延长音符", &mut m.sustain);
    });
    group(ui, t, "调性与音域", |g| {
        let key_name = |i: usize| {
            if i == 0 {
                "自动识别"
            } else {
                KEY_NAMES[i - 1]
            }
        };
        g.combo(
            "调号",
            "设置简谱的 1 所对应的音高",
            key_name(m.key),
            |ui| {
                for i in 0..=KEY_NAMES.len() {
                    ui.selectable_value(&mut m.key, i, key_name(i));
                }
            },
        );
        let shifts = [
            "自动适配",
            "降低两个八度",
            "降低一个八度",
            "升高一个八度",
            "升高两个八度",
        ];
        g.combo(
            "移调",
            "统一调整整首乐谱的音高",
            shifts[m.transpose],
            |ui| {
                for (i, label) in shifts.iter().enumerate() {
                    ui.selectable_value(&mut m.transpose, i, *label);
                }
            },
        );
        g.switch(
            "折叠超出音域的音符",
            "将越界音符按八度移回 36 键音域",
            &mut m.fold,
        );
    });
}

#[derive(PartialEq, Eq, Debug)]
enum SetupAction {
    None,
    Save,
    Cancel,
    Reset,
}

fn setup_panel(
    ui: &mut egui::Ui,
    form: &mut SetupForm,
    cat: &mut usize,
    error: Option<&str>,
    t: &Palette,
) -> SetupAction {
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
        FontId::proportional(18.),
        t.text,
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
            FontId::proportional(10.),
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
        1 => crate::score_view::FOLLOW_MODE_LABELS[form.follow_text_mode].to_owned(),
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
        right,
        header,
        title,
        desc,
        &status,
        *cat != 2 || cfg.cues.predict,
        t,
    );
    let content = Rect::from_min_max(
        egui::pos2(rx, header + 69.),
        egui::pos2(right, footer - 12.),
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
        ui.set_clip_rect(content.expand(1.));
        egui::ScrollArea::vertical()
            .id_salt(("settings_scroll", *cat))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                paint_setup_page(ui, form, *cat, t);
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
    let missing_target = *cat == 2
        && cfg.cues.predict
        && (cfg.cues.position == 2
            || form.follow_text_mode != crate::score_view::FollowTextMode::KeyMap.index())
        && (cfg.cues.position == 1 || !form.default_show_keys);
    let msg = error.unwrap_or(if missing_target {
        "请在「演奏跟谱」中显示对应谱面或琴键，才能看到淡金色提示"
    } else {
        "主题即时预览，按 Ctrl+S 保存全部设置"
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
    pub(super) fn ui_setup(&mut self, ctx: &egui::Context) {
        if !self.setup_open {
            return;
        }
        self.setup_category = self.setup_category.min(PAGES.len() - 1);
        let t = palette(self.setup_form.ui_theme);
        let action = themed_modal_card(ctx, "setup_modal", egui::vec2(824., 624.), &t, |ui| {
            setup_panel(
                ui,
                &mut self.setup_form,
                &mut self.setup_category,
                self.setup_error.as_deref(),
                &t,
            )
        });
        // 上层确认对话框优先处理快捷键。
        let focused = self.dialog.is_none() && !self.midi_form.open;
        let cancel = action == SetupAction::Cancel
            || (focused && ctx.input(|i| i.key_pressed(egui::Key::Escape)));
        let shortcut = focused && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        if action == SetupAction::Reset {
            self.setup_form.reset_page(self.setup_category);
            self.setup_error = None;
        }
        let theme = resolve_setup_theme(
            self.setup_initial_ui_theme,
            self.setup_form.ui_theme,
            cancel,
        );
        if self.ui_theme != theme {
            self.ui_theme = theme;
            setup_style(ctx, theme);
        }
        if cancel {
            self.setup_open = false;
        } else if action == SetupAction::Save || shortcut {
            self.save_setup(ctx);
        }
    }

    // ------------------------------------------------------------------
    // Message / update dialog
    // ------------------------------------------------------------------

    pub(super) fn ui_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let t = palette(self.ui_theme);
        let text_w = 332.0f32;
        let mut lines = 0usize;
        for l in dialog.text.lines() {
            if l.is_empty() {
                lines += 1;
                continue;
            }
            let est: f32 = l
                .chars()
                .map(|c| if c.is_ascii() { 7.8 } else { 14.6 })
                .sum();
            lines += ((est / text_w).ceil() as usize).max(1);
        }
        let card_h = 24.0 + 28.0 + 10.0 + lines as f32 * 22.5 + 18.0 + 36.0 + 22.0;
        let card_size = egui::vec2(
            380.0,
            card_h
                .max(168.0)
                .min((ctx.screen_rect().height() - 80.).max(168.)),
        );
        let primary_label = match &dialog.action {
            Some(DialogAction::RecycleSheet(_)) => "移到回收站",
            Some(DialogAction::RestartUpdater) => "立即重启",
            _ if dialog.yes_no => "立即下载",
            _ => "确定",
        };
        let mut primary_clicked = false;
        let mut secondary_clicked = false;
        themed_modal_card(ctx, "dialog_modal", card_size, &t, |ui| {
            let r = ui.max_rect();
            p_text_title(ui, &dialog.title, &t);
            let msg_rect = Rect::from_min_size(
                egui::pos2(r.left(), r.top() + 36.0),
                egui::vec2(r.width(), r.height() - 36.0 - 46.0),
            );
            ui.scope_builder(egui::UiBuilder::new().max_rect(msg_rect), |ui| {
                ui.style_mut().override_font_id = Some(FontId::new(14.0, FontFamily::Proportional));
                ui.style_mut().visuals.override_text_color = Some(t.body);
                egui::ScrollArea::vertical()
                    .max_height(msg_rect.height())
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&dialog.text).size(14.0).color(t.body),
                            )
                            .wrap(),
                        );
                    });
            });

            let by = r.bottom() - 36.0;
            let pw = 96.0f32;
            let primary_rect =
                Rect::from_min_size(egui::pos2(r.right() - pw, by), egui::vec2(pw, 36.0));
            if dialog.yes_no {
                let sw = 76.0f32;
                let secondary_rect = Rect::from_min_size(
                    egui::pos2(r.right() - pw - 10.0 - sw, by),
                    egui::vec2(sw, 36.0),
                );
                if draw_button(
                    ui,
                    egui::Id::new("dialog_secondary"),
                    secondary_rect,
                    if matches!(&dialog.action, Some(DialogAction::RecycleSheet(_))) {
                        "取消"
                    } else {
                        "暂不"
                    },
                    None,
                    t_secondary(&t),
                    true,
                    14.0,
                    8.0,
                )
                .clicked()
                {
                    secondary_clicked = true;
                }
            }
            if draw_button(
                ui,
                egui::Id::new("dialog_primary"),
                primary_rect,
                primary_label,
                None,
                t_primary(&t),
                true,
                14.0,
                8.0,
            )
            .clicked()
            {
                primary_clicked = true;
            }
        });
        if primary_clicked {
            self.dialog = None;
            if let Some(act) = dialog.action.clone() {
                match act {
                    DialogAction::DownloadUpdate { source } => {
                        update::download_in_background(
                            source,
                            self.ini_path.clone(),
                            self.update_tx.clone(),
                        );
                    }
                    DialogAction::RecycleSheet(target) => self.recycle_library_sheet(target, ctx),
                    DialogAction::RestartUpdater => {
                        self.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
        } else if secondary_clicked || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dialog = None;
        }
    }
}

fn p_text_title(ui: &mut egui::Ui, title: &str, t: &Palette) {
    let r = ui.max_rect();
    ui.painter().text(
        egui::pos2(r.left(), r.top() + 2.0),
        Align2::LEFT_TOP,
        title,
        FontId::new(18.0, FontFamily::Proportional),
        t.text,
    );
}

#[cfg(test)]
mod modal_tests {
    use super::*;

    fn setup_frame(
        ctx: &egui::Context,
        form: &mut SetupForm,
        cat: &mut usize,
        events: Vec<egui::Event>,
    ) -> (SetupAction, Vec<(String, Rect)>) {
        let mut action = SetupAction::None;
        let out = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(920., 680.))),
                events,
                ..Default::default()
            },
            |ctx| {
                let t = palette(form.ui_theme);
                action = themed_modal_card(ctx, "setup_modal", egui::vec2(824., 624.), &t, |ui| {
                    setup_panel(ui, form, cat, None, &t)
                });
            },
        );
        let text = out
            .shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(text) => {
                    let rect = Rect::from_min_size(text.pos, text.galley.size());
                    s.clip_rect
                        .contains(rect.center())
                        .then(|| (text.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect();
        (action, text)
    }

    fn click_setting(
        ctx: &egui::Context,
        form: &mut SetupForm,
        cat: &mut usize,
        label: &str,
    ) -> SetupAction {
        let (_, text) = setup_frame(ctx, form, cat, vec![]);
        let pos = text
            .iter()
            .find(|(s, _)| s == label)
            .unwrap_or_else(|| panic!("未找到 {label}"))
            .1
            .center();
        let mut action = SetupAction::None;
        for pressed in [true, false] {
            action = setup_frame(
                ctx,
                form,
                cat,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            )
            .0;
        }
        action
    }

    #[test]
    fn settings_pages_fit_both_themes_and_keep_footer_visible() {
        for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
            let ctx = egui::Context::default();
            setup_fonts(&ctx);
            setup_style(&ctx, theme);
            let mut form = SetupForm::load(&IniFile::default());
            form.ui_theme = theme;
            let mut cat = 0;
            setup_frame(&ctx, &mut form, &mut cat, vec![]);
            for (i, last) in [
                "关闭主窗口时",
                "点击谱面定位",
                "显示顶部按键提示",
                "启动音效",
                "显示悬停详情",
                "默认 BPM",
                "日志级别",
                "Esc",
            ]
            .iter()
            .enumerate()
            {
                click_setting(&ctx, &mut form, &mut cat, PAGES[i].0);
                assert_eq!(cat, i);
                let (_, text) = setup_frame(&ctx, &mut form, &mut cat, vec![]);
                let find = |s: &str| {
                    text.iter()
                        .find(|(name, _)| name == s)
                        .unwrap_or_else(|| panic!("第 {i} 页未显示 {s}"))
                        .1
                };
                assert!(find(last).right() < find("保存设置").right());
                assert!(find(last).bottom() < find("保存设置").top());
                assert!(find("取消").right() < find("保存设置").left());
                assert_eq!(
                    text.iter()
                        .filter(|(name, rect)| name == PAGES[i].0
                            && (rect.left() < 250. || rect.top() < 140.))
                        .count(),
                    2
                );
            }
        }
    }

    #[test]
    fn midi_defaults_allow_manual_input_and_channel_selection() {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let mut form = SetupForm::load(&IniFile::default());
        let mut cat = 5;
        setup_frame(&ctx, &mut form, &mut cat, vec![]);
        click_setting(&ctx, &mut form, &mut cat, "全部轨道");
        assert!(form.config.import.all_tracks);
        click_setting(&ctx, &mut form, &mut cat, "智能选轨");
        assert!(!form.config.import.all_tracks);
        click_setting(&ctx, &mut form, &mut cat, "全部通道");
        setup_frame(&ctx, &mut form, &mut cat, vec![]);
        click_setting(&ctx, &mut form, &mut cat, "跳过鼓轨");
        assert_eq!(form.config.import.channel, 1);
        click_setting(&ctx, &mut form, &mut cat, "自动识别");
        setup_frame(
            &ctx,
            &mut form,
            &mut cat,
            vec![egui::Event::Text("123.5".into())],
        );
        assert_eq!(form.config.import.bpm, "123.5");
    }

    #[test]
    fn prediction_controls_preserve_hidden_choices() {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let mut form = SetupForm::load(&IniFile::default());
        let mut cat = 2;
        setup_frame(&ctx, &mut form, &mut cat, vec![]);
        assert!(!form.config.cues.predict && !form.config.cues.split_held);
        click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
        click_setting(&ctx, &mut form, &mut cat, "500");
        click_setting(&ctx, &mut form, &mut cat, "底部琴键");
        click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
        assert!(!form.config.cues.predict);
        let (_, text) = setup_frame(&ctx, &mut form, &mut cat, vec![]);
        assert!(!text.iter().any(|(s, _)| s == "提前时间" || s == "提示位置"));
        click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
        assert_eq!(
            (form.config.cues.lead_ms, form.config.cues.position),
            (500, 2)
        );
        assert_eq!(
            click_setting(&ctx, &mut form, &mut cat, "恢复本页默认值"),
            SetupAction::Reset
        );
        assert_eq!(
            click_setting(&ctx, &mut form, &mut cat, "取消"),
            SetupAction::Cancel
        );
        assert_eq!(
            click_setting(&ctx, &mut form, &mut cat, "保存设置"),
            SetupAction::Save
        );
    }

    #[test]
    fn theme_preview_cancel_restores_and_save_keeps_choice() {
        assert_eq!(
            resolve_setup_theme(UiTheme::ManorDark, UiTheme::WarmPaper, true),
            UiTheme::ManorDark
        );
        assert_eq!(
            resolve_setup_theme(UiTheme::ManorDark, UiTheme::WarmPaper, false),
            UiTheme::WarmPaper
        );
        assert_eq!(
            resolve_setup_theme(UiTheme::WarmPaper, UiTheme::ManorDark, false),
            UiTheme::ManorDark
        );
    }
}
