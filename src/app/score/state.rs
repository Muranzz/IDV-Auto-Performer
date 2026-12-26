use crate::app::score::grid as follow_grid;
use std::sync::Arc;

pub(in crate::app) struct FollowViewState {
    /// Whether the 36-key drawer below the practice transport is expanded now.
    pub(in crate::app) show_key_preview: bool,
    /// Score card tab: true = card-based jianpu preview, false = raw text view.
    pub(in crate::app) score_follow_view: bool,
    /// Display mode of the follow score grid (五线谱 / 简谱).
    pub(in crate::app) follow_text_mode: crate::domain::notation::FollowTextMode,
    /// Transient click-press flash on the 36-key drawer (midi, click instant).
    pub(in crate::app) key_click_flash: Option<(u8, std::time::Instant)>,
    /// Whether the `⋯` sheet-actions popup menu is open.
    pub(in crate::app) score_more_open: bool,
    /// 简谱和弦纵排。
    pub(in crate::app) stack_chords: bool,
    /// 当前跟谱模式下按实际可用宽度排版的卡片。
    pub(in crate::app) follow_grid: Option<follow_grid::FollowGrid>,
    pub(in crate::app) previews:
        [Option<(u32, bool, Arc<crate::domain::notation::ScorePreview>)>; 2],
    pub(in crate::app) follow_last_row: Option<(usize, u32)>,
    /// Whether the previous frame had live transport for score-follow.
    pub(in crate::app) follow_was_live: bool,
}

use crate::services::preferences::DisplayOptions;
impl FollowViewState {
    pub(in crate::app) fn display_options(&self) -> DisplayOptions {
        DisplayOptions {
            mode: self.follow_text_mode,
            stack_chords: self.stack_chords,
            show_keys: self.show_key_preview,
        }
    }
}
