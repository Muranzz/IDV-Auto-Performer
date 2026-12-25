//! 跟谱卡片的排版结果同时供绘制、可视区查询与播放跳转使用。
use super::egui::{pos2, vec2, Rect};
use crate::score_view::{
    FollowTextMode, PreviewMeasure, ScorePreview, KEY_CAP, KEY_GAP, KEY_MARK, KEY_PADDING,
    KEY_UNIT_GAP,
};

const GAP: f32 = 8.;
const MIN_CARD: f32 = 184.;
const ROW_PITCH: f32 = 29.;

pub(super) struct FollowGrid {
    pub width: f32,
    pub mode: FollowTextMode,
    pub stacked: bool,
    pub height: f32,
    pub cards: Vec<Card>,
}

pub(super) struct Card {
    pub rect: Rect,
    pub strips: Vec<KeyStrip>,
}

/// 一个按键组占用的一行。超宽和弦的各行仍引用同一组高亮索引。
pub(super) struct KeyStrip {
    pub start: usize,
    pub end: usize,
    pub x: f32,
    pub y: f32,
    pub width: f32,
}

pub(super) fn token_width(token: &str) -> f32 {
    match token {
        "(" | ")" | "{" | "}" => KEY_MARK,
        _ => KEY_CAP,
    }
}

fn strip_width(tokens: &[&str]) -> f32 {
    tokens.iter().map(|t| token_width(t)).sum::<f32>()
        + tokens.len().saturating_sub(1) as f32 * KEY_GAP
}

fn key_card(m: &PreviewMeasure, width: f32) -> Card {
    let tokens: Vec<_> = m.text.split_whitespace().collect();
    let room = width - KEY_PADDING * 2.;
    let mut strips = Vec::with_capacity(m.wrap_units.len());
    let mut x = 0.;
    let mut y = 36.;
    for &(a, b) in &m.wrap_units {
        let size = strip_width(&tokens[a..=b]);
        if x > 0. && x + size > room {
            y += ROW_PITCH;
            x = 0.;
        }
        if size <= room {
            strips.push(KeyStrip {
                start: a,
                end: b,
                x: KEY_PADDING + x,
                y,
                width: size,
            });
            x += size + KEY_UNIT_GAP;
            continue;
        }
        // 仅当整个和弦超过整行宽度时才在内部换行。左右括号各保留一个，
        // 预留等宽缩进，均分各行键数，避免最后一行只剩一个键或右括号。
        let bracketed = tokens[a] == "(" && tokens[b] == ")";
        let count = b + 1 - a - 2 * usize::from(bracketed);
        let indent = if bracketed { KEY_MARK + KEY_GAP } else { 0. };
        let capacity =
            (((room - 2. * indent + KEY_GAP) / (KEY_CAP + KEY_GAP)).floor() as usize).max(1);
        let rows = count.div_ceil(capacity);
        let mut start = a;
        for row in 0..rows {
            if row > 0 {
                y += ROW_PITCH;
            }
            let keys = count / rows + usize::from(row < count % rows);
            let len = keys
                + usize::from(bracketed && row == 0)
                + usize::from(bracketed && row + 1 == rows);
            let end = start + len - 1;
            let w = strip_width(&tokens[start..=end]);
            strips.push(KeyStrip {
                start,
                end,
                x: KEY_PADDING + if row == 0 { 0. } else { indent },
                y,
                width: w,
            });
            start = end + 1;
        }
        x = room;
    }
    Card {
        rect: Rect::from_min_size(pos2(0., 0.), vec2(width, y + 28.)),
        strips,
    }
}

impl FollowGrid {
    pub fn new(preview: &ScorePreview, mode: FollowTextMode, width: f32, stacked: bool) -> Self {
        let mut cards = Vec::with_capacity(preview.measures.len());
        let mut top = 0.;
        if mode == FollowTextMode::KeyMap {
            // 短句按实际宽度共用一行。宽和弦可独占全宽，其他行保持原有密度。
            let mut start = 0;
            while start < preview.measures.len() {
                let mut widths = Vec::with_capacity(4);
                let mut used = 0.;
                for m in preview.measures[start..].iter().take(4) {
                    let mut natural = 2. * KEY_PADDING;
                    for token in m.text.split_whitespace() {
                        natural += token_width(token) + KEY_GAP;
                    }
                    natural += m.wrap_units.len().saturating_sub(1) as f32
                        * (KEY_UNIT_GAP - KEY_GAP)
                        - KEY_GAP;
                    let w = natural.max(MIN_CARD).min(width);
                    let gap = if widths.is_empty() { 0. } else { GAP };
                    if !widths.is_empty() && used + gap + w > width {
                        break;
                    }
                    widths.push(w);
                    used += gap + w;
                }
                let extra = (width - used) / widths.len() as f32;
                let mut left = 0.;
                let mut height = 0_f32;
                for w in widths {
                    let mut card = key_card(&preview.measures[start], w + extra);
                    card.rect = card.rect.translate(vec2(left, top));
                    left += card.rect.width() + GAP;
                    height = height.max(card.rect.height());
                    cards.push(card);
                    start += 1;
                }
                top += height + GAP;
            }
        } else {
            let h = if mode == FollowTextMode::Staff {
                112.
            } else {
                62. + if stacked {
                    preview.stack_size.saturating_sub(1) as f32 * 30.
                } else {
                    0.
                }
            };
            for _ in &preview.measures {
                cards.push(Card {
                    rect: Rect::from_min_size(pos2(0., top), vec2(width, h)),
                    strips: Vec::new(),
                });
                top += h + GAP;
            }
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
        // 同一行的卡片高度可能不同，只有上边缘保证单调。保留跨过视口上缘的整行。
        let end = self.cards.partition_point(|c| c.rect.top() < bottom);
        let mut first = self.cards[..end].partition_point(|c| c.rect.top() < top);
        if first > 0 {
            let y = self.cards[first - 1].rect.top();
            let row = self.cards[..first].partition_point(|c| c.rect.top() < y);
            if self.cards[row..first].iter().any(|c| c.rect.bottom() > top) {
                first = row;
            }
        }
        first..end
    }
}

#[test]
fn scrolling_keeps_tall_cards_next_to_short_cards() {
    let make = |y, h| Card {
        rect: Rect::from_min_size(pos2(0., y), vec2(180., h)),
        strips: vec![],
    };
    let grid = FollowGrid {
        width: 400.,
        mode: FollowTextMode::KeyMap,
        stacked: false,
        height: 200.,
        cards: vec![make(0., 125.), make(0., 65.), make(133., 65.)],
    };
    assert_eq!(grid.visible(80., 130.), 0..2);
    assert_eq!(grid.visible(130., 158.), 2..3);
    assert_eq!(grid.visible(205., 300.), 3..3);
}
