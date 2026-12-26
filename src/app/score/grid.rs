//! 跟谱卡片的排版结果同时供绘制、可视区查询与播放跳转使用。
use crate::domain::notation::{FollowTextMode, ScorePreview};
use egui::{pos2, vec2, Rect};

pub(in crate::app) struct FollowGrid {
    pub width: f32,
    pub mode: FollowTextMode,
    pub stacked: bool,
    pub height: f32,
    pub cards: Vec<Card>,
}

pub(in crate::app) struct Card {
    pub rect: Rect,
}

impl FollowGrid {
    pub fn new(preview: &ScorePreview, mode: FollowTextMode, width: f32, stacked: bool) -> Self {
        let mut cards = Vec::with_capacity(preview.measures.len());
        let mut top = 0.;
        for m in &preview.measures {
            let height = if mode == FollowTextMode::Staff {
                116.
            } else {
                78. + if stacked {
                    m.stacked_rows.saturating_sub(1).min(5) as f32 * 32.
                } else {
                    0.
                }
            };
            cards.push(Card {
                rect: Rect::from_min_size(pos2(0., top), vec2(width, height)),
            });
            top += height;
        }
        Self {
            width,
            mode,
            stacked,
            height: top,
            cards,
        }
    }

    pub fn visible(&self, top: f32, bottom: f32) -> std::ops::Range<usize> {
        let start = self.cards.partition_point(|c| c.rect.bottom() <= top);
        let end = self.cards.partition_point(|c| c.rect.top() < bottom);
        start..end
    }
}

#[test]
fn visible_rows_respect_local_chord_heights() {
    use crate::domain::notation::build_score_preview;
    let mode = FollowTextMode::ScoreStyle;
    let v = build_score_preview("1 2\n( 1 3 5 )\n6 7", mode, 10);
    let grid = FollowGrid::new(&v, mode, 480., true);
    assert_eq!(grid.cards[0].rect.height(), grid.cards[2].rect.height());
    assert!(grid.cards[1].rect.height() > grid.cards[0].rect.height());
    assert_eq!(grid.visible(80., 125.), 1..2);
    assert_eq!(grid.visible(grid.height, grid.height + 100.), 3..3);
}
