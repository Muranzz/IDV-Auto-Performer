use crate::app::shell::tray::{send_tray_msg, TrayMsg};
use crate::app::state::{AssistantApp, Dialog, DialogAction};
use crate::infra::{logging, windows as win};
use crate::services::library;
use eframe::egui;
use std::path::Path;
use std::sync::mpsc::TryRecvError;

impl AssistantApp {
    pub(in crate::app) fn start_scan(&mut self, ctx: &egui::Context) {
        let wake = ctx.clone();
        self.catalog
            .start_scan(self.playback.instrument, move || wake.request_repaint());
    }

    /// Receive a finished background scan, restore selection and kick off the
    /// one-time startup audition.
    pub(in crate::app) fn poll_library(&mut self, ctx: &egui::Context) {
        let msg = match &self.catalog.library_rx {
            Some(rx) => match rx.try_recv() {
                Ok(out) => Some(Ok(out)),
                Err(TryRecvError::Disconnected) => Some(Err(())),
                Err(TryRecvError::Empty) => None,
            },
            None => None,
        };
        match msg {
            Some(Ok(out)) => {
                let (target, had_pending) = self
                    .catalog
                    .apply_scan(out, self.document.current_rel.clone());
                match target {
                    Some(rel) => {
                        if self.document.current_rel.as_deref() != Some(rel.as_str())
                            || self.document.current_path.is_none()
                        {
                            self.open_sheet(&rel, had_pending || self.document.dirty);
                        }
                    }
                    None if !self.document.dirty => self.clear_current_sheet(),
                    None => {}
                }
                if !self.playback.startup_music_started {
                    self.playback.startup_music_started = true;
                    if self.playback.midi_device && self.preferences.settings.startup_music {
                        // Startup sound effect: a single short chime, never
                        // the whole sheet preview.
                        self.playback
                            .midi
                            .play_chime(84, self.playback.instrument.clamp(0, 127));
                    }
                }
                if self.catalog.rescan_after_scan {
                    self.catalog.rescan_after_scan = false;
                    self.start_scan(ctx);
                }
            }
            Some(Err(())) => {
                self.catalog.library_rx = None;
                self.catalog.library.scanning = false;
            }
            None => {}
        }
    }

    pub(in crate::app) fn request_rescan(&mut self, ctx: &egui::Context) {
        if self.catalog.library.scanning {
            self.catalog.rescan_after_scan = true;
        } else {
            self.start_scan(ctx);
        }
    }

    fn checked_delete_target(&self, rel: &str) -> Result<library::DeleteTarget, String> {
        if self.document.dirty && self.document.current_rel.as_deref() == Some(rel) {
            return Err("这份乐谱有未保存的编辑。请先保存，再移到回收站。".into());
        }
        let entry = self
            .catalog
            .library
            .entry(rel)
            .ok_or("乐谱已不在列表中，请刷新后重试。")?;
        library::DeleteTarget::checked(&self.catalog.library.root, entry)
    }

    pub(in crate::app) fn ask_recycle_sheet(&mut self, rel: &str) {
        match self.checked_delete_target(rel) {
            Ok(target) => {
                self.shell.dialog = Some(Dialog {
                    title: "删除乐谱".into(),
                    text: format!(
                    "将以下文件移到系统回收站？\n\n{rel}\n\n可以从回收站还原文件，再刷新乐谱库。"
                ),
                    yes_no: true,
                    action: Some(DialogAction::RecycleSheet(target)),
                })
            }
            Err(e) => self.show_msg("无法删除", &e),
        }
    }

    pub(in crate::app) fn recycle_library_sheet(
        &mut self,
        target: library::DeleteTarget,
        ctx: &egui::Context,
    ) {
        let rel = &target.rel;
        let result = self.checked_delete_target(rel).and_then(|now| {
            if now != target {
                return Err("乐谱已发生变化，请刷新后重新确认。".into());
            }
            win::recycle_sheet(&target.path)
        });
        if let Err(e) = result {
            self.show_msg("未移到回收站", &e);
            return;
        }
        // 丢弃删除前已经开始的扫描，防止旧结果重新选中已移除的谱。
        self.catalog.library_rx = None;
        self.catalog.library.scanning = false;
        self.catalog.rescan_after_scan = false;
        self.catalog.library_cache.remove(&target.path);
        if self.catalog.pending_select.as_deref() == Some(rel.as_str()) {
            self.catalog.pending_select = None;
        }
        let neighbor = self.catalog.library.forget(rel);
        self.save_pinned();
        if self.document.current_rel.as_deref() == Some(rel.as_str()) {
            self.clear_current_sheet();
            if let Some(next) = neighbor {
                self.open_sheet(&next, false);
            }
            self.save_last_opened();
        }
        self.request_rescan(ctx);
    }

    pub(in crate::app) fn save_last_opened(&mut self) {
        let _ = crate::services::preferences::save_changes(&self.preferences.ini_path, |ini| {
            ini.set(
                "library",
                "last",
                self.document.current_rel.as_deref().unwrap_or(""),
            );
        });
    }

    pub(in crate::app) fn save_pinned(&mut self) {
        let _ = crate::services::preferences::save_changes(&self.preferences.ini_path, |ini| {
            ini.set(
                "library",
                "pinned",
                &self.catalog.library.pinned_ini_value(),
            );
        });
    }

    pub(in crate::app) fn toggle_pin(&mut self, rel: &str) {
        self.catalog.library.toggle_pin(rel);
        self.save_pinned();
        logging::write(
            &format!(
                "{}乐谱：{}",
                if self.catalog.library.is_pinned(rel) {
                    "置顶"
                } else {
                    "取消置顶"
                },
                rel
            ),
            1,
        );
    }

    pub(in crate::app) fn open_library_folder(&self, sheet: Option<&Path>) {
        self.catalog
            .open_folder(sheet, |e| send_tray_msg(TrayMsg::FolderError(e)));
    }
}
