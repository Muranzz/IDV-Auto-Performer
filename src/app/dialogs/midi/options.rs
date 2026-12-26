use super::{ahk_num, MidiImportForm, KEY_NAMES};
use crate::app::design::{
    draw_button, draw_segmented_themed, draw_switch_themed, t_teal_outline, truncate_galley,
    Palette,
};

use eframe::egui;
use egui::{Align2, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

use crate::domain::midi_import::ParsedMidiFile;
pub(super) fn draw(
    ui: &mut egui::Ui,
    form: &mut MidiImportForm,
    file: &ParsedMidiFile,
    mut y: f32,
    t: &Palette,
) -> (f32, bool) {
    let p = ui.painter().clone();
    let r = ui.max_rect();
    let (l, rr, cw) = (r.left(), r.right(), r.width());
    let prop = FontFamily::Proportional;
    let mut changed = false;
    let preset_rect = Rect::from_min_size(egui::pos2(rr - 214., y - 40.), egui::vec2(96., 30.));
    let preset = draw_button(
        ui,
        egui::Id::new("midi_full_performance"),
        preset_rect,
        "完整演奏",
        None,
        t_teal_outline(&t),
        true,
        12.,
        8.,
    );
    if preset
        .on_hover_text(concat!(
            "混合伴奏和旋律，跳过鼓轨，保留各音时长和延音踏板。格式 2 单独选轨。\n",
            "自动调号、移调和八度折叠，跟随原速，按 1/16 拍量化并识别三连音。"
        ))
        .clicked()
    {
        form.full_performance(file);
        changed = true;
    }
    let tools_rect = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, 36.));
    ui.scope_builder(egui::UiBuilder::new().max_rect(tools_rect), |ui| {
        ui.visuals_mut().override_text_color = Some(t.body);
        ui.horizontal(|ui| {
            let old = form.channel;
            let label = |i| match i {
                0 => "全部通道".to_string(),
                1 => "跳过鼓轨（通道 10）".to_string(),
                _ => format!("仅通道 {}", i - 1),
            };
            egui::ComboBox::from_id_salt("midi_channel")
                .width(160.)
                .selected_text(label(old))
                .show_ui(ui, |ui| {
                    for i in 0..18 {
                        ui.selectable_value(&mut form.channel, i, label(i));
                    }
                });
            changed |= old != form.channel;
            changed |= ui.checkbox(&mut form.sustain, "延音踏板 CC64").changed();
            changed |= ui.checkbox(&mut form.triplets, "识别三连音").changed();
        });
    });
    y += 50.;

    let info = format!(
        "含音符轨道 {} 个 · 初始速度 {} BPM · 速度标记 {} 处",
        file.track_infos.len(),
        ahk_num(file.initial_bpm, 1),
        file.tempo_change_count
    );
    p.text(
        egui::pos2(l, y + 9.0),
        Align2::LEFT_CENTER,
        info,
        FontId::new(11.0, prop.clone()),
        t.muted,
    );
    y += 24.0;

    // Track ComboBox
    p.text(
        egui::pos2(l, y + 15.0),
        Align2::LEFT_CENTER,
        "音轨",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let first_label = crate::domain::midi_import::smart_track(
        file,
        form.channel.checked_sub(2).map(|x| x as u8),
        form.channel == 1,
    )
    .and_then(|idx| file.track_infos.iter().find(|t| t.index == idx))
    .map(|t| format!("智能选轨（轨道 {} · {} 音符）", t.index, t.note_count))
    .unwrap_or_else(|| "智能选轨".to_string());
    let sel_track_label = match form.track_choice {
        1 => "全部轨道混合".to_string(),
        0 => first_label.clone(),
        idx => file
            .track_infos
            .get(idx - 2)
            .map(|t| format!("轨道 {}：{}（{} 音符）", t.index, t.name, t.note_count))
            .unwrap_or_else(|| first_label.clone()),
    };
    let track_rect = Rect::from_min_size(egui::pos2(l + 42.0, y), egui::vec2(cw - 42.0, 30.0));
    let prev_tc = form.track_choice;
    ui.scope_builder(egui::UiBuilder::new().max_rect(track_rect), |ui| {
        ui.style_mut().spacing.combo_width = cw - 42.0;
        ui.style_mut().spacing.interact_size.y = 30.0;
        ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
        ui.style_mut().visuals.override_text_color = Some(t.body);
        egui::ComboBox::from_id_salt("midi_import_track")
            .width(cw - 42.0)
            .selected_text(
                truncate_galley(
                    &p,
                    &sel_track_label,
                    FontId::proportional(12.),
                    t.body,
                    cw - 96.,
                )
                .text(),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut form.track_choice, 0, first_label);
                ui.selectable_value(&mut form.track_choice, 1, "全部轨道混合（可能混入伴奏）");
                for (i, t) in file.track_infos.iter().enumerate() {
                    let mut name: String = t.name.chars().take(18).collect();
                    if t.name.chars().count() > 18 {
                        name.push('…');
                    }
                    let lbl = format!(
                        "轨道 {}：{}（{} 音符 · 音域 {}–{}）",
                        t.index, name, t.note_count, t.min_pitch, t.max_pitch
                    );
                    if ui.selectable_label(prev_tc == 2 + i, lbl).clicked() {
                        form.track_choice = 2 + i;
                    }
                }
            });
    });
    if form.track_choice != prev_tc {
        changed = true;
    }
    y += 38.0;

    // Key + Mode row
    p.text(
        egui::pos2(l, y + 15.0),
        Align2::LEFT_CENTER,
        "调式",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let key_rect = Rect::from_min_size(egui::pos2(l + 34.0, y), egui::vec2(222.0, 30.0));
    let prev_kc = form.key_choice;
    let key_sel_txt = if form.key_choice == 0 {
        "自动识别调式".to_string()
    } else {
        KEY_NAMES
            .get(form.key_choice - 1)
            .map(|k| format!("1={}", k))
            .unwrap_or_else(|| "自动识别调式".to_string())
    };
    ui.scope_builder(egui::UiBuilder::new().max_rect(key_rect), |ui| {
        ui.style_mut().spacing.combo_width = 222.0;
        ui.style_mut().spacing.interact_size.y = 30.0;
        ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
        ui.style_mut().visuals.override_text_color = Some(t.body);
        egui::ComboBox::from_id_salt("midi_import_key")
            .width(222.0)
            .selected_text(key_sel_txt)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut form.key_choice, 0, "自动识别调式");
                for (i, k) in KEY_NAMES.iter().enumerate() {
                    ui.selectable_value(&mut form.key_choice, i + 1, format!("1={}", k));
                }
            });
    });
    if form.key_choice != prev_kc {
        changed = true;
    }
    p.text(
        egui::pos2(l + 284.0, y + 15.0),
        Align2::LEFT_CENTER,
        "模式",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let mode_seg = Rect::from_min_size(egui::pos2(l + 318.0, y), egui::vec2(cw - 318.0, 30.0));
    if let Some(i) = draw_segmented_themed(
        ui,
        &p,
        "midi_mode_seg",
        mode_seg,
        &["简化和弦", "单旋律", "多声部"],
        Some(form.mode_idx),
        t,
    ) {
        form.mode_idx = i;
        changed = true;
    }
    y += 38.0;

    // BPM + Grid row
    p.text(
        egui::pos2(l, y + 15.0),
        Align2::LEFT_CENTER,
        "BPM",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let bpm_rect = Rect::from_min_size(egui::pos2(l + 36.0, y), egui::vec2(78.0, 30.0));
    p.rect_filled(bpm_rect, Rounding::same(7.0), t.inset);
    p.rect_stroke(
        bpm_rect,
        Rounding::same(7.0),
        Stroke::new(1.0_f32, t.border_soft),
    );
    ui.scope_builder(
        egui::UiBuilder::new().max_rect(bpm_rect.shrink2(egui::vec2(8.0, 0.0))),
        |ui| {
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            let te = egui::TextEdit::singleline(&mut form.bpm_text)
                .id(egui::Id::new("midi_import_bpm"))
                .font(FontId::new(12.0, prop.clone()))
                .text_color(t.text)
                .frame(false)
                .vertical_align(egui::Align::Center)
                .hint_text(egui::RichText::new("自动").size(11.5).color(t.muted))
                .desired_width(f32::INFINITY);
            if ui.add(te).changed() {
                changed = true;
            }
        },
    );
    p.text(
        egui::pos2(l + 122.0, y + 15.0),
        Align2::LEFT_CENTER,
        format!("留空跟随原速 ({})", ahk_num(file.initial_bpm, 0)),
        FontId::new(10.5, prop.clone()),
        t.muted,
    );
    p.text(
        egui::pos2(l + 284.0, y + 15.0),
        Align2::LEFT_CENTER,
        "精度",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let grid_seg = Rect::from_min_size(egui::pos2(l + 318.0, y), egui::vec2(cw - 318.0, 30.0));
    if let Some(i) = draw_segmented_themed(
        ui,
        &p,
        "midi_grid_seg",
        grid_seg,
        &["1/16 拍网格", "1/8 拍网格"],
        Some(form.grid_idx),
        t,
    ) {
        form.grid_idx = i;
        changed = true;
    }
    y += 38.0;

    // Transpose + Fold row
    p.text(
        egui::pos2(l, y + 15.0),
        Align2::LEFT_CENTER,
        "移调",
        FontId::new(12.0, prop.clone()),
        t.body,
    );
    let tr_rect = Rect::from_min_size(egui::pos2(l + 36.0, y), egui::vec2(222.0, 30.0));
    let prev_tr = form.transpose_choice;
    let tr_labels = [
        "自动匹配 36 键音域",
        "降低 2 个八度（-24 半音）",
        "降低 1 个八度（-12 半音）",
        "升高 1 个八度（+12 半音）",
        "升高 2 个八度（+24 半音）",
    ];
    let tr_sel = tr_labels
        .get(form.transpose_choice)
        .copied()
        .unwrap_or(tr_labels[0])
        .to_string();
    ui.scope_builder(egui::UiBuilder::new().max_rect(tr_rect), |ui| {
        ui.style_mut().spacing.combo_width = 222.0;
        ui.style_mut().spacing.interact_size.y = 30.0;
        ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
        ui.style_mut().visuals.override_text_color = Some(t.body);
        egui::ComboBox::from_id_salt("midi_import_transpose")
            .width(222.0)
            .selected_text(tr_sel)
            .show_ui(ui, |ui| {
                for (i, lbl) in tr_labels.iter().enumerate() {
                    ui.selectable_value(&mut form.transpose_choice, i, *lbl);
                }
            });
    });
    if form.transpose_choice != prev_tr {
        changed = true;
    }

    // Fold toggle on right
    let fold_row = Rect::from_min_size(egui::pos2(l + 284.0, y), egui::vec2(cw - 284.0, 30.0));
    let fold_resp = ui.interact(fold_row, egui::Id::new("midi_fold_toggle"), Sense::click());
    if fold_resp.clicked() {
        form.fold = !form.fold;
        changed = true;
    }
    p.text(
        egui::pos2(fold_row.left(), y + 15.0),
        Align2::LEFT_CENTER,
        if form.fold {
            "越界音按八度折入"
        } else {
            "越界音直接丢弃"
        },
        FontId::new(11.5, prop.clone()),
        t.body,
    );
    draw_switch_themed(
        &p,
        Rect::from_min_size(egui::pos2(rr - 36.0, y + 5.0), egui::vec2(36.0, 20.0)),
        form.fold,
        true,
        fold_resp.hovered(),
        t,
    );
    y += 38.0;

    (y, changed)
}
