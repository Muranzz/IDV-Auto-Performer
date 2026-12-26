use crate::app::shell::tray::menu::{TrayAction, TrayPopup};
use crate::app::shell::tray::{open_history, TrayMsg};
use crate::app::state::{AssistantApp, Dialog, DialogAction, UpdateStatus};
use crate::infra::windows::hotkeys::Hotkey;
use crate::infra::{logging, windows as win};
use crate::meta;
use crate::services::document::SheetMode;
use crate::services::update;
use crate::services::update::UpdateEvent;
use eframe::egui;
use std::sync::atomic::Ordering;

impl AssistantApp {
    pub(in crate::app) fn shutdown(&mut self) {
        if self.document.dirty && self.document.sheet_mode == SheetMode::Normal {
            self.save_current_sheet();
        }
        self.playback.player.stop();
        self.playback.midi.stop();
        let save_result =
            crate::services::preferences::save_changes(&self.preferences.ini_path, |ini| {
                ini.set("update", "inst", &self.playback.instrument.to_string());
                ini.set("update", "ver", meta::VERSION);
                ini.set(
                    "library",
                    "last",
                    self.document.current_rel.as_deref().unwrap_or(""),
                );
            });
        if let Err(e) = &save_result {
            logging::write(&format!("退出时保存 setting.ini 失败：{e}"), 0);
        }
        self.shell.hotkey_stop.store(true, Ordering::SeqCst);
        logging::flush();
        if let Err(e) = save_result {
            win::message_box_error(
                "设置保存失败",
                &format!("退出时无法保存 setting.ini：{e}\n请检查程序目录写入权限或磁盘空间。"),
            );
        }
    }

    // ------------------------------------------------------------------
    // Event pumping
    // ------------------------------------------------------------------

    /// Non-blocking drain of every background channel: global hotkeys, tray
    /// clicks/menu commands, update notifications and library scan results.
    /// Runs once at the top of each frame before the UI is drawn.
    pub(in crate::app) fn poll_channels(&mut self, ctx: &egui::Context) {
        while let Ok(hk) = self.shell.hotkey_rx.try_recv() {
            match hk {
                Hotkey::Stop => self.playback.stop(),
                Hotkey::Play => self.do_hotkey_play(),
                Hotkey::PauseToggle => self.playback.toggle_pause(),
            }
        }
        while let Ok(ev) = self.shell.tray_evt_rx.try_recv() {
            if let Some(tray) = &mut self.shell.tray {
                tray.popup = None;
            }
            match ev {
                TrayMsg::OpenMenu(cursor) => {
                    if let Some(tray) = &mut self.shell.tray {
                        tray.popup = Some(TrayPopup::new(ctx, cursor));
                    }
                }
                TrayMsg::ShowWindow => self.show_window(ctx),
                TrayMsg::FolderError(error) => {
                    if self.shell.hidden_to_tray {
                        self.show_window(ctx);
                    }
                    self.show_msg("无法打开文件夹", &error);
                }
                TrayMsg::Menu(action) => match action {
                    // One dynamic item: hide while shown, show while hidden.
                    TrayAction::ToggleWindow => {
                        if self.shell.hidden_to_tray {
                            self.show_window(ctx);
                        } else {
                            self.hide_to_tray(ctx);
                        }
                    }
                    TrayAction::Setup => {
                        self.show_window(ctx);
                        self.open_setup();
                    }
                    TrayAction::Play => {
                        self.do_hotkey_play();
                        // Errors (no game / not admin / self-focused) are shown in
                        // the main window dialog, so surface the window for them.
                        if self.shell.dialog.is_some() {
                            self.show_window(ctx);
                        }
                    }
                    TrayAction::Pause => self.playback.toggle_pause(),
                    TrayAction::Stop => self.playback.stop(),
                    TrayAction::Listen => {
                        self.btn_listen_clicked();
                        if self.shell.dialog.is_some() {
                            self.show_window(ctx);
                        }
                    }
                    TrayAction::Folder => self.open_library_folder(None),
                    TrayAction::GitHub => win::open_url(meta::GITHUB_PAGE),
                    TrayAction::History => open_history(),
                    TrayAction::Exit => {
                        self.shell.quitting = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    TrayAction::Dismiss => {}
                },
            }
        }
        // 已有对话框关闭后再处理更新通知，避免覆盖待确认的操作。
        if self.shell.dialog.is_none() {
            self.poll_update();
        }
        if self.playback.preview_active && !self.playback.midi.is_playing() {
            self.playback.preview_active = false;
            self.playback
                .reset_cursor_after_natural_finish(&self.document.parsed);
        }
        if self.playback.auto_active && !self.playback.player.is_playing() {
            self.playback.auto_active = false;
            self.playback
                .reset_cursor_after_natural_finish(&self.document.parsed);
        }
        if self.shell.dialog.is_none() {
            self.poll_log_error();
        }
    }

    fn poll_log_error(&mut self) {
        if let Some(err) = logging::take_error() {
            self.show_msg(
                "日志写入失败",
                &format!(
                    "无法写入 idv_assistant.log：{err}\n\n日志记录可能不完整，请检查程序目录的写入权限或磁盘空间。"
                ),
            );
        }
    }

    fn poll_update(&mut self) {
        if let Ok(ev) = self.shell.update_rx.try_recv() {
            match ev {
                UpdateEvent::Available { version, source } => {
                    self.shell.update_status = UpdateStatus::Available;
                    self.shell.dialog = Some(Dialog {
                        title: "发现新版本".to_string(),
                        text: format!(
                            "检测到新版本 {version}，是否立即下载？\n\n下载将在后台进行，完成后会提示重启安装。"
                        ),
                        yes_no: true,
                        action: Some(DialogAction::DownloadUpdate { source }),
                    });
                }
                UpdateEvent::UpToDate => {
                    self.shell.update_status = UpdateStatus::UpToDate;
                    update::mark_checked(&self.preferences.ini_path);
                }
                UpdateEvent::Failed => {
                    self.shell.update_status = UpdateStatus::Failed;
                    logging::write("检查更新失败", 0);
                }
                UpdateEvent::DownloadReady => {
                    self.shell.update_status = UpdateStatus::Ready;
                    self.shell.dialog = Some(Dialog {
                        title: "更新完成".to_string(),
                        text:
                            "更新包已下载完成。\n点击「立即重启」后，软件将自动完成替换并重新启动。"
                                .to_string(),
                        yes_no: false,
                        action: Some(DialogAction::RestartUpdater),
                    });
                }
                UpdateEvent::DownloadFailed(e) => {
                    self.shell.update_status = UpdateStatus::Available;
                    self.show_msg("更新失败", &format!("更新失败：{e}"));
                }
            }
        }
    }
}
