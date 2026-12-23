//! The widget toolkit the views, panes and dialogs are built from. Leaf code: it points down only (to `theme`, `dpi`,
//! `i18n`, `oscgeom` and the like), never up to `app`, `lanes` or `views` (`layering` tests it).

pub(crate) mod input;
pub(crate) mod scrollbar;
pub(crate) mod text;
