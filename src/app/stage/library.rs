use crate::app::design::{
    bpm_with_unit, draw_button, lerp_color, paint_icon_scaled, paint_runs, palette, rgb,
    stage_menu_item, t_accent_outline, t_secondary, t_teal_outline, truncate_galley, Icon, Palette,
    STATUSBAR_H, TOPBAR_H, WIN_RADIUS,
};
#[cfg(test)]
use crate::app::design::{setup_fonts, setup_style, UiTheme};
use crate::app::state::AssistantApp;
use eframe::egui;
use egui::{Align2, Color32, FontFamily, FontId, Rect, Rounding, Sense, Stroke};

const LIB_ROW_H: f32 = 58.0;

#[derive(Clone, Copy)]
enum SheetAction {
    Open,
    Listen,
    Pin,
    Locate,
    Recycle,
}

fn library_menu(
    ui: &mut egui::Ui,
    pinned: bool,
    listening: bool,
    can_listen: bool,
    t: &Palette,
) -> Option<SheetAction> {
    ui.set_min_width(170.);
    let mut choice = None;
    for (label, icon, action, enabled) in [
        ("打开乐谱", Some(Icon::Grid), SheetAction::Open, true),
        (
            if listening {
                "停止试听"
            } else {
                "试听乐谱"
            },
            Some(Icon::Sound),
            SheetAction::Listen,
            can_listen,
        ),
        (
            if pinned {
                "取消收藏"
            } else {
                "收藏置顶"
            },
            Some(Icon::Star),
            SheetAction::Pin,
            true,
        ),
        (
            "打开所在文件夹",
            Some(Icon::Folder),
            SheetAction::Locate,
            true,
        ),
        ("删除乐谱…", Some(Icon::Trash), SheetAction::Recycle, true),
    ] {
        let mut style = *t;
        if matches!(action, SheetAction::Recycle) {
            ui.separator();
            style.body = if t.is_dark {
                rgb(0xff, 0x92, 0x92)
            } else {
                rgb(0xb4, 0x34, 0x46)
            };
            style.text = style.body;
        }
        if stage_menu_item(ui, label, icon, enabled, &style).clicked() {
            choice = Some(action);
            ui.close_menu();
        }
    }
    choice
}

impl AssistantApp {
    pub(in crate::app) fn ui_stage_library(
        &mut self,
        ui: &mut egui::Ui,
        blocked: bool,
        sidebar_w: f32,
    ) {
        let ctx = ui.ctx().clone();
        let screen = ui.max_rect();
        let (sx, sy, h) = (screen.left(), screen.top(), screen.height());
        let rect =
            |x, y, ww, hh| Rect::from_min_size(egui::pos2(sx + x, sy + y), egui::vec2(ww, hh));
        let t = palette(self.preferences.ui_theme);
        let prop = FontFamily::Proportional;
        let mono = FontFamily::Monospace;
        let p = ui.painter().clone();
        let side_h = h - TOPBAR_H - STATUSBAR_H;
        let sb = rect(0.0, TOPBAR_H, sidebar_w, side_h);
        p.rect_filled(
            sb,
            Rounding {
                nw: 0.0,
                ne: 0.0,
                sw: WIN_RADIUS,
                se: 0.0,
            },
            t.sidebar,
        );
        p.line_segment(
            [
                egui::pos2(sb.right(), sb.top()),
                egui::pos2(sb.right(), sb.bottom()),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );

        let top = sy + TOPBAR_H;
        let sb_title_g = p.layout_no_wrap(
            "乐谱库".to_string(),
            FontId::new(13.5, prop.clone()),
            t.text,
        );
        p.galley(
            egui::pos2(sx + 14.0, top + 13.0),
            sb_title_g.clone(),
            t.text,
        );

        let ref_rect = Rect::from_min_size(
            egui::pos2(sb.right() - 13.0 - 25.0, top + 10.0),
            egui::vec2(25.0, 24.0),
        );
        let ref_resp = ui
            .interact(
                ref_rect,
                egui::Id::new("lib_refresh"),
                if blocked {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if ref_resp.hovered() && !blocked {
            p.rect_filled(ref_rect, Rounding::same(6.0), t.surface);
        }
        p.text(
            ref_rect.center(),
            Align2::CENTER_CENTER,
            "↻",
            FontId::new(15.0, prop.clone()),
            if ref_resp.hovered() && !blocked {
                t.text
            } else {
                t.muted
            },
        );
        ref_resp.clone().on_hover_text("刷新乐谱目录");
        if ref_resp.clicked() && !blocked {
            self.request_rescan(&ctx);
        }

        let mut locate = false;
        if self.document.current_rel.is_some() {
            let area = ref_rect.translate(egui::vec2(-29., 0.));
            let center = area.center();
            let resp = ui
                .interact(area, ui.id().with("locate_current"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let ink = if resp.hovered() { t.accent } else { t.muted };
            p.circle_stroke(center, 5.6, Stroke::new(1.3_f32, ink));
            p.circle_filled(center, 2., ink);
            for d in [
                egui::vec2(0., 1.),
                egui::vec2(1., 0.),
                egui::vec2(-1., 0.),
                egui::vec2(0., -1.),
            ] {
                p.line_segment(
                    [center + d * 5.6, center + d * 8.],
                    Stroke::new(1.3_f32, ink),
                );
            }
            if resp.on_hover_text("定位当前曲目，必要时清除筛选").clicked() && !blocked
            {
                locate = true;
                if !self.catalog.library.visible.iter().any(|&i| {
                    Some(&self.catalog.library.entries[i].rel_path)
                        == self.document.current_rel.as_ref()
                }) {
                    self.catalog.library.query.clear();
                    self.catalog.library.only_pinned = false;
                    self.catalog.library.rebuild_visible();
                }
            }
        }
        let count_str = if self.catalog.library.visible.len() != self.catalog.library.entries.len()
        {
            format!(
                "{}/{}",
                self.catalog.library.visible.len(),
                self.catalog.library.entries.len()
            )
        } else {
            self.catalog.library.entries.len().to_string()
        };
        let cg = p.layout_no_wrap(count_str.clone(), FontId::new(10.0, mono.clone()), t.muted);
        let count_rect = Rect::from_min_size(
            egui::pos2(sx + 14.0 + sb_title_g.size().x + 7.0, top + 13.0),
            egui::vec2(cg.size().x + 12.0, 18.0),
        );
        p.rect_filled(count_rect, Rounding::same(5.0), t.surface);
        p.text(
            count_rect.center(),
            Align2::CENTER_CENTER,
            &count_str,
            FontId::new(10.0, mono.clone()),
            t.muted,
        );

        // Three filter chips with matching vector icons: [▦ 全部] [★ 收藏] [◷ 最近演奏].
        let unit = (sidebar_w - 34.0) / 3.;
        let filter_specs = [
            ("全部", unit - 6., 0u8, Icon::Grid),
            ("收藏", unit - 6., 1, Icon::Star),
            ("最近打开", unit + 12., 2, Icon::Clock),
        ];
        let mut reset_list = false;
        let mut fx = sx + 12.0;
        for (label, cw, kind, chip_icon) in filter_specs {
            let chip = Rect::from_min_size(egui::pos2(fx, top + 40.0), egui::vec2(cw, 24.0));
            let active = match kind {
                0 => !self.catalog.library.only_pinned && !self.catalog.library.recent_first,
                1 => self.catalog.library.only_pinned,
                _ => self.catalog.library.recent_first,
            };
            let resp = ui
                .interact(
                    chip,
                    ui.id().with(("lib_filter_chip", kind)),
                    if blocked {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let (bg, bd, fg) = if active {
                (t.accent_soft, t.accent_soft_border, t.accent)
            } else if resp.hovered() && !blocked {
                (t.surface, Color32::TRANSPARENT, t.body)
            } else {
                (Color32::TRANSPARENT, Color32::TRANSPARENT, t.muted)
            };
            p.rect_filled(chip, Rounding::same(6.0), bg);
            if active {
                p.rect_stroke(chip, Rounding::same(6.0), Stroke::new(1.0_f32, bd));
            }
            let galley = p.layout_no_wrap(label.to_owned(), FontId::new(11.5, prop.clone()), fg);
            let (iw, igap) = (12.0_f32, 4.5_f32);
            let total_w = iw + igap + galley.size().x;
            let sx0 = chip.center().x - total_w / 2.0;
            paint_icon_scaled(
                &p,
                chip_icon,
                egui::pos2(sx0 + iw / 2.0, chip.center().y),
                0.72,
                fg,
            );
            p.galley(
                egui::pos2(sx0 + iw + igap, chip.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            if resp.clicked() && !blocked {
                match kind {
                    0 => {
                        self.catalog.library.only_pinned = false;
                        self.catalog.library.recent_first = false;
                    }
                    1 => {
                        self.catalog.library.only_pinned = !self.catalog.library.only_pinned;
                        if self.catalog.library.only_pinned {
                            self.catalog.library.recent_first = false;
                        }
                    }
                    _ => {
                        self.catalog.library.recent_first = !self.catalog.library.recent_first;
                        if self.catalog.library.recent_first {
                            self.catalog.library.only_pinned = false;
                        }
                    }
                }
                self.catalog.library.rebuild_visible();
                reset_list = true;
            }
            fx += cw + 5.0;
        }

        // Search input aligned to the design's `search-wrap` slot.
        let search_id = egui::Id::new("lib_search");
        let search_focused = ui.memory(|m| m.has_focus(search_id));
        let search_rect = rect(12.0, TOPBAR_H + 72.0, sidebar_w - 24.0, 31.0);
        p.rect_filled(
            search_rect,
            Rounding::same(7.0),
            if search_focused { t.card } else { t.inset },
        );
        p.rect_stroke(
            search_rect,
            Rounding::same(7.0),
            Stroke::new(
                1.0_f32,
                if search_focused {
                    t.accent_soft_border
                } else {
                    t.border_soft
                },
            ),
        );
        let pc = egui::pos2(search_rect.left() + 14.0, search_rect.center().y - 1.0);
        p.circle_stroke(
            pc,
            4.2,
            Stroke::new(1.5_f32, if search_focused { t.accent } else { t.muted }),
        );
        p.line_segment(
            [
                egui::pos2(pc.x + 3.0, pc.y + 3.0),
                egui::pos2(pc.x + 6.0, pc.y + 6.0),
            ],
            Stroke::new(1.5_f32, if search_focused { t.accent } else { t.muted }),
        );
        let search_edit_rect = Rect::from_min_max(
            egui::pos2(search_rect.left() + 25.0, search_rect.top()),
            egui::pos2(search_rect.right() - 29.0, search_rect.bottom()),
        );
        let mut query_changed = false;
        let mut action = None;
        let focus_search =
            !blocked && ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::F));
        let open_first =
            !blocked && search_focused && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if !self.catalog.library.query.is_empty() {
            let clear = Rect::from_center_size(
                egui::pos2(search_rect.right() - 15., search_rect.center().y),
                egui::vec2(24., 24.),
            );
            let resp = ui
                .interact(clear, ui.id().with("clear_search"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            p.text(
                clear.center(),
                Align2::CENTER_CENTER,
                "×",
                FontId::new(16., prop.clone()),
                if resp.hovered() { t.accent } else { t.muted },
            );
            if !blocked
                && (resp.clicked()
                    || (search_focused && ui.input(|i| i.key_pressed(egui::Key::Escape))))
            {
                self.catalog.library.query.clear();
                query_changed = true;
            }
            resp.on_hover_text("清空搜索（Esc）");
        }
        ui.scope_builder(egui::UiBuilder::new().max_rect(search_edit_rect), |ui| {
            ui.style_mut().override_font_id = Some(FontId::new(11.5, prop.clone()));
            ui.style_mut().visuals.override_text_color = Some(t.text);
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.hovered.bg_stroke = Stroke::NONE;
            ui.style_mut().visuals.widgets.active.bg_stroke = Stroke::NONE;
            let resp = ui.add_sized(
                [search_edit_rect.width(), search_edit_rect.height()],
                egui::TextEdit::singleline(&mut self.catalog.library.query)
                    .interactive(!blocked)
                    .id(search_id)
                    .frame(false)
                    .vertical_align(egui::Align::Center)
                    .hint_text(
                        egui::RichText::new("曲名、作者、演奏者   Ctrl+F")
                            .size(11.5)
                            .color(t.muted),
                    )
                    .desired_width(f32::INFINITY),
            );
            if focus_search {
                resp.request_focus();
            }
            if resp.changed() {
                query_changed = true;
            }
        });
        if query_changed {
            self.catalog.library.rebuild_visible();
            reset_list = true;
        }
        if open_first {
            if let Some(&i) = self.catalog.library.visible.first() {
                action = Some((
                    self.catalog.library.entries[i].rel_path.clone(),
                    SheetAction::Open,
                ));
            }
        }

        // Design list starts directly below search (no extra "全部曲目" band).
        let list_top_y = TOPBAR_H + 111.0;
        let list_rect = rect(
            8.0,
            list_top_y,
            sidebar_w - 16.0,
            h - STATUSBAR_H - list_top_y - 50.0,
        );
        let playing = self.playback.player.is_playing() || self.playback.midi.is_playing();
        if self.catalog.library.visible.is_empty() {
            let (msg, sub) = if self.catalog.library.scanning {
                ("正在扫描乐谱…", "稍候片刻，正在读取乐谱文件夹")
            } else if self.catalog.library.entries.is_empty() {
                ("乐谱库为空", "点击下方「导入乐谱」添加曲目")
            } else if self.catalog.library.only_pinned
                && self.catalog.library.query.trim().is_empty()
            {
                ("还没有收藏的乐谱", "点击右侧 ☆ 收藏常用曲目")
            } else {
                ("没有找到匹配的乐谱", "检查关键词或切换到「全部」")
            };
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y - 12.0),
                Align2::CENTER_CENTER,
                msg,
                FontId::new(12.5, prop.clone()),
                t.body,
            );
            p.text(
                egui::pos2(list_rect.center().x, list_rect.center().y + 10.0),
                Align2::CENTER_CENTER,
                sub,
                FontId::new(10.5, prop.clone()),
                t.muted,
            );
        } else {
            let entries = &self.catalog.library.entries;
            let visible = &self.catalog.library.visible;
            let pinned_set = &self.catalog.library.pinned_set;
            let cur_rel = self.document.current_rel.clone();
            ui.scope_builder(egui::UiBuilder::new().max_rect(list_rect), |ui| {
                ui.set_clip_rect(list_rect);
                ui.spacing_mut().item_spacing.y = 1.;
                ui.style_mut().visuals.selection.bg_fill = t.accent_soft;
                ui.style_mut().visuals.selection.stroke = Stroke::new(1.0_f32, t.text);
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("library_list")
                    .auto_shrink([false, false]);
                if locate {
                    if let Some(row) = visible
                        .iter()
                        .position(|&i| Some(&entries[i].rel_path) == cur_rel.as_ref())
                    {
                        let offset = row as f32 * (LIB_ROW_H + ui.spacing().item_spacing.y)
                            - (list_rect.height() - LIB_ROW_H) * 0.5;
                        scroll = scroll.vertical_scroll_offset(offset.max(0.));
                    }
                } else if reset_list {
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                scroll.show_rows(ui, LIB_ROW_H, visible.len(), |ui, range| {
                    let p = ui
                        .painter()
                        .with_clip_rect(list_rect.intersect(ui.clip_rect()));
                    for vi in range {
                        let idx = visible[vi];
                        let e = &entries[idx];
                        let selected = cur_rel.as_deref() == Some(e.rel_path.as_str());
                        let pinned = pinned_set.contains(&e.rel_path);
                        let row_full = ui
                            .allocate_exact_size(
                                egui::vec2(ui.available_width(), LIB_ROW_H),
                                Sense::hover(),
                            )
                            .0;
                        let row = Rect::from_min_size(
                            row_full.min + egui::vec2(4.0, 0.0),
                            egui::vec2(row_full.width() - 8.0, LIB_ROW_H - 3.0),
                        );
                        let row_resp = ui
                            .interact(
                                row,
                                ui.id().with(("stage_sheet_row", &e.rel_path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let star_rect = Rect::from_center_size(
                            egui::pos2(row.right() - 16.0, row.top() + 15.0),
                            egui::vec2(22.0, 22.0),
                        );
                        let star_resp = ui
                            .interact(
                                star_rect,
                                ui.id().with(("stage_sheet_pin", &e.rel_path)),
                                Sense::click(),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);

                        if selected {
                            p.rect_filled(row, Rounding::same(8.0), t.accent_soft);
                            p.rect_stroke(
                                row,
                                Rounding::same(8.0),
                                Stroke::new(1.0_f32, t.accent_soft_border),
                            );
                            p.rect_filled(
                                Rect::from_min_size(
                                    egui::pos2(row.left(), row.top() + 10.0),
                                    egui::vec2(3.0, row.height() - 20.0),
                                ),
                                Rounding::same(1.5),
                                t.accent,
                            );
                        } else if !blocked
                            && (row_resp.hovered()
                                || row_resp.context_menu_opened()
                                || star_resp.context_menu_opened()
                                || star_resp.hovered())
                        {
                            p.rect_filled(row, Rounding::same(8.0), t.surface);
                        }

                        let star_col = if pinned || (star_resp.hovered() && !blocked) {
                            t.gold
                        } else {
                            t.muted
                        };
                        p.text(
                            star_rect.center(),
                            Align2::CENTER_CENTER,
                            if pinned { "★" } else { "☆" },
                            FontId::new(14.0, prop.clone()),
                            star_col,
                        );

                        // Two-line song row: title line on top, `key · BPM` + fit badge below.
                        let live = selected && playing;
                        let title_left = row.left() + if live { 30. } else { 11. };
                        if live {
                            paint_icon_scaled(
                                &p,
                                Icon::Sound,
                                egui::pos2(row.left() + 17., row.top() + 15.),
                                0.78,
                                t.accent,
                            );
                        }
                        let title_col = if selected { t.accent } else { t.text };
                        let title_right = star_rect.left() - 4.0;
                        let tg = truncate_galley(
                            &p,
                            &e.title,
                            FontId::new(14., prop.clone()),
                            title_col,
                            (title_right - title_left).max(30.0),
                        );
                        p.galley(egui::pos2(title_left, row.top() + 6.0), tg, title_col);

                        let fit_txt = if selected && self.document.dirty {
                            "未保存".to_owned()
                        } else if e.encrypted {
                            "加密".to_string()
                        } else if e.parse_ok {
                            e.fit_pct.clone()
                        } else {
                            "异常".to_string()
                        };
                        let fit_col = if selected && self.document.dirty {
                            t.warn
                        } else if e.encrypted {
                            t.gold
                        } else if e.fit_full {
                            t.success
                        } else {
                            t.warn
                        };
                        let fg = p.layout_no_wrap(fit_txt, FontId::new(10., prop.clone()), fit_col);
                        let fit_left = row.right() - 10. - fg.size().x - 12.;
                        let chip = Rect::from_min_size(
                            egui::pos2(fit_left, row.top() + 29.),
                            egui::vec2(fg.size().x + 12., 18.),
                        );
                        p.rect_filled(
                            chip,
                            Rounding::same(5.),
                            lerp_color(
                                if selected { t.accent_soft } else { t.sidebar },
                                fit_col,
                                0.12,
                            ),
                        );
                        p.galley(
                            egui::pos2(fit_left + 6., chip.center().y - fg.size().y / 2.),
                            fg,
                            fit_col,
                        );
                        let credits = e.info.credits();
                        let meta_key = if credits.is_empty() {
                            e.key.clone()
                        } else {
                            credits
                        };
                        let meta_bpm = if matches!(e.bpm.trim(), "" | "-" | "—") {
                            String::new()
                        } else {
                            format!("  ·  {}", bpm_with_unit(&e.bpm))
                        };
                        let meta_max_w = (fit_left - 6.0 - title_left).max(24.0);
                        paint_runs(
                            &p,
                            title_left,
                            row.top() + 38.0,
                            meta_max_w,
                            &[
                                (
                                    if !self.preferences.settings.view.show_format {
                                        "".into()
                                    } else if e.rel_path.to_ascii_lowercase().ends_with(".dms") {
                                        "DMS  ".into()
                                    } else {
                                        "TXT  ".into()
                                    },
                                    FontId::new(10., mono.clone()),
                                    t.muted,
                                ),
                                (meta_key, FontId::new(11.5, prop.clone()), t.body),
                                (meta_bpm, FontId::new(11.5, prop.clone()), t.muted),
                            ],
                        );

                        if !blocked {
                            let choose = |kind| Some((e.rel_path.clone(), kind));
                            if star_resp.clicked() {
                                action = choose(SheetAction::Pin);
                            } else if row_resp.double_clicked()
                                && self.preferences.settings.view.double_listen
                                && self.playback.midi_device
                                && e.parse_ok
                                && !self.playback.player.is_playing()
                            {
                                action = choose(SheetAction::Listen);
                            } else if row_resp.clicked() {
                                action = choose(SheetAction::Open);
                            }
                            for resp in [&row_resp, &star_resp] {
                                resp.context_menu(|ui| {
                                    if let Some(kind) = library_menu(
                                        ui,
                                        pinned,
                                        selected && self.playback.preview_active,
                                        self.playback.midi_device
                                            && e.parse_ok
                                            && !self.playback.player.is_playing(),
                                        &t,
                                    ) {
                                        action = choose(kind);
                                    }
                                });
                            }
                            star_resp.on_hover_text(if pinned {
                                "取消收藏"
                            } else {
                                "收藏置顶"
                            });
                            if self.preferences.settings.view.show_tip {
                                let tip = if self.preferences.settings.view.double_listen
                                    && self.playback.midi_device
                                    && e.parse_ok
                                {
                                    "双击试听 · 右键管理"
                                } else {
                                    "右键管理"
                                };
                                row_resp.on_hover_text(format!(
                                    "{}\n{}\n{}\n{tip}",
                                    e.title,
                                    e.rel_path,
                                    e.error.clone().unwrap_or_else(|| format!(
                                        "{} · {} · {} · {} 音符\n{}",
                                        e.key,
                                        e.bpm,
                                        e.beats,
                                        e.notes,
                                        e.info.credits()
                                    ))
                                ));
                            }
                        }
                    }
                });
            });
        }

        let foot_y = h - STATUSBAR_H - 38.0;
        p.line_segment(
            [
                egui::pos2(sx + 12.0, sy + foot_y - 8.0),
                egui::pos2(sb.right() - 12.0, sy + foot_y - 8.0),
            ],
            Stroke::new(1.0_f32, t.border_soft),
        );
        let fw = (sidebar_w - 24.0 - 60.0 - 12.0) / 2.0;
        let folder_rect = rect(12.0, foot_y, 60., 30.0);
        let import_rect = rect(78., foot_y, fw, 30.0);
        let midi_rect = rect(84. + fw, foot_y, fw, 30.0);
        if draw_button(
            ui,
            egui::Id::new("lib_open_folder"),
            folder_rect,
            "目录",
            Some(Icon::Folder),
            t_secondary(&t),
            !blocked,
            11.5,
            7.0,
        )
        .on_hover_text("用默认文件管理器打开乐谱文件夹")
        .clicked()
        {
            self.open_library_folder(None);
        }
        if draw_button(
            ui,
            egui::Id::new("lib_import"),
            import_rect,
            "导入乐谱",
            Some(Icon::Import),
            t_accent_outline(&t),
            !blocked,
            11.5,
            7.0,
        )
        .on_hover_text("选择 .txt / .dms 简谱或 .mid / .midi 文件导入（也可直接拖入窗口）")
        .clicked()
        {
            self.import_any_file(&ctx);
        }
        if draw_button(
            ui,
            egui::Id::new("lib_midi_import"),
            midi_rect,
            "导入 MIDI",
            Some(Icon::Sound),
            t_teal_outline(&t),
            !blocked,
            11.5,
            7.,
        )
        .on_hover_text("打开 MIDI 导入页，选择文件并预览转换结果")
        .clicked()
            && !blocked
        {
            self.btn_midi_import_clicked();
        }

        if !blocked {
            let saving_on_switch = self.document.dirty
                && matches!(action, Some((_, SheetAction::Open | SheetAction::Listen)));
            if let Some((rel, kind)) = action {
                match kind {
                    SheetAction::Pin => self.toggle_pin(&rel),
                    SheetAction::Open => self.open_sheet(&rel, true),
                    SheetAction::Listen => {
                        self.open_sheet(&rel, true);
                        if self.document.current_rel.as_deref() == Some(rel.as_str())
                            && !self.playback.player.is_playing()
                        {
                            self.btn_listen_clicked();
                        }
                    }
                    SheetAction::Recycle => self.ask_recycle_sheet(&rel),
                    SheetAction::Locate => {
                        if let Some(e) = self.catalog.library.entry(&rel) {
                            self.open_library_folder(Some(&e.abs_path));
                        }
                    }
                }
            }
            if saving_on_switch && !self.document.dirty {
                self.request_rescan(&ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_context_menu_targets_the_clicked_row_and_gates_recycle() {
        use egui::{Event, PointerButton};
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        setup_style(&ctx, UiTheme::WarmPaper);
        let t = palette(UiTheme::WarmPaper);
        let frame = |events: Vec<Event>| {
            let mut action = None;
            let mut opened = None;
            let out = ctx.run(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        for row in 0..2 {
                            let area = Rect::from_min_size(
                                egui::pos2(20., 20. + row as f32 * 60.),
                                egui::vec2(240., 54.),
                            );
                            let resp =
                                ui.interact(area, egui::Id::new(("sheet", row)), Sense::click());
                            resp.context_menu(|ui| {
                                opened = Some(row);
                                if let Some(kind) = library_menu(ui, false, false, true, &t) {
                                    action = Some((row, kind));
                                }
                            });
                        }
                    });
                },
            );
            (opened, action, out.shapes)
        };
        let click = |pos, button, pressed| {
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Default::default(),
                },
            ]
        };
        let _ = frame(vec![]);
        let row = egui::pos2(60., 95.);
        let _ = frame(click(row, PointerButton::Secondary, true));
        let (opened, action, _) = frame(click(row, PointerButton::Secondary, false));
        assert_eq!(opened, Some(1));
        assert!(action.is_none());
        let (_, _, shapes) = frame(vec![]);
        let delete = shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::Shape::Text(text) if text.galley.text() == "删除乐谱…" => {
                    Some(text.pos + egui::vec2(6., 5.))
                }
                _ => None,
            })
            .unwrap();
        let _ = frame(click(delete, PointerButton::Primary, true));
        let (_, action, _) = frame(click(delete, PointerButton::Primary, false));
        assert!(matches!(action, Some((1, SheetAction::Recycle))));
    }
}
