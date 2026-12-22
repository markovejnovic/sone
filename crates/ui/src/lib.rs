//! The controls dial is built from (design.md section 5).
//!
//! Every component reads its colours from the [`dial_kit::theme::Theme`] global and takes its
//! sizes from the caller, which lays the screen out with `dial_kit::layout`. Components that
//! remember something between frames (a key's press, an LED's fade, a fader's drag) keep it in
//! `window.use_keyed_state` under the element id the caller gives them.

pub mod fader;
pub mod flash;
pub mod gesture;
pub mod icon;
pub mod key;
pub mod legend;
pub mod motion;
pub mod picture;
pub mod print;
pub mod ruler;
pub mod shadow;
pub mod tooltip;
