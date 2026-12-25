//! Main window layout and custom-painted panels (title bar, library sidebar,
//! overview card, score editor/preview, status bar).

use super::*;

impl AssistantApp {
    // ------------------------------------------------------------------
    // Main window
    // ------------------------------------------------------------------

    pub(super) fn mode_description(&self) -> String {
        "第五人格 · 36 键（21 白键 + 15 黑键）".to_string()
    }

    pub(super) fn ui_main(&mut self, ui: &mut egui::Ui, _origin: Pos2, blocked: bool) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let sx = screen.min.x;
        let sy = screen.min.y;
        let w = screen.width();
        let h = screen.height();
        let rect = |x: f32, y: f32, ww: f32, hh: f32| {
            Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh))
        };
        let prop = FontFamily::Proportional;
        let icon_id = self.icon_tex.as_ref().map(|t| t.id());

        let p = ui.painter().clone();
        // Rounded window body with a soft vertical gradient.
        paint_gradient_rounded(&p, screen, WIN_RADIUS, BG_TOP, BG_BOTTOM);
        // Soft ambient colour blobs for a little depth on the gradient. They
        // stay clear of the rounded corners so the transparent margin keeps
        // the window silhouette clean.
        p.circle_filled(
            egui::pos2(sx + w - 95.0, sy + 95.0),
            84.0,
            Color32::from_rgba_unmultiplied(226, 92, 126, 14),
        );
        p.circle_filled(
            egui::pos2(sx + SIDEBAR_W * 0.5, sy + h - 150.0),
            118.0,
            Color32::from_rgba_unmultiplied(43, 166, 160, 12),
        );

        // ==================================================================
        // Top bar (52 px)
        // ==================================================================
        let top_rect = rect(0.0, 0.0, w, TOPBAR_H);
        let top_rounding = Rounding {
            nw: WIN_RADIUS,
            ne: WIN_RADIUS,
            sw: 0.0,
            se: 0.0,
        };
        p.rect_filled(
            top_rect,
            top_rounding,
            Color32::from_rgba_unmultiplied(255, 255, 255, 214),
        );
        p.line_segment(
            [
                egui::pos2(top_rect.left(), top_rect.bottom()),
                egui::pos2(top_rect.right(), top_rect.bottom()),
            ],
            Stroke::new(1.0_f32, rgb(0xE3, 0xE8, 0xEF)),
        );

        let name_x;
        if let Some(id) = icon_id {
            let icon_rect = rect(16.0, 12.0, 28.0, 28.0);
            p.image(
                id,
                icon_rect,
                Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            name_x = sx + 52.0;
        } else {
            p.rect_filled(rect(18.0, 15.0, 4.0, 22.0), Rounding::same(2.0), ACCENT);
            name_x = sx + 30.0;
        }
        let name_galley = p.layout_no_wrap(
            meta::NAME_ZH.to_string(),
            FontId::new(19.0, FontFamily::Proportional),
            TEXT_DARK,
        );
        p.galley(
            egui::pos2(name_x, sy + TOPBAR_H / 2.0 - name_galley.size().y / 2.0),
            name_galley.clone(),
            TEXT_DARK,
        );
        let ver_rect = Rect::from_min_size(
            egui::pos2(name_x + name_galley.size().x + 10.0, sy + 17.0),
            egui::vec2(46.0, 19.0),
        );
        p.rect_filled(
            ver_rect,
            Rounding::same(9.5),
            Color32::from_white_alpha(235),
        );
        p.rect_stroke(ver_rect, Rounding::same(9.5), Stroke::new(1.0_f32, BORDER));
        p.text(
            ver_rect.center(),
            Align2::CENTER_CENTER,
            format!("v{}", meta::VERSION),
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );

        // Window buttons (close / minimize) on the far right.
        let close_rect = Rect::from_center_size(
            egui::pos2(sx + w - 28.0, sy + TOPBAR_H / 2.0),
            egui::vec2(26.0, 26.0),
        );
        let min_rect = close_rect.translate(egui::vec2(-30.0, 0.0));
        let mut win_close = false;
        let mut win_min = false;
        if !blocked {
            if draw_window_button(ui, close_rect, "win_close", true).clicked() {
                win_close = true;
            }
            if draw_window_button(ui, min_rect, "win_min", false).clicked() {
                win_min = true;
            }
        }

        // Settings button.
        let set_rect = Rect::from_min_size(
            egui::pos2(min_rect.left() - 10.0 - 78.0, sy + 12.0),
            egui::vec2(78.0, 28.0),
        );
        let mut settings_clicked = false;
        if draw_button(
            ui,
            egui::Id::new("open_setup"),
            set_rect,
            "设置",
            Some(Icon::Gear),
            soft_style(),
            !blocked,
            12.5,
            8.0,
        )
        .clicked()
        {
            settings_clicked = true;
        }

        // Always-on-top ("置顶") toggle. Off by default; clicking turns it on
        // and pins the window above other windows, clicking again releases it.
        let pin_rect = Rect::from_min_size(
            egui::pos2(set_rect.left() - 8.0 - 78.0, sy + 12.0),
            egui::vec2(78.0, 28.0),
        );
        let pin_style = if self.always_on_top {
            accent_outline_style()
        } else {
            soft_style()
        };
        let mut pin_toggle = false;
        let pin_resp = draw_button(
            ui,
            egui::Id::new("toggle_pin"),
            pin_rect,
            "置顶",
            Some(Icon::Pin),
            pin_style,
            !blocked,
            12.5,
            8.0,
        )
        .on_hover_text(if self.always_on_top {
            "窗口已置顶，点击取消置顶"
        } else {
            "窗口置顶：点击后保持在其他窗口之上"
        });
        if pin_resp.clicked() {
            pin_toggle = true;
        }

        // Game-window status indicator. It is informational only and never
        // opens settings or intercepts clicks intended for the title bar.
        let game_running = player::find_game_window().is_some();
        let mode_txt = if game_running {
            "第五人格 · 游戏正在运行".to_string()
        } else {
            "第五人格 · 游戏未打开".to_string()
        };
        let mode_color = if game_running {
            GREEN_DEEP
        } else {
            rgb(0xB4, 0x3A, 0x3A)
        };
        let mode_galley = p.layout_no_wrap(
            mode_txt.clone(),
            FontId::new(11.5, FontFamily::Proportional),
            mode_color,
        );
        let mode_width = mode_galley.size().x + 30.0;
        let mode_rect = Rect::from_min_size(
            egui::pos2(pin_rect.left() - 8.0 - mode_width, sy + 13.0),
            egui::vec2(mode_width, 26.0),
        );
        ui.interact(mode_rect, egui::Id::new("game_status"), Sense::hover());
        let (status_bg, status_border, status_dot) = if game_running {
            (
                Color32::from_rgb(0xE8, 0xF7, 0xEF),
                Color32::from_rgb(0x9E, 0xD8, 0xB8),
                GREEN_DEEP,
            )
        } else {
            (
                Color32::from_rgb(0xFD, 0xEC, 0xEC),
                Color32::from_rgb(0xF2, 0xBF, 0xBF),
                rgb(0xC0, 0x45, 0x45),
            )
        };
        p.rect_filled(mode_rect, Rounding::same(9.0), status_bg);
        p.rect_stroke(
            mode_rect,
            Rounding::same(9.0),
            Stroke::new(1.0_f32, status_border),
        );
        p.circle_filled(
            egui::pos2(mode_rect.left() + 11.0, mode_rect.center().y),
            3.0,
            status_dot,
        );
        p.galley(
            egui::pos2(
                mode_rect.left() + 19.0,
                mode_rect.center().y - mode_galley.size().y / 2.0,
            ),
            mode_galley,
            mode_color,
        );

        // Dragging the empty part of the title bar moves the window.
        let drag_rect = Rect::from_min_max(
            egui::pos2(sx, sy),
            egui::pos2(mode_rect.left() - 10.0, sy + TOPBAR_H),
        );
        let drag_resp = ui.interact(
            drag_rect,
            egui::Id::new("title_drag"),
            Sense::click_and_drag(),
        );
        if drag_resp.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }

        // Frameless windows have no native resize border. Add a transparent
        // hit area along the outer edge of the native window (covering both
        // the shadow margin and a few pixels of the rounded body) and show
        // the matching resize cursor on hover, so the edges and corners can
        // be grabbed and dragged to resize the window freely.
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
                    egui::pos2(outer.left() + corner, outer.bottom() - resize_border),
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
        for (id, resize_rect, direction, cursor) in resize_rects {
            let resp = ui
                .interact(resize_rect, egui::Id::new(id), Sense::click_and_drag())
                .on_hover_cursor(cursor);
            if resp.drag_started() {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
            }
        }

        // ==================================================================
        // Left sidebar: sheet library (272 px)
        // ==================================================================
        let side_h = h - TOPBAR_H - STATUSBAR_H;
        let sb = rect(0.0, TOPBAR_H, SIDEBAR_W, side_h);
        p.rect_filled(sb, 0.0, rgb(0xFC, 0xFD, 0xFE));
        p.line_segment(
            [
                egui::pos2(sb.right(), sb.top()),
                egui::pos2(sb.right(), sb.bottom()),
            ],
            Stroke::new(1.0_f32, rgb(0xE4, 0xE8, 0xEE)),
        );

        let top = sy + TOPBAR_H;
        let title_g = p.layout_no_wrap(
            "乐谱文件夹".to_string(),
            FontId::new(14.5, FontFamily::Proportional),
            TEXT_DARK,
        );
        p.galley(
            egui::pos2(sx + 16.0, top + 13.0),
            title_g.clone(),
            TEXT_DARK,
        );
        let count_str = self.library.entries.len().to_string();
        let cg = p.layout_no_wrap(
            count_str.clone(),
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );
        let count_rect = Rect::from_min_size(
            egui::pos2(sx + 16.0 + title_g.size().x + 8.0, top + 16.0),
            egui::vec2(cg.size().x + 12.0, 17.0),
        );
        p.rect_filled(count_rect, Rounding::same(8.5), rgb(0xF1, 0xF4, 0xF8));
        p.text(
            count_rect.center(),
            Align2::CENTER_CENTER,
            count_str,
            FontId::new(10.5, FontFamily::Proportional),
            TEXT_MUTED,
        );

        // Refresh button.
        let ref_rect = Rect::from_min_size(
            egui::pos2(sb.right() - 16.0 - 26.0, top + 10.0),
            egui::vec2(26.0, 26.0),
        );
        let ref_resp = ui.interact(
            ref_rect,
            egui::Id::new("lib_refresh"),
            if blocked {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        if ref_resp.hovered() && !blocked {
            p.rect_filled(ref_rect, Rounding::same(7.0), rgb(0xF3, 0xF5, 0xF9));
        }
        p.text(
            ref_rect.center(),
            Align2::CENTER_CENTER,
            "↻",
            FontId::new(15.0, prop.clone()),
            if ref_resp.hovered() && !blocked {
                ACCENT_DEEP
            } else {
                rgb(0x6B, 0x76, 0x86)
            },
        );
        if ref_resp.clicked() {
            self.request_rescan(&ctx);
        }

        // "Only pinned" filter chip.
        let pin_label = "★ 收藏";
        let pg = p.layout_no_wrap(
            pin_label.to_string(),
            FontId::new(11.0, FontFamily::Proportional),
            TEXT_BODY,
        );
        let fchip = Rect::from_min_size(
            egui::pos2(ref_rect.left() - 6.0 - (pg.size().x + 18.0), top + 11.0),
            egui::vec2(pg.size().x + 18.0, 24.0),
        );
        let f_resp = ui.interact(
            fchip,
            egui::Id::new("lib_only_pinned"),
            if blocked {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let pinned_filter_on = self.library.only_pinned;
        let (fc_bg, fc_border, fc_fg) = if pinned_filter_on {
            (rgb(0xFD, 0xF0, 0xF3), rgb(0xF4, 0xC6, 0xD4), ACCENT_DEEP)
        } else if f_resp.hovered() && !blocked {
            (rgb(0xF7, 0xF9, 0xFB), rgb(0xD5, 0xDB, 0xE4), TEXT_BODY)
        } else {
            (Color32::WHITE, rgb(0xDF, 0xE4, 0xEB), rgb(0x5B, 0x66, 0x77))
        };
        p.rect_filled(fchip, Rounding::same(12.0), fc_bg);
        p.rect_stroke(fchip, Rounding::same(12.0), Stroke::new(1.0_f32, fc_border));
        p.text(
            fchip.center(),
            Align2::CENTER_CENTER,
            pin_label,
            FontId::new(11.0, FontFamily::Proportional),
            fc_fg,
        );
        if f_resp.clicked() {
            self.library.only_pinned = !self.library.only_pinned;
            self.library.rebuild_visible();
        }

        // Path / search summary line.
        let query_trim = self.library.query.trim().to_string();
        let info_line = if self.library.scanning && self.library.entries.is_empty() {
            "正在扫描乐谱…".to_string()
        } else if !query_trim.is_empty() {
            format!(
                "找到 {} 份 · 搜索“{}”",
                self.library.visible.len(),
                query_trim
            )
        } else if self.library.only_pinned {
            format!(
                "根目录 / 乐谱 · 置顶 {} 份 / 共 {} 份",
                self.library.pinned.len(),
                self.library.entries.len()
            )
        } else {
            format!("根目录 / 乐谱 · 共 {} 份", self.library.entries.len())
        };
        let info_g = truncate_galley(
            &p,
            &info_line,
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
            SIDEBAR_W - 32.0,
        );
        p.galley(egui::pos2(sx + 16.0, top + 41.0), info_g, TEXT_MUTED);

        // Search box.
        let search_id = egui::Id::new("lib_search");
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let search_rect = rect(10.0, TOPBAR_H + 66.0, SIDEBAR_W - 20.0, 32.0);
        let search_painter = p.clone();
        if search_focused {
            search_painter.rect_stroke(
                search_rect.expand(2.0),
                Rounding::same(11.0),
                Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(226, 92, 126, 45)),
            );
        }
        search_painter.rect_filled(
            search_rect,
            Rounding::same(9.0),
            if search_focused {
                Color32::WHITE
            } else {
                rgb(0xF5, 0xF7, 0xFA)
            },
        );
        search_painter.rect_stroke(
            search_rect,
            Rounding::same(9.0),
            Stroke::new(
                1.0_f32,
                if search_focused {
                    rgb(0xF0, 0xB4, 0xC6)
                } else {
                    rgb(0xE4, 0xE8, 0xEE)
                },
            ),
        );
        let pc = egui::pos2(search_rect.left() + 15.0, search_rect.center().y - 1.0);
        let search_icon_col = if search_focused {
            ACCENT_DEEP
        } else {
            TEXT_MUTED
        };
        search_painter.circle_stroke(pc, 4.4, Stroke::new(1.6_f32, search_icon_col));
        search_painter.line_segment(
            [
                egui::pos2(pc.x + 3.2, pc.y + 3.2),
                egui::pos2(pc.x + 6.4, pc.y + 6.4),
            ],
            Stroke::new(1.6_f32, search_icon_col),
        );
        let search_edit_rect = Rect::from_min_max(
            egui::pos2(search_rect.left() + 26.0, search_rect.top()),
            egui::pos2(search_rect.right() - 7.0, search_rect.bottom()),
        );
        let mut query_changed = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(search_edit_rect), |ui| {
            ui.style_mut().override_font_id = Some(FontId::new(12.5, prop.clone()));
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            let resp = ui.add_sized(
                [search_edit_rect.width(), search_edit_rect.height()],
                egui::TextEdit::singleline(&mut self.library.query)
                    .id(search_id)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .hint_text(egui::RichText::new("按名称搜索…").color(rgb(0x9A, 0xA4, 0xB2)))
                    .desired_width(f32::INFINITY),
            );
            if resp.changed() {
                query_changed = true;
            }
        });
        if query_changed {
            self.library.rebuild_visible();
        }

        // The list occupies the space between the search field and the
        // bottom action buttons in the normal layout.
        let list_rect = rect(
            10.0,
            TOPBAR_H + 104.0,
            SIDEBAR_W - 20.0,
            side_h - 104.0 - 44.0,
        );
        let mut select_rel: Option<String> = None;
        let mut pin_rel: Option<String> = None;
        if self.library.visible.is_empty() {
            let (msg, sub) = if self.library.scanning {
                ("正在扫描乐谱…", "稍候片刻，正在读取乐谱文件夹")
            } else if self.library.entries.is_empty() {
                ("乐谱文件夹为空", "点击下方「打开文件」导入谱面")
            } else if self.library.only_pinned && query_trim.is_empty() {
                ("还没有置顶的乐谱", "点击乐谱右侧的 ☆ 即可置顶收藏")
            } else {
                ("没有找到匹配的乐谱", "换个关键词，或清空搜索条件")
            };
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y - 10.0),
                Align2::CENTER_CENTER,
                msg,
                FontId::new(13.0, FontFamily::Proportional),
                rgb(0x7C, 0x87, 0x98),
            );
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y + 10.0),
                Align2::CENTER_CENTER,
                sub,
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
        } else {
            let entries = &self.library.entries;
            let visible = &self.library.visible;
            let pinned_set = &self.library.pinned_set;
            let cur_rel = self.current_rel.clone();
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.set_clip_rect(list_rect);
                ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xF0, 0xFE);
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_DARK);
                egui::ScrollArea::vertical()
                    .id_salt("library_list")
                    .auto_shrink([false, false])
                    .show_rows(ui, LIST_ROW_H, visible.len(), |ui, range| {
                        // Clip the row painter to the scroll viewport so rows
                        // scrolled past the bottom of the list never bleed out
                        // over the footer buttons or the status bar.
                        let p = ui
                            .painter()
                            .with_clip_rect(list_rect.intersect(ui.clip_rect()));
                        for vi in range {
                            let idx = visible[vi];
                            let e = &entries[idx];
                            let selected = cur_rel.as_deref() == Some(e.rel_path.as_str());
                            let pinned = pinned_set.contains(&e.rel_path);
                            let row_w = ui.available_width();
                            let (row_full, _) = ui
                                .allocate_exact_size(egui::vec2(row_w, LIST_ROW_H), Sense::hover());
                            let row = Rect::from_min_size(
                                row_full.min,
                                egui::vec2(row_full.width(), LIST_ROW_H - 4.0),
                            );
                            let row_resp =
                                ui.interact(row, ui.id().with(("sheet_row", vi)), Sense::click());
                            let star_rect = Rect::from_center_size(
                                egui::pos2(row.right() - 14.0, row.center().y),
                                egui::vec2(22.0, 22.0),
                            );
                            let star_resp = ui.interact(
                                star_rect,
                                ui.id().with(("sheet_pin", vi)),
                                Sense::click(),
                            );

                            if selected {
                                p.rect_filled(row, Rounding::same(9.0), rgb(0xFD, 0xF0, 0xF3));
                                p.rect_stroke(
                                    row,
                                    Rounding::same(9.0),
                                    Stroke::new(1.0_f32, rgb(0xF6, 0xCD, 0xD9)),
                                );
                                p.rect_filled(
                                    Rect::from_min_size(
                                        egui::pos2(row.left(), row.top() + 8.0),
                                        egui::vec2(3.0, row.height() - 16.0),
                                    ),
                                    Rounding::same(1.5),
                                    ACCENT,
                                );
                            } else if row_resp.hovered() {
                                p.rect_filled(row, Rounding::same(9.0), rgb(0xF7, 0xF9, 0xFB));
                            }

                            let icon_rect = Rect::from_min_size(
                                egui::pos2(row.left() + 8.0, row.center().y - 14.0),
                                egui::vec2(28.0, 28.0),
                            );
                            p.rect_filled(
                                icon_rect,
                                Rounding::same(8.0),
                                if selected {
                                    rgb(0xFB, 0xE0, 0xE7)
                                } else {
                                    rgb(0xF3, 0xF5, 0xF9)
                                },
                            );
                            if e.encrypted {
                                paint_icon(
                                    &p,
                                    Icon::Lock,
                                    icon_rect.center(),
                                    if selected {
                                        ACCENT_DEEP
                                    } else {
                                        rgb(0x6B, 0x76, 0x86)
                                    },
                                );
                            } else {
                                p.text(
                                    icon_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "♪",
                                    FontId::new(15.0, prop.clone()),
                                    if selected {
                                        ACCENT_DEEP
                                    } else {
                                        rgb(0x6B, 0x76, 0x86)
                                    },
                                );
                            }

                            // Star (pin) toggle.
                            let star_color = if pinned {
                                rgb(0xE0, 0x9A, 0x2B)
                            } else if star_resp.hovered() {
                                rgb(0xB9, 0x8A, 0x3A)
                            } else {
                                rgb(0xAA, 0xB3, 0xC0)
                            };
                            p.text(
                                star_rect.center(),
                                Align2::CENTER_CENTER,
                                if pinned { "★" } else { "☆" },
                                FontId::new(15.0, prop.clone()),
                                star_color,
                            );

                            // Badge (fit % / read-only / parse failed).
                            let (badge, badge_bg, badge_border, badge_fg): (
                                &str,
                                Color32,
                                Color32,
                                Color32,
                            ) = if e.encrypted {
                                (
                                    "只读",
                                    rgb(0xFF, 0xF5, 0xE6),
                                    rgb(0xF4, 0xD9, 0xB0),
                                    rgb(0xA5, 0x66, 0x12),
                                )
                            } else if !e.parse_ok {
                                (
                                    "失败",
                                    rgb(0xFD, 0xEC, 0xEC),
                                    rgb(0xF5, 0xC6, 0xC6),
                                    rgb(0xB4, 0x3A, 0x3A),
                                )
                            } else if e.fit_full {
                                (
                                    e.fit_pct.as_str(),
                                    rgb(0xEC, 0xF8, 0xF1),
                                    rgb(0xBF, 0xE4, 0xD0),
                                    GREEN_DEEP,
                                )
                            } else {
                                (
                                    e.fit_pct.as_str(),
                                    rgb(0xFF, 0xF4, 0xE3),
                                    rgb(0xF3, 0xD9, 0xB0),
                                    rgb(0x9A, 0x63, 0x12),
                                )
                            };
                            let bg_g = p.layout_no_wrap(
                                badge.to_string(),
                                FontId::new(10.0, FontFamily::Proportional),
                                badge_fg,
                            );
                            let badge_w = (bg_g.size().x + 12.0).max(30.0);
                            let badge_rect = Rect::from_min_size(
                                egui::pos2(star_rect.left() - 2.0 - badge_w, row.center().y - 8.0),
                                egui::vec2(badge_w, 16.0),
                            );
                            p.rect_filled(badge_rect, Rounding::same(5.0), badge_bg);
                            p.rect_stroke(
                                badge_rect,
                                Rounding::same(5.0),
                                Stroke::new(1.0_f32, badge_border),
                            );
                            p.text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                badge,
                                FontId::new(10.0, FontFamily::Proportional),
                                badge_fg,
                            );

                            // Title + meta line.
                            let text_left = icon_rect.right() + 8.0;
                            let text_w = (badge_rect.left() - 6.0 - text_left).max(40.0);
                            let title_g = truncate_galley(
                                &p,
                                &e.title,
                                FontId::new(12.5, FontFamily::Proportional),
                                if selected { ACCENT_DEEP } else { TEXT_DARK },
                                text_w,
                            );
                            p.galley(
                                egui::pos2(
                                    text_left,
                                    row.top() + 9.0 - (title_g.size().y - 17.0) / 2.0,
                                ),
                                title_g,
                                if selected { ACCENT_DEEP } else { TEXT_DARK },
                            );
                            let meta_line = if e.parse_ok {
                                let base = format!("{} · {} · {} 音符", e.key, e.bpm, e.notes);
                                match e.rel_path.rsplit_once('/') {
                                    Some((dir, _)) if !dir.is_empty() => {
                                        format!("{} · {}", dir, base)
                                    }
                                    _ => base,
                                }
                            } else {
                                e.error.clone().unwrap_or_else(|| "无法解析".to_string())
                            };
                            let meta_color = if e.parse_ok {
                                TEXT_MUTED
                            } else {
                                rgb(0xB4, 0x3A, 0x3A)
                            };
                            let meta_g = truncate_galley(
                                &p,
                                &meta_line,
                                FontId::new(10.5, prop.clone()),
                                meta_color,
                                text_w,
                            );
                            p.galley(
                                egui::pos2(
                                    text_left,
                                    row.top() + 28.0 - (meta_g.size().y - 14.0) / 2.0,
                                ),
                                meta_g,
                                meta_color,
                            );

                            if star_resp.clicked() {
                                pin_rel = Some(e.rel_path.clone());
                            } else if row_resp.clicked() {
                                select_rel = Some(e.rel_path.clone());
                            }
                        }
                    });
            });
        }

        // Footer: open folder / import file.
        let foot_y = h - STATUSBAR_H - 38.0;
        let fw = (SIDEBAR_W - 20.0 - 8.0) / 2.0;
        let folder_rect = rect(10.0, foot_y, fw, 30.0);
        let import_rect = rect(10.0 + fw + 8.0, foot_y, fw, 30.0);
        if draw_button(
            ui,
            egui::Id::new("lib_open_folder"),
            folder_rect,
            "打开文件夹",
            None,
            soft_style(),
            !blocked,
            11.5,
            8.0,
        )
        .clicked()
        {
            let root = self.library.root.clone();
            let _ = std::fs::create_dir_all(&root);
            let _ = std::process::Command::new("explorer").arg(&root).spawn();
        }
        if draw_button(
            ui,
            egui::Id::new("lib_import"),
            import_rect,
            "打开文件",
            None,
            soft_style(),
            !blocked,
            11.5,
            8.0,
        )
        .clicked()
        {
            self.btn_file_clicked(&ctx);
        }

        // Apply list actions before drawing the detail pane.
        if let Some(rel) = pin_rel {
            self.toggle_pin(&rel);
        }
        if let Some(rel) = select_rel {
            self.open_sheet(&rel, true);
        }

        // ==================================================================
        // Right workspace: overview card + sheet content card
        // ==================================================================
        let mx = SIDEBAR_W + 14.0;
        let my = TOPBAR_H + 10.0;
        let mw = w - SIDEBAR_W - 28.0;
        let mh = h - TOPBAR_H - STATUSBAR_H - 20.0;

        let cur: Option<SheetMeta> = self
            .current_rel
            .as_deref()
            .and_then(|r| self.library.entry(r))
            .cloned();
        let has_selection = cur.is_some();

        let ov_rect = rect(mx, my, mw, OVERVIEW_H);
        paint_card(&p, ov_rect, 12.0, CARD, Some((BORDER, 1.0)), true);

        // Title + relative path.
        let title_area_right = ov_rect.right() - 14.0 - 426.0 - 14.0;
        if let Some(e) = cur.as_ref() {
            let title_font = FontId::new(18.0, FontFamily::Proportional);
            let max_w = (title_area_right - (ov_rect.left() + 14.0)).max(60.0);
            let g = truncate_galley(&p, &e.title, title_font, TEXT_DARK, max_w);
            p.galley(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 12.0),
                g,
                TEXT_DARK,
            );
            let path_txt = format!("乐谱 / {}", e.rel_path);
            let pg2 = truncate_galley(
                &p,
                &path_txt,
                FontId::new(11.0, prop.clone()),
                TEXT_MUTED,
                (mw - 28.0).max(120.0),
            );
            p.galley(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 38.0),
                pg2,
                TEXT_MUTED,
            );
        } else {
            p.text(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 16.0),
                Align2::LEFT_TOP,
                "未选择乐谱",
                FontId::new(18.0, FontFamily::Proportional),
                rgb(0x9A, 0xA4, 0xB2),
            );
            p.text(
                egui::pos2(ov_rect.left() + 14.0, ov_rect.top() + 40.0),
                Align2::LEFT_TOP,
                "从左侧列表选择一份乐谱，或把谱面 / MIDI 文件拖进窗口导入",
                FontId::new(11.0, prop.clone()),
                TEXT_MUTED,
            );
        }

        // Action buttons (right aligned): [播放] [试听] [乐器] [加密发布].
        let btn_y = ov_rect.top() + 10.0;
        let btn_h = 32.0;
        let publish_rect = Rect::from_min_size(
            egui::pos2(ov_rect.right() - 14.0 - 88.0, btn_y),
            egui::vec2(88.0, btn_h),
        );
        let inst_rect = Rect::from_min_size(
            egui::pos2(publish_rect.left() - 6.0 - 156.0, btn_y - 1.0),
            egui::vec2(156.0, btn_h + 2.0),
        );
        let listen_rect = Rect::from_min_size(
            egui::pos2(inst_rect.left() - 6.0 - 76.0, btn_y),
            egui::vec2(76.0, btn_h),
        );
        let play_rect = Rect::from_min_size(
            egui::pos2(listen_rect.left() - 6.0 - 86.0, btn_y),
            egui::vec2(86.0, btn_h),
        );

        let mut play_clicked = false;
        let mut listen_clicked = false;
        let mut publish_clicked = false;
        if !blocked {
            let (play_label, play_icon, play_style) = if self.is_btn1_playing {
                ("停止", Icon::Stop, accent_outline_style())
            } else {
                ("播放", Icon::Play, primary_style())
            };
            if draw_button(
                ui,
                egui::Id::new("main_play"),
                play_rect,
                play_label,
                Some(play_icon),
                play_style,
                has_selection,
                13.0,
                9.0,
            )
            .clicked()
            {
                play_clicked = true;
            }
            let (listen_label, listen_icon) = if self.is_btn2_playing {
                ("停止", Icon::Stop)
            } else {
                ("试听", Icon::Sound)
            };
            if draw_button(
                ui,
                egui::Id::new("main_listen"),
                listen_rect,
                listen_label,
                Some(listen_icon),
                teal_outline_style(),
                has_selection && self.midi_device,
                13.0,
                9.0,
            )
            .clicked()
            {
                listen_clicked = true;
            }
            if draw_button(
                ui,
                egui::Id::new("main_publish"),
                publish_rect,
                "加密发布",
                Some(Icon::Lock),
                green_outline_style(),
                has_selection && self.sheet_mode == SheetMode::Normal,
                12.0,
                9.0,
            )
            .clicked()
            {
                publish_clicked = true;
            }
        } else {
            let _ = draw_button(
                ui,
                egui::Id::new("main_play"),
                play_rect,
                "播放",
                Some(Icon::Play),
                primary_style(),
                false,
                13.0,
                9.0,
            );
            let _ = draw_button(
                ui,
                egui::Id::new("main_listen"),
                listen_rect,
                "试听",
                Some(Icon::Sound),
                teal_outline_style(),
                false,
                13.0,
                9.0,
            );
            let _ = draw_button(
                ui,
                egui::Id::new("main_publish"),
                publish_rect,
                "加密发布",
                Some(Icon::Lock),
                green_outline_style(),
                false,
                12.0,
                9.0,
            );
        }

        // Instrument selector.
        let inst_raw = midi_data()
            .instruments
            .get(self.instrument as usize)
            .cloned()
            .unwrap_or_default();
        let inst_selected = instrument_label(self.instrument as usize, &inst_raw);
        let inst_enabled = !blocked && has_selection && !self.is_btn2_playing;
        let mut inst_changed = false;
        let inst_list = midi_data().instruments.clone();
        ui.scope_builder(egui::UiBuilder::new().max_rect(inst_rect), |ui| {
            ui.style_mut().spacing.combo_width = 156.0;
            ui.style_mut().spacing.interact_size.y = 32.0;
            ui.style_mut().override_font_id = Some(FontId::new(12.0, prop.clone()));
            ui.add_enabled_ui(inst_enabled, |ui| {
                egui::ComboBox::from_id_salt("main_instrument")
                    .width(154.0)
                    .height(260.0)
                    .selected_text(inst_selected)
                    .show_ui(ui, |ui| {
                        let count = inst_list.len();
                        let current = self.instrument as usize;
                        for i in 0..count {
                            let label = instrument_label(i, &inst_list[i]);
                            if ui.selectable_label(current == i, label).clicked() {
                                self.instrument = i as u8;
                                self.settings.instrument = i as i32;
                                inst_changed = true;
                            }
                        }
                    });
            });
        });
        if inst_changed {
            let mut ini = IniFile::load(&self.ini_path);
            ini.set("update", "inst", &self.instrument.to_string());
            let _ = ini.save(&self.ini_path);
            self.resolve();
        }

        // Six stat tiles.
        let tile_y = ov_rect.top() + 60.0;
        let tile_h = 46.0;
        let tile_gap = 8.0;
        let tile_w = (mw - 28.0 - tile_gap * 5.0) / 6.0;
        let (key_txt, bpm_txt, beats_txt, notes_txt, fit_txt, fit_col, status_txt, status_col) =
            if let Some(e) = cur.as_ref() {
                let fit_col = if !e.parse_ok {
                    rgb(0xB4, 0x3A, 0x3A)
                } else if e.fit_full {
                    GREEN_DEEP
                } else {
                    rgb(0x9A, 0x63, 0x12)
                };
                let (st_txt, st_col) = if self.sheet_mode == SheetMode::Cipher {
                    ("只读".to_string(), rgb(0x9A, 0x63, 0x12))
                } else if self.dirty {
                    ("未保存".to_string(), rgb(0xC2, 0x7A, 0x12))
                } else {
                    ("已保存".to_string(), GREEN_DEEP)
                };
                (
                    e.key.clone(),
                    e.bpm.clone(),
                    e.beats.clone(),
                    e.notes.clone(),
                    if e.parse_ok {
                        e.fit_pct.clone()
                    } else {
                        "—".to_string()
                    },
                    fit_col,
                    st_txt,
                    st_col,
                )
            } else {
                (
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    "—".to_string(),
                    TEXT_MUTED,
                    "—".to_string(),
                    TEXT_MUTED,
                )
            };
        let tiles: [(&str, &str, Color32); 6] = [
            ("调号", &key_txt, TEXT_DARK),
            ("速度", &bpm_txt, TEXT_DARK),
            ("拍数", &beats_txt, TEXT_DARK),
            ("音符", &notes_txt, TEXT_DARK),
            ("适配游戏", &fit_txt, fit_col),
            ("文件状态", &status_txt, status_col),
        ];
        let tile_accents = [
            ACCENT,
            TEAL,
            rgb(0x6C, 0x7B, 0xD9),
            rgb(0xD9, 0x9A, 0x3A),
            fit_col,
            rgb(0x94, 0xA0, 0xB0),
        ];
        for (i, (label, value, color)) in tiles.iter().enumerate() {
            let tr = Rect::from_min_size(
                egui::pos2(
                    ov_rect.left() + 14.0 + i as f32 * (tile_w + tile_gap),
                    tile_y,
                ),
                egui::vec2(tile_w, tile_h),
            );
            p.rect_filled(tr, Rounding::same(8.0), rgb(0xFA, 0xFB, 0xFD));
            p.rect_stroke(
                tr,
                Rounding::same(8.0),
                Stroke::new(1.0_f32, rgb(0xEA, 0xEE, 0xF3)),
            );
            p.rect_filled(
                Rect::from_min_size(
                    egui::pos2(tr.left() + 8.0, tr.top() + 9.0),
                    egui::vec2(3.0, 14.0),
                ),
                Rounding::same(1.5),
                tile_accents[i],
            );
            p.text(
                egui::pos2(tr.left() + 16.0, tr.top() + 6.0),
                Align2::LEFT_TOP,
                *label,
                FontId::new(10.5, prop.clone()),
                TEXT_MUTED,
            );
            let vg = truncate_galley(
                &p,
                value,
                FontId::new(13.5, FontFamily::Proportional),
                *color,
                tile_w - 24.0,
            );
            p.galley(egui::pos2(tr.left() + 16.0, tr.top() + 23.0), vg, *color);
        }

        // ---- sheet content card -----------------------------------------
        let ed_h = (mh - OVERVIEW_H - 10.0 - PRACTICE_DOCK_H - 10.0).max(140.0);
        let ed_rect = rect(mx, my + OVERVIEW_H + 10.0, mw, ed_h);
        let prac_rect = Rect::from_min_size(
            egui::pos2(mx, ed_rect.bottom() + 10.0),
            egui::vec2(mw, PRACTICE_DOCK_H),
        );
        paint_card(&p, ed_rect, 12.0, CARD, Some((BORDER, 1.0)), true);
        let head_y = ed_rect.top() + 12.0;
        p.text(
            egui::pos2(ed_rect.left() + 14.0, head_y + 5.0),
            Align2::LEFT_TOP,
            "谱面内容",
            FontId::new(12.5, FontFamily::Proportional),
            rgb(0x7C, 0x87, 0x98),
        );

        // Small status pill next to the header.
        if has_selection {
            let (tag, tag_bg, tag_border, tag_fg) = if self.sheet_mode == SheetMode::Cipher {
                (
                    "只读 · 加密",
                    rgb(0xFF, 0xF6, 0xDF),
                    rgb(0xF0, 0xD9, 0xA6),
                    rgb(0x92, 0x6B, 0x1E),
                )
            } else if self.dirty {
                (
                    "未保存",
                    rgb(0xFF, 0xF4, 0xE3),
                    rgb(0xF3, 0xD9, 0xB0),
                    rgb(0x9A, 0x63, 0x12),
                )
            } else {
                (
                    "与文件同步",
                    rgb(0xEC, 0xF8, 0xF1),
                    rgb(0xBF, 0xE4, 0xD0),
                    GREEN_DEEP,
                )
            };
            let tg = p.layout_no_wrap(
                tag.to_string(),
                FontId::new(10.0, FontFamily::Proportional),
                tag_fg,
            );
            let tag_rect = Rect::from_min_size(
                egui::pos2(ed_rect.left() + 14.0 + 58.0, head_y + 2.0),
                egui::vec2(tg.size().x + 14.0, 19.0),
            );
            p.rect_filled(tag_rect, Rounding::same(9.5), tag_bg);
            p.rect_stroke(
                tag_rect,
                Rounding::same(9.5),
                Stroke::new(1.0_f32, tag_border),
            );
            p.text(
                tag_rect.center(),
                Align2::CENTER_CENTER,
                tag,
                FontId::new(10.0, FontFamily::Proportional),
                tag_fg,
            );
        }

        // Header buttons: [编辑/完成] [保存] [打开文件]
        let mini_h = 26.0;
        let mut bx = ed_rect.right() - 14.0;
        let open_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 66.0, head_y), egui::vec2(66.0, mini_h));
        bx -= 66.0 + 6.0;
        let save_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 48.0, head_y), egui::vec2(48.0, mini_h));
        bx -= 48.0 + 6.0;
        let edit_btn_rect =
            Rect::from_min_size(egui::pos2(bx - 48.0, head_y), egui::vec2(48.0, mini_h));
        let midi_btn_rect = Rect::from_min_size(
            egui::pos2(edit_btn_rect.left() - 6.0 - 80.0, head_y),
            egui::vec2(80.0, mini_h),
        );
        let mut midi_import_clicked = false;
        if draw_button(
            ui,
            egui::Id::new("sheet_midi_import"),
            midi_btn_rect,
            "导入 MIDI",
            None,
            soft_style(),
            !blocked,
            11.0,
            7.0,
        )
        .on_hover_text("导入 .mid 文件并自动转换为简谱（实验版）")
        .clicked()
        {
            midi_import_clicked = true;
        }
        let mut edit_toggle = false;
        let mut save_clicked = false;
        let mut open_file_clicked = false;
        if draw_button(
            ui,
            egui::Id::new("sheet_open_file"),
            open_btn_rect,
            "打开文件",
            None,
            soft_style(),
            !blocked,
            11.0,
            7.0,
        )
        .clicked()
        {
            open_file_clicked = true;
        }
        if has_selection && self.sheet_mode == SheetMode::Normal {
            if draw_button(
                ui,
                egui::Id::new("sheet_save"),
                save_btn_rect,
                "保存",
                None,
                if self.dirty {
                    primary_style()
                } else {
                    soft_style()
                },
                !blocked && self.dirty,
                11.5,
                7.0,
            )
            .clicked()
            {
                save_clicked = true;
            }
            if draw_button(
                ui,
                egui::Id::new("sheet_edit_toggle"),
                edit_btn_rect,
                if self.editing { "完成" } else { "编辑" },
                None,
                if self.editing {
                    accent_outline_style()
                } else {
                    soft_style()
                },
                !blocked,
                11.5,
                7.0,
            )
            .clicked()
            {
                edit_toggle = true;
            }
        }

        // Content area (preview / editor).
        let content_rect = Rect::from_min_max(
            egui::pos2(ed_rect.left() + 14.0, head_y + 34.0),
            egui::pos2(ed_rect.right() - 14.0, ed_rect.bottom() - 10.0),
        );
        let cipher = self.sheet_mode == SheetMode::Cipher;
        let editable = !blocked && !cipher && self.editing;
        // Separate undo/cursor state per sheet so Ctrl+Z never drags text from
        // a previously opened sheet into this one.
        let editor_id =
            egui::Id::new(("sheet_editor", self.current_rel.clone().unwrap_or_default()));
        // Inset surface behind the score text so the editor/preview reads as
        // a real page instead of floating directly on the white card.
        let editor_rect = content_rect.shrink2(egui::vec2(12.0, 9.0));
        if has_selection {
            p.rect_filled(
                content_rect,
                Rounding::same(10.0),
                if editable {
                    Color32::WHITE
                } else {
                    rgb(0xF8, 0xFA, 0xFC)
                },
            );
            p.rect_stroke(
                content_rect,
                Rounding::same(10.0),
                Stroke::new(
                    1.0_f32,
                    if editable {
                        rgb(0xF2, 0xC8, 0xD6)
                    } else {
                        rgb(0xE8, 0xEC, 0xF2)
                    },
                ),
            );
        }
        let mut content_changed = false;
        if !has_selection {
            // Empty state box.
            p.rect_filled(content_rect, Rounding::same(10.0), rgb(0xF9, 0xFA, 0xFC));
            p.rect_stroke(
                content_rect,
                Rounding::same(10.0),
                Stroke::new(1.0_f32, rgb(0xE6, 0xEA, 0xF0)),
            );
            let cx = content_rect.center().x;
            let cy = content_rect.center().y;
            if let Some(id) = icon_id {
                p.image(
                    id,
                    Rect::from_center_size(egui::pos2(cx, cy - 56.0), egui::vec2(42.0, 42.0)),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            } else {
                p.text(
                    egui::pos2(cx, cy - 52.0),
                    Align2::CENTER_CENTER,
                    "♪",
                    FontId::new(28.0, prop.clone()),
                    rgb(0xC9, 0xD1, 0xDC),
                );
            }
            p.text(
                egui::pos2(cx, cy - 22.0),
                Align2::CENTER_CENTER,
                "选择或导入一份乐谱开始练习",
                FontId::new(14.0, FontFamily::Proportional),
                TEXT_BODY,
            );
            p.text(
                egui::pos2(cx, cy - 2.0),
                Align2::CENTER_CENTER,
                "支持拖入 .txt / .dms 谱面，或拖入 .mid 自动转简谱",
                FontId::new(11.5, prop.clone()),
                TEXT_MUTED,
            );
            let empty_btn =
                Rect::from_center_size(egui::pos2(cx - 64.0, cy + 28.0), egui::vec2(118.0, 30.0));
            if draw_button(
                ui,
                egui::Id::new("empty_import"),
                empty_btn,
                "导入谱面文件",
                None,
                accent_outline_style(),
                !blocked,
                11.5,
                9.0,
            )
            .clicked()
            {
                open_file_clicked = true;
            }
            let empty_midi_btn =
                Rect::from_center_size(egui::pos2(cx + 64.0, cy + 28.0), egui::vec2(118.0, 30.0));
            if draw_button(
                ui,
                egui::Id::new("empty_midi_import"),
                empty_midi_btn,
                "导入 MIDI",
                None,
                teal_outline_style(),
                !blocked,
                11.5,
                9.0,
            )
            .clicked()
            {
                midi_import_clicked = true;
            }
        } else {
            ui.scope_builder(egui::UiBuilder::new().max_rect(editor_rect), |ui| {
                ui.set_clip_rect(editor_rect);
                ui.style_mut().visuals.selection.bg_fill = Color32::from_rgb(0xE8, 0xF0, 0xFE);
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_DARK);
                egui::ScrollArea::vertical()
                    .id_salt("sheet_editor_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let te = egui::TextEdit::multiline(&mut self.plain_content)
                            .id(editor_id)
                            .font(FontId::new(13.0, FontFamily::Monospace))
                            .text_color(if cipher {
                                rgb(0x5B, 0x66, 0x77)
                            } else {
                                TEXT_DARK
                            })
                            .hint_text(
                                egui::RichText::new("此谱面为空，点击「编辑」后可在此输入简谱…")
                                    .size(12.5)
                                    .color(rgb(0xA9, 0xB2, 0xBF)),
                            )
                            .frame(false)
                            .desired_width(f32::INFINITY)
                            .interactive(editable);
                        let resp = ui.add(te);
                        if resp.changed() {
                            content_changed = true;
                        }
                    });
            });
        }
        if content_changed {
            self.dirty = true;
            self.resolve();
        }
        if edit_toggle {
            if self.editing {
                self.editing = false;
            } else if has_selection && self.sheet_mode == SheetMode::Normal {
                self.editing = true;
            }
        }
        if save_clicked && self.save_current_sheet() {
            self.request_rescan(&ctx);
        }
        if open_file_clicked {
            self.btn_file_clicked(&ctx);
        }
        if midi_import_clicked {
            self.btn_midi_import_clicked();
        }

        // ---- practice control + 36-key keyboard dock ---------------------
        self.ui_practice_dock(ui, prac_rect, blocked, has_selection);

        // ==================================================================
        // Bottom status bar (28 px)
        // ==================================================================
        let bar_rect = rect(0.0, h - STATUSBAR_H, w, STATUSBAR_H);
        let bar_rounding = Rounding {
            nw: 0.0,
            ne: 0.0,
            sw: WIN_RADIUS,
            se: WIN_RADIUS,
        };
        p.rect_filled(bar_rect, bar_rounding, rgb(0xFB, 0xFC, 0xFE));
        p.line_segment(
            [
                egui::pos2(bar_rect.left(), bar_rect.top()),
                egui::pos2(bar_rect.right(), bar_rect.top()),
            ],
            Stroke::new(1.0_f32, rgb(0xE3, 0xE7, 0xED)),
        );
        let bcy = bar_rect.center().y;
        let left_txt = if has_selection {
            if self.status_text.is_empty() {
                "—"
            } else {
                self.status_text.as_str()
            }
        } else {
            "尚未选择乐谱"
        };
        let lg = truncate_galley(
            &p,
            left_txt,
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
            240.0,
        );
        p.galley(
            egui::pos2(sx + 16.0, bcy - lg.size().y / 2.0),
            lg,
            TEXT_MUTED,
        );

        let mid_raw = midi_data()
            .instruments
            .get(self.instrument as usize)
            .cloned()
            .unwrap_or_default();
        let mut mid_txt = format!(
            "{} · 乐器 {}",
            self.mode_description(),
            instrument_label(self.instrument as usize, &mid_raw)
        );
        if self.practice.loop_enabled {
            mid_txt.push_str(" · 循环");
        }
        if self.practice.section_enabled {
            mid_txt.push_str(" · 段落");
        }
        let midg = truncate_galley(
            &p,
            &mid_txt,
            FontId::new(11.0, prop.clone()),
            rgb(0x6B, 0x76, 0x86),
            330.0,
        );
        p.galley(
            egui::pos2(sx + 280.0, bcy - midg.size().y / 2.0),
            midg,
            rgb(0x6B, 0x76, 0x86),
        );

        let (state_txt, state_color) = if self.is_btn1_playing {
            if self.player.is_paused() {
                ("已暂停", rgb(0xD9, 0x8A, 0x1F))
            } else {
                ("演奏中", ACCENT)
            }
        } else if self.is_btn2_playing {
            ("试听中", TEAL)
        } else {
            ("待机", rgb(0x9A, 0xA4, 0xB2))
        };
        let sg = p.layout_no_wrap(
            state_txt.to_string(),
            FontId::new(11.5, FontFamily::Proportional),
            state_color,
        );
        let state_x = bar_rect.right() - 16.0 - sg.size().x;
        p.galley(
            egui::pos2(state_x, bcy - sg.size().y / 2.0),
            sg,
            state_color,
        );
        p.circle_filled(egui::pos2(state_x - 9.0, bcy), 3.5, state_color);
        let keys_g = p.layout_no_wrap(
            "F8 停止   F9 开始   F10 暂停".to_string(),
            FontId::new(11.0, prop.clone()),
            TEXT_MUTED,
        );
        let kx = state_x - 9.0 - 10.0 - keys_g.size().x;
        p.galley(
            egui::pos2(kx, bcy - keys_g.size().y / 2.0),
            keys_g,
            TEXT_MUTED,
        );

        // Crisp 1px outline around the rounded window body.
        p.rect_stroke(
            screen,
            Rounding::same(WIN_RADIUS),
            Stroke::new(
                1.0_f32,
                Color32::from_rgba_unmultiplied(0x1F, 0x29, 0x37, 26),
            ),
        );

        // ---- deferred actions -------------------------------------------
        if pin_toggle {
            self.always_on_top = !self.always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        if publish_clicked {
            self.open_dms_export(dms_export::Format::Encrypted);
        } else if play_clicked {
            self.btn_play_clicked();
        } else if listen_clicked {
            self.btn_listen_clicked();
        }
        if settings_clicked {
            self.open_setup();
        }
        if win_min {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
        if win_close {
            match close_action(self.tray.is_some(), self.settings.close_to_tray) {
                CloseAction::HideToTray => self.hide_to_tray(&ctx),
                CloseAction::Exit => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}
