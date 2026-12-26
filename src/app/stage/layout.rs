use crate::app::design::{palette, STATUSBAR_H, TOPBAR_H};
use crate::app::dialogs::dms as dms_export;
use crate::app::state::AssistantApp;
use crate::services::library::SheetMeta;
use eframe::egui;
use egui::{Pos2, Rect};

const STAGE_OV_H: f32 = 88.0;
const STAGE_GAP: f32 = 10.0;
const PRAC_BAR_H: f32 = 78.0;
/// Bottom transport card height with the piano open — kept unchanged so the
/// piano keys stay in their exact current bottom position and geometry.
const PRAC_KEYS_H: f32 = 188.0;
impl AssistantApp {
    pub(in crate::app) fn ui_stage_main(
        &mut self,
        ui: &mut egui::Ui,
        _origin: Pos2,
        blocked: bool,
    ) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let sidebar_w = (w * 0.23).round().clamp(254., 324.);
        let h = screen.height();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };

        self.ui_stage_topbar(ui, blocked);
        let sidebar_w = if self.catalog.library_collapsed {
            0.
        } else {
            self.ui_stage_library(ui, blocked, sidebar_w);
            sidebar_w
        };
        let has_selection = self.document.current_rel.is_some();

        // ==================================================================
        // Right workspace: compact song header + score card + bottom transport/piano.
        let mx = sidebar_w + 12.0;
        let my = TOPBAR_H + 12.0;
        let mw = w - sidebar_w - 24.0;
        let mh = h - TOPBAR_H - STATUSBAR_H - 24.0;
        let mut cur: Option<SheetMeta> = self
            .document
            .current_rel
            .as_deref()
            .and_then(|r| self.catalog.library.entry(r))
            .cloned();

        if let Some(entry) = &mut cur {
            entry.title = if self.document.song_info.title().is_empty() {
                entry
                    .abs_path
                    .file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            } else {
                self.document.song_info.title().to_owned()
            };
        }
        let prac_h = if self.follow.show_key_preview {
            PRAC_KEYS_H
        } else {
            PRAC_BAR_H
        };
        let ed_h = (mh - STAGE_OV_H - STAGE_GAP - prac_h - STAGE_GAP).max(130.0);
        let ov_rect = rect(mx, my, mw, STAGE_OV_H);
        let ed_rect = rect(mx, my + STAGE_OV_H + STAGE_GAP, mw, ed_h);
        let prac_rect = Rect::from_min_max(
            egui::pos2(ov_rect.left(), ed_rect.bottom() + STAGE_GAP),
            egui::pos2(ov_rect.right(), ed_rect.bottom() + STAGE_GAP + prac_h),
        );

        let (play_clicked, listen_clicked) = self.ui_overview(ui, ov_rect, blocked, cur.as_ref());
        let commands = self.ui_score_panel(ui, ed_rect, blocked, cur.as_ref());
        self.ui_stage_practice(
            ui,
            prac_rect,
            blocked,
            has_selection,
            &palette(self.preferences.ui_theme),
        );
        self.ui_status(ui, cur.as_ref());
        // ---- deferred actions ---------------------------------------------
        if commands.open_file {
            self.btn_file_clicked(&ctx);
        }
        if commands.midi_import {
            self.btn_midi_import_clicked();
        }
        if commands.export_dms {
            self.open_dms_export(dms_export::Format::Editable);
        } else if commands.publish {
            self.open_dms_export(dms_export::Format::Encrypted);
        } else if play_clicked {
            if self.playback.player.is_playing() {
                self.playback.stop();
            } else {
                self.btn_play_clicked();
            }
        } else if listen_clicked {
            self.btn_listen_clicked();
        }
    }
}
