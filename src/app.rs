//! egui front-end: main window, setup modal, message dialogs, tray & hotkeys.
//!
//! The layout keeps the original 500x782 frameless always-on-top window, but
//! the visuals are a clean card-based design (soft gradient background, rounded
//! cards, filled / outlined buttons with vector icons) and all labels, buttons,
//! options, messages and dialogs are in Simplified Chinese.

mod actions;
mod dms_export;
mod follow_grid;
mod midi_ui;
#[allow(dead_code)]
mod practice_ui;
mod stage_ui;
mod state;
mod theme;
mod tray;
#[allow(dead_code)]
mod ui_main;
mod ui_modals;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;

use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Rounding, Sense, Stroke};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::encrypt;
use crate::hotkeys::{self, Hotkey};
use crate::library::{self, CachedMeta, LibraryView, SeedSheet, SheetMeta};
use crate::logging;
use crate::meta;
use crate::midi::NotePlayer;
use crate::player::{self, IdvPlayer, PlayOptions, StartError};
use crate::practice::{self, SPEED_PRESETS};
use crate::settings::{IniFile, Settings};
use crate::sheet::{midi_data, parse_sheet, ParsedSheet};
use crate::sheet_io;
use crate::update::{self, UpdateEvent, UpdateSource};
use crate::win;

#[allow(unused_imports)]
use self::midi_ui::*;
#[allow(unused_imports)]
use self::practice_ui::*;
pub use self::state::AssistantApp;
#[allow(unused_imports)]
use self::state::*;
#[allow(unused_imports)]
use self::theme::*;
pub use self::tray::request_show_window;
#[allow(unused_imports)]
use self::tray::*;

impl eframe::App for AssistantApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Remember our HWND once the window exists so tray events / the wake
        // thread can post WM_PAINT to us while hidden.
        if MAIN_HWND.load(Ordering::Relaxed) == 0 {
            if let Some(hwnd) = win::find_own_main_window() {
                MAIN_HWND.store(hwnd, Ordering::SeqCst);
            }
        }
        // Reconcile the hidden flag with real window visibility. If something
        // outside `show_window` surfaced the window (e.g. a second launch's
        // fallback path or the Windows shell), the tray item must switch back
        // to "隐藏到托盘" instead of offering "显示主窗口".
        if self.hidden_to_tray {
            let hwnd = MAIN_HWND.load(Ordering::SeqCst);
            if hwnd != 0 && unsafe { win::IsWindowVisible(hwnd) != 0 } {
                self.hidden_to_tray = false;
                HIDDEN_TO_TRAY.store(false, Ordering::SeqCst);
            }
        }
        // Alt+F4 / taskbar close: follow the saved close preference ("最小化到
        // 托盘" hides, "直接退出" quits). Tray "退出" and an updater restart set
        // `quitting` first and always bypass the preference.
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            match close_action(self.tray.is_some(), self.settings.close_to_tray) {
                CloseAction::HideToTray => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                    self.hide_to_tray(ctx);
                }
                CloseAction::Exit => {
                    self.quitting = true;
                }
            }
        }
        self.poll_channels(ctx);
        self.handle_dropped_files(ctx);
        self.poll_library(ctx);

        // Refresh the folder when the window regains focus (the user may have
        // added or edited sheets in Explorer).
        let focused = ctx.input(|i| i.viewport().focused.unwrap_or(true));
        if focused && !self.was_focused {
            self.request_rescan(ctx);
        }
        self.was_focused = focused;

        // 弹窗内的保存快捷键不能同时写入正在编辑的乐谱。
        let blocked = self.dialog.is_some()
            || self.setup_open
            || self.midi_form.open
            || self.dms_export.is_some();
        if !blocked
            && self.sheet_mode == SheetMode::Normal
            && self.current_path.is_some()
            && self.dirty
            && ctx.input(|i| i.key_pressed(egui::Key::S) && i.modifiers.command)
            && self.save_current_sheet()
        {
            self.request_rescan(ctx);
        }

        let origin = ctx.screen_rect().min;
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::same(WIN_SHADOW_PAD)),
            )
            .show(ctx, |ui| {
                // Soft drop shadow painted behind the rounded window body.
                // The surrounding margin is transparent (see `clear_color`),
                // so the shadow composites over the desktop.
                let body = ui.max_rect();
                let shadow = egui::epaint::Shadow {
                    offset: egui::vec2(0.0, WIN_SHADOW_OFFSET_Y),
                    blur: WIN_SHADOW_BLUR,
                    spread: 0.0,
                    color: Color32::from_black_alpha(80),
                };
                ui.painter()
                    .add(shadow.as_shape(body, Rounding::same(WIN_RADIUS)));
                self.ui_stage_main(ui, origin, blocked);
            });

        self.ui_setup(ctx);
        self.ui_midi_import(ctx);
        self.ui_dms_export(ctx);
        self.ui_dialog(ctx);
        self.sync_tray();

        // While hidden, never ask eframe to repaint: winit uses
        // RedrawWindow(RDW_INTERNALPAINT) on Windows, which a hidden window
        // never turns into WM_PAINT, so eframe's timer would spin at 100% CPU
        // without ever calling update(). Tray events and the wake thread post
        // WM_PAINT explicitly instead.
        if !self.hidden_to_tray {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // Fully transparent framebuffer: the rounded body + shadow are painted
        // by egui, and the margin around them shows the desktop behind.
        [0.0, 0.0, 0.0, 0.0]
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

/// Build the startup sample sheet (version log + video links + demo tune),
/// ported from `Gui.ahk`.
fn build_sample_sheet() -> String {
    let changes = include_str!("../assets/changes.md");
    let mut changelog = String::new();
    let mut flag = 0;
    for line in changes.lines() {
        if line.starts_with("## ") || line == "##" {
            flag += 1;
        } else if flag == 1 {
            if !changelog.is_empty() {
                changelog.push('\n');
            }
            changelog.push_str(line);
        }
        if flag > 1 {
            break;
        }
    }

    let template = r#"
Videos(EN)::
v0.99 Publish: https://youtu.be/11E3XElFfIg

相关视频(CN)::
0.99版本发布视频: https://www.bilibili.com/video/BV1Sr4y1Q7AZ/
0.4版本更新视频: https://www.bilibili.com/video/BV1tA411g7XM/
首发视频: https://www.bilibili.com/video/BV1564y1Q7Uq/
编谱教程01: https://www.bilibili.com/video/BV1pX4y1G76r/


Discord(EN): https://discord.gg/5PCebykNaC
官方社群(CN): https://kook.top/VXCE5O

更多谱面尽在官方社群哦

===============

1=C
bpm=96
-6#------- ~2------- ~4------- ~+5. ~+6. ~++2. +6/ +6---- 0
-6------- ~1------- ~3------- ~5------- ~+4. ~+5. ~++1. +5/ +5---- 0
"#;

    format!(
        "\nv{} update log:\n{}\n{}",
        meta::VERSION,
        changelog,
        template
    )
}

pub fn run() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            // Outer size includes the transparent shadow margin around the
            // rounded window body, so the layout area stays WIN_W × WIN_H.
            .with_inner_size([WIN_W + WIN_SHADOW_PAD * 2.0, WIN_H + WIN_SHADOW_PAD * 2.0])
            .with_min_inner_size([
                MIN_WIN_W + WIN_SHADOW_PAD * 2.0,
                MIN_WIN_H + WIN_SHADOW_PAD * 2.0,
            ])
            .with_decorations(false)
            // Transparent framebuffer + painted rounded body and shadow.
            .with_transparent(true)
            // Not always-on-top by default: the title-bar "置顶" button toggles it.
            .with_resizable(true)
            .with_title(meta::NAME_ZH)
            .with_icon(load_window_icon().unwrap_or_default()),
        ..Default::default()
    };
    eframe::run_native(
        meta::NAME_ZH,
        options,
        Box::new(|cc| Ok(Box::new(AssistantApp::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icon_uses_new_artwork_resized_to_32px() {
        let (rgba, w, h) = load_tray_rgba().expect("tray icon should decode from icon.png");
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        let opaque = rgba.chunks_exact(4).filter(|p| p[3] > 200).count();
        // The rounded-square badge covers most of the 32x32 canvas.
        assert!(opaque > 500, "opaque pixels: {opaque}");
    }

    #[test]
    fn close_action_hides_only_when_tray_exists_and_preference_is_tray() {
        assert_eq!(close_action(true, true), CloseAction::HideToTray);
        assert_eq!(close_action(true, false), CloseAction::Exit);
        // No tray icon: nowhere to hide, so closing must exit.
        assert_eq!(close_action(false, true), CloseAction::Exit);
        assert_eq!(close_action(false, false), CloseAction::Exit);
    }

    #[test]
    fn tray_window_item_label_tracks_visibility() {
        assert_eq!(tray_window_item_label(true), "显示主窗口");
        assert_eq!(tray_window_item_label(false), "隐藏到托盘");
    }
}
