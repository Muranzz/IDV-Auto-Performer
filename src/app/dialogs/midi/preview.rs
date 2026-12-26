use super::{ahk_num, MidiImportForm};
use crate::app::design::{truncate_galley, Palette};

use crate::domain::document::codec as encrypt;
use eframe::egui;
use egui::{Align2, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

pub(super) fn draw(ui: &mut egui::Ui, form: &MidiImportForm, y: f32, t: &Palette) {
    let p = ui.painter().clone();
    let r = ui.max_rect();
    let l = r.left();
    let cw = r.width();
    let prop = FontFamily::Proportional;
    // Live preview card
    let pv_rect = Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, 118.0));
    p.rect_filled(pv_rect, Rounding::same(10.0), t.surface);
    p.rect_stroke(
        pv_rect,
        Rounding::same(10.0),
        Stroke::new(1.0_f32, t.border_soft),
    );
    match &form.preview {
        Some(Ok(res)) => {
            p.text(
                egui::pos2(l + 12.0, y + 14.0),
                Align2::LEFT_CENTER,
                format!(
                    "预览：1={} · {} BPM · 偏移 {:+} 半音 · 保留 {}/{} 音符",
                    res.key, res.bpm, res.octave_shift, res.kept_notes, res.original_notes
                ),
                FontId::new(12.0, prop.clone()),
                t.text,
            );
            p.text(
                egui::pos2(l + 12.0, y + 34.0),
                Align2::LEFT_CENTER,
                format!(
                    "{} 组 · {} 拍 · 越界 {} · 折叠 {} · 合并 {} · 筛除 {} · 缩短 {} · 延长 {}",
                    res.chord_count,
                    ahk_num(res.total_beats, 2),
                    res.dropped_notes,
                    res.folded_notes,
                    res.merged_notes,
                    res.filtered_notes,
                    res.shortened_notes,
                    res.lengthened_notes
                ),
                FontId::new(10.5, prop.clone()),
                t.muted,
            );
            // Show first non-header body line as a snippet.
            let body = encrypt::dms_parser(&res.jianpu).1;
            let snippet: String = body
                .lines()
                .map(|s| s.trim())
                .filter(|s| {
                    !s.is_empty()
                        && !s.contains("1=")
                        && !s.starts_with("meter=")
                        && !s.to_ascii_lowercase().contains("bpm=")
                })
                .take(2)
                .collect::<Vec<_>>()
                .join("  /  ");
            let sg = truncate_galley(
                &p,
                &snippet,
                FontId::new(11.5, FontFamily::Monospace),
                t.body,
                cw - 24.0,
            );
            p.galley(egui::pos2(l + 12.0, y + 56.0), sg, t.body);
            let warn_txt = if res.warnings.is_empty() {
                "预览实时更新，点击「生成并载入简谱」写入乐谱库。".to_string()
            } else {
                let extra = if res.warnings.len() > 1 {
                    format!(" 等 {} 条提示", res.warnings.len())
                } else {
                    String::new()
                };
                format!("注意：{}{}", res.warnings[0], extra)
            };
            let warning_color = if res.warnings.is_empty() {
                t.success
            } else {
                t.warn
            };
            let wg = truncate_galley(
                &p,
                &warn_txt,
                FontId::new(10.5, prop.clone()),
                warning_color,
                cw - 24.0,
            );
            p.galley(egui::pos2(l + 12.0, y + 92.0), wg, warning_color);
            if !res.warnings.is_empty() {
                ui.interact(pv_rect, egui::Id::new("midi_warnings"), Sense::hover())
                    .on_hover_text(res.warnings.join("\n"));
            }
        }
        Some(Err(e)) => {
            p.text(
                egui::pos2(l + 12.0, y + 20.0),
                Align2::LEFT_CENTER,
                "当前参数无法生成简谱：",
                FontId::new(12.0, prop.clone()),
                t.accent,
            );
            ui.scope_builder(
                egui::UiBuilder::new().max_rect(Rect::from_min_size(
                    egui::pos2(l + 12.0, y + 34.0),
                    egui::vec2(cw - 24.0, 74.0),
                )),
                |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(e.as_str()).size(11.5).color(t.body))
                            .wrap(),
                    );
                },
            );
        }
        None => {
            p.text(
                egui::pos2(l + 12.0, y + 30.0),
                Align2::LEFT_CENTER,
                "调整上方参数后将自动生成简谱预览…",
                FontId::new(11.5, prop.clone()),
                t.muted,
            );
        }
    }
}
