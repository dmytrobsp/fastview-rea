//! The marks on the oscillogram (#352, #353): intervals, moments, levels and texts on its channels.
//!
//! [`model`] is what a mark is, [`bind`] how the marks of a document follow its channels, and their steps in the history,
//! [`values`] what their live values read, [`set`] their form in the settings file, [`draw`] how they look and are hit,
//! [`window`] the window of their text. They still look and are placed as the review elements of versions before 0.12: a
//! moment over the whole plot, an interval as an area.

pub(crate) mod bind;
pub(crate) mod draw;
pub(crate) mod model;
pub(crate) mod set;
mod values;
pub(crate) mod window;

pub(crate) use bind::{DroppedMark, MarksStep};
pub(crate) use draw::{hit, paint, Geo};
#[cfg(test)]
pub(crate) use model::End;
pub(crate) use model::{Kept, Mark, MarkId, MarkKind, Part, Under};
pub(crate) use window::MarkEdit;

#[cfg(test)]
mod tests;
