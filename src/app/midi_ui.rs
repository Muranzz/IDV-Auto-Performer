//! Experimental MIDI import modal and conversion workflow:
//! pick `.mid` -> adjust track/key/BPM/mode options -> preview conversion stats
//! -> write an unencrypted UTF-8 `.dms` text sheet into the library -> audition,
//! proofread and publish (encrypted DoMiSo export remains optional).

use std::sync::Arc;

use crate::midi_import::{
    convert_midi_to_jianpu, parse_midi_bytes, ConvertMode, ConvertOptions, ConvertResult,
    ParsedMidiFile, TrackSelect, KEY_NAMES,
};
use crate::sheet::ahk_num;

use super::*;

/// True for `.mid` / `.midi` file paths (case-insensitive).
pub(super) fn is_midi_path(p: &Path) -> bool {
    p.extension()
        .map(|ext| {
            let e = ext.to_string_lossy().to_ascii_lowercase();
            e == "mid" || e == "midi"
        })
        .unwrap_or(false)
}

fn midi_file_area(ui: &mut egui::Ui, rect: Rect, error: Option<&str>, t: &Palette) -> bool {
    let response = ui
        .interact(rect, egui::Id::new("midi_file_area"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let color = if error.is_some() { t.warn } else { t.accent };
    let center = rect.center();
    p.rect_filled(
        rect,
        Rounding::same(12.),
        if response.hovered() {
            t.accent_soft
        } else {
            t.surface
        },
    );
    p.rect_stroke(
        rect,
        Rounding::same(12.),
        Stroke::new(
            1.0_f32,
            if response.hovered() {
                color
            } else {
                t.border_soft
            },
        ),
    );
    paint_icon_scaled(p, Icon::Import, center - egui::vec2(0., 65.), 1.55, color);
    p.text(
        center - egui::vec2(0., 21.),
        Align2::CENTER_CENTER,
        if error.is_some() {
            "无法导入这个文件，点击重新选择"
        } else {
            "点击选择文件，或将 MIDI 拖到这里"
        },
        FontId::proportional(15.),
        t.text,
    );
    let detail = error.unwrap_or("支持 .mid 和 .midi 文件，最大 64 MB");
    let g = truncate_galley(
        p,
        detail,
        FontId::proportional(12.),
        if error.is_some() { t.warn } else { t.muted },
        rect.width() - 40.,
    );
    p.galley(center + egui::vec2(-g.size().x * 0.5, 3.), g, t.muted);
    let button = Rect::from_center_size(center + egui::vec2(0., 61.), egui::vec2(142., 34.));
    p.rect_filled(button, Rounding::same(8.), t.accent);
    p.text(
        button.center(),
        Align2::CENTER_CENTER,
        "选择 MIDI 文件…",
        FontId::proportional(12.5),
        Color32::WHITE,
    );
    let clicked = response.clicked();
    if let Some(e) = error {
        response.on_hover_text(e);
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_opens_empty_and_requests_file_only_on_click() {
        let mut form = MidiImportForm::with_defaults(&Default::default());
        form.refresh_preview();
        assert!(
            form.open
                && form.source_path.is_none()
                && form.parsed.is_none()
                && form.preview.is_none()
        );
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let rect = Rect::from_min_size(egui::pos2(40., 40.), egui::vec2(600., 320.));
        let frame = |events| {
            let mut pick = false;
            let _ = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        pick = midi_file_area(ui, rect, None, &palette(UiTheme::WarmPaper));
                    });
                },
            );
            pick
        };
        assert!(!frame(vec![]));
        let pos = rect.center();
        for pressed in [true, false] {
            assert_eq!(
                frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default()
                    }
                ]),
                !pressed
            );
        }
    }

    #[test]
    fn import_defaults_reach_converter() {
        let prefs = crate::settings::ImportDefaults {
            all_tracks: true,
            channel: 17,
            mode: 2,
            grid: 8,
            transpose: 1,
            key: 12,
            bpm: "95.5".into(),
            fold: false,
            sustain: true,
            triplets: false,
        };
        let form = MidiImportForm::with_defaults(&prefs);
        let file = parse_midi_bytes(
            b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x40\x60\x80\x3c\0\0\xff\x2f\0",
        )
        .unwrap();
        let opts = form.build_options(&file);
        assert_eq!(opts.track_select, TrackSelect::All);
        assert_eq!(opts.mode, ConvertMode::Polyphonic);
        assert_eq!(
            (opts.channel, opts.grid, opts.transpose),
            (Some(15), 8, Some(-24))
        );
        assert_eq!(opts.key.as_deref(), Some(KEY_NAMES[11]));
        assert_eq!(opts.bpm, Some(95.5));
        assert!(!opts.fold && opts.sustain && !opts.triplets && !opts.skip_drums);
        let mut form = form;
        form.full_performance(&file);
        let opts = form.build_options(&file);
        assert_eq!(opts.track_select, TrackSelect::All);
        assert_eq!(opts.mode, ConvertMode::Polyphonic);
        assert!(opts.fold && opts.sustain && opts.triplets && opts.skip_drums);
        assert_eq!(
            (opts.grid, opts.key, opts.transpose, opts.bpm, opts.channel),
            (16, None, None, None, None)
        );
    }

    #[test]
    fn recognizes_midi_extensions_only() {
        assert!(is_midi_path(Path::new("a.mid")));
        assert!(is_midi_path(Path::new("B.MIDI")));
        assert!(!is_midi_path(Path::new("a.txt")));
        assert!(!is_midi_path(Path::new("a.dms")));
        assert!(!is_midi_path(Path::new("midfile")));
    }
}

pub(super) struct MidiImportForm {
    pub(super) open: bool,
    pub(super) source_path: Option<PathBuf>,
    pub(super) parsed: Option<Arc<ParsedMidiFile>>,
    pub(super) error: Option<String>,
    /// 0 智能选轨，1 全轨，2+i 手动选择。
    pub(super) track_choice: usize,
    /// 0 = auto key, 1..=12 = `KEY_NAMES[i-1]`.
    pub(super) key_choice: usize,
    /// BPM override text (empty = use MIDI tempo).
    pub(super) bpm_text: String,
    /// 0 = auto octave shift, 1..=4 = -24, -12, +12, +24 semitones.
    pub(super) transpose_choice: usize,
    /// 0 简化和弦，1 单旋律，2 多声部。
    pub(super) mode_idx: usize,
    pub(super) fold: bool,
    sustain: bool,
    triplets: bool,
    channel: usize,
    /// 每拍量化为 16 或 8 格。
    pub(super) grid_idx: usize,
    pub(super) preview: Option<Result<ConvertResult, String>>,
    pub(super) preview_dirty: bool,
}

impl Default for MidiImportForm {
    fn default() -> Self {
        Self {
            open: false,
            source_path: None,
            parsed: None,
            error: None,
            track_choice: 0,
            key_choice: 0,
            bpm_text: String::new(),
            transpose_choice: 0,
            mode_idx: 0,
            fold: true,
            sustain: false,
            triplets: true,
            channel: 0,
            grid_idx: 0,
            preview: None,
            preview_dirty: true,
        }
    }
}

impl MidiImportForm {
    fn with_defaults(d: &crate::settings::ImportDefaults) -> Self {
        Self {
            open: true,
            track_choice: usize::from(d.all_tracks),
            key_choice: d.key,
            bpm_text: d.bpm.clone(),
            transpose_choice: d.transpose,
            mode_idx: d.mode,
            fold: d.fold,
            sustain: d.sustain,
            triplets: d.triplets,
            channel: d.channel,
            grid_idx: usize::from(d.grid == 8),
            ..Default::default()
        }
    }

    fn full_performance(&mut self, file: &ParsedMidiFile) {
        // 格式 2 的各轨是独立序列。保留单独选中的轨道。
        if file.format != 2 {
            self.track_choice = 1;
        } else if self.track_choice == 1 {
            self.track_choice = 0;
        }
        self.mode_idx = 2;
        let melodic = match self
            .track_choice
            .checked_sub(2)
            .and_then(|i| file.track_infos.get(i))
        {
            Some(track) => file.tracks[track.index].iter().any(|n| n.channel != 9),
            None => file.tracks.iter().flatten().any(|n| n.channel != 9),
        };
        self.channel = if melodic { 1 } else { 0 };
        self.sustain = true;
        self.triplets = true;
        self.fold = true;
        self.grid_idx = 0;
        self.transpose_choice = 0;
        self.key_choice = 0;
        self.bpm_text.clear();
    }

    fn build_options(&self, file: &ParsedMidiFile) -> ConvertOptions {
        let track_select = match self.track_choice {
            1 => TrackSelect::All,
            0 => TrackSelect::Smart,
            _ => file
                .track_infos
                .get(self.track_choice - 2)
                .map(|t| TrackSelect::Track(t.index))
                .unwrap_or(TrackSelect::FirstMelody),
        };
        let mode = if self.mode_idx == 2 {
            ConvertMode::Polyphonic
        } else if self.mode_idx == 1 {
            ConvertMode::Melody
        } else {
            ConvertMode::Block
        };
        let key = if self.key_choice == 0 {
            None
        } else {
            KEY_NAMES.get(self.key_choice - 1).map(|s| (*s).to_string())
        };
        let bpm = self
            .bpm_text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && *v > 30.0 && *v < 600.0);
        let transpose = match self.transpose_choice {
            1 => Some(-24),
            2 => Some(-12),
            3 => Some(12),
            4 => Some(24),
            _ => None,
        };
        let title = self
            .source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().replace(['\r', '\n'], " "))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "MIDI 导入".to_string());
        ConvertOptions {
            track_select,
            mode,
            key,
            bpm,
            transpose,
            fold: self.fold,
            sustain: self.sustain,
            triplets: self.triplets,
            skip_drums: self.channel == 1,
            channel: self.channel.checked_sub(2).map(|c| c as u8),
            grid: if self.grid_idx == 1 { 8 } else { 16 },
            title,
        }
    }

    pub(super) fn refresh_preview(&mut self) {
        self.preview_dirty = false;
        let Some(file) = self.parsed.as_ref().cloned() else {
            self.preview = None;
            return;
        };
        if !self.bpm_text.trim().is_empty()
            && !self
                .bpm_text
                .trim()
                .parse::<f64>()
                .is_ok_and(|b| (31.0..=599.0).contains(&b))
        {
            self.preview = Some(Err("BPM 请填 31 到 599 之间的数字，留空保留速度变化".into()));
            return;
        }
        let opts = self.build_options(&file);
        let mut result = convert_midi_to_jianpu(&file, &opts);
        if let Ok(converted) = &mut result {
            let (header, body) = encrypt::dms_section_lengths(&converted.jianpu);
            if header.max(body) > u16::MAX as usize {
                converted
                    .warnings
                    .push("谱面超过加密 DMS 的单段上限，仍可保存为未加密 DMS。".into());
            }
        }
        self.preview = Some(result);
    }
}

impl AssistantApp {
    /// Open the MIDI import modal (optionally loading a specific `.mid` file).
    pub(super) fn open_midi_import_dialog(&mut self, path: Option<PathBuf>) {
        self.midi_form = MidiImportForm::with_defaults(&self.settings.import);
        if let Some(p) = path {
            self.load_midi_into_form(p);
        }
    }

    pub(super) fn btn_midi_import_clicked(&mut self) {
        self.open_midi_import_dialog(None);
    }

    fn pick_midi_file_for_form(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("选择要转换的 MIDI 文件")
            .add_filter("MIDI 文件 (*.mid; *.midi)", &["mid", "midi"])
            .pick_file()
        {
            self.load_midi_into_form(path);
        }
    }

    pub(super) fn load_midi_into_form(&mut self, path: PathBuf) {
        let form = &mut self.midi_form;
        if form.track_choice >= 2 {
            form.track_choice = usize::from(self.settings.import.all_tracks);
        }
        form.preview = None;
        form.error = None;
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 64 * 1024 * 1024) {
            form.error = Some("文件超过 64 MB，无法导入".into());
            form.source_path = Some(path);
            form.parsed = None;
            return;
        }
        match std::fs::read(&path) {
            Ok(data) => {
                if data.len() > 64 * 1024 * 1024 {
                    form.error = Some("MIDI 文件过大（超过 64 MB），无法导入。".to_string());
                    form.source_path = Some(path);
                    form.parsed = None;
                    return;
                }
                match parse_midi_bytes(&data) {
                    Ok(parsed) => {
                        form.source_path = Some(path);
                        form.parsed = Some(Arc::new(parsed));
                        form.error = None;
                        form.preview_dirty = true;
                        self.midi_form.refresh_preview();
                    }
                    Err(e) => {
                        form.source_path = Some(path);
                        form.parsed = None;
                        let log_line = format!("MIDI 解析失败：{e}");
                        form.error = Some(e);
                        logging::write(&log_line, 0);
                    }
                }
            }
            Err(e) => {
                form.source_path = Some(path);
                form.parsed = None;
                form.error = Some(format!("无法读取 MIDI 文件：{e}"));
            }
        }
    }

    /// Persist the converted jianpu into the library and open it in the editor
    /// so the user can immediately audition, edit and publish it.
    fn commit_midi_import(&mut self, ctx: &egui::Context) {
        if self.midi_form.preview_dirty {
            self.midi_form.refresh_preview();
        }
        let Some(Ok(res)) = self.midi_form.preview.clone() else {
            return;
        };
        let Some(stem) = self
            .midi_form
            .source_path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
        else {
            return;
        };
        if let Err(e) = sheet_io::load_from_bytes(res.jianpu.as_bytes()) {
            self.show_msg("导入失败", &e);
            return;
        }
        if self.dirty && !self.save_current_sheet() {
            return;
        }
        let root = self.library.root.clone();
        let stem = stem.trim_start_matches('.').trim();
        let title = if stem.is_empty() { "MIDI" } else { stem };
        let base = format!(
            "{}（MIDI转简谱）",
            title.chars().take(100).collect::<String>()
        );
        let dest = match dms_export::write_copy(&root, &base, res.jianpu.as_bytes()) {
            Ok(path) => path,
            Err(e) => {
                self.show_msg("导入失败", &e);
                return;
            }
        };
        let rel = library::normalize_rel(&root, &dest);
        logging::write(
            &format!(
                "MIDI 导入简谱：{} -> {}（保留 {}/{} 音符）",
                self.midi_form
                    .source_path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default(),
                rel,
                res.kept_notes,
                res.original_notes
            ),
            0,
        );
        self.do_play_stop();
        self.midi_form.open = false;
        if !self.load_sheet_file(&dest) {
            return;
        }
        self.pending_select = Some(rel.clone());
        self.request_rescan(ctx);
        self.current_rel = Some(rel);
        self.current_path = Some(dest);
        self.dirty = false;
        self.editing = false;
        self.practice.idle_cursor_ms = 0;
        self.save_last_opened();
        self.show_msg(
            "MIDI 转换完成（实验版）",
            &format!(
                "已生成未加密 DMS 简谱并加入乐谱库（保留 {} / {} 个音符）。\n\n请先点击「试听」确认效果，点击「编辑」人工校对节奏、调号与和弦后可直接保存；含 & 延音的谱面在旧版 DoMiSo 中可能重复起音。",
                res.kept_notes, res.original_notes
            ),
        );
    }

    pub(super) fn ui_midi_import(&mut self, ctx: &egui::Context) {
        if !self.midi_form.open {
            return;
        }
        if self.midi_form.preview_dirty {
            self.midi_form.refresh_preview();
        }
        let icon_id = self.icon_tex.as_ref().map(|t| t.id());
        let outer_t = palette(self.ui_theme);
        let form_theme = self.ui_theme;
        let (close, pick, commit, changed) = ui_modals::themed_modal_card(
            ctx,
            "midi_import_modal",
            egui::vec2(
                660.0,
                if self.midi_form.parsed.is_some() {
                    590.
                } else {
                    444.
                },
            ),
            &outer_t,
            |ui| {
                let form = &mut self.midi_form;
                let t = palette(form_theme);
                let r = ui.max_rect();
                let p = ui.painter().clone();
                let prop = FontFamily::Proportional;
                let l = r.left();
                let rr = r.right();
                let cw = r.width();

                // Header
                if let Some(id) = icon_id {
                    p.image(
                        id,
                        Rect::from_min_size(egui::pos2(l, r.top()), egui::vec2(34.0, 34.0)),
                        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                p.text(
                    egui::pos2(l + 44.0, r.top() - 1.0),
                    Align2::LEFT_TOP,
                    "导入 MIDI（实验版）",
                    FontId::new(18.0, prop.clone()),
                    t.text,
                );
                p.text(
                    egui::pos2(l + 44.0, r.top() + 24.0),
                    Align2::LEFT_TOP,
                    "选择 MIDI 文件，确认转换预览后即可生成可编辑的 DMS 乐谱",
                    FontId::new(11.0, prop.clone()),
                    t.muted,
                );
                let close_x = draw_window_button_themed(
                    ui,
                    Rect::from_center_size(
                        egui::pos2(rr - 12.0, r.top() + 13.0),
                        egui::vec2(26.0, 26.0),
                    ),
                    "midi_import_close_x",
                    true,
                    &t,
                )
                .clicked();
                let hdr_line = r.top() + 44.0;
                p.line_segment(
                    [egui::pos2(l, hdr_line), egui::pos2(rr, hdr_line)],
                    Stroke::new(1.0_f32, t.border_soft),
                );

                let mut y = hdr_line + 12.0;
                let mut pick = false;
                let mut changed = false;

                if let Some(path) = form.source_path.as_ref() {
                    p.text(
                        egui::pos2(l, y + 15.0),
                        Align2::LEFT_CENTER,
                        "MIDI 文件",
                        FontId::new(12.0, prop.clone()),
                        t.body,
                    );
                    let pick_rect =
                        Rect::from_min_size(egui::pos2(rr - 110.0, y), egui::vec2(110.0, 30.0));
                    let file_label = path
                        .file_name()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path.display().to_string());
                    let fg_g = truncate_galley(
                        &p,
                        &file_label,
                        FontId::new(12.0, prop.clone()),
                        t.text,
                        pick_rect.left() - 116.0 - (l + 68.0),
                    );
                    p.galley(
                        egui::pos2(l + 68.0, y + 15.0 - fg_g.size().y / 2.0),
                        fg_g,
                        t.text,
                    );
                    if draw_button(
                        ui,
                        egui::Id::new("midi_import_pick"),
                        pick_rect,
                        "更换文件…",
                        None,
                        t_teal_outline(&t),
                        true,
                        12.0,
                        8.0,
                    )
                    .clicked()
                    {
                        pick = true;
                    }
                    y += 40.0;
                }

                if let Some(file) = form.parsed.clone() {
                    let preset_rect =
                        Rect::from_min_size(egui::pos2(rr - 214., y - 40.), egui::vec2(96., 30.));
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
                        form.full_performance(&file);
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
                    let first_label = crate::midi_import::smart_track(
                        &file,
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
                            .map(|t| {
                                format!("轨道 {}：{}（{} 音符）", t.index, t.name, t.note_count)
                            })
                            .unwrap_or_else(|| first_label.clone()),
                    };
                    let track_rect =
                        Rect::from_min_size(egui::pos2(l + 42.0, y), egui::vec2(cw - 42.0, 30.0));
                    let prev_tc = form.track_choice;
                    ui.scope_builder(egui::UiBuilder::new().max_rect(track_rect), |ui| {
                        ui.style_mut().spacing.combo_width = cw - 42.0;
                        ui.style_mut().spacing.interact_size.y = 30.0;
                        ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
                        ui.style_mut().visuals.override_text_color = Some(t.body);
                        egui::ComboBox::from_id_salt("midi_import_track")
                            .width(cw - 42.0)
                            .selected_text(sel_track_label)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut form.track_choice, 0, first_label);
                                ui.selectable_value(
                                    &mut form.track_choice,
                                    1,
                                    "全部轨道混合（可能混入伴奏）",
                                );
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
                    let key_rect =
                        Rect::from_min_size(egui::pos2(l + 34.0, y), egui::vec2(222.0, 30.0));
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
                                    ui.selectable_value(
                                        &mut form.key_choice,
                                        i + 1,
                                        format!("1={}", k),
                                    );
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
                    let mode_seg =
                        Rect::from_min_size(egui::pos2(l + 318.0, y), egui::vec2(cw - 318.0, 30.0));
                    if let Some(i) = draw_segmented_themed(
                        ui,
                        &p,
                        "midi_mode_seg",
                        mode_seg,
                        &["简化和弦", "单旋律", "多声部"],
                        Some(form.mode_idx),
                        &t,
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
                    let bpm_rect =
                        Rect::from_min_size(egui::pos2(l + 36.0, y), egui::vec2(78.0, 30.0));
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
                    let grid_seg =
                        Rect::from_min_size(egui::pos2(l + 318.0, y), egui::vec2(cw - 318.0, 30.0));
                    if let Some(i) = draw_segmented_themed(
                        ui,
                        &p,
                        "midi_grid_seg",
                        grid_seg,
                        &["1/16 拍网格", "1/8 拍网格"],
                        Some(form.grid_idx),
                        &t,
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
                    let tr_rect =
                        Rect::from_min_size(egui::pos2(l + 36.0, y), egui::vec2(222.0, 30.0));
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
                    let fold_row =
                        Rect::from_min_size(egui::pos2(l + 284.0, y), egui::vec2(cw - 284.0, 30.0));
                    let fold_resp =
                        ui.interact(fold_row, egui::Id::new("midi_fold_toggle"), Sense::click());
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
                        &t,
                    );
                    y += 38.0;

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
                                    res.key,
                                    res.bpm,
                                    res.octave_shift,
                                    res.kept_notes,
                                    res.original_notes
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
                                    res.folded_notes,res.merged_notes,res.filtered_notes,res.shortened_notes,res.lengthened_notes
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
                            let wg = truncate_galley(
                                &p,
                                &warn_txt,
                                FontId::new(10.5, prop.clone()),
                                t.warn,
                                cw - 24.0,
                            );
                            p.galley(egui::pos2(l + 12.0, y + 96.0), wg, t.warn);
                            if !res.warnings.is_empty() {
                                ui.interact(
                                    pv_rect,
                                    egui::Id::new("midi_warnings"),
                                    Sense::hover(),
                                )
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
                                        egui::Label::new(
                                            egui::RichText::new(e.as_str())
                                                .size(11.5)
                                                .color(t.body),
                                        )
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
                } else {
                    pick |= midi_file_area(
                        ui,
                        Rect::from_min_size(egui::pos2(l, y), egui::vec2(cw, r.bottom() - y - 72.)),
                        form.error.as_deref(),
                        &t,
                    );
                }

                // Footer
                let foot_line = r.bottom() - 54.0;
                p.line_segment(
                    [egui::pos2(l, foot_line), egui::pos2(rr, foot_line)],
                    Stroke::new(1.0_f32, t.border_soft),
                );
                p.text(
                    egui::pos2(l, r.bottom() - 27.0),
                    Align2::LEFT_CENTER,
                    "生成后保存为未加密 .dms 文本谱面并加入左侧乐谱列表",
                    FontId::new(11.0, prop.clone()),
                    t.muted,
                );
                let ok_rect = Rect::from_min_size(
                    egui::pos2(rr - 124.0, r.bottom() - 44.0),
                    egui::vec2(124.0, 34.0),
                );
                let cancel_rect = Rect::from_min_size(
                    egui::pos2(ok_rect.left() - 10.0 - 76.0, r.bottom() - 44.0),
                    egui::vec2(76.0, 34.0),
                );
                let can_commit = matches!(form.preview, Some(Ok(_)));
                let commit = draw_button(
                    ui,
                    egui::Id::new("midi_import_commit"),
                    ok_rect,
                    "生成并载入简谱",
                    None,
                    t_primary(&t),
                    can_commit,
                    12.5,
                    8.0,
                )
                .clicked()
                    && can_commit;
                let cancel = draw_button(
                    ui,
                    egui::Id::new("midi_import_cancel"),
                    cancel_rect,
                    "取消",
                    None,
                    t_secondary(&t),
                    true,
                    12.5,
                    8.0,
                )
                .clicked();

                (close_x || cancel, pick, commit, changed)
            },
        );

        if changed {
            self.midi_form.refresh_preview();
        }
        if close || (self.dialog.is_none() && ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.midi_form.open = false;
            return;
        }
        if pick {
            self.pick_midi_file_for_form();
        } else if commit {
            self.commit_midi_import(ctx);
        }
    }
}
