use super::*;
pub(in crate::app) fn about_page(
    ui: &mut egui::Ui,
    icon: Option<egui::TextureId>,
    t: &Palette,
) -> SetupAction {
    let info = block(ui, 184.);
    let p = ui.painter().clone();
    paint_group_card(&p, info, t);
    let at = |x, y| info.min + egui::vec2(x, y);
    if let Some(id) = icon {
        p.image(
            id,
            Rect::from_min_size(at(20., 20.), egui::vec2(84., 84.)),
            Rect::from_min_max(Pos2::ZERO, egui::pos2(1., 1.)),
            Color32::WHITE,
        );
    }
    let x = if icon.is_some() { 122. } else { 20. };
    p.text(
        at(x, 34.),
        Align2::LEFT_CENTER,
        meta::NAME_ZH,
        title_font(30.),
        t.text,
    );
    p.text(
        at(x, 65.),
        Align2::LEFT_CENTER,
        meta::NAME_EN,
        FontId::proportional(13.),
        t.body,
    );
    p.text(
        at(x, 91.),
        Align2::LEFT_CENTER,
        format!("作者  {}     /     MIT License", meta::AUTHOR),
        FontId::proportional(12.),
        t.muted,
    );
    paint_row_divider(
        &p,
        info.left() + 20.,
        info.right() - 20.,
        info.top() + 120.,
        t,
    );
    let width = (info.width() - 52.) / 2.;
    let mut action = SetupAction::None;
    for (i, (label, style, event)) in [
        ("访问 GitHub 仓库", t_primary(t), SetupAction::GitHub),
        ("查看开源协议", t_secondary(t), SetupAction::License),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::from_min_size(
            at(20. + i as f32 * (width + 12.), 134.),
            egui::vec2(width, 34.),
        );
        if draw_button(
            ui,
            ui.id().with(label),
            rect,
            label,
            None,
            style,
            true,
            13.,
            8.,
        )
        .clicked()
        {
            action = event;
        }
    }
    group(ui, t, "常用快捷键", |g| {
        for pair in [
            [("F9", "开始自动演奏"), ("Ctrl+F", "搜索乐谱库")],
            [("F10", "暂停或继续"), ("Ctrl+S", "保存乐谱或设置")],
            [("F8", "停止演奏"), ("Esc", "返回或取消设置")],
        ] {
            let row = g.row();
            for (i, (key, label)) in pair.into_iter().enumerate() {
                let start = row.left_center() + egui::vec2(i as f32 * row.width() / 2., 0.);
                paint_keycap(
                    &p,
                    Rect::from_center_size(start + egui::vec2(50., 0.), egui::vec2(62., 24.)),
                    key,
                    t,
                );
                p.text(
                    start + egui::vec2(94., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    FontId::proportional(12.5),
                    t.body,
                );
            }
        }
    });
    action
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum LicenseTab {
    App,
    Bravura,
}

pub(in crate::app) fn license_panel(ui: &mut egui::Ui, tab: &mut LicenseTab, t: &Palette) -> bool {
    let r = ui.max_rect();
    let p = ui.painter().clone();
    p.text(
        r.min + egui::vec2(0., 15.),
        Align2::LEFT_CENTER,
        "开源协议",
        title_font(22.),
        t.text,
    );
    let close = Rect::from_center_size(r.right_top() + egui::vec2(-14., 15.), egui::vec2(28., 28.));
    let dismiss = draw_window_button_themed(ui, close, "license_close", true, t).clicked();
    let tabs = Rect::from_min_size(r.min + egui::vec2(0., 44.), egui::vec2(r.width(), 36.));
    if let Some(index) = draw_segmented_themed(
        ui,
        &p,
        "license_tabs",
        tabs,
        &["应用程序 · MIT License", "Bravura 字体 · SIL OFL 1.1"],
        Some(usize::from(*tab == LicenseTab::Bravura)),
        t,
    ) {
        *tab = if index == 0 {
            LicenseTab::App
        } else {
            LicenseTab::Bravura
        };
    }
    let body = Rect::from_min_max(r.min + egui::vec2(0., 94.), r.max);
    p.rect_filled(body, Rounding::same(10.), t.inset);
    let text = match tab {
        LicenseTab::App => include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/LICENSE")),
        LicenseTab::Bravura => include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/fonts/Bravura-LICENSE.txt"
        )),
    };
    let inner = body.shrink(16.);
    ui.scope_builder(egui::UiBuilder::new().max_rect(inner), |ui| {
        ui.set_clip_rect(inner);
        egui::ScrollArea::vertical()
            .id_salt(("license_text", *tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width() - 12.);
                ui.add(
                    egui::Label::new(egui::RichText::new(text).size(14.).color(t.body))
                        .wrap()
                        .selectable(true),
                );
            });
    });
    dismiss
}
