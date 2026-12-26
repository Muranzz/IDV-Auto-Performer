use crate::app::design::{
    draw_button, draw_window_button_themed, lerp_color, paint_gradient_rounded, palette,
    t_accent_outline, t_soft, title_font, Icon, TOPBAR_H, WIN_RADIUS, WIN_SHADOW_PAD,
};
use crate::app::state::{close_action, AssistantApp, CloseAction};
use crate::meta;
use crate::services::playback::player;
use eframe::egui;
use egui::{Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

impl AssistantApp {
    pub(in crate::app) fn ui_stage_topbar(&mut self, ui: &mut egui::Ui, blocked: bool) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let icon_id = self.shell.icon_tex.as_ref().map(|t| t.id());
        let t = palette(self.preferences.ui_theme);
        let p = ui.painter().clone();

        paint_gradient_rounded(&p, screen, WIN_RADIUS, t.bg_top, t.bg_bot);

        let game_running = player::find_game_window().is_some();

        // ==================================================================
        // Top bar (52 px)
        // ==================================================================
        let top_rect = rect(0.0, 0.0, w, TOPBAR_H);
        p.rect_filled(
            top_rect,
            Rounding {
                nw: WIN_RADIUS,
                ne: WIN_RADIUS,
                sw: 0.0,
                se: 0.0,
            },
            t.topbar,
        );
        p.line_segment(
            [
                egui::pos2(top_rect.left(), top_rect.bottom()),
                egui::pos2(top_rect.right(), top_rect.bottom()),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        if let Some(id) = icon_id {
            p.image(
                id,
                rect(16.0, 12.0, 28.0, 28.0),
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        let name_x = sx + (if icon_id.is_some() { 52.0 } else { 18.0 });
        let name_galley = p.layout_no_wrap(meta::NAME_ZH.to_string(), title_font(22.), t.text);
        p.galley(
            egui::pos2(name_x, sy + TOPBAR_H / 2.0 - name_galley.size().y / 2.0),
            name_galley.clone(),
            t.text,
        );
        let ver_x = name_x + name_galley.size().x + 9.0;
        let ver_txt = format!("v{}", meta::VERSION);
        let ver_g = p.layout_no_wrap(ver_txt, FontId::new(10.0, mono.clone()), t.muted);
        let ver_rect = Rect::from_min_size(
            egui::pos2(ver_x, sy + 17.0),
            egui::vec2(ver_g.size().x + 12.0, 18.0),
        );
        p.rect_filled(ver_rect, Rounding::same(5.0), t.surface);
        p.rect_stroke(
            ver_rect,
            Rounding::same(5.0),
            Stroke::new(1.0_f32, t.border_soft),
        );
        p.galley(
            egui::pos2(
                ver_rect.center().x - ver_g.size().x / 2.0,
                ver_rect.center().y - ver_g.size().y / 2.0,
            ),
            ver_g,
            t.muted,
        );
        let mut brand_right = ver_rect.right();

        // Design's gold layout tag after the version chip: `36 键 · 提线木偶剧场`.
        let layout_tag = "36 键 · 提线木偶剧场";
        let lg_tag = p.layout_no_wrap(
            layout_tag.to_string(),
            FontId::new(10.5, prop.clone()),
            t.gold,
        );
        let tag_x = ver_rect.right() + 19.0;
        if w >= 980.0 {
            p.line_segment(
                [
                    egui::pos2(ver_rect.right() + 9.0, sy + 19.0),
                    egui::pos2(ver_rect.right() + 9.0, sy + 33.0),
                ],
                Stroke::new(1.0_f32, t.border_soft),
            );
            p.galley(
                egui::pos2(tag_x, sy + TOPBAR_H / 2.0 - lg_tag.size().y / 2.0),
                lg_tag.clone(),
                t.gold,
            );
            brand_right = tag_x + lg_tag.size().x;
        }

        // Window close / minimize at the far right.
        let close_rect = Rect::from_center_size(
            egui::pos2(sx + w - 26.0, sy + TOPBAR_H / 2.0),
            egui::vec2(26.0, 26.0),
        );
        let min_rect = close_rect.translate(egui::vec2(-28.0, 0.0));
        let mut win_close = false;
        let mut win_min = false;
        if draw_window_button_themed(ui, close_rect, "win_close", true, &t).clicked() && !blocked {
            win_close = true;
        }
        if draw_window_button_themed(ui, min_rect, "win_min", false, &t).clicked() && !blocked {
            win_min = true;
        }

        let set_w = if w >= 980.0 { 74.0 } else { 64.0 };
        let set_rect = Rect::from_min_size(
            egui::pos2(min_rect.left() - 8.0 - set_w, sy + 12.0),
            egui::vec2(set_w, 28.0),
        );
        let pin_w = 68.;
        let pin_rect = Rect::from_min_size(
            egui::pos2(set_rect.left() - 6.0 - pin_w, sy + 12.0),
            egui::vec2(pin_w, 28.0),
        );
        let mut settings_clicked = false;
        let mut pin_toggle = false;

        if draw_button(
            ui,
            egui::Id::new("open_setup"),
            set_rect,
            "设置",
            Some(Icon::Gear),
            t_soft(&t),
            !blocked,
            12.0,
            8.0,
        )
        .clicked()
        {
            settings_clicked = true;
        }

        let pin_style = if self.shell.always_on_top {
            t_accent_outline(&t)
        } else {
            t_soft(&t)
        };
        if draw_button(
            ui,
            egui::Id::new("toggle_pin"),
            pin_rect,
            "置顶",
            Some(Icon::Pin),
            pin_style,
            !blocked,
            11.5,
            8.0,
        )
        .on_hover_text(if self.shell.always_on_top {
            "窗口已置顶，点击取消置顶"
        } else {
            "窗口置顶：保持在其他窗口之上"
        })
        .clicked()
        {
            pin_toggle = true;
        }

        // Neutral game-connection pill (amber when absent — editing & MIDI
        // preview still work without the game running). Theme switching lives
        // exclusively in the Settings modal (no topbar shortcut).
        let mut right_cluster_left = pin_rect.left();
        {
            let (mode_txt, mode_bg, mode_bd, mode_fg) = if game_running {
                ("游戏已连接", t.success_bg, t.success_border, t.success)
            } else {
                ("未连接游戏", t.warn_bg, t.warn_border, t.warn)
            };
            let mg = p.layout_no_wrap(
                mode_txt.to_string(),
                FontId::new(10.5, prop.clone()),
                mode_fg,
            );
            let mode_w = mg.size().x + 30.0;
            let mode_rect = Rect::from_min_size(
                egui::pos2(pin_rect.left() - 8.0 - mode_w, sy + 13.0),
                egui::vec2(mode_w, 26.0),
            );
            if mode_rect.left() >= brand_right + 12.0 {
                ui.interact(mode_rect, egui::Id::new("game_status"), Sense::hover())
                    .on_hover_text(if game_running {
                        "已检测到第五人格游戏窗口，可使用全局快捷键与自动演奏"
                    } else {
                        "未检测到第五人格窗口：仍可正常编辑乐谱、试听 MIDI 与练习；自动演奏请打开游戏后使用 F9"
                    });
                p.rect_filled(mode_rect, Rounding::same(6.0), mode_bg);
                p.rect_stroke(
                    mode_rect,
                    Rounding::same(6.0),
                    Stroke::new(1.0_f32, mode_bd),
                );
                p.circle_filled(
                    egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
                    5.0,
                    lerp_color(mode_bg, mode_fg, 0.22),
                );
                p.circle_filled(
                    egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
                    2.8,
                    mode_fg,
                );
                p.galley(
                    egui::pos2(
                        mode_rect.left() + 19.0,
                        mode_rect.center().y - mg.size().y / 2.0,
                    ),
                    mg,
                    mode_fg,
                );
                right_cluster_left = mode_rect.left();
            }
        }

        let library_button = Rect::from_min_size(
            egui::pos2(right_cluster_left - 102., sy + 12.),
            egui::vec2(94., 28.),
        );
        if draw_button(
            ui,
            ui.id().with("toggle_library"),
            library_button,
            if self.catalog.library_collapsed {
                "显示乐谱库"
            } else {
                "收起乐谱库"
            },
            None,
            t_soft(&t),
            !blocked,
            12.,
            8.,
        )
        .on_hover_text("切换左栏，Ctrl+F 可随时展开并搜索")
        .clicked()
        {
            self.catalog.library_collapsed = !self.catalog.library_collapsed;
            self.follow.follow_last_row = None;
        }
        if !blocked && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F)) {
            self.catalog.library_collapsed = false;
        }
        right_cluster_left = library_button.left();
        // Design's vertical separator before the window minimize/close controls.
        p.line_segment(
            [
                egui::pos2(min_rect.left() - 4.0, sy + TOPBAR_H / 2.0 - 8.0),
                egui::pos2(min_rect.left() - 4.0, sy + TOPBAR_H / 2.0 + 8.0),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        // Drag region (brand area + space before game pill) and window resize.
        let drag_right = (right_cluster_left - 10.0).max(brand_right + 6.0);
        let drag_rect = Rect::from_min_max(
            egui::pos2(sx + 4.0, sy),
            egui::pos2(drag_right, sy + TOPBAR_H),
        );
        if ui
            .interact(
                drag_rect,
                egui::Id::new("title_drag"),
                Sense::click_and_drag(),
            )
            .drag_started()
            && !blocked
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        let outer = screen.expand(WIN_SHADOW_PAD);
        let resize_border = WIN_SHADOW_PAD + 4.0;
        let corner = WIN_RADIUS + WIN_SHADOW_PAD;
        let resize_rects = [
            (
                "resize_n",
                Rect::from_min_size(
                    egui::pos2(outer.left() + corner, outer.top()),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::North,
                egui::CursorIcon::ResizeNorth,
            ),
            (
                "resize_s",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.bottom() - resize_border),
                    egui::vec2(outer.width() - corner * 2.0, resize_border),
                ),
                egui::ResizeDirection::South,
                egui::CursorIcon::ResizeSouth,
            ),
            (
                "resize_w",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::West,
                egui::CursorIcon::ResizeWest,
            ),
            (
                "resize_e",
                Rect::from_min_size(
                    egui::pos2(outer.right() - resize_border, outer.top() + corner),
                    egui::vec2(resize_border, outer.height() - corner * 2.0),
                ),
                egui::ResizeDirection::East,
                egui::CursorIcon::ResizeEast,
            ),
            (
                "resize_nw",
                Rect::from_min_size(outer.min, egui::vec2(corner, corner)),
                egui::ResizeDirection::NorthWest,
                egui::CursorIcon::ResizeNorthWest,
            ),
            (
                "resize_ne",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.top()),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::NorthEast,
                egui::CursorIcon::ResizeNorthEast,
            ),
            (
                "resize_sw",
                Rect::from_min_size(
                    egui::pos2(outer.left(), outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthWest,
                egui::CursorIcon::ResizeSouthWest,
            ),
            (
                "resize_se",
                Rect::from_min_size(
                    egui::pos2(outer.right() - corner, outer.bottom() - corner),
                    egui::vec2(corner, corner),
                ),
                egui::ResizeDirection::SouthEast,
                egui::CursorIcon::ResizeSouthEast,
            ),
        ];
        for (id, rrect, direction, cursor) in resize_rects {
            let resp = ui
                .interact(rrect, egui::Id::new(id), Sense::click_and_drag())
                .on_hover_cursor(cursor);
            if resp.drag_started() && !blocked {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }

        if pin_toggle {
            self.shell.always_on_top = !self.shell.always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                if self.shell.always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                },
            ));
        }
        if settings_clicked {
            self.open_setup();
        }
        if win_min {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if win_close {
            match close_action(
                self.shell.tray.is_some(),
                self.preferences.settings.close_to_tray,
            ) {
                CloseAction::HideToTray => self.hide_to_tray(&ctx),
                CloseAction::Exit => {
                    self.shell.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
