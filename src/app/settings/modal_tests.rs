use super::*;

fn setup_frame(
    ctx: &egui::Context,
    form: &mut SetupForm,
    cat: &mut usize,
    events: Vec<egui::Event>,
) -> (SetupAction, Vec<(String, Rect)>) {
    let mut action = SetupAction::None;
    let out = ctx.run(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(920., 680.))),
            events,
            ..Default::default()
        },
        |ctx| {
            let t = palette(form.ui_theme);
            action = themed_modal_card(ctx, "setup_modal", egui::vec2(824., 624.), &t, |ui| {
                setup_panel(ui, form, cat, SetupContext::default(), &t)
            });
        },
    );
    let text = out
        .shapes
        .into_iter()
        .filter_map(|s| match s.shape {
            egui::Shape::Text(text) => {
                let rect = Rect::from_min_size(text.pos, text.galley.size());
                s.clip_rect
                    .contains(rect.center())
                    .then(|| (text.galley.text().to_owned(), rect))
            }
            _ => None,
        })
        .collect();
    (action, text)
}

fn click_setting(
    ctx: &egui::Context,
    form: &mut SetupForm,
    cat: &mut usize,
    label: &str,
) -> SetupAction {
    let (_, text) = setup_frame(ctx, form, cat, vec![]);
    let pos = text
        .iter()
        .find(|(s, _)| s == label)
        .unwrap_or_else(|| panic!("未找到 {label}"))
        .1
        .center();
    let mut action = SetupAction::None;
    for pressed in [true, false] {
        action = setup_frame(
            ctx,
            form,
            cat,
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        )
        .0;
    }
    action
}

#[test]
fn settings_pages_fit_both_themes_and_keep_footer_visible() {
    for theme in [UiTheme::ManorDark, UiTheme::WarmPaper] {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        setup_style(&ctx, theme);
        let mut form = SetupForm::load(&IniFile::default());
        form.ui_theme = theme;
        let mut cat = 0;
        setup_frame(&ctx, &mut form, &mut cat, vec![]);
        for (i, last) in [
            "关闭主窗口时",
            "点击谱面定位",
            "显示顶部按键提示",
            "启动时播放一个短促的提示音",
            "显示悬停详情",
            "默认 BPM",
            "日志级别",
            "Esc",
        ]
        .iter()
        .enumerate()
        {
            click_setting(&ctx, &mut form, &mut cat, PAGES[i].0);
            assert_eq!(cat, i);
            let (_, text) = setup_frame(&ctx, &mut form, &mut cat, vec![]);
            let find = |s: &str| {
                text.iter()
                    .find(|(name, _)| name == s)
                    .unwrap_or_else(|| panic!("第 {i} 页未显示 {s}"))
                    .1
            };
            if i == 3 {
                for (first, second) in [("默认速度", "默认循环播放"), ("默认试听音色", "启动音效")]
                {
                    let spacing = find(second).top() - find(first).top();
                    assert!((spacing - 52.).abs() <= 1., "{first} 行距 {spacing}");
                }
            }
            assert!(find(last).right() < find("保存设置").right());
            assert!(find(last).bottom() < find("保存设置").top());
            assert!(find("取消").right() < find("保存设置").left());
            assert_eq!(
                text.iter()
                    .filter(|(name, rect)| name == PAGES[i].0
                        && (rect.left() < 250. || rect.top() < 140.))
                    .count(),
                2
            );
        }
    }
}

#[test]
fn manual_updates_and_about_buttons_are_independent_of_save() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);
    let mut form = SetupForm::load(&IniFile::parse("[update]\nautoupdate=0\nmirror=2"));
    let original = form.clone();
    let mut cat = 6;
    setup_frame(&ctx, &mut form, &mut cat, vec![]);
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "检查更新"),
        SetupAction::CheckUpdate
    );
    assert!(!UpdateStatus::Checking.can_check());
    assert!(!UpdateStatus::Downloading.can_check());
    assert!(UpdateStatus::Failed.can_check());
    click_setting(&ctx, &mut form, &mut cat, "关于");
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "访问 GitHub 仓库"),
        SetupAction::GitHub
    );
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "查看开源协议"),
        SetupAction::License
    );
    assert_eq!(form, original);
}

#[test]
fn midi_defaults_allow_manual_input_and_channel_selection() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);
    let mut form = SetupForm::load(&IniFile::default());
    let mut cat = 5;
    setup_frame(&ctx, &mut form, &mut cat, vec![]);
    click_setting(&ctx, &mut form, &mut cat, "全部轨道");
    assert!(form.config.import.all_tracks);
    click_setting(&ctx, &mut form, &mut cat, "智能选轨");
    assert!(!form.config.import.all_tracks);
    click_setting(&ctx, &mut form, &mut cat, "全部通道");
    setup_frame(&ctx, &mut form, &mut cat, vec![]);
    click_setting(&ctx, &mut form, &mut cat, "跳过鼓轨");
    assert_eq!(form.config.import.channel, 1);
    click_setting(&ctx, &mut form, &mut cat, "自动识别");
    setup_frame(
        &ctx,
        &mut form,
        &mut cat,
        vec![egui::Event::Text("123.5".into())],
    );
    assert_eq!(form.config.import.bpm, "123.5");
}

#[test]
fn prediction_controls_preserve_hidden_choices() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);
    let mut form = SetupForm::load(&IniFile::default());
    let mut cat = 2;
    setup_frame(&ctx, &mut form, &mut cat, vec![]);
    assert!(!form.config.cues.predict && !form.config.cues.split_held);
    click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
    click_setting(&ctx, &mut form, &mut cat, "500");
    click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
    assert!(!form.config.cues.predict);
    let (_, text) = setup_frame(&ctx, &mut form, &mut cat, vec![]);
    assert!(!text.iter().any(|(s, _)| s == "提前时间" || s == "提示位置"));
    click_setting(&ctx, &mut form, &mut cat, "开启按键预测");
    assert_eq!(form.config.cues.lead_ms, 500);
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "恢复本页默认值"),
        SetupAction::Reset
    );
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "取消"),
        SetupAction::Cancel
    );
    assert_eq!(
        click_setting(&ctx, &mut form, &mut cat, "保存设置"),
        SetupAction::Save
    );
}

#[test]
fn theme_preview_cancel_restores_and_save_keeps_choice() {
    assert_eq!(
        resolve_setup_theme(UiTheme::ManorDark, UiTheme::WarmPaper, true),
        UiTheme::ManorDark
    );
    assert_eq!(
        resolve_setup_theme(UiTheme::ManorDark, UiTheme::WarmPaper, false),
        UiTheme::WarmPaper
    );
    assert_eq!(
        resolve_setup_theme(UiTheme::WarmPaper, UiTheme::ManorDark, false),
        UiTheme::ManorDark
    );
}
