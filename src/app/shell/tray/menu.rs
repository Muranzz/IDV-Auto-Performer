//! 与主窗口共享主题和字体的独立托盘菜单。主窗口隐藏时仍独立响应输入。

use crate::app::design::{
    paint_icon_scaled, palette, title_font, truncate_galley, Icon, Palette, UiTheme,
};
#[cfg(test)]
use crate::app::design::{setup_fonts, setup_style};
use crate::app::shell::tray::{send_tray_msg, TrayMsg};
use crate::app::state::tray_window_item_label;
use crate::infra::windows as win;
use crate::meta;
use eframe::egui;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke};
use std::time::Duration;

use egui::{pos2, vec2, Key, TextureId, ViewportBuilder, ViewportCommand, ViewportId};
const WINDOW_TITLE: &str = "演奏助手 · 托盘菜单";
const CORNER: f32 = 13.;
const WIDTH: f32 = 288.;
const HEADER: f32 = 64.;
const SEPARATOR: f32 = 9.;
const ROW: f32 = 33.;
const GROUPS: [usize; 4] = [0, 2, 6, 9];
const ITEM_COUNT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum TrayAction {
    ToggleWindow,
    Setup,
    Play,
    Pause,
    Stop,
    Listen,
    Folder,
    GitHub,
    History,
    Exit,
    Dismiss,
}

#[derive(Clone, PartialEq)]
pub(in crate::app) struct TrayMenu {
    pub(in crate::app) status: &'static str,
    pub(in crate::app) sheet: String,
    pub(in crate::app) hidden: bool,
    pub(in crate::app) auto_playing: bool,
    pub(in crate::app) paused: bool,
    pub(in crate::app) listening: bool,
    pub(in crate::app) has_sheet: bool,
    pub(in crate::app) midi_available: bool,
    pub(in crate::app) theme: UiTheme,
}

pub(in crate::app) struct TrayPopup {
    frame: Rect,
    previous: Option<TrayMenu>,
}

fn placement(cursor: Pos2, work: Rect) -> Rect {
    let work = work.shrink(6.);
    let height = HEADER + GROUPS.len() as f32 * SEPARATOR + ITEM_COUNT as f32 * ROW + 7.;
    let size = vec2(WIDTH, height).min(work.size());
    let x = if cursor.x > work.center().x {
        cursor.x - size.x
    } else {
        cursor.x
    };
    let y = if cursor.y - size.y >= work.top() || cursor.y > work.center().y {
        cursor.y - size.y - 4.
    } else {
        cursor.y + 4.
    };
    Rect::from_min_size(pos2(x, y).max(work.min).min(work.max - size), size)
}

impl TrayPopup {
    pub(in crate::app) fn new(ctx: &egui::Context, cursor: Pos2) -> Self {
        // 托盘的坐标为物理像素，取点击所在屏幕的工作区，避开任务栏。
        let (bounds, dpi) = win::monitor_at(cursor.x as i32, cursor.y as i32);
        let scale = dpi
            .map(|dpi| dpi as f32 / 96. * ctx.zoom_factor())
            .unwrap_or_else(|| ctx.pixels_per_point());
        let work = if let Some([l, t, r, b]) = bounds {
            Rect::from_min_max(pos2(l as f32, t as f32), pos2(r as f32, b as f32))
        } else {
            Rect::from_min_size(
                Pos2::ZERO,
                ctx.input(|i| i.viewport().monitor_size.unwrap_or(i.screen_rect().size())) * scale,
            )
        };
        Self {
            frame: placement(cursor / scale, work / scale),
            previous: None,
        }
    }

    pub(in crate::app) fn show(
        &mut self,
        ctx: &egui::Context,
        menu: TrayMenu,
        icon: Option<TextureId>,
    ) {
        let id = ViewportId::from_hash_of("tray_menu");
        let builder = ViewportBuilder::default()
            .with_title(WINDOW_TITLE)
            .with_taskbar(false)
            .with_decorations(false)
            .with_transparent(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_active(true)
            .with_position(self.frame.min)
            .with_inner_size(self.frame.size());
        let changed = self.previous.as_ref() != Some(&menu);
        if changed {
            self.previous = Some(menu.clone());
        }
        ctx.show_viewport_deferred(id, builder, move |ctx, _| {
            // 原生窗口首帧绘制完成后才可见，届时再申请键盘焦点。
            match ctx.cumulative_pass_nr() {
                0 => {
                    win::round_popup(WINDOW_TITLE, CORNER, ctx.pixels_per_point());
                    ctx.request_repaint();
                }
                1 => ctx.send_viewport_cmd(ViewportCommand::Focus),
                _ => {}
            }
            let dismiss_outside = if !ctx.input(|i| i.focused) {
                // 系统未授予焦点时不会发出失焦事件，仍需响应菜单外的点击。
                ctx.request_repaint_after(Duration::from_millis(32));
                (win::is_key_down(1) || win::is_key_down(2))
                    && win::cursor_position().is_some_and(|(x, y)| {
                        ctx.input(|i| {
                            i.viewport().outer_rect.is_some_and(|rect| {
                                !rect.contains(pos2(x as f32, y as f32) / i.pixels_per_point())
                            })
                        })
                    })
            } else {
                false
            };
            let dismiss = ctx.input(|i| {
                i.viewport().close_requested()
                    || i.key_pressed(Key::Escape)
                    || i.events
                        .iter()
                        .any(|ev| matches!(ev, egui::Event::WindowFocused(false)))
            });
            // 收起前的最后一帧也要覆盖整个窗口，避免只提交黑色清屏缓冲。
            let clicked = egui::CentralPanel::default()
                .frame(egui::Frame::none())
                .show(ctx, |ui| menu.draw(ui, icon))
                .inner;
            let action = if dismiss || dismiss_outside {
                Some(TrayAction::Dismiss)
            } else {
                clicked
            };
            if let Some(action) = action {
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
                send_tray_msg(TrayMsg::Menu(action));
            }
        });
        if changed {
            ctx.request_repaint_of(id);
        }
    }
}

struct Item(TrayAction, &'static str, Icon, &'static str, bool);

impl TrayMenu {
    fn items(&self) -> [Item; ITEM_COUNT] {
        use TrayAction::*;
        [
            Item(
                ToggleWindow,
                tray_window_item_label(self.hidden),
                Icon::Grid,
                "",
                true,
            ),
            Item(Setup, "设置", Icon::Gear, "", true),
            Item(
                Play,
                "开始自动演奏",
                Icon::Play,
                "F9",
                self.has_sheet && !self.auto_playing,
            ),
            Item(
                Pause,
                if self.paused {
                    "继续演奏"
                } else {
                    "暂停演奏"
                },
                Icon::Play,
                "F10",
                self.auto_playing,
            ),
            Item(Stop, "停止演奏", Icon::Stop, "F8", self.auto_playing),
            Item(
                Listen,
                if self.listening {
                    "停止试听"
                } else {
                    "试听当前乐谱"
                },
                Icon::Sound,
                "",
                self.midi_available && !self.auto_playing && self.has_sheet,
            ),
            Item(Folder, "打开乐谱文件夹", Icon::Folder, "", true),
            Item(GitHub, "GitHub 仓库", Icon::Export, "", true),
            Item(History, "更新历史", Icon::Clock, "", true),
            Item(Exit, "退出程序", Icon::Exit, "", true),
        ]
    }

    fn header(&self, p: &egui::Painter, card: Rect, t: &Palette, icon: Option<TextureId>) {
        let left = card.left() + 16.;
        let right = card.right() - 15.;
        let top = card.top();
        if let Some(icon) = icon {
            p.image(
                icon,
                Rect::from_min_size(pos2(left, top + 16.), vec2(36., 36.)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let x = left + 46.;
        let (fg, bg) = if self.paused {
            (t.warn, t.warn_bg)
        } else if self.auto_playing || self.listening {
            (t.success, t.success_bg)
        } else {
            (t.muted, t.inset)
        };
        let pill = Rect::from_center_size(pos2(right - 28., top + 23.), vec2(56., 21.));
        p.rect_filled(pill, 10.5, bg);
        p.circle_filled(pill.left_center() + vec2(10., 0.), 2.7, fg);
        p.text(
            pill.center() + vec2(5., 0.),
            Align2::CENTER_CENTER,
            self.status,
            FontId::proportional(11.),
            fg,
        );
        let title = truncate_galley(
            p,
            meta::NAME_ZH,
            title_font(17.),
            t.text,
            pill.left() - x - 5.,
        );
        p.galley(pos2(x, top + 23. - title.size().y / 2.), title, t.text);
        let song = truncate_galley(
            p,
            &self.sheet,
            FontId::proportional(12.),
            t.muted,
            right - x,
        );
        p.galley(pos2(x, top + 45. - song.size().y / 2.), song, t.muted);
    }

    fn draw(&self, ui: &mut egui::Ui, icon: Option<TextureId>) -> Option<TrayAction> {
        let t = palette(self.theme);
        let card = ui.max_rect();
        let p = ui.painter().clone();
        p.rect_filled(card.expand(1.), 0., t.card);
        p.rect_stroke(card.shrink(0.5), CORNER, Stroke::new(1.0_f32, t.border));
        self.header(&p, card, &t, icon);
        let items = self.items();
        let row_h =
            (card.height() - HEADER - GROUPS.len() as f32 * SEPARATOR - 7.) / items.len() as f32;
        let mut y = card.top() + HEADER;
        let mut clicked = None;
        let row_id = |index| ui.id().with(("tray_item", index));
        // 在下一帧应用焦点，以免和 egui 自带的方向键导航叠加而跳过一行。
        let pending = ui.id().with("tray_pending_focus");
        if let Some(id) = ui.data_mut(|data| data.remove_temp::<usize>(pending)) {
            ui.memory_mut(|mem| mem.request_focus(row_id(id)));
        }
        if ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
            ui.memory_mut(|mem| {
                if let Some(id) = mem.focused() {
                    mem.surrender_focus(id);
                }
            });
        }
        let step = ui.input(|i| {
            if i.key_pressed(Key::ArrowDown) {
                1
            } else if i.key_pressed(Key::ArrowUp) {
                -1
            } else {
                0
            }
        });
        if step != 0 {
            let next = ui.memory(|mem| {
                let n = items.len() as i32;
                let start = (0..items.len())
                    .find(|&i| mem.has_focus(row_id(i)))
                    .map(|i| i as i32)
                    .unwrap_or(if step > 0 { -1 } else { 0 });
                (1..=n)
                    .map(|offset| (start + offset * step).rem_euclid(n) as usize)
                    .find(|&i| items[i].4)
            });
            if let Some(id) = next {
                ui.data_mut(|data| data.insert_temp(pending, id));
                ui.ctx().request_repaint();
            }
        }
        for (i, Item(action, label, glyph, shortcut, enabled)) in items.into_iter().enumerate() {
            if GROUPS.contains(&i) {
                p.hline(
                    card.left() + 16. ..=card.right() - 16.,
                    y + SEPARATOR * 0.5,
                    Stroke::new(1.0_f32, t.border_soft),
                );
                y += SEPARATOR;
            }
            let row =
                Rect::from_min_size(pos2(card.left() + 7., y), vec2(card.width() - 14., row_h));
            y += row_h;
            let resp = ui.interact(
                row,
                row_id(i),
                if enabled {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label)
            });
            let active = enabled
                && ui
                    .memory(|mem| mem.focused())
                    .map_or_else(|| resp.hovered(), |id| id == resp.id);
            if active {
                p.rect_filled(
                    row.shrink2(vec2(0., 1.)),
                    7.,
                    if resp.is_pointer_button_down_on() {
                        t.accent_soft_border
                    } else {
                        t.accent_soft
                    },
                );
            }
            if enabled && resp.clicked() {
                clicked = Some(action);
            }
            let accent = if t.is_dark {
                t.accent_hover
            } else {
                t.accent_deep
            };
            let fg = if !enabled {
                t.disabled_fg.lerp_to_gamma(t.muted, 0.35)
            } else if active || action == TrayAction::Exit {
                accent
            } else {
                t.body
            };
            let c = row.left_center() + vec2(19., 0.);
            let tint = if enabled && action == TrayAction::Play {
                t.accent
            } else {
                fg
            };
            if action == TrayAction::Pause && !self.paused {
                for dx in [-3.2, 3.2] {
                    p.rect_filled(
                        Rect::from_center_size(c + vec2(dx, 0.), vec2(3.2, 12.)),
                        1.,
                        fg,
                    );
                }
            } else if action == TrayAction::GitHub {
                let stroke = Stroke::new(1.5_f32, fg);
                for offset in [vec2(-4., -5.), vec2(5., -5.), vec2(-4., 6.)] {
                    p.circle_stroke(c + offset, 2., stroke);
                }
                p.line_segment([c + vec2(-4., -3.), c + vec2(-4., 4.)], stroke);
                p.add(egui::Shape::line(
                    vec![
                        c + vec2(5., -3.),
                        c + vec2(5., -1.),
                        c + vec2(3., 1.),
                        c + vec2(-4., 1.),
                    ],
                    stroke,
                ));
            } else if action == TrayAction::ToggleWindow {
                p.rect_stroke(
                    Rect::from_center_size(c, vec2(15., 12.)),
                    2.,
                    Stroke::new(1.5_f32, fg),
                );
                p.line_segment(
                    [c + vec2(-7., -2.), c + vec2(7., -2.)],
                    Stroke::new(1.5_f32, fg),
                );
            } else {
                paint_icon_scaled(&p, glyph, c, 0.78, tint);
            }
            p.text(
                row.left_center() + vec2(39., 0.),
                Align2::LEFT_CENTER,
                label,
                FontId::proportional(14.),
                fg,
            );
            if !shortcut.is_empty() {
                let key =
                    Rect::from_center_size(row.right_center() - vec2(27., 0.), vec2(32., 19.));
                p.rect_filled(key, 5., t.kbd_bg);
                p.rect_stroke(key, 5., Stroke::new(1.0_f32, t.kbd_border));
                p.text(
                    key.center(),
                    Align2::CENTER_CENTER,
                    shortcut,
                    FontId::proportional(11.),
                    if enabled { t.kbd_fg } else { fg },
                );
            } else if action == TrayAction::Exit {
                p.text(
                    row.right_center() - vec2(11., 0.),
                    Align2::RIGHT_CENTER,
                    format!("v{}", meta::VERSION),
                    FontId::proportional(11.5),
                    t.muted,
                );
            }
        }
        clicked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn idle(theme: UiTheme) -> TrayMenu {
        TrayMenu {
            status: "待机",
            sheet: "未选择乐谱".into(),
            hidden: true,
            auto_playing: false,
            paused: false,
            listening: false,
            has_sheet: false,
            midi_available: true,
            theme,
        }
    }

    #[test]
    fn anchors_to_work_area_on_either_display() {
        for work in [
            Rect::from_min_max(pos2(-1440., -100.), pos2(0., 760.)),
            Rect::from_min_max(pos2(0., 40.), pos2(1024., 768.)),
            Rect::from_min_max(pos2(0., 0.), pos2(640., 420.)),
        ] {
            for cursor in [
                work.min,
                work.max,
                work.left_bottom(),
                work.right_top(),
                work.center(),
            ] {
                assert!(work.contains_rect(placement(cursor, work)));
            }
        }
    }

    #[test]
    fn tray_controls_follow_playback() {
        let mut menu = idle(UiTheme::WarmPaper);
        assert!(menu.items()[2..6].iter().all(|row| !row.4));
        menu.has_sheet = true;
        menu.listening = true;
        assert_eq!(menu.items()[5].1, "停止试听");
        menu.listening = false;
        menu.auto_playing = true;
        menu.paused = true;
        let rows = menu.items();
        assert_eq!(rows[3].1, "继续演奏");
        assert!(rows[3].4 && rows[4].4 && !rows[2].4 && !rows[5].4);
    }

    #[test]
    fn full_title_and_keyboard_navigation_in_both_themes() {
        for theme in [UiTheme::WarmPaper, UiTheme::ManorDark] {
            let ctx = egui::Context::default();
            setup_style(&ctx, theme);
            setup_fonts(&ctx);
            let mut menu = idle(theme);
            menu.sheet = "测试很长的曲名".repeat(6);
            let screen = Rect::from_min_size(
                Pos2::ZERO,
                placement(
                    Pos2::ZERO,
                    Rect::from_min_size(Pos2::ZERO, vec2(1024., 720.)),
                )
                .size(),
            );
            let frame = |events| {
                let mut action = None;
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::none())
                            .show(ctx, |ui| action = menu.draw(ui, None));
                    },
                );
                (action, out.shapes)
            };
            let (_, shapes) = frame(vec![]);
            assert!(
                shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                if r.fill == palette(theme).card && r.rect.contains_rect(screen))),
                "菜单的实色背景必须覆盖完整窗口"
            );
            assert!(shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text()==meta::NAME_ZH)
            ));
            let press = |key| {
                let event = |pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                };
                let action = frame(vec![event(true)]).0;
                frame(vec![event(false)]);
                action
            };
            press(Key::ArrowDown);
            assert_eq!(press(Key::Enter), Some(TrayAction::ToggleWindow));
            press(Key::ArrowDown);
            press(Key::ArrowDown);
            assert_eq!(press(Key::Enter), Some(TrayAction::Folder));
        }
    }
}
