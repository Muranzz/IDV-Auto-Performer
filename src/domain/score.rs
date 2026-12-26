//! Jianpu (numbered musical notation) parser.
//!
//! This is a behaviour-preserving port of the parsing logic in the upstream
//! AutoHotkey implementation (`resolve`, `note_parser`, `extra_length_parser`,
//! `bracket_*_parser`, `bpm_parser`, `tone_parser`, `rollback_parser`)
//! including its quirks:
//!
//! * `0` is not treated as a rest; it resolves to the base pitch (index 0 of
//!   the offset table, `base + 0`) just like the original.
//! * Chords `(...)` and multiplets `{...}` do not span lines: their state is
//!   reset at every line.
//! * `bpm` is only applied when `30 < bpm < 600` (unlike what the docs say).
//! * Notes outside the Identity V 36-key range (MIDI 48–83) are still emitted
//!   to MIDI, but carry `note: None` in the play list (and are skipped by the
//!   player).

use std::collections::BTreeMap;
use std::sync::OnceLock;

mod instruments;
mod model;
mod parser;
mod timeline;
mod token;
pub(crate) use instruments::*;
pub(crate) use model::*;
pub(crate) use parser::*;
pub(crate) use timeline::*;
pub(crate) use token::*;

#[cfg(test)]
mod tests;
