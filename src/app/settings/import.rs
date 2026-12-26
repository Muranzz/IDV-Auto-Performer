use super::*;
pub(in crate::app) fn paint_import_defaults(
    ui: &mut egui::Ui,
    m: &mut crate::services::preferences::ImportDefaults,
    t: &Palette,
) {
    use crate::domain::midi_import::KEY_NAMES;
    group(ui, t, "选轨与声部", |g| {
        g.pair(
            "默认轨道",
            "可在导入时指定单一轨道",
            ["智能选轨", "全部轨道"],
            &mut m.all_tracks,
        );
        let channel_name = |i| match i {
            0 => "全部通道".to_owned(),
            1 => "跳过鼓轨".to_owned(),
            _ => format!("通道 {}", i - 1),
        };
        g.combo(
            "通道",
            "鼓轨通常使用通道 10",
            &channel_name(m.channel),
            |ui| {
                for i in 0..=17 {
                    ui.selectable_value(&mut m.channel, i, channel_name(i));
                }
            },
        );
        g.choice(
            "转换模式",
            "决定如何处理同时发声的音符",
            &["简化和弦", "单旋律", "多声部"],
            &mut m.mode,
        );
    });
    group(ui, t, "速度与节奏", |g| {
        g.edit("默认 BPM", "可填写 31 至 599", "自动识别", &mut m.bpm);
        let mut grid = usize::from(m.grid == 8);
        g.choice(
            "量化网格",
            "网格越细，保留的节奏细节越多",
            &["1/16", "1/8"],
            &mut grid,
        );
        m.grid = [16, 8][grid];
        g.switch("识别三连音", "保留适合三等分节奏的音符组", &mut m.triplets);
        g.switch("应用延音踏板", "根据 MIDI 踏板事件延长音符", &mut m.sustain);
    });
    group(ui, t, "调性与音域", |g| {
        let key_name = |i: usize| {
            if i == 0 {
                "自动识别"
            } else {
                KEY_NAMES[i - 1]
            }
        };
        g.combo(
            "调号",
            "设置简谱的 1 所对应的音高",
            key_name(m.key),
            |ui| {
                for i in 0..=KEY_NAMES.len() {
                    ui.selectable_value(&mut m.key, i, key_name(i));
                }
            },
        );
        let shifts = [
            "自动适配",
            "降低两个八度",
            "降低一个八度",
            "升高一个八度",
            "升高两个八度",
        ];
        g.combo(
            "移调",
            "统一调整整首乐谱的音高",
            shifts[m.transpose],
            |ui| {
                for (i, label) in shifts.iter().enumerate() {
                    ui.selectable_value(&mut m.transpose, i, *label);
                }
            },
        );
        g.switch(
            "折叠超出音域的音符",
            "将越界音符按八度移回 36 键音域",
            &mut m.fold,
        );
    });
}
