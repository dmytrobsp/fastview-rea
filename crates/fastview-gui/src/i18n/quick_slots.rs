//! The slot registry of the Quick-analysis sheet, the formula editor and the file finder (language work, unit j2):
//! every translated text that sits in a fixed rectangle of those dialogs' templates. The dialog helpers
//! (`dialogs::win_label_fit`, `fit_dlg` in the buttons, groups, radios and check boxes) fit each text when it is drawn;
//! these rows let `every_registered_text_fits_its_slot` prove that every shipped language fits without a cut.
//! Widths are the room the text has in the template's pixels (a dialog unit is 1.5 px across): a label's rectangle
//! (a right-aligned one up to its neighbour), a push button's face less 8, a group's width less 20, a radio button's
//! or check box's width less its 16 / 19 px mark, a list column's width less its inset (and the sort image).
//! Several rows of a key are the same text in several places of the sheet (its pages), the narrowest registered.

use super::fit::{Face, Slot};

const fn row(key: &'static str, id: &'static str, place: &'static str, width: f32) -> Slot {
    Slot { key, id, place, width, face: Face::Regular, size: 11.0, args: &[], dialog: true, area: false }
}

const BUTTON: &str = "a Quick-analysis, formula or finder dialog, a push button";
const GROUP: &str = "a Quick-analysis page, the caption of a group box";
const RADIO: &str = "a Quick-analysis page, the text of a radio button";
const LABEL: &str = "a Quick-analysis, formula or finder dialog, a static text (its room runs up to the next control)";
const CHECK: &str = "a Quick-analysis or finder dialog, the text of a check box";
const COLUMN: &str = "a list's column header (formula editor, file finder)";

/// The registered slots of the three dialogs (see [`super::fit::all_slots`]).
pub const QUICK_SLOTS: &[Slot] = &[
    row("quick-itr", "page", LABEL, 36.0),
    row("quick-itr-note", "page", LABEL, 153.0),
    row("quick-isolated-note", "page", LABEL, 243.0),
    row("quick-uni", "page", LABEL, 24.0),
    row("quick-uik", "page", LABEL, 24.0),
    row("quick-comp-title", "page", LABEL, 405.0),
    row("quick-x1", "page", LABEL, 63.0),
    row("quick-r1", "page", LABEL, 63.0),
    row("quick-x0", "page", LABEL, 63.0),
    row("quick-r0", "page", LABEL, 63.0),
    row("quick-xm", "page", LABEL, 63.0),
    row("quick-rm", "page", LABEL, 61.5),
    row("quick-f0", "page", LABEL, 49.5),
    row("quick-fm", "page", LABEL, 52.5),
    row("quick-i0-note", "page", LABEL, 358.5),
    row("quick-arms-count", "page", LABEL, 135.0),
    row("quick-phases-count", "page", LABEL, 108.0),
    row("quick-current-arm", "page", LABEL, 99.0),
    row("quick-by-reduction-ratio-colon", "page", LABEL, 225.0),
    row("quick-by-ct-ratio-colon", "page", LABEL, 225.0),
    row("quick-by-power-colon", "page", LABEL, 195.0),
    row("quick-by-rated-current-colon", "page", LABEL, 195.0),
    row("quick-k-reduction", "page", LABEL, 45.0),
    row("quick-k-ct", "by-ct", LABEL, 40.5),
    row("quick-k-ct", "by-power", LABEL, 36.0),
    row("quick-k-ct-base", "page", LABEL, 43.5),
    row("quick-s-rated", "page", LABEL, 63.0),
    row("quick-u-rated", "page", LABEL, 63.0),
    row("quick-i-rated", "page", LABEL, 54.0),
    row("quick-group-colon", "page", LABEL, 42.0),
    row("quick-k-restraint", "page", LABEL, 72.0),
    row("quick-phase-voltages", "page", RADIO, 111.5),
    row("quick-line-voltages", "page", RADIO, 123.5),
    row("quick-calculated", "page", RADIO, 104.0),
    row("quick-measured", "page", RADIO, 119.0),
    row("quick-measured-voltage", "page", RADIO, 92.0),
    row("quick-u0-from-phase", "page", RADIO, 144.5),
    row("quick-u0-from-delta", "page", RADIO, 137.0),
    row("quick-per-unit", "page", RADIO, 231.5),
    row("quick-per-coeff", "page", RADIO, 173.0),
    row("quick-by-power", "page", RADIO, 74.0),
    row("quick-by-rated-current", "page", RADIO, 123.5),
    row("quick-by-reduction-ratio", "page", RADIO, 162.5),
    row("quick-by-ct-ratio", "page", RADIO, 195.5),
    row("quick-conn-none", "page", RADIO, 80.0),
    row("quick-conn-sequences", "page", RADIO, 137.0),
    row("quick-conn-delta", "page", RADIO, 128.0),
    row("quick-restraint-sum", "page", RADIO, 141.5),
    row("quick-restraint-diff", "page", RADIO, 111.5),
    row("quick-restraint-max", "page", RADIO, 129.5),
    row("quick-calc-ib", "page", CHECK, 134.0),
    row("quick-off", "symmetric-currents", CHECK, 110.0),
    row("quick-off", "symmetric-voltages", CHECK, 149.0),
    row("quick-off", "zero-voltages", CHECK, 98.0),
    row("quick-remove-i0", "page", CHECK, 86.0),
    row("finder-recursive", "page", CHECK, 147.5),
    row("quick-currents", "page", GROUP, 439.0),
    row("quick-voltages", "page", GROUP, 439.0),
    row("quick-zero-i-group", "page", GROUP, 457.0),
    row("quick-zero-u-group", "page", GROUP, 457.0),
    row("quick-phase-i0-group", "page", GROUP, 452.5),
    row("quick-parallel-group", "page", GROUP, 454.0),
    row("quick-reduction-group", "page", GROUP, 437.5),
    row("quick-conn-group", "page", GROUP, 439.0),
    row("quick-restraint-group", "page", GROUP, 437.5),
    row("quick-calc", "sheet", BUTTON, 102.5),
    row("quick-cancel", "sheet", BUTTON, 102.5),
    row("axis-add", "sheet", BUTTON, 102.5),
    row("axis-name", "page", LABEL, 144.0),
    row("axis-unit", "page", LABEL, 144.0),
    row("axis-zero", "page", LABEL, 144.0),
    row("axis-place", "page", LABEL, 144.0),
    row("axis-name", "rename-dialog", LABEL, 84.0),
    row("formula-load", "page", BUTTON, 68.0),
    row("formula-save", "page", BUTTON, 68.0),
    row("formula-add", "page", BUTTON, 68.0),
    row("formula-delete", "page", BUTTON, 68.0),
    row("formula-delete-all", "page", BUTTON, 68.0),
    row("quick-cancel", "formula-dialog", BUTTON, 65.0),
    row("finder-select", "page", BUTTON, 50.0),
    row("finder-delete", "page", BUTTON, 114.5),
    row("finder-open", "page", BUTTON, 114.5),
    row("finder-close", "page", BUTTON, 114.5),
    row("finder-choose-folder", "page", LABEL, 261.0),
    row("finder-folder", "page", LABEL, 54.0),
    row("finder-station", "page", LABEL, 54.0),
    row("finder-block", "page", LABEL, 37.5),
    row("finder-from", "page", LABEL, 30.0),
    row("finder-to", "page", LABEL, 33.0),
    row("finder-searching", "page", LABEL, 225.0),
    row("formula-name-label", "page", LABEL, 93.0),
    row("formula-formula-label", "page", LABEL, 150.0),
    row("formula-no-params", "page", LABEL, 150.0),
    row("finder-col-name", "column", COLUMN, 224.0),
    row("finder-col-station", "column", COLUMN, 223.0),
    row("finder-col-block", "column", COLUMN, 52.0),
    row("finder-col-date", "column", COLUMN, 52.0),
    row("finder-col-time", "column", COLUMN, 52.0),
    row("formula-col-name", "column", COLUMN, 112.0),
    row("formula-col-formula", "column", COLUMN, 323.0),
    // "Arm 24": the widest number of the 24 arm slots.
    Slot { key: "quick-arm", id: "page", place: GROUP, width: 306.0 * 1.5 - 20.0, face: Face::Regular, size: 11.0, args: &[("n", 24.0)], dialog: true, area: false },
];
