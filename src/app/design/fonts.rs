#[cfg(test)]
use crate::app::design::UiTheme;

use eframe::egui;
#[cfg(test)]
use egui::Color32;
use egui::{FontFamily, FontId};

#[cfg(test)]
mod theme_tests {
    use super::*;

    #[test]
    fn ui_theme_ini_roundtrip_and_default() {
        assert_eq!(UiTheme::from_ini("dark"), UiTheme::ManorDark);
        assert_eq!(UiTheme::from_ini("light"), UiTheme::WarmPaper);
        assert_eq!(UiTheme::from_ini("unknown"), UiTheme::WarmPaper);
        assert_eq!(UiTheme::from_ini(""), UiTheme::WarmPaper);
        for th in [UiTheme::ManorDark, UiTheme::WarmPaper] {
            assert_eq!(UiTheme::from_ini(th.ini_str()), th);
        }
    }

    #[test]
    fn monospace_family_advances_digits_and_letters_equally() {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);
        let mut widths = (0.0, 0.0, 0.0);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let m = |s: &str| {
                ctx.fonts(|f| {
                    f.layout_no_wrap(
                        s.to_string(),
                        FontId::new(13.0, FontFamily::Monospace),
                        Color32::BLACK,
                    )
                    .size()
                    .x
                })
            };
            widths = (m("1"), m("W"), m("-"));
        });
        assert!((widths.0 - widths.1).abs() < 0.05);
        assert!((widths.0 - widths.2).abs() < 0.05);
    }
}

pub(in crate::app) const UI_FONT_ID: &str = "huakang_pop_w5";

pub(in crate::app) fn title_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Brand".into()))
}

pub(in crate::app) fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // 制谱字体独立于界面与文本编辑器。
    fonts.font_data.insert(
        "Bravura".into(),
        egui::FontData::from_static(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/fonts/Bravura.otf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("Bravura".into()), vec!["Bravura".into()]);
    let mut digits = fonts.families[&FontFamily::Proportional].clone();
    if let Ok(data) = std::fs::read(r"C:\Windows\Fonts\timesbd.ttf") {
        fonts
            .font_data
            .insert("score_digits".into(), egui::FontData::from_owned(data));
        digits.insert(0, "score_digits".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("Jianpu".into()), digits);

    // 装饰字体只用于标题，正文与制谱继续沿用原有字体。
    fonts.font_data.insert(
        "hanyi_idv".into(),
        egui::FontData::from_static(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/fonts/hanyi_idv.ttf"
        ))),
    );
    fonts.font_data.insert(
        UI_FONT_ID.to_string(),
        egui::FontData::from_static(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/assets/fonts/huakang_pop_w5.ttf"
        ))),
    );

    // System CJK font / default fonts remain as fallbacks for rare characters
    // or symbols that the bundled fonts do not cover.
    let mut fallback_ids: Vec<String> = Vec::new();
    for path in [
        "C:\\Windows\\Fonts\\msyh.ttc",
        "C:\\Windows\\Fonts\\simhei.ttf",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ] {
        if let Ok(data) = std::fs::read(path) {
            fonts
                .font_data
                .insert("cjk_fallback".to_string(), egui::FontData::from_owned(data));
            fallback_ids.push("cjk_fallback".to_string());
            break;
        }
    }
    let mut consolas_id: Option<String> = None;
    if let Ok(data) = std::fs::read("C:\\Windows\\Fonts\\consola.ttf") {
        fonts
            .font_data
            .insert("consolas".to_string(), egui::FontData::from_owned(data));
        consolas_id = Some("consolas".to_string());
    }

    let default_prop = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let default_mono = fonts
        .families
        .get(&egui::FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();

    let dedup = |mut ids: Vec<String>| -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in ids.drain(..) {
            if !out.contains(&id) {
                out.push(id);
            }
        }
        out
    };

    let mut prop_ids = fallback_ids.clone();
    prop_ids.push(UI_FONT_ID.to_string());
    prop_ids.extend(default_prop);
    let mut titles = vec!["hanyi_idv".to_owned()];
    titles.extend(prop_ids.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name("Brand".into()), titles);
    fonts
        .families
        .insert(egui::FontFamily::Proportional, dedup(prop_ids));

    // Monospace slots (score editor, beat numbers) put Consolas first so ASCII
    // digits and dashes are genuinely fixed-width; CJK glyphs still fall back
    // to the system CJK face and the bundled POP face.
    let mut mono_ids: Vec<String> = Vec::new();
    if let Some(cid) = consolas_id {
        mono_ids.push(cid);
    }
    mono_ids.extend(default_mono);
    mono_ids.extend(fallback_ids);
    mono_ids.push(UI_FONT_ID.to_string());
    fonts
        .families
        .insert(egui::FontFamily::Monospace, dedup(mono_ids));

    ctx.set_fonts(fonts);
}

pub(in crate::app) fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/icon.ico"
    )))
    .ok()?
    .to_rgba8();
    let (w, h) = (img.width(), img.height());
    Some((img.into_raw(), w, h))
}

/// 512px transparent PNG used inside the UI (title bar brand mark, empty
/// state, settings header). Falls back to `None` if decoding fails.
pub(in crate::app) fn load_icon_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/assets/icon.png"
    )))
    .ok()?
    .to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let color = egui::ColorImage::from_rgba_unmultiplied([w, h], &img.into_raw());
    Some(ctx.load_texture("app_icon", color, egui::TextureOptions::LINEAR))
}

pub fn load_window_icon() -> Option<egui::IconData> {
    let (rgba, width, height) = load_icon_rgba()?;
    Some(egui::IconData {
        rgba,
        width,
        height,
    })
}
