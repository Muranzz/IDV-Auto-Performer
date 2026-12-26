//! 曲目信息表单与原谱编辑器共用一份待保存文档。
use crate::app::design::{
    draw_button, draw_window_button_themed, instrument_short_label, palette, t_primary,
    t_secondary, title_font, truncate_galley, Palette,
};
#[cfg(test)]
use crate::app::design::{setup_fonts, setup_style, UiTheme, MIN_WIN_H, MIN_WIN_W};
use crate::app::settings as ui_modals;
use crate::app::state::AssistantApp;
use crate::domain::document::song_info::{Field, SongInfo};
use crate::domain::score::midi_data;
use crate::services::document::SheetMode;
use eframe::egui;
#[cfg(test)]
use egui::Pos2;
use egui::{Align2, FontId, Rect, Rounding, Sense, Stroke};

use crate::domain::document::song_info::FIELDS;

#[derive(Default)]
pub(in crate::app) struct SongForm {
    pub info: SongInfo,
    pub error: Option<&'static str>,
}

#[derive(PartialEq, Debug)]
enum Action {
    None,
    Close,
    Apply,
}

impl SongForm {
    fn panel(
        &mut self,
        ui: &mut egui::Ui,
        t: &Palette,
        readonly: bool,
        program: u8,
        path: &str,
    ) -> Action {
        let r = ui.max_rect();
        let at = |x, y| r.min + egui::vec2(x, y);
        let w = r.width();
        let p = ui.painter().clone();
        let line = |x, y, s: &str, size, color, width| {
            let g = truncate_galley(&p, s, FontId::proportional(size), color, width);
            p.galley(at(x, y - g.size().y / 2.), g, color);
        };
        p.text(
            at(0., 16.),
            Align2::LEFT_CENTER,
            "曲目信息",
            title_font(22.),
            t.text,
        );
        line(110., 16., path, 12., t.muted, w - 150.);
        let close = Rect::from_center_size(at(w - 14., 16.), egui::vec2(28., 28.));
        if draw_window_button_themed(ui, close, "song_close", true, t).clicked() {
            return Action::Close;
        }
        let subtitle = if readonly {
            "加密乐谱只能查看。试听时可以在主界面临时切换音色。"
        } else if path.to_ascii_lowercase().ends_with(".txt") {
            "保存后将在 TXT 文件顶部加入 DMS 信息和分隔线，原文件名保持不变。"
        } else {
            "应用后可在原谱文本中查看修改。按 Ctrl+S 保存，切换曲目时也会自动保存。"
        };
        line(0., 49., subtitle, 12.5, t.body, w);
        let col = (w - 24.) / 2.;
        for (i, f) in FIELDS.into_iter().enumerate() {
            let x = if i % 2 == 0 { 0. } else { col + 24. };
            let y = 79. + (i / 2) as f32 * 58.;
            let width = if f == Field::Description { w } else { col };
            line(x, y + 15., f.label(), 13., t.text, 60.);
            let field = Rect::from_min_size(at(x + 64., y), egui::vec2(width - 64., 32.));
            let hint = match f {
                Field::Title => "留空时显示文件名",
                Field::Author => "制谱者",
                Field::Instrument => "乐器名或 MIDI 编号",
                Field::Source => "出处或网址",
                Field::Description => "乐曲简介或演奏提示",
                _ => "选填",
            };
            let value = self.info.value_mut(f);
            if readonly {
                p.rect_filled(field, Rounding::same(6.), t.inset);
                line(
                    x + 74.,
                    y + 16.,
                    if value.is_empty() { "—" } else { value },
                    13.,
                    t.body,
                    field.width() - 20.,
                );
                ui.interact(field, ui.id().with(("song_read", i)), Sense::hover())
                    .on_hover_text(value.as_str());
            } else {
                ui.scope_builder(egui::UiBuilder::new().max_rect(field), |ui| {
                    let resp = ui.add_sized(
                        field.size(),
                        egui::TextEdit::singleline(value)
                            .vertical_align(egui::Align::Center)
                            .id_salt(("song_value", path, i))
                            .hint_text(hint)
                            .font(FontId::proportional(13.)),
                    );
                    if resp.changed() {
                        self.error = None;
                    }
                    if !value.is_empty() {
                        resp.on_hover_text(value.as_str());
                    }
                });
            }
        }
        let name = |idx: u8| instrument_short_label(&midi_data().instruments[idx as usize]);
        let (note, color) = if let Some(err) = self.error {
            (err.to_owned(), t.warn)
        } else if let Some(idx) = self.info.program() {
            (
                format!("谱面音色   {}   ·   MIDI {idx}", name(idx)),
                t.accent,
            )
        } else if !self.info.value(Field::Instrument).is_empty() {
            ("音色无法识别，将使用设置中的默认音色。".into(), t.warn)
        } else {
            ("未指定音色，试听时使用设置中的默认音色。".into(), t.muted)
        };
        line(0., 373., &note, 12.5, color, w - 160.);
        if !readonly
            && draw_button(
                ui,
                ui.id().with("song_preset"),
                Rect::from_min_size(at(w - 150., 358.), egui::vec2(150., 30.)),
                "填入当前试听音色",
                None,
                t_secondary(t),
                true,
                12.,
                7.,
            )
            .on_hover_text(format!("{} · MIDI {program}", name(program)))
            .clicked()
        {
            *self.info.value_mut(Field::Instrument) = program.to_string();
            self.error = None;
        }
        p.line_segment(
            [at(0., 403.), at(w, 403.)],
            Stroke::new(1_f32, t.border_soft),
        );
        line(
            0.,
            437.,
            "曲目信息会以明文保留在导出的 DMS 中。",
            12.,
            t.muted,
            w - 214.,
        );
        if draw_button(
            ui,
            ui.id().with("song_cancel"),
            Rect::from_min_size(
                at(w - if readonly { 88. } else { 200. }, 420.),
                egui::vec2(88., 34.),
            ),
            if readonly { "关闭" } else { "取消" },
            None,
            t_secondary(t),
            true,
            13.,
            8.,
        )
        .clicked()
        {
            return Action::Close;
        }
        if !readonly
            && draw_button(
                ui,
                ui.id().with("song_apply"),
                Rect::from_min_size(at(w - 100., 420.), egui::vec2(100., 34.)),
                "应用修改",
                None,
                t_primary(t),
                true,
                13.,
                8.,
            )
            .clicked()
        {
            return Action::Apply;
        }
        Action::None
    }
}

impl AssistantApp {
    pub(in crate::app) fn ui_song_info(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.shell.song_form.take() else {
            return;
        };
        let t = palette(self.preferences.ui_theme);
        let readonly = self.document.sheet_mode == SheetMode::Cipher;
        let action =
            ui_modals::themed_modal_card(ctx, "song_info", egui::vec2(704., 500.), &t, |ui| {
                form.panel(
                    ui,
                    &t,
                    readonly,
                    self.audition_program(),
                    self.document.current_rel.as_deref().unwrap_or(""),
                )
            });
        if self.shell.dialog.is_some() {
            self.shell.song_form = Some(form);
            return;
        }
        if action == Action::Close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            return;
        }
        if action == Action::Apply && !readonly {
            match form.info.apply(&self.document.plain_content) {
                Ok(doc) => {
                    if doc != self.document.plain_content {
                        let info = SongInfo::from_document(&doc);
                        let instrument_changed = info.value(Field::Instrument)
                            != self.document.song_info.value(Field::Instrument);
                        self.document.plain_content = doc;
                        self.document.dirty = true;
                        if instrument_changed {
                            if self.playback.midi.is_playing() {
                                self.playback.stop();
                            }
                            self.resolve();
                        } else {
                            // 修改署名不影响当前播放位置。
                            self.document.song_info = info;
                        }
                    }
                    return;
                }
                Err(msg) => form.error = Some(msg),
            }
        }
        self.shell.song_form = Some(form);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn info_panel_keeps_fields_and_actions_inside_minimum_window() {
        for (theme, readonly) in [(UiTheme::ManorDark, false), (UiTheme::WarmPaper, true)] {
            let ctx = egui::Context::default();
            setup_style(&ctx, theme);
            setup_fonts(&ctx);
            let t = palette(theme);
            let mut form = SongForm::default();
            *form.info.value_mut(Field::Description) = "很长的演奏说明".repeat(50);
            *form.info.value_mut(Field::Instrument) = "小提琴".into();
            let mut labels = std::collections::HashMap::new();
            for _ in 0..3 {
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            egui::vec2(MIN_WIN_W, MIN_WIN_H),
                        )),
                        ..Default::default()
                    },
                    |ctx| {
                        ui_modals::themed_modal_card(
                            ctx,
                            "song_info",
                            egui::vec2(704., 500.),
                            &t,
                            |ui| form.panel(ui, &t, readonly, 40, "测试.dms"),
                        );
                    },
                );
                for s in out.shapes {
                    if let egui::Shape::Text(x) = s.shape {
                        labels.insert(
                            x.galley.text().to_owned(),
                            Rect::from_min_size(x.pos, x.galley.size()),
                        );
                    }
                }
            }
            for f in FIELDS {
                assert!(labels.contains_key(f.label()));
            }
            assert_eq!(labels.contains_key("应用修改"), !readonly);
            assert_eq!(labels.contains_key("填入当前试听音色"), !readonly);
            let button = labels[if readonly { "关闭" } else { "应用修改" }];
            assert!(button.top() > labels["说明"].bottom() && button.bottom() < MIN_WIN_H);
            assert!(button.right() < MIN_WIN_W);
        }
    }
}
