use super::*;
#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn setup_group_bg(t: &Palette) -> Color32 {
    if t.is_dark {
        t.surface
    } else {
        t.card
    }
}

pub(in crate::app) fn paint_group_card(p: &egui::Painter, rect: Rect, t: &Palette) {
    paint_card(
        p,
        rect,
        10.0,
        setup_group_bg(t),
        Some((t.border_soft, 1.0)),
        false,
    );
}

pub(in crate::app) fn paint_row_divider(p: &egui::Painter, x0: f32, x1: f32, y: f32, t: &Palette) {
    p.line_segment(
        [egui::pos2(x0, y), egui::pos2(x1, y)],
        Stroke::new(1.0_f32, t.border_soft),
    );
}

/// One row inside a grouped settings card (no outer card border of its own).
#[allow(clippy::too_many_arguments)]
pub(in crate::app) fn grouped_switch_row(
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
        FontId::new(13.5, FontFamily::Proportional),
        t.text,
        max_text_w,
    );
    p.galley(egui::pos2(row.left() + pad, row.top() + 9.0), tg, t.text);
    let dg = truncate_galley(
        p,
        desc,
        FontId::new(11.5, FontFamily::Proportional),
        t.muted,
        max_text_w,
    );
    p.galley(egui::pos2(row.left() + pad, row.top() + 29.0), dg, t.muted);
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
pub(in crate::app) fn paint_nav_cat_icon(
    p: &egui::Painter,
    cat: usize,
    c: egui::Pos2,
    color: Color32,
) {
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
pub(in crate::app) fn paint_keycap(p: &egui::Painter, rect: Rect, label: &str, t: &Palette) {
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
pub(in crate::app) fn paint_pane_header(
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
        title_font(20.),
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
        FontId::new(11.5, prop),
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
pub(in crate::app) fn paint_theme_option_card(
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

pub(in crate::app) fn block(ui: &mut egui::Ui, height: f32) -> Rect {
    ui.allocate_exact_size(egui::vec2(ui.available_width(), height), Sense::hover())
        .0
}

pub(in crate::app) struct Rows<'a> {
    ui: &'a mut egui::Ui,
    t: &'a Palette,
    first: bool,
}

pub(in crate::app) fn group(
    ui: &mut egui::Ui,
    t: &Palette,
    title: &str,
    add: impl FnOnce(&mut Rows<'_>),
) {
    if ui.min_rect().height() > 2. {
        ui.add_space(10.);
    }
    let head = block(ui, 32.);
    ui.painter().text(
        head.left_center() + egui::vec2(1., 0.),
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
    pub(in crate::app) fn row(&mut self) -> Rect {
        let rect = block(self.ui, 52.);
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

    pub(in crate::app) fn switch(&mut self, title: &str, desc: &str, value: &mut bool) {
        let row = self.row();
        let p = self.ui.painter().clone();
        grouped_switch_row(self.ui, &p, title, row, title, desc, value, false, self.t);
    }

    pub(in crate::app) fn field(&mut self, title: &str, desc: &str) -> Rect {
        let row = self.row();
        let p = self.ui.painter();
        let width = (row.width() * 0.51).min(290.);
        let ctrl = Rect::from_center_size(
            row.right_center() - egui::vec2(width / 2. + 16., 0.),
            egui::vec2(width, 30.),
        );
        for (text, dy, size, color) in [
            (title, 9., 13.5, self.t.text),
            (desc, 29., 11.5, self.t.muted),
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

    pub(in crate::app) fn choice(
        &mut self,
        title: &str,
        desc: &str,
        labels: &[&str],
        value: &mut usize,
    ) {
        let ctrl = self.field(title, desc);
        let p = self.ui.painter().clone();
        if let Some(i) =
            draw_segmented_themed(self.ui, &p, title, ctrl, labels, Some(*value), self.t)
        {
            *value = i;
        }
    }

    pub(in crate::app) fn pair(
        &mut self,
        title: &str,
        desc: &str,
        labels: [&str; 2],
        value: &mut bool,
    ) {
        let mut i = usize::from(*value);
        self.choice(title, desc, &labels, &mut i);
        *value = i == 1;
    }

    pub(in crate::app) fn preset(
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

    pub(in crate::app) fn combo(
        &mut self,
        title: &str,
        desc: &str,
        current: &str,
        add: impl FnOnce(&mut egui::Ui),
    ) {
        let ctrl = self.field(title, desc);
        // 行已由 row() 占位。控件独立排版，不能把父级光标拉回到控件底部。
        let mut ui = self
            .ui
            .new_child(egui::UiBuilder::new().max_rect(ctrl).id_salt(title));
        ui.style_mut().spacing.interact_size.y = ctrl.height();
        ui.style_mut().spacing.item_spacing.y = 3.;
        ui.style_mut().override_font_id = Some(FontId::proportional(12.));
        egui::ComboBox::from_id_salt(title)
            .width(ctrl.width())
            .selected_text(current)
            .show_ui(&mut ui, add);
    }

    pub(in crate::app) fn edit(&mut self, title: &str, desc: &str, hint: &str, value: &mut String) {
        let ctrl = self.field(title, desc);
        let mut ui = self
            .ui
            .new_child(egui::UiBuilder::new().max_rect(ctrl).id_salt(title));
        ui.add_sized(
            ctrl.size(),
            egui::TextEdit::singleline(value)
                .vertical_align(egui::Align::Center)
                .id_salt(title)
                .font(FontId::proportional(12.))
                .hint_text(hint),
        );
    }
}

pub(in crate::app) fn cue_legend(
    ui: &mut egui::Ui,
    c: &crate::services::preferences::CueOptions,
    t: &Palette,
) {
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
