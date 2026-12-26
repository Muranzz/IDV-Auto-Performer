use super::*;
pub(in crate::app) fn paint_setup_page(
    ui: &mut egui::Ui,
    form: &mut SetupForm,
    cat: usize,
    t: &Palette,
    context: &SetupContext<'_>,
) -> SetupAction {
    let mut action = SetupAction::None;
    ui.spacing_mut().item_spacing.y = 0.;
    // 为浮动滚动条与卡片描边留出空间。
    ui.set_width(ui.available_width() - SCROLL_GUTTER);
    ui.add_space(2.);
    let cfg = &mut form.config;
    let view = &mut cfg.view;
    match cat {
        0 => {
            let area = block(ui, 178.);
            let size = egui::vec2((area.width() - 14.) * 0.5, area.height());
            let p = ui.painter().clone();
            for (offset, label, theme) in [
                (0., "浅色暖纸剧场", UiTheme::WarmPaper),
                (size.x + 14., "深色庄园剧场", UiTheme::ManorDark),
            ] {
                let r = Rect::from_min_size(area.min + egui::vec2(offset, 0.), size);
                if paint_theme_option_card(
                    ui,
                    &p,
                    label,
                    r,
                    label,
                    form.ui_theme == theme,
                    theme,
                    t,
                ) {
                    form.ui_theme = theme;
                }
            }
            group(ui, t, "窗口行为", |g| {
                g.switch(
                    "启动时置顶",
                    "让主窗口保持在其他窗口上方，可在标题栏临时切换",
                    &mut view.topmost,
                );
                g.pair(
                    "关闭主窗口时",
                    "托盘不可用时将直接退出",
                    ["直接退出", "隐藏到托盘"],
                    &mut cfg.close_to_tray,
                );
            });
        }
        1 => {
            group(ui, t, "默认视图", |g| {
                g.pair(
                    "启动时显示",
                    "选择启动后的谱面区域",
                    ["原谱文本", "演奏跟谱"],
                    &mut view.follow_on_start,
                );
                g.choice(
                    "跟谱显示模式",
                    crate::domain::notation::FollowTextMode::from_index(form.follow_text_mode)
                        .hint(),
                    &crate::domain::notation::FOLLOW_MODE_LABELS,
                    &mut form.follow_text_mode,
                );
                g.pair(
                    "简谱和弦",
                    "同一拍的多个音符如何排列",
                    ["横排", "纵排"],
                    &mut form.stack_chords,
                );
                g.switch(
                    "展开 36 键琴键",
                    "在谱面下方显示琴键、实时高亮和预测提示",
                    &mut form.default_show_keys,
                );
            });
            group(ui, t, "跟随播放", |g| {
                g.switch(
                    "自动滚动",
                    "播放时尽量将当前行保持在谱面中央，关闭后可自由浏览",
                    &mut view.auto_scroll,
                );
                g.switch(
                    "点击谱面定位",
                    "点击音符、和弦或休止符，跳转到相应时间",
                    &mut view.click_seek,
                );
            });
        }
        2 => {
            let c = &mut cfg.cues;
            cue_legend(ui, c, t);
            group(ui, t, "下一组按键", |g| {
                g.switch(
                    "开启按键预测",
                    "提前标记下一组按键，关闭后仍会高亮当前按键",
                    &mut c.predict,
                );
                if c.predict {
                    g.preset(
                        "提前时间",
                        "按实际播放速度计算，单位为毫秒",
                        &["始终", "250", "500", "1000"],
                        &crate::services::preferences::LEAD_TIMES,
                        &mut c.lead_ms,
                    );
                }
            });
            group(ui, t, "当前按键与文字提示", |g| {
                g.switch(
                    "区分新按与持续",
                    "长按转为浅色，方便识别需要再次按下的键",
                    &mut c.split_held,
                );
                if c.split_held {
                    g.preset(
                        "新按高亮时长",
                        "按谱面时间计算，单位为毫秒",
                        &["100", "160", "250", "400"],
                        &crate::services::preferences::ATTACK_TIMES,
                        &mut c.attack_ms,
                    );
                }
                g.switch(
                    "显示顶部按键提示",
                    "在跟谱标尺显示当前按键，开启预测时也显示下一组",
                    &mut c.ruler,
                );
            });
        }
        3 => {
            group(ui, t, "自动演奏", |g| {
                g.switch(
                    "全局模式",
                    "F9 启动后，切换到其他窗口仍继续演奏",
                    &mut cfg.global_mode,
                );
                g.switch(
                    "非管理员模式",
                    "重启后不请求管理员权限，仅可编辑与试听，无法自动演奏",
                    &mut cfg.non_admin,
                );
            });
            group(ui, t, "练习与声音", |g| {
                g.combo(
                    "默认速度",
                    "主界面仍可临时调速",
                    &format_speed_label(SPEED_PRESETS[view.speed_index]),
                    |ui| {
                        for (i, speed) in SPEED_PRESETS.iter().enumerate() {
                            ui.selectable_value(
                                &mut view.speed_index,
                                i,
                                format_speed_label(*speed),
                            );
                        }
                    },
                );
                g.switch(
                    "默认循环播放",
                    "循环整首乐谱或选中的练习段落",
                    &mut view.loop_enabled,
                );
                let current =
                    instrument_short_label(&midi_data().instruments[cfg.instrument as usize]);
                g.combo(
                    "默认试听音色",
                    "曲目未指定音色时使用",
                    &current,
                    |ui| {
                        for (idx, name) in crate::domain::score::selectable_instruments() {
                            ui.selectable_value(
                                &mut cfg.instrument,
                                idx as i32,
                                format!("{idx:03}   {}", instrument_short_label(name)),
                            );
                        }
                    },
                );
                g.switch(
                    "启动音效",
                    "启动时播放一个短促的提示音",
                    &mut cfg.startup_music,
                );
            });
        }
        4 => {
            group(ui, t, "启动与打开", |g| {
                g.choice(
                    "默认列表",
                    "最近打开的乐谱按时间排序",
                    &["全部", "收藏", "最近打开"],
                    &mut view.library_filter,
                );
                g.switch(
                    "恢复上次打开的乐谱",
                    "下次启动时自动选中上次浏览的曲目",
                    &mut view.remember_last,
                );
                g.switch(
                    "双击试听",
                    "双击曲目开始试听，单击仍仅选中曲目",
                    &mut view.double_listen,
                );
            });
            group(ui, t, "列表信息", |g| {
                g.switch(
                    "显示格式标签",
                    "在曲名旁显示 DMS、TXT 等文件格式",
                    &mut view.show_format,
                );
                g.switch(
                    "显示悬停详情",
                    "指针停留在曲目上时显示乐谱详细信息",
                    &mut view.show_tip,
                );
            });
        }
        5 => paint_import_defaults(ui, &mut cfg.import, t),
        6 => {
            let info = block(ui, 78.);
            let p = ui.painter().clone();
            paint_group_card(&p, info, t);
            let (message, color) = match context.update {
                UpdateStatus::Idle => ("可随时手动检查新版本", t.muted),
                UpdateStatus::Checking => ("正在获取最新版本信息…", t.body),
                UpdateStatus::UpToDate => ("未发现更新版本", t.success),
                UpdateStatus::Available => ("有新版本可用", t.accent),
                UpdateStatus::Failed => ("检查失败，请检查网络或切换线路后重试", t.warn),
                UpdateStatus::Downloading => ("正在下载更新包…", t.body),
                UpdateStatus::Ready => ("更新包已就绪，重启后安装", t.success),
            };
            p.text(
                info.min + egui::vec2(16., 26.),
                Align2::LEFT_CENTER,
                format!("当前版本   v{}", meta::VERSION),
                FontId::proportional(15.),
                t.text,
            );
            p.text(
                info.min + egui::vec2(16., 52.),
                Align2::LEFT_CENTER,
                message,
                FontId::proportional(12.),
                color,
            );
            let check = Rect::from_center_size(
                info.right_center() - egui::vec2(80., 0.),
                egui::vec2(128., 34.),
            );
            if draw_button(
                ui,
                ui.id().with("check_updates"),
                check,
                if context.update == UpdateStatus::Checking {
                    "正在检查…"
                } else {
                    "检查更新"
                },
                None,
                t_primary(t),
                context.update.can_check(),
                13.,
                8.,
            )
            .clicked()
            {
                action = SetupAction::CheckUpdate;
            }
            group(ui, t, "版本更新", |g| {
                g.switch(
                    "自动检查更新",
                    "启动时检查新版本，每天一次",
                    &mut cfg.auto_update,
                );
                g.combo(
                    "更新线路",
                    update::mirror_host_hint(cfg.mirror),
                    update::mirror_label(cfg.mirror),
                    |ui| {
                        for (id, label, _) in update::MIRROR_OPTIONS {
                            ui.selectable_value(&mut cfg.mirror, id, label);
                        }
                    },
                );
            });
            let hint = block(ui, 30.);
            ui.painter().text(
                hint.left_center() + egui::vec2(16., 1.),
                Align2::LEFT_CENTER,
                update::mirror_route_hint(cfg.mirror),
                FontId::proportional(11.5),
                t.muted,
            );
            group(ui, t, "诊断", |g| {
                let mut level = cfg.log_level as usize;
                g.choice(
                    "日志级别",
                    "记录到 idv_assistant.log",
                    &["精简", "标准", "详细", "全部"],
                    &mut level,
                );
                cfg.log_level = level as i32;
            });
        }
        _ => action = about_page(ui, context.icon, t),
    }
    ui.add_space(3.);
    action
}
