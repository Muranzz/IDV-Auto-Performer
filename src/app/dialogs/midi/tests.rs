use super::*;
use crate::domain::midi_import::{parse_midi_bytes, ConvertMode, TrackSelect};

#[test]
fn import_opens_empty_and_requests_file_only_on_click() {
    let mut form = MidiImportForm::with_defaults(&Default::default());
    form.refresh_preview();
    assert!(
        form.open && form.source_path.is_none() && form.parsed.is_none() && form.preview.is_none()
    );
    let ctx = egui::Context::default();
    setup_fonts(&ctx);
    let rect = Rect::from_min_size(egui::pos2(40., 40.), egui::vec2(600., 320.));
    let frame = |events| {
        let mut pick = false;
        let _ = ctx.run(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    pick = midi_file_area(ui, rect, None, &palette(UiTheme::WarmPaper));
                });
            },
        );
        pick
    };
    assert!(!frame(vec![]));
    let pos = rect.center();
    for pressed in [true, false] {
        assert_eq!(
            frame(vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default()
                }
            ]),
            !pressed
        );
    }
}

#[test]
fn import_defaults_reach_converter() {
    let prefs = crate::services::preferences::ImportDefaults {
        all_tracks: true,
        channel: 17,
        mode: 2,
        grid: 8,
        transpose: 1,
        key: 12,
        bpm: "95.5".into(),
        fold: false,
        sustain: true,
        triplets: false,
    };
    let form = MidiImportForm::with_defaults(&prefs);
    let file = parse_midi_bytes(
        b"MThd\0\0\0\x06\0\0\0\x01\0\x60MTrk\0\0\0\x0c\0\x90\x3c\x40\x60\x80\x3c\0\0\xff\x2f\0",
    )
    .unwrap();
    let opts = form.build_options(&file);
    assert_eq!(opts.track_select, TrackSelect::All);
    assert_eq!(opts.mode, ConvertMode::Polyphonic);
    assert_eq!(
        (opts.channel, opts.grid, opts.transpose),
        (Some(15), 8, Some(-24))
    );
    assert_eq!(opts.key.as_deref(), Some(KEY_NAMES[11]));
    assert_eq!(opts.bpm, Some(95.5));
    assert!(!opts.fold && opts.sustain && !opts.triplets && !opts.skip_drums);
    let mut form = form;
    form.full_performance(&file);
    let opts = form.build_options(&file);
    assert_eq!(opts.track_select, TrackSelect::All);
    assert_eq!(opts.mode, ConvertMode::Polyphonic);
    assert!(opts.fold && opts.sustain && opts.triplets && opts.skip_drums);
    assert_eq!(
        (opts.grid, opts.key, opts.transpose, opts.bpm, opts.channel),
        (16, None, None, None, None)
    );
}

#[test]
fn recognizes_midi_extensions_only() {
    assert!(is_midi_path(Path::new("a.mid")));
    assert!(is_midi_path(Path::new("B.MIDI")));
    assert!(!is_midi_path(Path::new("a.txt")));
    assert!(!is_midi_path(Path::new("a.dms")));
    assert!(!is_midi_path(Path::new("midfile")));
}
