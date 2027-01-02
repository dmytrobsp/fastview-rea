//! The widget toolkit the views, panes and dialogs are built from. Leaf code: its own code never names `app`, `lanes`,
//! `views` or the other upper modules (`layering` tests that). One upward edge is known (#501): `scrollbar`'s menu is
//! `popmenu`, which names `lanes` and `views`.

pub(crate) mod controls;
pub(crate) mod dialog;
#[cfg(test)]
mod dialog_tests;
pub(crate) mod face;
pub(crate) mod input;
pub(crate) mod numfield;
pub(crate) mod panel;
#[cfg(test)]
mod panel_guide;
pub(crate) mod property_grid;
#[cfg_attr(not(test), expect(dead_code, reason = "the windows of the marks (#352, #353) are built on it in a unit of their own"))]
pub(crate) mod richedit;
pub(crate) mod scrollbar;
pub(crate) mod slimbar;
pub(crate) mod text;
pub(crate) mod tree;
