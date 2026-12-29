//! The slot registry of the dialogs (language work, unit j3): the texts of push buttons, group captions, radio buttons
//! and check boxes that sit in a template's fixed rectangle. The dialog helpers (`dialogs::fit_dlg`) fit each such text
//! when it is drawn; these rows let the registry test prove that every shipped language fits without a cut. Widths are
//! the room the text has at 100 % in the template's pixels (a dialog unit is 1.5 px across): a button's face (the rectangle less 2) less 8, a
//! group's width less 20, a radio button's or check box's width less its 16-19 px mark. The dialog font is 11 px.
//!
//! The one-line static texts (`dialogs::win_label_fit`) are here too, with their whole room: up to the control that
//! follows on their line (an edit, the value column), not only the template rectangle's width. Texts from a file and
//! wrapped statics (a taller rectangle) are not slots.
//!
//! Every width is in pixels of the 6 x 13 base units (what the templates are laid out in); the slots are `dialog`
//! slots, so the registry test scales them with `dpi::dlg_x` and `dpi::dlg_font`, as the dialogs draw. A push button's
//! room is its face (the rectangle shrunk by 1 px a side) less 8.

use super::fit::{Face, Slot};

const fn row(key: &'static str, id: &'static str, place: &'static str, width: f32) -> Slot {
    Slot { key, id, place, width, face: Face::Regular, size: 11.0, args: &[], dialog: true, area: false }
}

const BUTTON: &str = "a dialog, a push button";
const GROUP: &str = "a dialog, the caption of a group box";
const RADIO: &str = "a dialog, the text of a radio button";
const LABEL: &str = "a dialog, a static text (its room runs up to the next control on the line)";
const CHECK: &str = "a dialog, the text of a check box";

/// A quantity's heading in the display limits' window.
const fn heading(key: &'static str) -> Slot {
    Slot { face: Face::Bold, size: 12.0, ..row(key, "heading", "the display limits' window, a quantity's heading", 328.0) }
}

/// The dialogs' registered slots (see [`super::fit::all_slots`]).
pub const DIALOG_SLOTS: &[Slot] = &[
    row("btn-ok", "button", BUTTON, 65.0),
    row("btn-cancel", "button", BUTTON, 65.0),
    row("btn-close", "button", BUTTON, 110.0),
    row("btn-yes", "button", BUTTON, 65.0),
    row("btn-no", "button", BUTTON, 65.0),
    row("btn-add", "button", BUTTON, 63.0),
    row("btn-delete", "button", BUTTON, 65.0),
    row("color-pick", "button", BUTTON, 69.0),
    row("print-properties", "button", BUTTON, 80.0),
    row("print-page-setup", "button", BUTTON, 170.0),
    row("print-preview", "button", BUTTON, 170.0),
    row("merge-sync", "button", "the merge bar, the Synchronize button", 90.0),
    row("merge-join", "button", "the merge bar, the Merge button", 90.0),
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
    row("print-at-100", "check", CHECK, 190.0),
    row("print-tick-oscillogram", "check", CHECK, 83.0),
    row("print-tick-frequency", "check", CHECK, 116.0),
    row("print-tick-vector", "check", CHECK, 116.0),
    row("print-tick-circle", "check", CHECK, 110.0),
    row("print-tick-differential", "check", CHECK, 164.0),
    row("color-hue", "label", LABEL, 63.0),
    row("color-saturation", "label", LABEL, 63.0),
    row("color-lightness", "label", LABEL, 63.0),
    row("color-red", "label", LABEL, 52.5),
    row("color-green", "label", LABEL, 52.5),
    row("color-blue", "label", LABEL, 52.5),
    row("freq-periods", "label", LABEL, 181.5),
    row("freq-harmonics", "label", LABEL, 180.0),
    row("print-name", "label", LABEL, 54.0),
    row("print-state", "label", LABEL, 79.5),
    row("print-type", "label", LABEL, 81.0),
    row("print-place", "label", LABEL, 81.0),
    row("print-comment", "label", LABEL, 81.0),
    row("pagesetup-size", "label", LABEL, 70.0),
    row("pagesetup-source", "label", LABEL, 70.0),
    row("pagesetup-left", "label", LABEL, 44.0),
    row("pagesetup-top", "label", LABEL, 44.0),
    row("pagesetup-right", "label", LABEL, 44.0),
    row("pagesetup-bottom", "label", LABEL, 44.0),
    row("fileparams-channels", "label", LABEL, 144.0),
    row("fileparams-analog", "label", LABEL, 144.0),
    row("fileparams-digital", "label", LABEL, 144.0),
    row("fileparams-samples", "label", LABEL, 144.0),
    row("fileparams-line-freq", "label", LABEL, 144.0),
    row("fileparams-station", "label", LABEL, 144.0),
    row("fileparams-device", "label", LABEL, 144.0),
    row("fileparams-start", "label", LABEL, 144.0),
    row("fileparams-trigger", "label", LABEL, 144.0),
    row("fileparams-duration", "label", LABEL, 144.0),
    row("fileparams-sample-rate", "label", LABEL, 144.0),
    row("fileparams-encoding", "label", LABEL, 144.0),
    heading("quantity-voltage"),
    heading("quantity-current"),
    heading("quantity-none"),
    heading("quantity-adc"),
    row("limits-upper", "label", LABEL, 166.0),
    row("limits-lower", "label", LABEL, 166.0),
    Slot { args: &[("count", 888.0)], ..row("limits-channels", "label", LABEL, 328.0) },
    Slot { args: &[("count", 888.0)], ..row("limits-channels-widest", "label", LABEL, 328.0) },
    row("settings-dst-folder", "label", LABEL, 607.5),
];
