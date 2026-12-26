mod editor;
mod follow;
mod geometry;
pub(in crate::app) mod grid;
mod jianpu;
mod menu;
mod panel;
mod staff;
use geometry::ScoreTargets;
use jianpu::draw_jianpu_measure_card;
use staff::draw_staff_measure_card;
#[cfg(test)]
mod tests;

mod state;
pub(super) use state::FollowViewState;
