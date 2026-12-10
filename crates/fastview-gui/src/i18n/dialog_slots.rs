//! The slot registry of the dialogs (language work, unit j3): the texts of push buttons, group captions, radio buttons
//! and check boxes that sit in a template's fixed rectangle. The dialog helpers (`dialogs::fit_dlg`) fit each such text
//! when it is drawn; these rows let the registry test prove that every shipped language fits without a cut. Widths are
//! the room the text has at 100 % in the template's pixels (a dialog unit is 1.5 px across): a button's face less 8, a
//! group's width less 20, a radio button's or check box's width less its 16-19 px mark. The dialog font is 11 px.
//!
//! Labels (static texts) are not fitted: they keep one unclipped line, as the original's do, so they are not here.

use super::fit::{Face, Slot};

const fn row(key: &'static str, id: &'static str, place: &'static str, width: f32) -> Slot {
    Slot { key, id, place, width, face: Face::Regular, size: 11.0, args: &[] }
}

const BUTTON: &str = "a dialog, a push button";
const GROUP: &str = "a dialog, the caption of a group box";
const RADIO: &str = "a dialog, the text of a radio button";
const CHECK: &str = "a dialog, the text of a check box";

/// The dialogs' registered slots (see [`super::fit::all_slots`]).
pub const DIALOG_SLOTS: &[Slot] = &[
    row("btn-ok", "button", BUTTON, 66.0),
    row("btn-cancel", "button", BUTTON, 66.0),
    row("btn-close", "button", BUTTON, 112.0),
    row("btn-yes", "button", BUTTON, 67.0),
    row("btn-no", "button", BUTTON, 67.0),
    row("btn-add", "button", BUTTON, 65.0),
    row("btn-delete", "button", BUTTON, 67.0),
    row("color-pick", "button", BUTTON, 71.0),
    row("print-properties", "button", BUTTON, 82.0),
    row("print-page-setup", "button", BUTTON, 172.0),
    row("print-preview", "button", BUTTON, 172.0),
    row("merge-sync", "button", "the merge bar, the Synchronize button", 92.0),
    row("merge-join", "button", "the merge bar, the Merge button", 92.0),
    row("freq-group-calc", "group", GROUP, 286.0),
    row("freq-group-values", "group", GROUP, 286.0),
    row("freq-group-norm", "group", GROUP, 286.0),
    row("freq-absolute", "radio", RADIO, 126.0),
    row("freq-percent", "radio", RADIO, 251.0),
    row("freq-by-fundamental", "radio", RADIO, 173.0),
    row("freq-by-rms", "radio", RADIO, 209.0),
    row("pdf-group-pages", "group", GROUP, 286.0),
    row("pdf-group-paper", "group", GROUP, 286.0),
    row("pdf-all", "radio", RADIO, 164.0),
    row("pdf-pages-colon", "radio", RADIO, 68.0),
    row("settings-utc", "radio", RADIO, 104.0),
    row("settings-local", "radio", RADIO, 149.0),
    row("pagesetup-group-paper", "group", GROUP, 316.0),
    row("pagesetup-group-orientation", "group", GROUP, 76.0),
    row("pagesetup-group-margins", "group", GROUP, 208.0),
    row("pagesetup-portrait", "radio", RADIO, 64.0),
    row("pagesetup-landscape", "radio", RADIO, 64.0),
    row("print-tick-oscillogram", "check", CHECK, 83.0),
    row("print-tick-frequency", "check", CHECK, 116.0),
    row("print-tick-vector", "check", CHECK, 116.0),
    row("print-tick-circle", "check", CHECK, 110.0),
    row("print-tick-differential", "check", CHECK, 164.0),
];
