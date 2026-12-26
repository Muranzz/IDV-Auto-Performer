use egui::Rect;

mod actions;
mod bar;
mod controls;
mod geometry;
mod keyboard;
pub(in crate::app) use geometry::*;
#[derive(Clone, Copy)]
struct TransportFrame {
    card: Rect,
    enabled: bool,
    has_selection: bool,
    playing_game: bool,
    playing_preview: bool,
    pos_ms: i64,
    total_ms: i64,
    sec_s: i64,
    sec_e: i64,
}
