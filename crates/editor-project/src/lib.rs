//! One episode from opening it to handing over the edit, and what is remembered in between.
//!
//! Everything here can block for as long as reading an hour of audio takes, so an app calls it
//! from a thread of its own. Nothing here writes beside the recordings except a [`handoff`].

mod episode;
mod explain;
mod failure;
mod follow;
mod habits;
pub mod handoff;
mod hearing;
mod helper;
mod library;
mod model;
mod moved;
mod net;
mod parts;
mod progress;
mod project;
mod show;
mod spectrum;
mod web;

pub use episode::{Episode, Input, LooseFile, Reel, TrackKind, episode, guess_kind, sources};
pub use explain::{Left, cut_mark, explain_cut, explain_left, explain_silence, left_mark};
pub use failure::{Failure, ProjectError, caught};
pub use follow::{Copy, follow};
pub use habits::{Habit, Setting};
pub use hearing::{Audio, listen, needs_model};
pub use helper::{Helper, Transcript};
pub use library::{Library, Recent};
pub use model::{Model, ModelFile, ModelState};
pub use moved::bring_over;
pub use net::NetError;
pub use parts::{Choice, Part};
pub use progress::{Progress, Step};
pub use project::{Answer, Flag, Project, ProjectTrack};
pub use show::{Preferences, Show, ShowStyle};

pub use editor_find::{FoundPart, PartKind, Phrases};

/// The result of nearly everything here.
pub type Result<T> = std::result::Result<T, ProjectError>;

/// Seconds as samples.
pub fn samples(seconds: f64, rate: u32) -> i64 {
    (seconds * f64::from(rate)).round() as i64
}
