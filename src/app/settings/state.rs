use crate::app::design::UiTheme;
use crate::app::settings as ui_modals;
use crate::infra::storage::ini::IniFile;
use crate::services::preferences::DisplayOptions;
use crate::services::preferences::Settings;
use crate::services::update;
use std::path::PathBuf;

/// Editable copy of the persisted settings shown inside the setup modal.
/// Nothing is written back to `Settings` / `setting.ini` until the user saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::app) struct SetupForm {
    pub config: Settings,
    pub ui_theme: UiTheme,
    pub default_show_keys: bool,
    pub follow_text_mode: usize,
    pub stack_chords: bool,
}

impl SetupForm {
    pub(in crate::app) fn load(ini: &IniFile) -> Self {
        let display = DisplayOptions::load(ini);
        let mut config = Settings::from_ini(ini);
        config.mirror = update::normalize_mirror(config.mirror);
        config.log_level = config.log_level.clamp(0, 3);
        if !(0..=127).contains(&config.instrument) {
            config.instrument = 0;
        }
        Self {
            config,
            ui_theme: UiTheme::from_ini(ini.get("ui", "theme").unwrap_or("light")),
            default_show_keys: display.show_keys,
            follow_text_mode: display.mode.index(),
            stack_chords: display.stack_chords,
        }
    }
    pub(in crate::app) fn write(&self, ini: &mut IniFile) {
        self.config.write_options(ini);
        ini.set("ui", "theme", self.ui_theme.ini_str());
        DisplayOptions {
            mode: crate::domain::notation::FollowTextMode::from_index(self.follow_text_mode),
            show_keys: self.default_show_keys,
            stack_chords: self.stack_chords,
        }
        .write(ini);
    }
    pub(in crate::app) fn reset_page(&mut self, page: usize) {
        let d = Self::load(&IniFile::default());
        let c = &mut self.config;
        let v = &mut c.view;
        let defaults = d.config;
        let view = defaults.view;
        match page {
            0 => {
                self.ui_theme = d.ui_theme;
                v.topmost = view.topmost;
                c.close_to_tray = defaults.close_to_tray;
            }
            1 => {
                self.default_show_keys = d.default_show_keys;
                self.follow_text_mode = d.follow_text_mode;
                self.stack_chords = d.stack_chords;
                v.auto_scroll = view.auto_scroll;
                v.click_seek = view.click_seek;
                v.follow_on_start = view.follow_on_start;
            }
            2 => c.cues = defaults.cues,
            3 => {
                c.global_mode = defaults.global_mode;
                c.non_admin = defaults.non_admin;
                c.instrument = defaults.instrument;
                c.startup_music = defaults.startup_music;
                v.speed_index = view.speed_index;
                v.loop_enabled = view.loop_enabled;
            }
            4 => {
                v.library_filter = view.library_filter;
                v.remember_last = view.remember_last;
                v.double_listen = view.double_listen;
                v.show_format = view.show_format;
                v.show_tip = view.show_tip;
            }
            5 => c.import = defaults.import,
            6 => {
                c.mirror = defaults.mirror;
                c.log_level = defaults.log_level;
                c.auto_update = defaults.auto_update;
            }
            _ => {}
        }
    }

    pub(in crate::app) fn validate(&self) -> Result<(), (usize, &'static str)> {
        let cfg = &self.config;
        let bpm = cfg.import.bpm.trim();
        if !bpm.is_empty()
            && !bpm
                .parse::<f64>()
                .is_ok_and(|n| (31.0..=599.0).contains(&n))
        {
            return Err((5, "BPM 请填写 31 至 599，或留空使用原曲速度"));
        }
        Ok(())
    }
}

pub(in crate::app) struct PreferencesState {
    pub(in crate::app) ini_path: PathBuf,
    pub(in crate::app) settings: Settings,
    pub(in crate::app) setup_open: bool,
    pub(in crate::app) setup_category: usize,
    pub(in crate::app) setup_form: SetupForm,
    pub(in crate::app) license_tab: Option<ui_modals::LicenseTab>,
    /// Active UI palette theme (live-previewed in settings, persisted in ini).
    pub(in crate::app) ui_theme: UiTheme,
    /// Theme active when the settings modal was opened (cancel rollback target).
    pub(in crate::app) setup_initial_ui_theme: UiTheme,
    pub(in crate::app) setup_error: Option<String>,
}
#[cfg(test)]
mod setup_tests {
    use super::*;

    #[test]
    fn preferences_round_trip_without_changing_library_or_update_history() {
        let mut ini=IniFile::parse("[library]\npinned=keep.dms\nlast=first.dms\nseeded=1\n[update]\nlast=20261220\n[extra]\ncustom=42");
        let mut form = SetupForm::load(&ini);
        form.ui_theme = UiTheme::WarmPaper;
        form.stack_chords = false;
        form.follow_text_mode = 1;
        form.default_show_keys = false;
        let c = &mut form.config;
        c.global_mode = true;
        c.non_admin = true;
        c.close_to_tray = false;
        c.auto_update = false;
        c.startup_music = false;
        c.mirror = 12;
        c.instrument = 35;
        c.log_level = 3;
        c.cues = crate::services::preferences::CueOptions {
            predict: true,
            lead_ms: 500,
            split_held: true,
            attack_ms: 250,
            ruler: false,
        };
        c.view = crate::services::preferences::ViewOptions {
            auto_scroll: false,
            click_seek: false,
            follow_on_start: false,
            topmost: true,
            remember_last: false,
            library_filter: 2,
            double_listen: false,
            show_format: false,
            show_tip: false,
            speed_index: 5,
            loop_enabled: true,
        };
        c.import = crate::services::preferences::ImportDefaults {
            all_tracks: true,
            channel: 13,
            mode: 2,
            grid: 8,
            transpose: 4,
            key: 9,
            bpm: "93.5".into(),
            fold: false,
            sustain: true,
            triplets: false,
        };
        let original = form.clone();
        form.write(&mut ini);
        let loaded = IniFile::parse(&ini.to_string());
        assert_eq!(SetupForm::load(&loaded), form);
        for (section, key, value) in [
            ("library", "last", "first.dms"),
            ("library", "pinned", "keep.dms"),
            ("library", "seeded", "1"),
            ("update", "last", "20261220"),
            ("extra", "custom", "42"),
        ] {
            assert_eq!(loaded.get(section, key), Some(value));
        }
        form.reset_page(2);
        let mut expected = original.clone();
        expected.config.cues = Default::default();
        assert_eq!(form, expected);
        for page in 0..7 {
            form.reset_page(page);
        }
        let mut defaults = SetupForm::load(&IniFile::default());
        defaults.config.last_update = "20261220".to_owned();
        assert_eq!(form, defaults);
    }

    #[test]
    fn old_files_and_invalid_indices_use_safe_defaults() {
        let old = SetupForm::load(&IniFile::parse(
            "[ui]\ntheme=light\nfollowTextMode=key\nshowKeysDefault=0\n[update]\ninst=44",
        ));
        assert_eq!(old.ui_theme, UiTheme::WarmPaper);
        assert_eq!(old.follow_text_mode, 0);
        assert!(!old.default_show_keys);
        assert_eq!(old.config.instrument, 44);
        assert_eq!(old.config.cues, Default::default());
        let bad=SetupForm::load(&IniFile::parse("[ui]\nattackMs=0\npredictionPosition=3\npredictionLeadMs=-1\n[library]\ndefaultFilter=6\n[practice]\nspeedIndex=100\n[midiImport]\nchannel=-1\nkey=13\nmode=8\nbpm=NaN\ntranspose=5\ngrid=3\n[update]\nmirror=-2"));
        assert_eq!(bad, SetupForm::load(&IniFile::default()));
    }

    #[test]
    fn defaults_preserve_explicit_choices_and_ignore_legacy_urls() {
        let default = SetupForm::load(&IniFile::default());
        assert_eq!(default.ui_theme, UiTheme::WarmPaper);
        assert_eq!(default.config.instrument, 0);
        assert_eq!(Settings::default().instrument, 0);
        let mut old = SetupForm::load(&IniFile::parse(
            "[ui]\ntheme=dark\n[update]\ninst=127\nproxy=old\nfeed=old",
        ));
        assert_eq!(old.ui_theme, UiTheme::ManorDark);
        assert_eq!(old.config.instrument, 127);
        old.reset_page(0);
        old.reset_page(3);
        assert_eq!(old, default);
    }

    #[test]
    fn validation_reports_the_right_page() {
        let mut f = SetupForm::load(&IniFile::default());
        for bpm in ["30", "600", "NaN", "∞", "abc"] {
            f.config.import.bpm = bpm.into();
            assert_eq!(f.validate().unwrap_err().0, 5);
        }
        f.config.import.bpm = " 120.5 ".into();
        assert_eq!(f.validate(), Ok(()));
    }
}
