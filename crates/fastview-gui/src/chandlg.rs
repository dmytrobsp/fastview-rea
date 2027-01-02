//! The channel dialogs of the ribbon: `Command::ChannelsDialog` («Відображення
//! каналів», `ChannelsDlg`) and `Command::Coefficients` («Коефіцієнти
//! трансформації», `CoefDlg`).

use crate::outline::Outline;
use crate::app::{App, ChanKey, Doc, NamePart};
use crate::i18n::tr;
use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::collections::BTreeSet;

// ---------------------------------------------------------------------------
// The channel display dialog («Відображення каналів»)
// ---------------------------------------------------------------------------

/// Columns of the channel grid: 0 the name, 1–5 image columns, 6–8 the name's format (bold, italic, underline; #453),
/// 9 the curve's colour, 10 the name's colour (#469).
pub const COLS: usize = 11;

/// The first formatting column: «Ж К П», the curve colour and the name colour, from here to the last column, are the
/// columns the «Форматування» toggle shows or hides (#469).
pub const FORMAT_COLS: usize = 6;

/// The curve-colour column: a swatch of the colour each channel's curve is drawn in (a discrete channel's bar
/// colour); a click opens the colour dialog for that channel (#469).
pub const CURVE_COLOR_COL: usize = 9;

/// The name-colour column: a swatch of each channel's name colour; a click opens the colour dialog for that channel.
pub const NAME_COLOR_COL: usize = 10;

/// A colour column: its cells are swatches, not check boxes; its header does nothing.
pub fn color_col(col: usize) -> bool {
    col == CURVE_COLOR_COL || col == NAME_COLOR_COL
}

/// The number of columns the grid shows: all of them with the formatting columns shown, else the name and the
/// diagram columns.
pub fn shown_cols(formatting: bool) -> usize {
    if formatting { COLS } else { FORMAT_COLS }
}

/// The program setting that keeps whether the formatting columns are shown ("1", the default when missing, or "0").
pub const FORMATTING_KEY: &str = "ChannelsDialog/Formatting";

/// The name-format part a column switches (6 bold, 7 italic, 8 underline).
pub fn format_part(col: usize) -> Option<NamePart> {
    col.checked_sub(6).and_then(|i| NamePart::ALL.get(i)).copied()
}

/// The message of a name already taken (the key of its text; show it through `tr`).
pub const MSG_NAME_TAKEN: &str = "chan-name-taken";
/// A name that no formula could say, for a channel that formulas use ([`Doc::unsayable`]).
pub const MSG_NAME_IN_FORMULA: &str = "chan-name-in-formula";

/// State of the open channel display dialog: the in-place rename edit, if any.
#[derive(Debug, Clone, Default)]
pub struct ChannelsDlg {
    pub rename: Option<(ChanKey, String)>,
    /// The rename edit's rect at the last frame: a press outside commits.
    pub rename_rect: Option<Rect>,
    /// Every mark drawn in the last frame: (its cell without the grid lines, the mark's box) — tests read it.
    pub marks: Vec<(Rect, Rect)>,
    /// The rename was refused: its edit shows the text under the message
    /// box and goes once the box is closed.
    pub refused: bool,
    /// Top-left of the header row at the last frame (for tests).
    pub origin: Option<Pos2>,
    /// The list's height at the last frame (for tests).
    pub list_h: Option<f32>,
    /// The formatting columns are shown (the «Форматування» toggle pressed; #469). Read from the program's settings
    /// when the dialog opens.
    pub formatting: bool,
    /// The toggle's rect and id at the last frame (for tests).
    pub toggle_rect: Option<Rect>,
    /// A channel row's menu (a right click on it) and the channels it is for.
    pub menu: Option<(crate::popmenu::PopMenu, Vec<ChanKey>)>,
    pub toggle_id: Option<egui::Id>,
}

/// The channel rows: the analog channels (file channels, then the computed
/// ones, kept in the same record vector with bit 13), then the
/// discrete channels (kind 1); the pair rows go between them ([`dlg_rows`]).
pub fn rows(doc: &Doc) -> Vec<ChanKey> {
    // The record's vector: the analog block — a pasted analog
    // channel at its insertion point (before a file channel, or at the
    // block's end, with the formula channels in creation
    // order) —, then the digital block with a pasted digital channel at
    // its point (before a digital channel, or the end).
    let comp = |want_digital: bool, at: Option<ChanKey>| {
        (0..doc.computed.len()).filter(move |&j| doc.pending_digital(j) == want_digital && doc.computed[j].before == at).map(ChanKey::Computed)
    };
    let nd = doc.osc.digital.len();
    let mut v: Vec<ChanKey> = doc.kind0_order();
    for n in 0..nd {
        v.extend(comp(true, Some(ChanKey::Digital(n))));
        v.push(ChanKey::Digital(n));
    }
    v.extend((0..doc.computed.len()).filter(|&j| doc.pending_digital(j) && !matches!(doc.computed[j].before, Some(ChanKey::Digital(n)) if n < nd)).map(ChanKey::Computed));
    v
}

/// Is a row a discrete channel's (a pasted digital one included)?
pub fn digital_row(doc: &Doc, k: ChanKey) -> bool {
    match k {
        ChanKey::Digital(_) => true,
        ChanKey::Computed(j) => doc.pending_digital(j),
        ChanKey::Analog(_) | ChanKey::Axis(_) => false,
    }
}

/// A pair row: a differential pair
/// or an R/X pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PairRow {
    Dif(usize),
    Rx(usize),
}

/// A row of the grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DlgRow {
    Chan(ChanKey),
    Pair(PairRow),
    /// An added time axis (its id, #357): its name and the box that shows or hides it.
    Axis(u32),
}

/// Every row in the dialog's order: the analog channels, one row per
/// differential pair, one per R/X pair, then the discrete channels, then the added time axes.
pub fn dlg_rows(doc: &Doc) -> Vec<DlgRow> {
    let (dig, chan): (Vec<ChanKey>, Vec<ChanKey>) = rows(doc).into_iter().partition(|&k| digital_row(doc, k));
    chan.into_iter()
        .map(DlgRow::Chan)
        .chain((0..doc.dif_pairs.len()).map(|i| DlgRow::Pair(PairRow::Dif(i))))
        .chain((0..doc.rx_pairs.len()).map(|i| DlgRow::Pair(PairRow::Rx(i))))
        .chain(dig.into_iter().map(DlgRow::Chan))
        .chain(doc.axes.iter().map(|a| DlgRow::Axis(a.id)))
        .collect()
}

/// A pair row's text: the stored first name « | » the second (" | ")
/// — for a differential pair Iгальм | Iдиф (the pair is stored as (Iдиф,
/// Iгальм), so the row shows it reversed).
pub fn pair_name(doc: &Doc, p: PairRow) -> String {
    match p {
        PairRow::Dif(i) => doc.dif_pairs.get(i).map(|q| format!("{} | {}", q.b, q.a)),
        PairRow::Rx(i) => doc.rx_pairs.get(i).map(|q| format!("{} | {}", q.a, q.b)),
    }
    .unwrap_or_default()
}

/// A pair row's cell: column 5 on a differential pair, column
/// 4 on an R/X pair — its enabled flag; nothing elsewhere.
pub fn pair_cell(doc: &Doc, p: PairRow, col: usize) -> Option<bool> {
    match (p, col) {
        (PairRow::Dif(i), 5) => doc.dif_pairs.get(i).map(|q| q.on),
        (PairRow::Rx(i), 4) => doc.rx_pairs.get(i).map(|q| q.on),
        _ => None,
    }
}

fn set_pair_cell(doc: &mut Doc, p: PairRow, col: usize, v: bool) {
    if pair_cell(doc, p, col).is_none() {
        return;
    }
    doc.set.modified = true;
    match p {
        PairRow::Dif(i) => doc.dif_pairs[i].on = v,
        PairRow::Rx(i) => doc.rx_pairs[i].on = v,
    }
}

/// A click on a pair's cell flips it (then the diagrams are rebound and the
/// document marked modified).
pub fn toggle_pair_cell(doc: &mut Doc, p: PairRow, col: usize) {
    if let Some(v) = pair_cell(doc, p, col) {
        set_pair_cell(doc, p, col, !v);
    }
}

pub fn row_name(doc: &Doc, key: ChanKey) -> String {
    match key {
        ChanKey::Analog(i) => doc.osc.analog[i].id.clone(),
        ChanKey::Computed(j) => doc.computed[j].name.clone(),
        ChanKey::Digital(k) => doc.osc.digital[k].id.clone(),
        ChanKey::Axis(id) => doc.axis(id).map_or_else(String::new, |a| a.name.clone()),
    }
}

/// The unit the eligibility tests read: empty in ADC mode.
fn unit_of(doc: &Doc, key: ChanKey) -> Option<String> {
    match key {
        ChanKey::Analog(i) => Some(if doc.chans[i].adc_counts { String::new() } else { doc.osc.analog[i].unit.clone() }),
        ChanKey::Computed(j) => Some(doc.computed[j].canon_unit().to_string()),
        ChanKey::Digital(_) | ChanKey::Axis(_) => None,
    }
}

/// Column 3 (vector, bit 2): an analog channel whose
/// canonical unit is "A", "V", «ном» or empty — the same test
/// as the menu's (the click compares case-sensitively, the paint does not;
/// canonical units make that moot).
pub fn vector_unit_ok(unit: &str) -> bool {
    crate::diagram::vector_unit_ok(unit)
}

/// Column 4 (circle, bit 3): an analog channel, not pending a
/// merge, whose unit is Ohm, W, VA or var (no-case compare).
pub fn circle_unit_ok(unit: &str) -> bool {
    ["Ohm", "W", "VA", "var"].iter().any(|u| unit.eq_ignore_ascii_case(u))
}

/// The circle window's refresh (at every refresh-all): a channel on the
/// circle diagram whose canonical unit is
/// neither "Ohm" nor "VA" (CompareNoCase) leaves it — so a W
/// or var channel ticked in column 4 keeps the tick only until then.
pub fn circle_refresh_flags(doc: &mut Doc) {
    for key in rows(doc) {
        let (circle, vector) = refresh_keeps(doc, key);
        let flags = match key {
            ChanKey::Analog(i) => {
                let c = &mut doc.chans[i];
                Some((&mut c.on_circle, &mut c.on_vector))
            }
            // The computed channels are reached mutably only for a change: that forgets their ranges, a scan of each
            // whole series for the next frame (#665).
            ChanKey::Computed(j) if doc.computed[j].on_circle && !circle || doc.computed[j].on_vector && !vector => {
                let c = &mut doc.computed[j];
                Some((&mut c.on_circle, &mut c.on_vector))
            }
            ChanKey::Computed(_) | ChanKey::Digital(_) | ChanKey::Axis(_) => None,
        };
        if let Some((c, v)) = flags {
            if !circle {
                *c = false;
            }
            if !vector {
                *v = false;
            }
        }
    }
}

/// The refresh-all's rule for one channel, (circle, vector): whether it may stay on the circle diagram (its
/// canonical unit "Ohm" or "VA") and on the vector diagram (the vector window's refresh clears every channel
/// failing the vector test). The record's flags ([`circle_refresh_flags`]) and a
/// copy's own choice (#156) follow the same rule.
pub fn refresh_keeps(doc: &Doc, key: ChanKey) -> (bool, bool) {
    let unit = unit_of(doc, key);
    let circle = unit.as_deref().is_some_and(|u| ["Ohm", "VA"].iter().any(|x| u.eq_ignore_ascii_case(x)));
    (circle, unit.is_some_and(|u| vector_unit_ok(&u)))
}

/// The flag a cell shows, or `None` where it does not apply (drawn grey).
pub fn cell(doc: &Doc, key: ChanKey, col: usize) -> Option<bool> {
    let unit = unit_of(doc, key);
    match (key, col) {
        (ChanKey::Analog(i), 1) => Some(doc.chans[i].visible),
        (ChanKey::Computed(j), 1) => Some(doc.computed[j].visible),
        (ChanKey::Digital(k), 1) => Some(doc.digital_visible.get(k).copied().unwrap_or(true)),
        // Column 2: every analog-kind record not pending a merge.
        (ChanKey::Analog(i), 2) => Some(doc.chans[i].on_freq),
        (ChanKey::Computed(j), 2) if !pending(doc, j) => Some(doc.computed[j].on_freq),
        (ChanKey::Analog(i), 3) if vector_unit_ok(unit.as_deref().unwrap_or("")) => Some(doc.chans[i].on_vector),
        (ChanKey::Computed(j), 3) if vector_unit_ok(unit.as_deref().unwrap_or("")) => Some(doc.computed[j].on_vector),
        (ChanKey::Analog(i), 4) if circle_unit_ok(unit.as_deref().unwrap_or("")) => Some(doc.chans[i].on_circle),
        // Not for a channel pending a merge (bit 14; click and paint alike).
        (ChanKey::Computed(j), 4) if circle_unit_ok(unit.as_deref().unwrap_or("")) && !pending(doc, j) => Some(doc.computed[j].on_circle),
        // The name's format: every channel row.
        (_, 6..=8) => format_part(col).map(|p| doc.name_style_of(key).get(p)),
        _ => None,
    }
}

/// Set a cell's flag (only where it applies). Hiding an analog channel also
/// dissolves its channel group and deselects it (column 1).
pub fn set_cell(doc: &mut Doc, key: ChanKey, col: usize, v: bool) {
    if cell(doc, key, col).is_none() {
        return;
    }
    // Every click marks the document modified.
    doc.set.modified = true;
    match (key, col) {
        // Hiding takes the whole group: every member hidden and deselected,
        // the group dissolved.
        (ChanKey::Analog(_) | ChanKey::Computed(_), 1) if !v => {
            let members = doc.with_groups(&[key]);
            doc.dissolve_groups(&members);
            for m in members {
                match m {
                    ChanKey::Analog(i) => doc.chans[i].visible = false,
                    ChanKey::Computed(j) => doc.computed[j].visible = false,
                    ChanKey::Digital(_) | ChanKey::Axis(_) => {}
                }
                doc.deselect(m);
            }
        }
        (ChanKey::Analog(i), 1) => doc.chans[i].visible = true,
        (ChanKey::Computed(j), 1) => {
            doc.computed[j].visible = v;
            if !v {
                doc.deselect(key);
            }
        }
        (ChanKey::Digital(k), 1) => {
            if let Some(f) = doc.digital_visible.get_mut(k) {
                *f = v;
            }
            if !v {
                doc.deselect(key);
            }
        }
        (ChanKey::Analog(i), 2) => doc.chans[i].on_freq = v,
        (ChanKey::Computed(j), 2) => doc.computed[j].on_freq = v,
        (ChanKey::Analog(i), 3) => doc.chans[i].on_vector = v,
        (ChanKey::Computed(j), 3) => doc.computed[j].on_vector = v,
        (ChanKey::Analog(i), 4) => doc.chans[i].on_circle = v,
        (ChanKey::Computed(j), 4) => doc.computed[j].on_circle = v,
        (_, 6..=8) => {
            if let Some(p) = format_part(col) {
                doc.set_name_part(key, p, v);
            }
        }
        _ => {}
    }
}

/// A click on a cell flips the flag.
pub fn toggle_cell(doc: &mut Doc, key: ChanKey, col: usize) {
    if let Some(v) = cell(doc, key, col) {
        set_cell(doc, key, col, !v);
    }
}

/// Runs a change of the channels' cells; as one undo step when it hid or showed any (#655) or changed any name's format
/// (#453), the diagrams' cells being no steps.
pub fn undoable(doc: &mut Doc, change: impl FnOnce(&mut Doc)) {
    doc.lane_step(change);
}

fn pending(doc: &Doc, j: usize) -> bool {
    doc.computed[j].formula == crate::merge_ui::PENDING
}

/// A header click (HDN_ITEMCLICK): the flag is set everywhere it
/// can be when fewer rows have it than the column counts as applicable,
/// else cleared — with the column's own counts, which are not the cells':
/// column 2 counts every analog row (computed and pending ones included)
/// and writes the non-pending ones, column 3 counts the flag on any row,
/// column 4 counts the eligible rows pending or not (and the R/X pairs) but
/// writes the non-pending ones; column 5 is the differential pairs alone.
/// No group is dissolved; the document is marked and the diagrams
/// refreshed even when nothing applies. Columns 6–8 (the name's format) set
/// the part on every channel row unless all have it, then clear it.
pub fn toggle_column(doc: &mut Doc, col: usize) {
    let keys = rows(doc);
    // The name's format on every channel row: on unless every row has it (no diagram flag is touched).
    if let Some(p) = format_part(col) {
        let v = !keys.iter().all(|&k| doc.name_style_of(k).get(p));
        for &k in &keys {
            doc.set_name_part(k, p, v);
        }
        doc.set.modified = true;
        return;
    }
    let analog: Vec<ChanKey> = keys.iter().copied().filter(|&k| !digital_row(doc, k)).collect();
    let unit_ok = |doc: &Doc, k: ChanKey, f: fn(&str) -> bool| unit_of(doc, k).is_some_and(|u| f(&u));
    match col {
        1 => {
            let set = keys.iter().filter(|&&k| cell(doc, k, 1) == Some(true)).count();
            let v = set < keys.len();
            for &k in &keys {
                match k {
                    ChanKey::Analog(i) => doc.chans[i].visible = v,
                    ChanKey::Computed(j) => doc.computed[j].visible = v,
                    ChanKey::Digital(d) => {
                        if let Some(f) = doc.digital_visible.get_mut(d) {
                            *f = v;
                        }
                    }
                    ChanKey::Axis(_) => {}
                }
                if !v {
                    doc.deselect(k);
                }
            }
        }
        2 => {
            // Set: bit 1 and not bit 14; applicable: every analog-kind row;
            // written: the non-pending ones.
            let set = doc.chans.iter().filter(|c| c.on_freq).count() + (0..doc.computed.len()).filter(|&j| doc.computed[j].on_freq && !pending(doc, j)).count();
            let v = set < analog.len();
            for c in &mut doc.chans {
                c.on_freq = v;
            }
            for j in 0..doc.computed.len() {
                if !pending(doc, j) {
                    doc.computed[j].on_freq = v;
                }
            }
        }
        3 => {
            let eligible: Vec<ChanKey> = analog.iter().copied().filter(|&k| unit_ok(doc, k, vector_unit_ok)).collect();
            let set = doc.chans.iter().filter(|c| c.on_vector).count() + doc.computed.iter().filter(|c| c.on_vector).count();
            let v = set < eligible.len();
            for k in eligible {
                set_flag(doc, k, 3, v);
            }
        }
        4 => {
            let eligible: Vec<ChanKey> = analog.iter().copied().filter(|&k| unit_ok(doc, k, circle_unit_ok)).collect();
            let set = eligible.iter().filter(|&&k| match k {
                ChanKey::Computed(j) => doc.computed[j].on_circle && !pending(doc, j),
                ChanKey::Analog(i) => doc.chans[i].on_circle,
                ChanKey::Digital(_) | ChanKey::Axis(_) => false,
            }).count() + doc.rx_pairs.iter().filter(|p| p.on).count();
            let v = set < eligible.len() + doc.rx_pairs.len();
            for k in eligible {
                if !matches!(k, ChanKey::Computed(j) if pending(doc, j)) {
                    set_flag(doc, k, 4, v);
                }
            }
            for p in &mut doc.rx_pairs {
                p.on = v;
            }
        }
        5 => {
            let v = doc.dif_pairs.iter().filter(|p| p.on).count() < doc.dif_pairs.len();
            for p in &mut doc.dif_pairs {
                p.on = v;
            }
        }
        _ => {}
    }
    doc.set.modified = true;
    circle_refresh_flags(doc);
}

fn set_flag(doc: &mut Doc, k: ChanKey, col: usize, v: bool) {
    match (k, col) {
        (ChanKey::Analog(i), 3) => doc.chans[i].on_vector = v,
        (ChanKey::Computed(j), 3) => doc.computed[j].on_vector = v,
        (ChanKey::Analog(i), 4) => doc.chans[i].on_circle = v,
        (ChanKey::Computed(j), 4) => doc.computed[j].on_circle = v,
        _ => {}
    }
}

/// Why channel `key` cannot be called `name`: another one is called so, as shown, in its definition or in its file, in
/// whichever code page (#692), and in any letter case: formulas do not tell capital letters from small ones and would read
/// the wrong one of two channels. The key of the message, and the other name where the letter case alone tells the two apart.
fn name_refused(doc: &Doc, key: ChanKey, name: &str) -> Option<(&'static str, String)> {
    let others: Vec<ChanKey> = rows(doc).into_iter().filter(|&k| k != key).collect();
    let called: Vec<String> = others.iter().flat_map(|&k| std::iter::once(row_name(doc, k)).chain(doc.original_name(k))).collect();
    let trimmed = |n: &str| n.trim_end_matches(' ').to_string();
    if called.iter().any(|n| trimmed(n) == trimmed(name)) {
        return Some((MSG_NAME_TAKEN, String::new()));
    }
    if let Some(n) = called.into_iter().find(|n| crate::setfile::same_name(n, name)) {
        return Some((crate::setfile::MSG_NAME_ALIKE, n));
    }
    if others.iter().any(|&k| doc.file_names(k).iter().any(|f| crate::setfile::same_name(f, name))) {
        return Some((MSG_NAME_TAKEN, String::new()));
    }
    // No computed channel is called as one deleted from the document still is in the file (#674).
    let made = matches!(key, ChanKey::Computed(j) if doc.computed[j].formula != crate::merge_ui::PENDING);
    (made && doc.hidden_file_names().iter().any(|f| crate::setfile::same_name(f, name))).then(|| (crate::setfile::MSG_NAME_IN_FILE, String::new()))
}

/// The text of `why`, the refusal ([`rename`]) of the name `name` for channel `key`.
pub fn refusal_text(doc: &Doc, key: ChanKey, name: &str, why: &str) -> String {
    let alike = name_refused(doc, key, name).map_or_else(String::new, |r| r.1);
    crate::setfile::refusal(why, &alike)
}

/// The name shown after a rename to `name`: it becomes the channel's alias,
/// and an empty alias shows the file's name.
pub fn shown_after_rename(doc: &Doc, key: ChanKey, name: &str) -> String {
    match key {
        _ if !name.is_empty() => name.to_string(),
        ChanKey::Analog(_) | ChanKey::Digital(_) | ChanKey::Axis(_) => doc.original_name(key).unwrap_or_else(|| row_name(doc, key)),
        // A pasted lane: its name as pasted, decoded now; a computed channel: its definition's.
        ChanKey::Computed(j) => doc.computed[j].name_raw.as_ref().map_or_else(|| doc.computed[j].def_name().to_string(), |r| r.seen.clone()),
    }
}

impl App {
    /// Channel `key` of document `ai` is given the name `name` by hand, in «Канали» or in its lane: one step of the undo history
    /// (#655). What names it follows, in the document ([`rename`]) and on the diagrams, which know no discrete channels. A
    /// refusal is the key of its message.
    pub fn rename_channel(&mut self, ai: usize, key: ChanKey, name: &str) -> Result<(), &'static str> {
        let doc = &mut self.docs[ai];
        let old = row_name(doc, key);
        rename(doc, key, name)?;
        let new = row_name(doc, key);
        if !matches!(key, ChanKey::Digital(_)) && old != new {
            self.rename_channels(ai, &[(old, new)]);
        }
        Ok(())
    }
}

/// The document's part of [`App::rename_channel`]: unchanged text does nothing; a
/// name another channel already has is refused ([`name_refused`]; the key of the message). The formulas, the pages of the quick
/// analysis, the pasted channel and an automatic colour follow.
pub fn rename(doc: &mut Doc, key: ChanKey, name: &str) -> Result<(), &'static str> {
    if name == row_name(doc, key) {
        return Ok(());
    }
    if let Some((why, _)) = name_refused(doc, key, name) {
        return Err(why);
    }
    // The names as read are taken before the new one is written.
    doc.ensure_name_raw();
    let shown = shown_after_rename(doc, key, name);
    let alias = !name.is_empty();
    let name = shown.as_str();
    if doc.unsayable(key, name) {
        return Err(MSG_NAME_IN_FORMULA);
    }
    if matches!(key, ChanKey::Axis(_)) {
        return Ok(());
    }
    doc.name_step(key, name, alias);
    doc.set.modified = true;
    Ok(())
}

// ---------------------------------------------------------------------------
// The transformation ratios dialog («Коефіцієнти трансформації»)
// ---------------------------------------------------------------------------

/// `_wtof`: the longest leading decimal number (after white space), 0 when
/// there is none — the dialog does no validation.
pub fn wtof(s: &str) -> f64 {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i > d0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        digits |= i > f0;
    }
    if !digits {
        return 0.0;
    }
    let mut end = i;
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let e0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > e0 {
            end = j;
        }
    }
    s[..end].parse().unwrap_or(0.0)
}

/// The analog channel whose coefficients a row edits: a file channel, or a
/// pasted analog lane's own channel; none for a formula channel.
fn coef_channel(doc: &Doc, k: ChanKey) -> Option<&fvb_core::comtrade::AnalogChannel> {
    match k {
        ChanKey::Analog(i) => doc.osc.analog.get(i),
        ChanKey::Computed(j) => doc.pending_of(j)?.pasted.channel.as_ref().ok(),
        ChanKey::Digital(_) | ChanKey::Axis(_) => None,
    }
}

fn coef_channel_mut(doc: &mut Doc, k: ChanKey) -> Option<&mut fvb_core::comtrade::AnalogChannel> {
    match k {
        ChanKey::Analog(i) => doc.osc.analog.get_mut(i),
        ChanKey::Computed(j) => doc.pending_of_mut(j)?.pasted.channel.as_mut().ok(),
        ChanKey::Digital(_) | ChanKey::Axis(_) => None,
    }
}

/// A cell of the coefficient grid: (row, column 0 = primary / 1 = secondary).
pub type Cell = (usize, usize);

/// What the pointer is over in the list: a row, and its value column (`None`: the name column).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub row: usize,
    pub col: Option<usize>,
}

impl Hit {
    fn cell(self) -> Cell {
        (self.row, self.col.unwrap_or(0))
    }
}

/// The value cells of the rectangle between two hits; a hit on the name column
/// spans both value columns (the whole rows).
fn span(a: Hit, b: Hit) -> BTreeSet<Cell> {
    let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
    let (c0, c1) = match (a.col, b.col) {
        (Some(x), Some(y)) => (x.min(y), x.max(y)),
        _ => (0, 1),
    };
    (r0..=r1).flat_map(|r| (c0..=c1).map(move |c| (r, c))).collect()
}

/// A press being dragged: the selection follows the pointer until the release.
#[derive(Debug, Clone)]
struct Drag {
    /// Where the rectangle starts (the anchor for a Shift press).
    start: Hit,
    /// What the press itself made of the selection (the pointer still on its hit).
    first: BTreeSet<Cell>,
    /// The cells kept under a Ctrl drag's rectangle.
    base: BTreeSet<Cell>,
    /// The hit of the press.
    press: Hit,
    /// What the pointer dragged back onto the press cell leaves: the cell itself
    /// for a press inside a group, otherwise what the press made.
    back: BTreeSet<Cell>,
    /// The pointer has left the press cell.
    left: bool,
}

/// The coefficient grid: one row per analog-kind record
/// but the formula ones (file and pasted analog channels), `%g` texts of
/// the primary / secondary ratios, an Excel-like selection of value cells (#214:
/// a familiar way to pick a block of cells) and an
/// in-place edit whose text fills every selected cell on commit.
#[derive(Debug, Clone, Default)]
pub struct CoefDlg {
    /// Each row's record and its index in the record vector.
    pub keys: Vec<(ChanKey, usize)>,
    pub names: Vec<String>,
    pub cells: Vec<[String; 2]>,
    pub sel: BTreeSet<Cell>,
    pub anchor: Option<Cell>,
    /// The moving end of a Shift + arrows selection.
    cursor: Option<Cell>,
    drag: Option<Drag>,
    /// A press on a selected cell of a group: the selection resets to the cell
    /// when no double-click follows (the cell and the release's time).
    pending: Option<(Hit, f64)>,
    pub edit: Option<(Cell, String)>,
    /// The edit was started by typing: its caret is at the end.
    pub edit_typed: bool,
    pub dirty: bool,
    /// Top-left of the header row at the last frame (for tests).
    pub origin: Option<Pos2>,
    /// Where each value cell was drawn at the last frame (for tests).
    pub cell_rects: Vec<(Cell, Rect)>,
    /// The open edit's cell at the last frame: a press elsewhere commits.
    pub edit_rect: Option<Rect>,
    /// A cell the keyboard moved to: scrolled into view at the next draw.
    pub scroll_to: Option<Cell>,
    /// The rows' visible area at the last frame (for tests and hit-testing).
    pub list_rect: Option<Rect>,
}

impl CoefDlg {
    /// The dialog's rows at opening: over the analog-kind records, the
    /// formula ones (bit 13) skipped, each inserted at its **vector** index
    /// and its cells set there — so a row after a formula
    /// channel is appended and its cells stay empty.
    pub fn new(doc: &Doc) -> CoefDlg {
        let g = fvb_core::views::fmt_g;
        let mut dlg = CoefDlg::default();
        for (vi, k) in doc.kind0_order().into_iter().enumerate() {
            let Some(ch) = coef_channel(doc, k) else { continue };
            let row = dlg.keys.len();
            dlg.keys.push((k, vi));
            dlg.names.push(row_name(doc, k));
            dlg.cells.push(if vi == row { [g(ch.primary), g(ch.secondary)] } else { Default::default() });
        }
        dlg
    }

    /// A press on a cell or a name (#214, Excel's way): the edit committed;
    /// Shift extends the rectangle from the anchor; Ctrl toggles the cell (a drag
    /// from it adds a rectangle); a plain press selects the cell — except on a
    /// selected cell of a group, whose reset waits for the double-click delay.
    pub fn press_cell(&mut self, hit: Hit, shift: bool, ctrl: bool) {
        self.commit();
        if self.pending.is_some_and(|(p, _)| p != hit) {
            self.pending = None;
        }
        let cell = hit.cell();
        let own = span(hit, hit);
        if let (true, Some(a)) = (shift, self.anchor) {
            let start = Hit { row: a.0, col: Some(a.1) };
            self.sel = span(start, hit);
            self.cursor = Some(cell);
            self.drag = Some(Drag { start, first: self.sel.clone(), base: BTreeSet::new(), press: hit, back: self.sel.clone(), left: false });
            return;
        }
        if ctrl {
            let base = self.sel.clone();
            if own.iter().all(|c| base.contains(c)) {
                // Toggled off: the anchor never rests on an unselected cell.
                self.sel.retain(|c| !own.contains(c));
                if self.anchor.is_some_and(|a| !self.sel.contains(&a)) {
                    self.anchor = self.sel.iter().next().copied();
                }
                self.cursor = self.anchor;
            } else {
                self.sel.extend(own);
                self.anchor = Some(cell);
                self.cursor = Some(cell);
            }
            self.drag = Some(Drag { start: hit, first: self.sel.clone(), base, press: hit, back: self.sel.clone(), left: false });
            return;
        }
        self.anchor = Some(cell);
        self.cursor = Some(cell);
        if self.sel.len() > 1 && own.iter().all(|c| self.sel.contains(c)) {
            self.pending = Some((hit, f64::MAX));
            self.drag = Some(Drag { start: hit, first: self.sel.clone(), base: BTreeSet::new(), press: hit, back: own, left: false });
        } else {
            self.sel = own;
            self.drag = Some(Drag { start: hit, first: self.sel.clone(), base: BTreeSet::new(), press: hit, back: self.sel.clone(), left: false });
        }
    }

    /// The pointer moved with the button down: the selection is the rectangle
    /// from the press (added to the kept cells under Ctrl).
    pub fn drag_to(&mut self, hit: Hit) {
        let Some(d) = &mut self.drag else { return };
        if hit == d.press {
            self.sel = if d.left { d.back.clone() } else { d.first.clone() };
        } else {
            d.left = true;
            self.sel = d.base.union(&span(d.start, hit)).copied().collect();
            self.pending = None;
        }
        self.cursor = Some(hit.cell());
    }

    /// Whether a press is being dragged.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether a lone click's reset is waiting for the double-click delay.
    pub fn reset_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The button released at `now`.
    pub fn release(&mut self, now: f64) {
        self.drag = None;
        if let Some(p) = &mut self.pending {
            p.1 = now;
        }
    }

    /// A frame at `now`: a click on a selected cell of a group that no second
    /// click followed within `delay` resets the selection to the cell.
    pub fn tick(&mut self, now: f64, delay: f64) {
        if let Some((hit, t)) = self.pending {
            if self.drag.is_none() && now - t > delay {
                self.pending = None;
                self.sel = span(hit, hit);
            }
        }
    }

    /// A press that is on no cell (the empty list, the dialog's body): only
    /// the commit; the selection stays.
    pub fn press_elsewhere(&mut self) {
        self.commit();
    }

    /// A double-click on a cell (#214): the edit committed and opened on the
    /// cell; the selection stays when the cell is in it (the value typed goes
    /// into all of it), otherwise it becomes that cell.
    pub fn double_click(&mut self, at: Cell) {
        self.commit();
        self.pending = None;
        self.drag = None;
        self.begin_edit(at, None);
    }

    /// Open the edit on `at`; `typed` replaces the text (its caret at the end).
    pub fn begin_edit(&mut self, at: Cell, typed: Option<&str>) {
        if !self.sel.contains(&at) {
            self.sel = BTreeSet::from([at]);
        }
        self.anchor = Some(at);
        self.cursor = Some(at);
        self.edit_typed = typed.is_some();
        self.edit = Some((at, typed.map(str::to_string).unwrap_or_else(|| self.cells[at.0][at.1].clone())));
    }

    /// The arrows: move the single selection, or with `extend` the rectangle's
    /// moving end (Shift); the anchor stays.
    pub fn move_cursor(&mut self, dr: isize, dc: isize, extend: bool) {
        let Some(from) = self.cursor.or(self.anchor) else { return };
        let r = (from.0 as isize + dr).clamp(0, self.cells.len() as isize - 1) as usize;
        let c = (from.1 as isize + dc).clamp(0, 1) as usize;
        self.pending = None;
        self.cursor = Some((r, c));
        self.scroll_to = Some((r, c));
        if extend {
            let a = self.anchor.unwrap_or(from);
            self.sel = span(Hit { row: a.0, col: Some(a.1) }, Hit { row: r, col: Some(c) });
        } else {
            self.anchor = Some((r, c));
            self.sel = BTreeSet::from([(r, c)]);
        }
    }

    /// Commit the edit: the text goes into the edited cell and
    /// every selected cell whose own text differs from it (the dirty rule per
    /// cell, so a group of mixed values is filled even when the edited cell
    /// already held the value); any write makes the grid dirty. The
    /// selection stays (#214), so the same cells can be filled again.
    pub fn commit(&mut self) {
        let Some(((r, c), text)) = self.edit.take() else { return };
        let mut targets = self.sel.clone();
        targets.insert((r, c));
        for (tr, tc) in targets {
            if self.cells[tr][tc] != text {
                self.cells[tr][tc] = text.clone();
                self.dirty = true;
            }
        }
    }

    pub fn cancel_edit(&mut self) {
        self.edit = None;
    }

    /// OK: nothing dirty → the dialog ends as if cancelled (`None`); otherwise
    /// every cell is read with [`wtof`] and the changed values stored — the
    /// caller then marks the document modified. Returns the
    /// channels whose coefficients changed.
    ///
    /// Each record reads the row at its vector index: a row past the list
    /// reads "" — 0.
    pub fn apply(&mut self, doc: &mut Doc) -> Option<Vec<ChanKey>> {
        self.commit();
        if !self.dirty {
            return None;
        }
        let mut changed = Vec::new();
        for &(k, vi) in &self.keys {
            let [p, s] = self.cells.get(vi).cloned().unwrap_or_default();
            let Some(ch) = coef_channel_mut(doc, k) else { continue };
            let (p, s) = (wtof(&p), wtof(&s));
            if p != ch.primary || s != ch.secondary {
                ch.primary = p;
                ch.secondary = s;
                changed.push(k);
            }
        }
        Some(changed)
    }
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------

const GREY: Color32 = crate::theme::MUTED;
const SEL_BG: Color32 = crate::theme::CHECKED;

/// Header glyph of an image column (no bitmap: our own
/// marks for visible / frequency / vector / circle / digital).
fn header_glyph(p: &egui::Painter, r: Rect, col: usize, c: Color32) {
    let m = r.center();
    let s = Stroke::new(1.3f32, c);
    match col {
        // Column 1 is a waveform (the oscillogram).
        1 => sine_glyph(p, m, c),
        2 => {
            for (k, h) in [5.0f32, 9.0, 3.0, 6.0].into_iter().enumerate() {
                let x = m.x - 6.0 + k as f32 * 4.0;
                p.line_segment([Pos2::new(x, m.y + 6.0), Pos2::new(x, m.y + 6.0 - h)], Stroke::new(2.0f32, c));
            }
        }
        3 => {
            let a = m + Vec2::new(-6.0, 5.0);
            let b = m + Vec2::new(6.0, -5.0);
            p.line_segment([a, b], s);
            p.line_segment([b, b + Vec2::new(-5.0, 0.5)], s);
            p.line_segment([b, b + Vec2::new(-0.5, 5.0)], s);
        }
        4 => {
            p.circle_stroke(m, 6.0, s);
        }
        _ => {
            // Column 5 is the differential pairs': a differential
            // characteristic — axes, a flat start
            // and a rising slope.
            p.line_segment([m + Vec2::new(-7.0, 6.0), m + Vec2::new(7.0, 6.0)], s);
            p.line_segment([m + Vec2::new(-7.0, 6.0), m + Vec2::new(-7.0, -6.0)], s);
            let pts = [(-7.0, 2.0), (-2.0, 2.0), (7.0, -6.0)];
            p.add(egui::Shape::line(pts.iter().map(|&(x, y)| m + Vec2::new(x, y)).collect(), s));
        }
    }
}

/// The header of a name-format column: its letter («Ж» / «К» / «П», "B" / "I" / "U") in the face that format gives a
/// channel name (Roboto Mono Bold, Italic; the regular one underlined).
fn format_glyph(p: &egui::Painter, r: Rect, part: NamePart, c: Color32) {
    let mut style = crate::app::NameStyle::default();
    style.set(part, true);
    let key = match part {
        NamePart::Bold => "chan-col-bold",
        NamePart::Italic => "chan-col-italic",
        NamePart::Underline => "chan-col-underline",
    };
    let size = crate::dialogs::dlg_font().size * 1.15;
    let family = crate::laneheader::name_family(style);
    let font = if p.ctx().fonts(|f| f.families().contains(&family)) { egui::FontId::new(size, family) } else { egui::FontId::monospace(size) };
    crate::laneheader::text_underlined(p, r.center(), egui::Align2::CENTER_CENTER, &tr(key), font, c, style.underline);
}

/// The header of the name-colour column: its letter («А» / "A") over a bar in the accent colour, as a text-colour
/// button shows it.
fn name_color_glyph(p: &egui::Painter, r: Rect, c: Color32) {
    let t = p.text(r.center() - Vec2::new(0.0, 2.0), egui::Align2::CENTER_CENTER, tr("chan-col-name-color"), color_glyph_font(), c);
    p.rect_filled(Rect::from_min_size(Pos2::new(r.center().x - 6.0, t.bottom()), Vec2::new(12.0, 3.0)), 0.0, c);
}

/// The font of the name-colour header's letter.
fn color_glyph_font() -> egui::FontId {
    egui::FontId::proportional(crate::dialogs::dlg_font().size * 1.15)
}

/// The header of the curve-colour column: a stroke of a curve (a sine's period, 12 px) over the same colour bar as the
/// name colour's, at the same height — the bar says "colour", the curve says "of the curve" where the other has the
/// letter.
fn curve_color_glyph(p: &egui::Painter, r: Rect, c: Color32) {
    let h = p.layout_no_wrap(tr("chan-col-name-color"), color_glyph_font(), c).size().y;
    let bar_y = r.center().y - 2.0 + h / 2.0;
    let m = Pos2::new(r.center().x, bar_y - 6.5);
    let pts: Vec<Pos2> = (0..=12).map(|k| m + Vec2::new(k as f32 - 6.0, -3.5 * (k as f32 / 12.0 * std::f32::consts::TAU).sin())).collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.5f32, c)));
    p.rect_filled(Rect::from_min_size(Pos2::new(r.center().x - 6.0, bar_y), Vec2::new(12.0, 3.0)), 0.0, c);
}

/// The inside of a grid cell: the cell less its right and bottom grid lines.
fn cell_inside(r: Rect) -> Rect {
    Rect::from_min_max(r.min, r.max - Vec2::splat(1.0))
}

/// The box of a cell's mark (a check box or a colour swatch): one size for every cell, 13 px at 100 % and scaled as
/// the dialog's columns are (`dpi::dx`), never taller than the row allows; centred in the cell's inside, on whole
/// pixels.
pub fn mark_rect(r: Rect) -> Rect {
    let inside = cell_inside(r);
    let side = crate::dpi::dx(13.0).min(inside.height() - 2.0).max(1.0).round();
    let min = (inside.center() - Vec2::splat(side / 2.0)).round();
    Rect::from_min_size(min, Vec2::splat(side))
}

/// A channel's name-colour cell: a swatch where the check boxes stand ([`mark_rect`]), in a `line` frame. Returns
/// its box.
fn color_mark(p: &egui::Painter, r: Rect, col: Color32) -> Rect {
    let b = mark_rect(r);
    let k = b.width() / 13.0;
    p.boxed(b, 3.0 * k, col, Stroke::new(1.0f32, crate::theme::LINE));
    b
}

/// A small sine wave, 14 px wide (our drawing of a waveform image).
fn sine_glyph(p: &egui::Painter, m: Pos2, c: Color32) {
    let pts: Vec<Pos2> = (0..=14).map(|k| m + Vec2::new(k as f32 - 7.0, -4.5 * (k as f32 / 14.0 * std::f32::consts::TAU).sin())).collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.3f32, c)));
}

/// The image of an added time axis' row ([`row_icon`]).
const AXIS_IMAGE: u8 = 10;

/// The row's image at x + 5, by its index: a channel 8 (a
/// discrete one 9), a differential pair 4, an R/X pair 3, a time axis [`AXIS_IMAGE`] — our drawings.
fn row_icon(p: &egui::Painter, r: Rect, image: u8, c: Color32) {
    let at = Rect::from_min_size(Pos2::new(r.left() + 5.0, r.center().y - 8.0), Vec2::splat(16.0));
    match image {
        8 => sine_glyph(p, at.center(), c),
        9 => {
            let m = at.center();
            let pts = [(-7.0, 4.0), (-3.0, 4.0), (-3.0, -4.0), (3.0, -4.0), (3.0, 4.0), (7.0, 4.0)];
            p.add(egui::Shape::line(pts.iter().map(|&(x, y)| m + Vec2::new(x, y)).collect(), Stroke::new(1.3f32, c)));
        }
        3 => header_glyph(p, at, 4, c),
        AXIS_IMAGE => crate::axis_page::paint_glyph(p, at.center(), c),
        _ => header_glyph(p, at, 5, c),
    }
}

/// A cell's check box as the list shows it, in [`mark_rect`] (one size, centred, at every scale), drawn as
/// `win_check_ex` does: checked an `accent` box with a white tick, unchecked white in a `line` frame. Not applicable:
/// the box `sunken` in a `border` frame. The tick scales with the box. Returns the box.
fn cell_mark(p: &egui::Painter, r: Rect, v: Option<bool>, _accent: Color32) -> Rect {
    let b = mark_rect(r);
    let k = b.width() / 13.0;
    let (fill, frame) = match v {
        None => (crate::theme::SUNKEN, crate::theme::BORDER),
        Some(true) => (crate::theme::ACCENT, crate::theme::ACCENT),
        Some(false) => (crate::theme::WINDOW, crate::theme::LINE),
    };
    p.boxed(b, 3.0 * k, fill, Stroke::new(1.0f32, frame));
    if v == Some(true) {
        let o = b.min;
        p.add(egui::Shape::line(vec![o + Vec2::new(3.0, 6.5) * k, o + Vec2::new(5.5, 9.0) * k, o + Vec2::new(10.0, 4.0) * k], Stroke::new(1.5f32 * k, Color32::WHITE)));
    }
    b
}

/// The height of the strip above the column headers that holds the «Форматування» toggle (28 px at 100 %).
fn strip_h() -> f32 {
    crate::dpi::base_units().1 as f32 + 15.0
}

/// The «Aa» icon's width and the toggle's paddings, scaled as the dialog's columns are.
fn toggle_metrics() -> (f32, f32, f32) {
    (crate::dpi::dx(18.0), crate::dpi::dx(8.0), crate::dpi::dx(6.0))
}

/// The toggle's rect: at the strip's right edge, as wide as its icon and text need, 3 px inside the strip top and
/// bottom and 4 px from the right.
fn toggle_rect(ui: &egui::Ui, strip: Rect) -> Rect {
    let (icon_w, pad, gap) = toggle_metrics();
    let text_w = ui.painter().layout_no_wrap(tr("chan-formatting"), crate::dialogs::dlg_font(), crate::theme::TEXT).size().x;
    let w = (pad + icon_w + gap + text_w + pad).ceil();
    let inset = crate::dpi::dx(4.0).round();
    Rect::from_min_max(Pos2::new(strip.right() - inset - w, strip.top() + 3.0), Pos2::new(strip.right() - inset, strip.bottom() - 3.0))
}

/// The «Форматування» toggle (#469): a flat button with an «Aa» icon and its text; pressed (`checked` with an
/// `accent` outline) while the formatting columns are shown, `sunken` under the pointer, `pressed` while held. A tab
/// stop of the dialog: Space, or Enter (the dialog turns it into Space on a focused button), toggles it. Returns the
/// toggle's click.
fn format_toggle(ui: &mut egui::Ui, r: Rect, on: bool) -> (bool, egui::Id) {
    let resp = ui.interact(r, ui.id().with("fv_ch_formatting"), Sense::click()).on_hover_text(tr("chan-formatting-tip"));
    let focused = crate::dialogs::tab_stop(ui, resp.id, crate::dialogs::StopKind::Button);
    let (fill, edge) = match (resp.is_pointer_button_down_on(), resp.hovered(), on) {
        (true, _, _) => (crate::theme::PRESSED, if on { crate::theme::ACCENT } else { crate::theme::BORDER }),
        (false, _, true) => (crate::theme::CHECKED, crate::theme::ACCENT),
        (false, true, false) => (crate::theme::SUNKEN, crate::theme::BORDER),
        (false, false, false) => (crate::theme::WINDOW, crate::theme::BORDER),
    };
    let radius = crate::dpi::s(crate::theme::RADIUS);
    let p = ui.painter();
    p.boxed(r, radius, fill, Stroke::new(1.0f32, edge));
    let (icon_w, pad, gap) = toggle_metrics();
    let ink = if on { crate::theme::ACCENT } else { crate::theme::TEXT };
    // «Aa»: a capital and a small letter in the bold face, their baselines together.
    let font = crate::dialogs::dlg_font();
    let big = p.ctx().fonts(|f| crate::lanes::bold_font(f, font.size * 1.2)).unwrap_or_else(|| egui::FontId::proportional(font.size * 1.2));
    let small = egui::FontId::new(font.size * 0.95, big.family.clone());
    let cap = big.size * 0.73;
    let ga = p.layout_no_wrap("A".into(), big, ink);
    let gb = p.layout_no_wrap("a".into(), small, ink);
    // A galley's baseline (its first glyph's).
    let base = |g: &std::sync::Arc<egui::Galley>| g.rows.first().and_then(|row| row.glyphs.first()).map_or(g.size().y, |gl| gl.pos.y);
    let x0 = (r.left() + pad + (icon_w - ga.size().x - gb.size().x) / 2.0).round();
    // The capital's height centred on the button.
    let y = (r.center().y + cap / 2.0).round();
    let (wa, ba, bb) = (ga.size().x, base(&ga), base(&gb));
    p.galley(Pos2::new(x0, y - ba), ga, ink);
    p.galley(Pos2::new(x0 + wa, y - bb), gb, ink);
    let t = p.text(Pos2::new(r.left() + pad + icon_w + gap, r.center().y), egui::Align2::LEFT_CENTER, tr("chan-formatting"), font, crate::theme::TEXT);
    if focused && crate::dialogs::cues(ui) {
        crate::dialogs::focus_rect(ui.painter(), t.expand2(Vec2::new(2.0, 1.0)));
    }
    (resp.clicked_by(egui::PointerButton::Primary) || (resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Space))), resp.id)
}

impl App {
    pub fn open_channels_dialog(&mut self) {
        if self.active_doc().is_some() {
            let formatting = self.store.view.get(FORMATTING_KEY).is_none_or(|v| v != "0");
            self.dlg.channels = Some(ChannelsDlg { formatting, ..ChannelsDlg::default() });
        }
    }

    /// The «Форматування» toggle's state kept in the program's settings: the dialog opens with it next time (#469).
    fn keep_channels_formatting(&mut self, on: bool) {
        self.store.view.insert(FORMATTING_KEY.into(), u8::from(on).to_string());
        if self.persist {
            self.store.save();
        }
    }

    pub fn open_coef_dialog(&mut self) {
        if let Some(d) = self.active_doc() {
            self.dlg.coef = Some(CoefDlg::new(d));
        }
    }

    /// The channel display dialog: the channel grid.
    pub fn channels_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.channels.take() else { return };
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let pal = crate::theme::palette();
        // The dialog holds only the list: no OK button. Enter only commits a
        // running rename; Esc closes the dialog, a running rename dropped.
        let esc = st.menu.is_none() && self.dialog_keys(ctx) == Some(false);
        if st.refused && self.dlg.alerts.is_empty() {
            st.refused = false;
            st.rename = None;
        }
        let mut open = true;
        let mut alert: Option<String> = None;
        // A press outside the rename's edit commits it (its kill
        // focus): a click on another name commits, then starts that
        // one (IA → «X», then IB's edit).
        if let (Some(er), Some(p)) = (st.rename_rect, ctx.input(|i| i.pointer.any_pressed().then(|| crate::lanes::press_pos(i)).flatten())) {
            if !er.contains(p) {
                if let Some((k, name)) = st.rename.take() {
                    alert = self.rename_channel(ai, k, &name).err().map(|why| refusal_text(&self.docs[ai], k, &name, why));
                }
                st.rename_rect = None;
            }
        }
        // The rename committed by a key in this pass.
        let mut renamed: Option<(ChanKey, String)> = None;
        // A colour cell clicked: what the colour dialog changes and the colour it starts from.
        let mut pick_colour: Option<(crate::app::ColorTarget, Color32)> = None;
        // A row clicked with the right button: where, and the channels its menu is for.
        let mut menu_at: Option<(Pos2, Vec<ChanKey>)> = None;
        // The «Форматування» toggle pressed, and the width of the columns it shows or hides.
        let mut toggled = false;
        let mut fmt_w = 0.0;
        crate::dialogs::dlg(ctx, tr("chan-title")).tool().margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                let doc = &mut self.docs[ai];
                // Under a strip that holds the «Форматування» toggle at its right edge (#469), the list: 463 DLU
                // high (752 px at 100 %), a 24 px header, 17 px rows ruled in `sunken` across the whole list down to
                // its bottom, the name column 172 px, the five image columns, then — while the toggle is pressed —
                // the three name-format columns, the curve-colour and the name-colour column, 32 px each. The list is
                // as wide as the columns shown and a scroll bar's room after them: the dialog's width follows them.
                // At > 100 % the list in dialog units of the larger font, the rows and header from its height (the
                // base unit's + 4 and + 11), the columns with the dialog units' width.
                // On a work area too low for it (a 768 px screen, a large display scale) the list gives up height so the
                // whole dialog fits, its caption and close button too; its rows scroll (#460). It keeps the header and
                // a few rows however low the area.
                let by = crate::dpi::base_units().1 as f32;
                let (name_w, row_h, hdr_h) = (crate::dpi::dx(172.0), by + 4.0, by + 11.0);
                let img_w = crate::dpi::dx(32.0);
                let ncols = shown_cols(st.formatting);
                let col_x = |c: usize| if c == 0 { 0.0 } else { name_w + img_w * (c - 1) as f32 };
                let col_w = |c: usize| if c == 0 { name_w } else { img_w };
                let width = col_x(ncols) + crate::dpi::dx(17.0);
                let full_h = crate::dialogs::dlu_size(323, 463).y;
                let strip_h = strip_h();
                let room = (crate::dialogs::client_room(ui.ctx(), Vec2::ZERO).floor() - strip_h).max(hdr_h + 3.0 * row_h);
                let (client, _) = ui.allocate_exact_size(Vec2::new(width, strip_h + full_h.min(room)), Sense::hover());
                let strip = Rect::from_min_size(client.min, Vec2::new(width, strip_h));
                let list = Rect::from_min_max(Pos2::new(client.left(), strip.bottom()), client.max);
                st.list_h = Some(list.height());
                let tr_rect = toggle_rect(ui, strip);
                st.toggle_rect = Some(tr_rect);
                let (clicked, id) = format_toggle(ui, tr_rect, st.formatting);
                toggled = clicked;
                st.toggle_id = Some(id);
                // The formatting columns' width: the window's change when they are shown or hidden.
                fmt_w = col_x(COLS) - col_x(FORMAT_COLS);
                ui.painter().boxed(list, 0.0, crate::theme::WINDOW, Stroke::new(1.0f32, crate::theme::BORDER));
                let grid = Stroke::new(1.0f32, crate::theme::SUNKEN);
                let ink = crate::theme::TEXT;
                for c in 0..ncols {
                    let x = list.left() + col_x(c) + col_w(c) - 0.5;
                    ui.painter().vline(x, list.top() + hdr_h..=list.bottom(), grid);
                }
                let mut y = list.top() + hdr_h + row_h - 0.5;
                while y < list.bottom() {
                    ui.painter().hline(list.x_range(), y, grid);
                    y += row_h;
                }
                // Header: white, a `border` separator 2 px inside each column's
                // right edge.
                let hr = Rect::from_min_size(list.min, Vec2::new(list.width(), hdr_h));
                st.origin = Some(hr.min);
                st.marks.clear();
                for c in 0..ncols {
                    let r = Rect::from_min_size(hr.min + Vec2::new(col_x(c), 0.0), Vec2::new(col_w(c), hr.height()));
                    let mut resp = ui.interact(r, ui.id().with(("fv_ch_hdr", c)), Sense::click());
                    let p = ui.painter();
                    p.vline(r.right() - 1.5, r.y_range(), Stroke::new(1.0f32, crate::theme::BORDER));
                    if c == 0 {
                        p.text(r.left_center() + Vec2::new(5.0, 0.0), egui::Align2::LEFT_CENTER, tr("chan-col-channels"), crate::dialogs::dlg_font(), ink);
                    } else if let Some(part) = format_part(c) {
                        format_glyph(p, r, part, pal.accent);
                        resp = resp.on_hover_text(tr(crate::lanes::name_part_key(part)));
                    } else if c == NAME_COLOR_COL {
                        name_color_glyph(p, r, pal.accent);
                        resp = resp.on_hover_text(tr("chan-col-name-color-tip"));
                    } else if c == CURVE_COLOR_COL {
                        curve_color_glyph(p, r, pal.accent);
                        resp = resp.on_hover_text(tr("chan-col-curve-color-tip"));
                    } else {
                        header_glyph(p, r, c, pal.accent);
                    }
                    if c > 0 && !color_col(c) && resp.clicked() {
                        // (One undo step for the whole column.)
                        undoable(doc, |doc| toggle_column(doc, c));
                        // Every header click refreshes the views, even when nothing applies (#258).
                        doc.drop_bar_position();
                    }
                }
                let rows = Rect::from_min_max(Pos2::new(list.left(), hr.bottom()), list.max);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rows), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical().max_height(rows.height()).show(ui, |ui| {
                    for row in dlg_rows(doc) {
                        let key = match row {
                            DlgRow::Chan(k) => k,
                            DlgRow::Pair(pr) => {
                                let (rr, _) = ui.allocate_exact_size(Vec2::new(list.width(), row_h), Sense::hover());
                                for c in 0..ncols {
                                    let r = Rect::from_min_size(rr.min + Vec2::new(col_x(c), 0.0), Vec2::new(col_w(c), row_h));
                                    if c == 0 {
                                        let p = ui.painter().with_clip_rect(r);
                                        row_icon(&p, r, if matches!(pr, PairRow::Dif(_)) { 4 } else { 3 }, pal.accent);
                                        p.text(r.left_center() + Vec2::new(26.0, 0.0), egui::Align2::LEFT_CENTER, pair_name(doc, pr), crate::dialogs::dlg_font(), ink);
                                    } else {
                                        let resp = ui.interact(r, ui.id().with(("fv_ch_pair", pr, c)), Sense::click());
                                        let b = cell_mark(ui.painter(), r, pair_cell(doc, pr, c), pal.accent);
                                        st.marks.push((cell_inside(r), b));
                                        if resp.clicked() {
                                            toggle_pair_cell(doc, pr, c);
                                            // A pair's flag click refreshes the views; a
                                            // cell the pair has no flag in does nothing (#258).
                                            if pair_cell(doc, pr, c).is_some() {
                                                doc.drop_bar_position();
                                            }
                                            // Every click ends in the refresh-all.
                                            circle_refresh_flags(doc);
                                        }
                                    }
                                }
                                continue;
                            }
                            DlgRow::Axis(id) => {
                                let (rr, _) = ui.allocate_exact_size(Vec2::new(list.width(), row_h), Sense::hover());
                                for c in 0..ncols {
                                    let r = Rect::from_min_size(rr.min + Vec2::new(col_x(c), 0.0), Vec2::new(col_w(c), row_h));
                                    if c == 0 {
                                        let p = ui.painter().with_clip_rect(r);
                                        row_icon(&p, r, AXIS_IMAGE, pal.accent);
                                        p.text(r.left_center() + Vec2::new(26.0, 0.0), egui::Align2::LEFT_CENTER, row_name(doc, ChanKey::Axis(id)), crate::dialogs::dlg_font(), ink);
                                        continue;
                                    }
                                    let shown = (c == 1).then(|| doc.lane_visible(ChanKey::Axis(id)));
                                    let b = cell_mark(ui.painter(), r, shown, pal.accent);
                                    st.marks.push((cell_inside(r), b));
                                    if let (Some(on), true) = (shown, ui.interact(r, ui.id().with(("fv_ch_axis", id, c)), Sense::click()).clicked()) {
                                        doc.lane_step(|d| d.show_axis(id, !on));
                                        doc.drop_bar_position();
                                    }
                                }
                                continue;
                            }
                        };
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(list.width(), row_h), Sense::hover());
                        let mut right = None;
                        // The channels the open menu is for.
                        if st.menu.as_ref().is_some_and(|(_, keys)| keys.contains(&key)) {
                            ui.painter().rect_filled(cell_inside(rr), 0.0, SEL_BG);
                        }
                        for c in 0..ncols {
                            let r = Rect::from_min_size(rr.min + Vec2::new(col_x(c), 0.0), Vec2::new(col_w(c), row_h));
                            if c == 0 {
                                if let Some((k, text)) = st.rename.as_mut().filter(|(k, _)| *k == key) {
                                    let k = *k;
                                    // A borderless edit over the cell from 23 px in, 1 px
                                    // inside top and bottom, to column 0's right edge.
                                    let er = Rect::from_min_max(r.min + Vec2::new(23.0, 1.0), Pos2::new(r.right(), r.bottom() - 1.0));
                                    st.rename_rect = Some(er);
                                    // The row's image stays left of the edit.
                                    row_icon(&ui.painter().with_clip_rect(r), r, if digital_row(doc, k) { 9 } else { 8 }, pal.accent);
                                    ui.painter().rect_filled(er, 0.0, crate::theme::WINDOW);
                                    if st.refused {
                                        ui.painter().with_clip_rect(er).text(er.left_center() + Vec2::new(2.0, 0.0), egui::Align2::LEFT_CENTER, text.as_str(), crate::dialogs::dlg_font(), ink);
                                        continue;
                                    }
                                    // The edit opens with its caret at the start of the text (F2, then typing
                                    // gives the typed text before the name).
                                    let eid = egui::Id::new(("fv_ch_rename", k));
                                    if egui::TextEdit::load_state(ui.ctx(), eid).is_none() {
                                        let mut state = egui::text_edit::TextEditState::default();
                                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(0))));
                                        state.store(ui.ctx(), eid);
                                    }
                                    let te = ui.put(er, egui::TextEdit::singleline(text).id(eid).frame(false).margin(egui::Margin::symmetric(1.0, 0.0)).desired_width(er.width() - 2.0));
                                    te.request_focus();
                                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                        st.rename = None;
                                    } else if te.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                        let name = text.clone();
                                        // A committed rename refreshes the views, refused or not (#258).
                                        doc.drop_bar_position();
                                        renamed = Some((k, name));
                                    }
                                    continue;
                                }
                                // A finished rename leaves no caret behind: the next one starts at the text's start.
                                ui.data_mut(|d| d.remove::<egui::text_edit::TextEditState>(egui::Id::new(("fv_ch_rename", key))));
                                let resp = ui.interact(r, ui.id().with(("fv_ch_name", key)), Sense::click());
                                right = right.or(resp.interact_pointer_pos().filter(|_| resp.secondary_clicked()));
                                // Every name in black; a renamed channel's original
                                // name follows in (150, 150, 150).
                                let p = ui.painter().with_clip_rect(r);
                                row_icon(&p, r, if digital_row(doc, key) { 9 } else { 8 }, pal.accent);
                                let at = r.left_center() + Vec2::new(26.0, 0.0);
                                let name = p.text(at, egui::Align2::LEFT_CENTER, row_name(doc, key), crate::dialogs::dlg_font(), ink);
                                if let Some(orig) = doc.original_name(key) {
                                    p.text(Pos2::new(name.right() + 5.0, at.y), egui::Align2::LEFT_CENTER, format!("({orig})"), crate::dialogs::dlg_font(), GREY);
                                }
                                if resp.clicked() {
                                    // A click on a channel's row refreshes the views, the name's one
                                    // (the rename's start) too (#258).
                                    doc.drop_bar_position();
                                    st.rename = Some((key, row_name(doc, key)));
                                }
                            } else if color_col(c) {
                                // A colour cell: the curve's colour (a discrete channel's bar) or the name's.
                                let (target, col) = if c == CURVE_COLOR_COL {
                                    (crate::app::ColorTarget::CurveOf(key), doc.curve_color_of(key))
                                } else {
                                    (crate::app::ColorTarget::NameOf(key), doc.name_color_of(key))
                                };
                                let resp = ui.interact(r, ui.id().with(("fv_ch_cell", key, c)), Sense::click());
                                right = right.or(resp.interact_pointer_pos().filter(|_| resp.secondary_clicked()));
                                let b = color_mark(ui.painter(), r, col);
                                st.marks.push((cell_inside(r), b));
                                if resp.clicked() {
                                    pick_colour = Some((target, col));
                                }
                            } else {
                                let resp = ui.interact(r, ui.id().with(("fv_ch_cell", key, c)), Sense::click());
                                right = right.or(resp.interact_pointer_pos().filter(|_| resp.secondary_clicked()));
                                let b = cell_mark(ui.painter(), r, cell(doc, key, c), pal.accent);
                                st.marks.push((cell_inside(r), b));
                                if resp.clicked() {
                                    undoable(doc, |doc| toggle_cell(doc, key, c));
                                    if format_part(c).is_none() {
                                        circle_refresh_flags(doc);
                                    }
                                    doc.drop_bar_position();
                                }
                            }
                        }
                        // The menu of the lanes' selected channels when the row is one of them, else of this one.
                        if let Some(p) = right {
                            let keys = if doc.selection.contains(&key) { doc.selection.iter().copied().collect() } else { vec![key] };
                            menu_at = Some((p, keys));
                        }
                    }
                });
                });
            });
        if let Some((k, name)) = renamed {
            match self.rename_channel(ai, k, &name) {
                Ok(()) => st.rename = None,
                Err(why) => {
                    alert = Some(refusal_text(&self.docs[ai], k, &name, why));
                    st.refused = true;
                }
            }
            // (The list has been drawn with the name from before.)
            ctx.request_repaint();
        }
        // The colour dialog for that one channel's curve or name; its OK is one undo step (as the menu's), none when
        // the colour stays.
        if let Some((target, col)) = pick_colour {
            self.slots.color_target = target;
            self.slots.color_dialog = Some(col);
        }
        if toggled {
            st.formatting = !st.formatting;
            self.keep_channels_formatting(st.formatting);
            // The window keeps its right edge, so the toggle stays under the pointer: its left edge moves by the
            // columns' width. A window that grows past the work area's left edge is moved back inside, as at its
            // opening (`dialogs::work_area_fit`).
            let title = tr("chan-title");
            if let Some(win) = ctx.memory(|m| m.area_rect(egui::Id::new(&title))) {
                let size = Vec2::new(win.width() + if st.formatting { fmt_w } else { -fmt_w }, win.height());
                let at = crate::dialogs::work_area_fit(Pos2::new(win.right() - size.x, win.top()), size, ctx.screen_rect());
                crate::dialogs::move_dialog(ctx, &title, at);
            }
        }
        if let Some(m) = alert {
            self.dlg.push_alert(m);
        }
        if let Some((at, keys)) = menu_at {
            self.lane_menu_serial += 1;
            st.menu = Some((crate::popmenu::PopMenu::new(self.lane_menu_serial, at).opened_in(ctx.cumulative_pass_nr()), keys));
        }
        if let Some((mut menu, keys)) = st.menu.take() {
            let d = &self.docs[ai];
            let count = d.channels_of(&keys).len();
            let entry = |key: &str, enabled: bool, delete: bool| crate::popmenu::Entry::item(crate::lanes::count_label(key, count), enabled, crate::popmenu::Mark::None, delete);
            let entries = [entry("cmenu-duplicate", d.can_duplicate(&keys), false), entry("cmenu-delete", d.can_delete(&keys), true)];
            let out = crate::popmenu::show(ctx, "fv_channels_menu", &mut menu, &entries);
            if let Some(delete) = out.chosen {
                st.rename = None;
                if delete { self.ask_delete(ai, &keys) } else { self.duplicate_channels(ai, &keys) }
            } else if !out.close {
                st.menu = Some((menu, keys));
            }
        }
        if open && !esc {
            self.dlg.channels = Some(st);
        }
    }

    /// The transformation ratios dialog: the coefficient grid.
    pub fn coef_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.coef.take() else { return };
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let mut open = true;
        let mut result: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("ratios-title"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                st.cell_rects.clear();
                let (shift, ctrl, now) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl, i.time));
                let delay = ui.ctx().options(|o| o.input_options.max_double_click_delay);
                st.tick(now, delay);
                // An open edit takes Enter (commit into every selected cell)
                // and Esc (cancel, the selection kept) — the dialog stays
                // (#214: a key in the edit does not close the dialog).
                let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                let mut key_used = false;
                if st.edit.is_some() && (enter || esc) {
                    if esc {
                        st.cancel_edit();
                    } else {
                        st.commit();
                    }
                    key_used = true;
                }
                // Any press not on the open edit commits it: «5» typed, a click
                // below the rows → the typed text kept in front of the ratio.
                let pressed = ui.input(|i| i.pointer.primary_pressed().then(|| crate::lanes::press_pos(i)).flatten());
                if let (Some(er), Some(p)) = (st.edit_rect, pressed) {
                    if st.edit.is_some() && !er.contains(p) {
                        st.press_elsewhere();
                    }
                }
                st.edit_rect = None;
                // The 341 × 255 DLU client (512 × 414 px): the list at 7, 7
                // (11, 11 px; 491 × 359 px) in a `border` frame,
                // its 25 px header, 19 px rows ruled in `sunken`, columns 155 /
                // 153 / 153 px; OK and Cancel 110 × 23 px at (272, 380)
                // and (392, 380).
                // At > 100 % in the larger font's base units, the rows and
                // header from its height (+ 6, + 12).
                use crate::dpi::dx;
                let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(341, 255), Sense::hover());
                let list = crate::dialogs::dp(client, 11.0, 11.0, 491.0, 359.0);
                let inner = list.shrink(1.0);
                ui.painter().boxed(list, 0.0, crate::theme::WINDOW, Stroke::new(1.0f32, crate::theme::BORDER));
                let by = crate::dpi::base_units().1 as f32;
                let (row_h, hdr_h) = (by + 6.0, by + 12.0);
                let cols = [(0.0, dx(155.0)), (dx(155.0), dx(308.0) - dx(155.0)), (dx(308.0), dx(461.0) - dx(308.0))];
                let grid = Stroke::new(1.0f32, crate::theme::SUNKEN);
                let ink = crate::theme::TEXT;
                let font = crate::dialogs::dlg_font();
                for (x, w) in cols {
                    ui.painter().vline(inner.left() + x + w - 0.5, inner.top() + hdr_h..=inner.bottom(), grid);
                }
                let mut y = inner.top() + hdr_h + row_h - 0.5;
                while y < inner.bottom() {
                    ui.painter().hline(inner.x_range(), y, grid);
                    y += row_h;
                }
                let hr = Rect::from_min_size(inner.min, Vec2::new(inner.width(), hdr_h));
                st.origin = Some(hr.min);
                for (t, (x, w)) in [tr("ratios-col-channel"), tr("ratios-col-primary"), tr("ratios-col-secondary")].into_iter().zip(cols) {
                    let r = Rect::from_min_size(hr.min + Vec2::new(x, 0.0), Vec2::new(w, hdr_h));
                    let p = ui.painter();
                    p.vline(r.right() - 1.5, r.y_range(), Stroke::new(1.0f32, crate::theme::BORDER));
                    p.with_clip_rect(r).text(r.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, &t, font.clone(), ink);
                }
                let rows = Rect::from_min_max(Pos2::new(inner.left(), hr.bottom()), inner.max);
                // The list is the first tab stop (the template's order: the
                // list, OK, Cancel).
                let list_id = egui::Id::new("fv_coef_list");
                ui.interact(rows, list_id, Sense::click());
                let list_focused = crate::dialogs::tab_stop(ui, list_id, crate::dialogs::StopKind::Other);
                // The keyboard, Excel's way, with the list focused (#214): the
                // arrows move the selection (Shift extends it), F2
                // opens the edit on the anchor, a typed digit starts one; with
                // no edit open Enter / Esc are the dialog's OK / Cancel.
                if list_focused && st.edit.is_none() && !key_used {
                    // The dialog manager keeps the arrows from egui for the focused stop.
                    let arrows = crate::dialogs::focused_arrows(ui, list_id);
                    let (f2, typed) = ui.input(|i| {
                        let typed = i.events.iter().find_map(|e| match e {
                            egui::Event::Text(t) if t.chars().next().is_some_and(|c| c.is_ascii_digit() || c == '-' || c == '.') => Some(t.clone()),
                            _ => None,
                        });
                        (i.key_pressed(egui::Key::F2), typed)
                    });
                    let arrow = arrows.first().map(|k| match k {
                        egui::Key::ArrowUp => (0, -1, 0),
                        egui::Key::ArrowDown => (0, 1, 0),
                        egui::Key::ArrowLeft => (0, 0, -1),
                        _ => (0, 0, 1),
                    });
                    if let Some((_, dr, dc)) = arrow {
                        st.move_cursor(dr, dc, shift);
                        key_used = true;
                    } else if let Some(at) = st.anchor.filter(|_| f2 || typed.is_some()) {
                        st.begin_edit(at, typed.as_deref());
                        st.scroll_to = Some(at);
                        key_used = true;
                    }
                }
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rows), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical().max_height(rows.height()).drag_to_scroll(false).show(ui, |ui| {
                    // Dragging a selection past the view scrolls the list (Excel's).
                    if st.dragging() && ui.input(|i| i.pointer.primary_down()) {
                        if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
                            let beyond = if p.y < rows.top() { p.y - rows.top() } else if p.y > rows.bottom() { p.y - rows.bottom() } else { 0.0 };
                            if beyond != 0.0 {
                                // Px per 1/60 s, so the speed does not depend on the display's rate.
                                let per_frame = ui.input(|i| i.stable_dt).clamp(1.0 / 240.0, 0.1) * 60.0;
                                ui.scroll_with_delta(Vec2::new(0.0, -beyond.signum() * (beyond.abs() * 0.4).clamp(3.0, 40.0) * per_frame));
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                    for row in 0..st.cells.len() {
                        let (rr, _) = ui.allocate_exact_size(Vec2::new(rows.width(), row_h), Sense::hover());
                        let nr = Rect::from_min_size(rr.min, Vec2::new(cols[0].1 - 1.0, row_h - 1.0));
                        ui.painter().with_clip_rect(nr).text(nr.left_center() + Vec2::new(6.0, 0.0), egui::Align2::LEFT_CENTER, &st.names[row], font.clone(), ink);
                        for col in 0..2 {
                            let (x, w) = cols[col + 1];
                            let r = Rect::from_min_size(rr.min + Vec2::new(x, 0.0), Vec2::new(w - 1.0, row_h - 1.0));
                            st.cell_rects.push(((row, col), r));
                            if let Some((_, text)) = st.edit.as_mut().filter(|(at, _)| *at == (row, col)) {
                                // A borderless edit at the cell's left + 3, top
                                // + 1, bottom − 1, its caret at the start as
                                // SetWindowText leaves it (a typed «5» lands in front of the old text).
                                st.edit_rect = Some(r);
                                ui.painter().rect_filled(r, 0.0, crate::theme::WINDOW);
                                let er = Rect::from_min_max(r.min + Vec2::new(3.0, 1.0), r.max - Vec2::new(0.0, 1.0));
                                let id = egui::Id::new(("fv_coef_edit", row, col));
                                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(er));
                                let mut out = egui::TextEdit::singleline(text).id(id).frame(false).font(font.clone()).margin(egui::Margin { left: 3.0, right: 1.0, top: 1.0, bottom: 0.0 }).desired_width(er.width() - 4.0).show(&mut child);
                                let te = out.response.clone();
                                if !te.has_focus() && !te.lost_focus() {
                                    let at = if st.edit_typed { text.chars().count() } else { 0 };
                                    out.state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
                                    out.state.store(ui.ctx(), id);
                                    te.request_focus();
                                }
                                if te.lost_focus() {
                                    // A press elsewhere commits.
                                    st.commit();
                                }
                                continue;
                            }
                            let selected = st.sel.contains(&(row, col));
                            let resp = ui.interact(r, ui.id().with(("fv_coef", row, col)), Sense::click());
                            let p = ui.painter();
                            if selected {
                                p.rect_filled(r, 0.0f32, SEL_BG);
                            }
                            p.with_clip_rect(r).text(
                                r.left_center() + Vec2::new(6.0, 0.0),
                                egui::Align2::LEFT_CENTER,
                                &st.cells[row][col],
                                font.clone(),
                                ink,
                            );
                            if st.scroll_to == Some((row, col)) {
                                ui.scroll_to_rect(r, None);
                            }
                            if resp.double_clicked() && !shift && !ctrl {
                                st.double_click((row, col));
                            }
                        }
                    }
                });
                });
                st.scroll_to = None;
                st.list_rect = Some(rows);
                // The pointer: a press on a cell or a name selects (Shift
                // extends, Ctrl adds), the button held drags the rectangle,
                // the release ends it (#214). The cells' places are this
                // frame's.
                let hit_at = |st: &CoefDlg, p: Pos2, clamp: bool| -> Option<Hit> {
                    let tops: Vec<(usize, Rect)> = st.cell_rects.iter().filter(|(c, _)| c.1 == 0).map(|(c, r)| (c.0, *r)).collect();
                    let (first, last) = (tops.first()?, tops.last()?);
                    // Only the visible rows: a drag past the view clamps to its edge rows.
                    let y = if clamp { p.y.clamp(rows.top(), rows.bottom() - 1.0) } else { p.y };
                    let row = match tops.iter().find(|(_, r)| y >= r.top() && y < r.bottom() + 1.0) {
                        Some(t) => t.0,
                        None if !clamp => return None,
                        None if y < first.1.top() => first.0,
                        None => last.0,
                    };
                    let col = if p.x < inner.left() + cols[1].0 {
                        None
                    } else if p.x < inner.left() + cols[2].0 {
                        Some(0)
                    } else {
                        Some(1)
                    };
                    Some(Hit { row, col })
                };
                let on_list = |p: Pos2| rows.contains(p) && p.x < inner.left() + cols[2].0 + cols[2].1 && ui.ctx().layer_id_at(p) == Some(ui.layer_id());
                if let Some(p) = pressed.filter(|p| on_list(*p) && !st.edit_rect.is_some_and(|er| er.contains(*p))) {
                    match hit_at(&st, p, false) {
                        Some(h) => st.press_cell(h, shift, ctrl),
                        None => st.press_elsewhere(),
                    }
                }
                if ui.input(|i| i.pointer.primary_down()) {
                    if let Some(p) = ui.input(|i| i.pointer.latest_pos()) {
                        if let Some(h) = hit_at(&st, p, true) {
                            st.drag_to(h);
                        }
                    }
                }
                if ui.input(|i| i.pointer.primary_released()) {
                    st.release(now);
                }
                if st.reset_pending() {
                    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(delay + 0.05));
                }
                let btn = |x: f32| crate::dialogs::dp(client, x, 380.0, 110.0, 23.0);
                // No WS_GROUP on the buttons: with the control before them they make one span for the arrows
                // (↑ from OK focuses the list).
                crate::dialogs::group_continue(ui);
                if crate::dialogs::win_button(ui, btn(272.0), &tr("btn-ok"), true).clicked() {
                    result = Some(true);
                }
                if crate::dialogs::win_button(ui, btn(392.0), &tr("btn-cancel"), false).clicked() {
                    result = Some(false);
                }
                // OK is the default button, Esc cancels.
                if st.edit.is_none() && result.is_none() && !key_used {
                    result = ui.input(|i| if i.key_pressed(egui::Key::Enter) { Some(true) } else if i.key_pressed(egui::Key::Escape) { Some(false) } else { None });
                }
            });
        // OK with nothing edited ends as a cancel: `apply` gives
        // None, the same result as Cancel, Esc and the caption's close
        // box (the dialog has no close handling of its own).
        let ok = match result {
            Some(true) => st.apply(&mut self.docs[ai]),
            Some(false) => None,
            None if open => {
                self.dlg.coef = Some(st);
                return;
            }
            None => None,
        };
        match ok {
            Some(changed) => {
                // An applied OK marks the document modified, changed or not.
                self.docs[ai].set.modified = true;
                if !changed.is_empty() {
                    self.docs[ai].batch_makes_rows = true;
                    self.recompute_doc(ai);
                } else {
                    self.run_definition_batch();
                }
            }
            // The close recomputes and runs the batch whatever the dialog returned.
            None => {
                self.docs[ai].batch_makes_rows = true;
                self.recompute_doc(ai);
            }
        }
        // ... and refreshes the views and the bar, also on Cancel: the bar's
        // position goes now, not when the dialog opened (#258).
        self.docs[ai].drop_bar_position();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::demo_app;

    fn demo_doc() -> Doc {
        let osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        Doc::new(osc, "demo".into())
    }

    #[test]
    fn eligibility_follows_the_canonical_unit() {
        assert!(vector_unit_ok("A") && vector_unit_ok("V") && vector_unit_ok("ном") && vector_unit_ok(""));
        assert!(!vector_unit_ok("kV") && !vector_unit_ok("Ohm"));
        assert!(circle_unit_ok("Ohm") && circle_unit_ok("va") && circle_unit_ok("W") && circle_unit_ok("var"));
        assert!(!circle_unit_ok("A") && !circle_unit_ok(""));
        let mut d = demo_doc();
        // Ua is in V: vector yes (unticked — 0xE1 puts no channel on a
        // diagram), circle no; the discrete channel has only column 1.
        assert_eq!(cell(&d, ChanKey::Analog(0), 3), Some(false));
        assert_eq!(cell(&d, ChanKey::Analog(0), 4), None);
        assert_eq!(cell(&d, ChanKey::Digital(0), 2), None);
        assert!(cell(&d, ChanKey::Digital(0), 1).is_some());
        // ADC mode empties the unit: still vector-eligible.
        d.chans[0].adc_counts = true;
        assert!(cell(&d, ChanKey::Analog(0), 3).is_some());
    }

    #[test]
    fn header_click_sets_all_unless_all_are_set() {
        let mut d = demo_doc();
        d.chans[1].on_freq = false;
        toggle_column(&mut d, 2);
        assert!(d.chans.iter().all(|c| c.on_freq));
        toggle_column(&mut d, 2);
        assert!(d.chans.iter().all(|c| !c.on_freq));
    }

    #[test]
    fn hiding_dissolves_the_group_and_deselects() {
        let mut d = demo_doc();
        d.chans[0].group = Some(7);
        d.chans[1].group = Some(7);
        d.selection.insert(ChanKey::Analog(0));
        d.selection.insert(ChanKey::Analog(1));
        d.hviz[0] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(1)), value: 5.0 };
        d.hviz[1] = crate::app::HVizir { shown: true, chan: Some(ChanKey::Analog(2)), value: 5.0 };
        toggle_cell(&mut d, ChanKey::Analog(0), 1);
        assert!(!d.chans[0].visible && !d.chans[1].visible, "the whole group hides");
        assert_eq!((d.chans[0].group, d.chans[1].group), (None, None));
        assert!(d.selection.is_empty());
        assert_eq!(d.hviz[0], crate::app::HVizir::default(), "a ГВ on a member: never placed");
        assert!(d.hviz[1].shown, "a ГВ on another channel stays");
        toggle_cell(&mut d, ChanKey::Digital(0), 1);
        assert!(!d.digital_visible[0]);
    }

    /// The header's counts: column 2 counts every analog-kind
    /// row and writes the non-pending ones — formula channels too;
    /// column 1 hides without dissolving groups.
    #[test]
    fn header_clicks_use_the_column_counts() {
        let mut d = demo_doc();
        d.computed.push(crate::app::Computed::new("X".into(), "Ua".into(), vec![].into(), Color32::RED));
        toggle_column(&mut d, 2);
        assert!(d.chans.iter().all(|c| c.on_freq) && d.computed[0].on_freq);
        assert_eq!(cell(&d, ChanKey::Computed(0), 2), Some(true));
        toggle_column(&mut d, 2);
        assert!(d.chans.iter().all(|c| !c.on_freq) && !d.computed[0].on_freq, "all set: cleared");
        d.chans[0].group = Some(3);
        d.chans[1].group = Some(3);
        toggle_column(&mut d, 1);
        assert!(d.chans.iter().all(|c| !c.visible));
        assert_eq!(d.chans[0].group, Some(3), "no dissolve from the header");
    }

    /// A level keeps the name it was made on: renaming its channel unbinds
    /// it (not drawn, saved with that name), renaming back binds it again.
    #[test]
    fn a_rename_unbinds_a_level_by_name() {
        use crate::comments::{Comment, CommentKind};
        let mut d = demo_doc();
        let old = d.osc.analog[0].id.clone();
        d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        assert_eq!(rename(&mut d, ChanKey::Analog(0), "Новое"), Ok(()));
        assert!(matches!(&d.comments[0].kind, CommentKind::Kept(r) if matches!(&r.kind, fvb_core::recset::CommentKindRec::Level { channel, .. } if *channel == old)));
        assert_eq!(rename(&mut d, ChanKey::Analog(0), &old), Ok(()));
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(0), .. }));
    }

    /// A renamed channel shows its file name after the new one.
    #[test]
    fn a_renamed_channel_keeps_its_original_name() {
        let mut d = demo_doc();
        d.init_set_keys();
        assert_eq!(d.original_name(ChanKey::Analog(0)), None);
        let old = d.osc.analog[0].id.clone();
        assert_eq!(rename(&mut d, ChanKey::Analog(0), "Новое"), Ok(()));
        assert_eq!(d.original_name(ChanKey::Analog(0)), Some(old.clone()));
        // Its file name stays taken; an empty alias shows it again.
        assert_eq!(rename(&mut d, ChanKey::Analog(1), &old), Err(MSG_NAME_TAKEN));
        assert_eq!(rename(&mut d, ChanKey::Analog(0), ""), Ok(()));
        assert_eq!((d.osc.analog[0].id.as_str(), d.original_name(ChanKey::Analog(0))), (old.as_str(), None));
    }

    /// The refresh keeps only Ohm / VA channels on
    /// the circle diagram (no case), W / var ones ticked in column 4 leave.
    #[test]
    fn the_circle_refresh_keeps_ohm_and_va_only() {
        let mut d = demo_doc();
        for (name, unit) in [("P", "W"), ("Q", "var"), ("Z", "OHM"), ("S", "VA")] {
            let mut c = crate::app::Computed::new(name.into(), "Ua".into(), vec![].into(), Color32::RED);
            c.unit = unit.into();
            c.on_circle = true;
            d.computed.push(c);
        }
        assert!(d.computed.iter().all(|c| cell(&d, ChanKey::Computed(d.computed.iter().position(|x| x.name == c.name).unwrap()), 4).is_some()), "all four tickable");
        circle_refresh_flags(&mut d);
        assert_eq!(d.computed.iter().map(|c| c.on_circle).collect::<Vec<_>>(), [false, false, true, true]);
    }

    #[test]
    fn rename_refuses_taken_names() {
        let mut d = demo_doc();
        d.computed.push(crate::app::Computed::new("X".into(), "Ua".into(), vec![].into(), Color32::RED));
        assert_eq!(rename(&mut d, ChanKey::Computed(0), "Ub"), Err(MSG_NAME_TAKEN));
        assert_eq!(rename(&mut d, ChanKey::Computed(0), "Ub "), Err(MSG_NAME_TAKEN));
        assert_eq!(rename(&mut d, ChanKey::Computed(0), "uB"), Err(crate::setfile::MSG_NAME_ALIKE));
        assert_eq!(rename(&mut d, ChanKey::Analog(0), "Ub"), Err(MSG_NAME_TAKEN));
        assert_eq!(rename(&mut d, ChanKey::Analog(0), "X"), Err(MSG_NAME_TAKEN));
        assert_eq!(rename(&mut d, ChanKey::Analog(0), "Ua1"), Ok(()));
        assert_eq!(d.osc.analog[0].id, "Ua1");
        assert_eq!(rename(&mut d, ChanKey::Digital(0), "Пуск"), Ok(()));
        assert_eq!(d.osc.digital[0].id, "Пуск");
    }

    #[test]
    fn wtof_takes_the_leading_number() {
        assert_eq!(wtof(" 12.5kV"), 12.5);
        assert_eq!(wtof("abc"), 0.0);
        assert_eq!(wtof("1,5"), 1.0);
        assert_eq!(wtof("-2e3x"), -2000.0);
        assert_eq!(wtof("3e"), 3.0);
        assert_eq!(wtof(".5"), 0.5);
    }

    /// #214: a Shift + click rectangle from the anchor, the edit opened on a cell of it; the
    /// commit fills every selected cell and keeps the selection; no validation (bad text is 0).
    #[test]
    fn coefficient_bulk_entry_fills_the_selection() {
        let mut d = demo_doc();
        let mut g = CoefDlg::new(&d);
        assert_eq!(g.cells[0], ["1".to_string(), "1".to_string()]);
        let hit = |row, col| Hit { row, col: Some(col) };
        g.press_cell(hit(0, 0), false, false);
        g.release(0.0);
        g.press_cell(hit(2, 1), true, false);
        g.release(0.0);
        assert_eq!(g.sel.len(), 6);
        g.double_click((2, 1));
        assert_eq!(g.sel.len(), 6, "the group stays");
        g.edit.as_mut().unwrap().1 = "110000".into();
        g.commit();
        for r in 0..3 {
            assert_eq!(g.cells[r], ["110000".to_string(), "110000".to_string()]);
        }
        assert_eq!(g.cells[3][0], "1");
        assert_eq!(g.sel.len(), 6, "the selection stays after the write");
        // A double-click outside the selection makes that cell the selection.
        g.double_click((4, 1));
        assert_eq!(g.sel.iter().copied().collect::<Vec<_>>(), [(4, 1)]);
        g.edit.as_mut().unwrap().1 = "bad".into();
        g.commit();
        assert_eq!(g.cells[4][1], "bad");
        let changed = g.apply(&mut d);
        assert_eq!(changed, Some([0, 1, 2, 4].map(ChanKey::Analog).to_vec()));
        assert_eq!(d.osc.analog[1].primary, 110000.0);
        // No validation: bad text is 0.
        assert_eq!(d.osc.analog[4].secondary, 0.0);
    }

    /// The channel display dialog's pair rows: differential then R/X pairs
    /// between the analog and the discrete channels, «b | a» / «a | b»;
    /// column 5 toggles a differential pair, column 4 an R/X one.
    #[test]
    fn channels_dialog_lists_the_pairs() {
        let mut d = demo_doc();
        d.dif_pairs = vec![crate::diagram::ChanPair::new("Ia", "Ib")];
        d.rx_pairs = vec![crate::diagram::ChanPair::new("Ua", "Ia")];
        let r = dlg_rows(&d);
        let na = d.osc.analog.len();
        assert_eq!((r[na], r[na + 1]), (DlgRow::Pair(PairRow::Dif(0)), DlgRow::Pair(PairRow::Rx(0))));
        assert!(matches!(r[na + 2], DlgRow::Chan(ChanKey::Digital(0))));
        assert_eq!((pair_name(&d, PairRow::Dif(0)), pair_name(&d, PairRow::Rx(0))), ("Ib | Ia".to_string(), "Ua | Ia".to_string()));
        assert_eq!((pair_cell(&d, PairRow::Dif(0), 4), pair_cell(&d, PairRow::Rx(0), 5)), (None, None));
        let on = d.dif_pairs[0].on;
        toggle_pair_cell(&mut d, PairRow::Dif(0), 5);
        assert_eq!(d.dif_pairs[0].on, !on);
        assert!(d.set.modified);
    }

    /// The dialog's window rect after it settled on a `screen` (the work area) at `dpi`, the list's height, and whether
    /// the dialog's client fitted its room (no generic scroll of the whole client, `dialogs::client_room`).
    fn channels_dialog_on(dpi: u32, screen: Vec2, formatting: bool) -> (Rect, f32, bool) {
        crate::dpi::set(dpi);
        let mut app = demo_app();
        app.store.view.insert(FORMATTING_KEY.into(), u8::from(formatting).to_string());
        app.open_channels_dialog();
        assert_eq!(app.dlg.channels.as_ref().map(|s| s.formatting), Some(formatting));
        let ctx = egui::Context::default();
        for k in 0..6 {
            let raw = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)), time: Some(0.05 * f64::from(k)), ..Default::default() };
            let _ = ctx.run(raw, |ctx| app.channels_window(ctx));
        }
        let win = ctx.memory(|m| m.area_rect(egui::Id::new(tr("chan-title")))).expect("the dialog is shown");
        let list = app.dlg.channels.as_ref().and_then(|s| s.list_h).expect("the list is drawn");
        let client: Vec2 = ctx.data(|d| d.get_temp(egui::Id::new(tr("chan-title")).with("fv_dlg_client_size"))).expect("the client's size kept");
        let fits = client.y <= crate::dialogs::client_room(&ctx, Vec2::ZERO).floor() + 0.5;
        crate::dpi::set(96);
        (win, list, fits)
    }

    /// #460: the dialog fits the work area at every display scale — on a 768 px high screen (and its work area above
    /// a 40 px task bar) at 100 / 125 / 150 / 165 % the whole window, its caption's close button too, lies inside;
    /// the list gives up the height (its rows scroll). With room enough the list keeps its 463 dialog units.
    /// #469: with the formatting columns shown and hidden alike; the window is as wide as the columns it shows (and a
    /// scroll bar's room), so hiding them narrows it by their five columns.
    #[test]
    fn the_channels_dialog_fits_the_work_area_at_every_scale() {
        for dpi in [96, 120, 144, 158] {
            for h in [768.0, 728.0] {
                let mut widths = Vec::new();
                for formatting in [true, false] {
                    let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(1366.0, h));
                    let (win, list, fits) = channels_dialog_on(dpi, screen.size(), formatting);
                    let at = format!("{dpi} dpi, {h} px, formatting {formatting}");
                    assert!(screen.contains_rect(win), "{at}: the dialog {win:?} lies outside the work area");
                    crate::dpi::set(dpi);
                    let full = crate::dialogs::dlu_size(323, 463).y;
                    let cols = crate::dpi::dx(172.0) + crate::dpi::dx(32.0) * (shown_cols(formatting) - 1) as f32;
                    let bar = crate::dpi::dx(17.0);
                    crate::dpi::set(96);
                    // The full list (752 px at 100 %) never fits these areas: the list itself gives way, its client
                    // fits the room (the dialog does not scroll as a whole, its column header stays), and the window
                    // takes the work area's height less a pixel or two.
                    assert!(list < full, "{at}: the list keeps its template's {full} px");
                    assert!(fits, "{at}: the whole client scrolls instead of the list");
                    assert!(win.height() >= h - 4.0, "{at}: the list gave up more than it had to: {win:?}");
                    // The window: the columns shown, the scroll bar's room and its 1 pt border both sides.
                    assert!((win.width() - (cols + bar + 2.0)).abs() <= 1.0, "{at}: {win:?} for {cols} px of columns");
                    widths.push(win.width());
                }
                crate::dpi::set(dpi);
                let five = 5.0 * crate::dpi::dx(32.0);
                crate::dpi::set(96);
                assert!((widths[0] - widths[1] - five).abs() <= 1.0, "{dpi} dpi, {h} px: hiding narrows by the five columns: {widths:?}");
            }
            for formatting in [true, false] {
                let (_, list, _) = channels_dialog_on(dpi, Vec2::new(2560.0, 1600.0), formatting);
                crate::dpi::set(dpi);
                assert_eq!(list, crate::dialogs::dlu_size(323, 463).y, "{dpi} dpi, formatting {formatting}: room enough");
                crate::dpi::set(96);
            }
        }
    }

    #[test]
    fn coefficients_ok_without_edits_changes_nothing() {
        let mut d = demo_doc();
        let mut g = CoefDlg::new(&d);
        g.press_elsewhere();
        // An edit that keeps the text is no change either.
        g.double_click((1, 1));
        g.commit();
        assert!(g.apply(&mut d).is_none(), "nothing dirty: ends as a cancel");
    }
}

/// Headless egui tests of the two dialogs (synthetic pointer and key events).
#[cfg(test)]
mod ui_tests {
    use super::*;
    use crate::app::Command;
    use crate::testkit::{self, demo_app, event};

    /// The two dialogs, their Tab as the application hands it to them.
    struct Dialogs;

    impl testkit::Frame for Dialogs {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            app.channels_window(ctx);
            app.coef_window(ctx);
        }

        fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            crate::dialogs::take_dialog_tabs(ctx, raw);
        }
    }

    type Harness = testkit::Harness<Dialogs>;

    impl Harness {
        fn new() -> Harness {
            Harness::of(demo_app(), Vec2::new(1200.0, 800.0), Dialogs)
        }

        /// The pointer arrives first: a move and a press in one frame
        /// would be read as a drag (and move the window).
        fn click_mod(&mut self, pos: Pos2, modifiers: egui::Modifiers) {
            self.arrive_and_click(pos, egui::PointerButton::Primary, modifiers);
        }

        /// Where the channel grid is now (the window settles its size over
        /// the first frames).
        fn ch_origin(&self) -> Pos2 {
            self.app.dlg.channels.as_ref().and_then(|s| s.origin).expect("dialog drawn")
        }

        /// A click, then idle frames past the double-click delay (0.3 s).
        fn click(&mut self, pos: Pos2) {
            self.click_mod(pos, Default::default());
            self.idle(7);
        }

        fn ptr(&mut self, pos: Pos2, pressed: Option<bool>, m: egui::Modifiers) {
            let mut ev = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                ev = vec![event::button_mod(pos, egui::PointerButton::Primary, pressed, m)];
            }
            self.frame_mod(ev, m);
        }

        /// Press at `from`, move through the middle to `to`, release there.
        fn drag_mod(&mut self, from: Pos2, to: Pos2, m: egui::Modifiers) {
            self.idle(7);
            self.ptr(from, None, m);
            self.ptr(from, Some(true), m);
            self.ptr(from.lerp(to, 0.5), None, m);
            self.ptr(to, None, m);
            self.ptr(to, Some(false), m);
            self.frame_mod(vec![], m);
        }

        fn key_mod(&mut self, key: egui::Key, m: egui::Modifiers) {
            self.frame_mod(vec![event::key_mod(key, m)], m);
            self.frame_mod(vec![], m);
        }

        fn key(&mut self, key: egui::Key) {
            self.key_mod(key, Default::default());
        }

        fn coef_open() -> Harness {
            let mut h = Harness::new();
            h.app.dispatch(Command::Coefficients);
            h.idle(7);
            h
        }

        fn at(&self, r: usize, c: usize) -> Pos2 {
            let st = self.app.dlg.coef.as_ref().expect("dialog drawn");
            st.cell_rects.iter().find(|(at, _)| *at == (r, c)).map(|(_, rect)| rect.center()).expect("cell drawn")
        }

        /// The name column of row `r`.
        fn name_at(&self, r: usize) -> Pos2 {
            let p = self.at(r, 0);
            Pos2::new(p.x - 200.0, p.y)
        }

        fn sel(&self) -> Vec<Cell> {
            self.app.dlg.coef.as_ref().expect("dialog open").sel.iter().copied().collect()
        }

        fn double_click(&mut self, pos: Pos2) {
            self.double_click_mod(pos, Default::default());
        }

        fn double_click_mod(&mut self, pos: Pos2, m: egui::Modifiers) {
            // Past the last click's double-click window first (0.3 s).
            self.idle(7);
            self.click_mod(pos, m);
            self.click_mod(pos, m);
            self.frame_mod(vec![], m);
        }
    }

    /// Centre of cell (row, col) of the channel grid; row None = header.
    fn ch_cell(o: Pos2, row: Option<usize>, col: usize) -> Pos2 {
        let name_w = 172.0;
        let x = if col == 0 { 40.0 } else { name_w + 32.0 * (col - 1) as f32 + 16.0 };
        let y = match row {
            None => 12.0,
            Some(r) => 24.0 + 17.0 * r as f32 + 8.0,
        };
        o + Vec2::new(x, y)
    }

    /// #453: the three name-format columns (6 bold, 7 italic, 8 underline) after the image columns: a cell toggles
    /// its channel's part (a discrete one's too) and is one undo step; a header click sets the part on every channel
    /// (off once all have it), one undo step for the column; a pair row has no format cell.
    #[test]
    fn the_name_format_columns_toggle_cells_and_columns_with_undo() {
        use crate::app::NameStyle;
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let d = &h.app.docs[0];
        let grid = dlg_rows(d);
        let dig_row = grid.iter().position(|r| matches!(r, DlgRow::Chan(ChanKey::Digital(0)))).expect("a discrete row");
        assert!(grid.iter().all(|&r| match r {
            DlgRow::Chan(k) => (6..=8).all(|c| cell(d, k, c) == Some(false)),
            DlgRow::Pair(p) => (6..=8).all(|c| pair_cell(d, p, c).is_none()),
            DlgRow::Axis(_) => true,
        }), "every channel plain");
        let undo0 = d.undo.len();
        h.click(ch_cell(h.ch_origin(), Some(0), 6));
        h.click(ch_cell(h.ch_origin(), Some(dig_row), 8));
        let d = &h.app.docs[0];
        assert_eq!(d.name_style_of(ChanKey::Analog(0)), NameStyle { bold: true, italic: false, underline: false });
        assert_eq!(d.name_style_of(ChanKey::Digital(0)), NameStyle { bold: false, italic: false, underline: true });
        assert_eq!(d.name_style_of(ChanKey::Analog(1)), NameStyle::default());
        assert_eq!(d.undo.len(), undo0 + 2, "a step per click");
        // The italic header: on for every channel, one step; again: off for all.
        h.click(ch_cell(h.ch_origin(), None, 7));
        let d = &h.app.docs[0];
        assert!(rows(d).iter().all(|&k| d.name_style_of(k).italic));
        assert_eq!(d.undo.len(), undo0 + 3);
        h.click(ch_cell(h.ch_origin(), None, 7));
        assert!(rows(&h.app.docs[0]).iter().all(|&k| !h.app.docs[0].name_style_of(k).italic));
        h.app.dispatch(Command::Undo);
        assert!(rows(&h.app.docs[0]).iter().all(|&k| h.app.docs[0].name_style_of(k).italic), "the column's clear undone");
        h.app.dispatch(Command::Undo);
        h.app.dispatch(Command::Undo);
        let d = &h.app.docs[0];
        assert_eq!((d.name_style_of(ChanKey::Analog(0)), d.name_style_of(ChanKey::Digital(0))), (NameStyle { bold: true, italic: false, underline: false }, NameStyle::default()));
        h.app.dispatch(Command::Redo);
        assert!(h.app.docs[0].name_style_of(ChanKey::Digital(0)).underline, "redone");
        // The dialog's cells show the state.
        h.frame(vec![]);
        assert_eq!(cell(&h.app.docs[0], ChanKey::Digital(0), 8), Some(true));
    }

    /// A row hidden by its box, by its column's header or by «Приховати» is no start of a Shift+click range any more: of an
    /// analog channel, one hidden with its group, a formula channel and a discrete one.
    #[test]
    fn a_channel_hidden_in_the_window_or_by_the_menu_is_no_anchor_of_a_range() {
        let doc = || {
            let mut app = crate::testkit::demo_app();
            app.append_computed(&[("X".into(), "Ua+Ub".into())]).unwrap();
            let d = app.active_doc_mut().unwrap();
            d.selection = [ChanKey::Analog(1), ChanKey::Analog(2)].into();
            assert!(d.combine_selected());
            app
        };
        let (a0, a1, a2, f, g) = (ChanKey::Analog(0), ChanKey::Analog(1), ChanKey::Analog(2), ChanKey::Computed(0), ChanKey::Digital(0));
        type Hide = fn(&mut Doc, ChanKey);
        let cell: Hide = |d, k| set_cell(d, k, 1, false);
        let column: Hide = |d, _| toggle_column(d, 1);
        let menu: Hide = |d, k| {
            d.selection = [k].into();
            d.hide_selected();
        };
        let mut failed = Vec::new();
        for (how, hide, hidden, anchor) in [("cell", cell, a0, a0), ("cell", cell, a1, a2), ("cell", cell, f, f), ("cell", cell, g, g), ("column", column, a0, f), ("menu", menu, a0, a0), ("menu", menu, a1, a2), ("menu", menu, f, f), ("menu", menu, g, g)] {
            // Another row's anchor stays, unless every row is hidden.
            for (at, want) in [(anchor, None), (ChanKey::Analog(3), (how != "column").then_some(ChanKey::Analog(3)))] {
                let mut app = doc();
                let d = app.active_doc_mut().unwrap();
                d.sel_anchor = Some(at);
                hide(d, hidden);
                assert!(!d.lane_visible(anchor), "{how} {hidden:?}");
                if d.sel_anchor != want {
                    failed.push((how, hidden, at, d.sel_anchor));
                }
            }
        }
        assert!(failed.is_empty(), "the anchor after hiding: {failed:?}");
    }

    /// #357: an added time axis has a row of its own after the channels, with its name; a click on its box in the
    /// oscillogram's column hides it and shows it again, an undo step each; the other columns, the column's header and a
    /// click on its name change nothing.
    #[test]
    fn an_added_time_axis_is_listed_with_its_visibility_box() {
        use crate::timeaxis::AxisZero;
        let mut h = Harness::new();
        let id = h.app.docs[0].add_axis("Axis", crate::app::TimeUnit::Milli, AxisZero::Start, false);
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let row = dlg_rows(&h.app.docs[0]).len() - 1;
        assert_eq!(dlg_rows(&h.app.docs[0])[row], DlgRow::Axis(id));
        assert!(!rows(&h.app.docs[0]).contains(&ChanKey::Axis(id)), "it is no channel");
        for (on, steps) in [(false, 1), (true, 2)] {
            h.click(ch_cell(h.ch_origin(), Some(row), 1));
            assert_eq!((h.app.docs[0].axes[0].visible, h.app.docs[0].undo.len()), (on, steps));
        }
        for c in [0, 2, 5, 6, CURVE_COLOR_COL, NAME_COLOR_COL] {
            h.click(ch_cell(h.ch_origin(), Some(row), c));
        }
        // (The header hides and shows the channels, a step each.)
        h.click(ch_cell(h.ch_origin(), None, 1));
        h.click(ch_cell(h.ch_origin(), None, 1));
        let d = &h.app.docs[0];
        assert!(d.axes[0].visible && d.undo.len() == 4 && h.app.slots.color_dialog.is_none() && h.app.dlg.alerts.is_empty());
        assert!(h.app.dlg.channels.as_ref().is_some_and(|c| c.rename.is_none()));
    }

    /// Round 2 (the maintainer): the name-colour column (9) shows each channel's name colour; a click opens the colour
    /// dialog on that channel's colour, and its OK recolours that one name only (whatever is selected), one undo
    /// step; a header click opens nothing.
    #[test]
    fn the_name_colour_cell_recolours_its_own_channel_with_undo() {
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let own = Color32::from_rgb(10, 20, 30);
        h.app.docs[0].chans[1].name_color = Some(own);
        h.app.docs[0].selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into_iter().collect();
        let undo0 = h.app.docs[0].undo.len();
        h.click(ch_cell(h.ch_origin(), None, NAME_COLOR_COL));
        assert!(h.app.slots.color_dialog.is_none(), "the header opens nothing");
        h.click(ch_cell(h.ch_origin(), Some(1), NAME_COLOR_COL));
        assert_eq!((h.app.slots.color_dialog, h.app.slots.color_target), (Some(own), crate::app::ColorTarget::NameOf(ChanKey::Analog(1))), "the dialog on Ub's own colour");
        let new = Color32::from_rgb(200, 0, 100);
        h.app.slots.color_dialog = Some(new);
        let enter = event::key(egui::Key::Enter);
        let app = &mut h.app;
        let _ = egui::Context::default().run(egui::RawInput { events: vec![enter], ..Default::default() }, |ctx| app.color_window(ctx));
        assert!(h.app.slots.color_dialog.is_none(), "accepted");
        let d = &h.app.docs[0];
        assert_eq!(d.name_color_of(ChanKey::Analog(1)), new);
        assert_eq!((d.name_color_of(ChanKey::Analog(0)), d.name_color_of(ChanKey::Digital(0))), (crate::app::NAME_COLOR, crate::app::NAME_COLOR), "the selected channels keep theirs");
        assert_eq!(d.undo.len(), undo0 + 1, "one step");
        h.app.dispatch(Command::Undo);
        assert_eq!(h.app.docs[0].name_color_of(ChanKey::Analog(1)), own, "undone");
        h.app.dispatch(Command::Redo);
        assert_eq!(h.app.docs[0].name_color_of(ChanKey::Analog(1)), new, "redone");
        assert_eq!(cell(&h.app.docs[0], ChanKey::Analog(1), NAME_COLOR_COL), None, "not a check cell");
    }

    /// The colour dialog's OK on `col` (Enter), as the dialog the cell opened shows it.
    fn colour_ok(h: &mut Harness, col: Color32) {
        h.app.slots.color_dialog = Some(col);
        let enter = event::key(egui::Key::Enter);
        let app = &mut h.app;
        let _ = egui::Context::default().run(egui::RawInput { events: vec![enter], ..Default::default() }, |ctx| app.color_window(ctx));
        assert!(h.app.slots.color_dialog.is_none(), "accepted");
    }

    /// #469: the curve-colour column (9, before the name colour's) shows the colour each curve is drawn in — the
    /// automatic one too, a discrete channel's bar colour —; a click opens the colour dialog on that colour for that one
    /// channel (the selection untouched), and its OK sets it as the channel menu's «Колір графіка…» does (the same
    /// field and custom mark; a discrete channel's bar; a formula channel's own), one undo step each, none when the
    /// colour stays; a header click opens nothing.
    #[test]
    fn the_curve_colour_cell_recolours_its_own_channel_with_undo() {
        let mut h = Harness::new();
        h.app.docs[0].computed.push(crate::app::Computed::new("X".into(), "Ua".into(), vec![].into(), Color32::RED));
        h.app.docs[0].computed[0].custom_color = true;
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let d = &h.app.docs[0];
        let grid = dlg_rows(d);
        let row_of = |k: ChanKey| grid.iter().position(|&r| r == DlgRow::Chan(k)).expect("a row");
        let (ub, trip, x) = (row_of(ChanKey::Analog(1)), row_of(ChanKey::Digital(0)), row_of(ChanKey::Computed(0)));
        let auto = d.chans[1].color;
        assert!(!d.chans[1].custom_color, "Ub's colour is the automatic one");
        h.app.docs[0].selection = [ChanKey::Analog(0), ChanKey::Digital(0)].into_iter().collect();
        let undo0 = h.app.docs[0].undo.len();
        assert_eq!(CURVE_COLOR_COL + 1, NAME_COLOR_COL, "the curve colour before the name colour");
        h.app.docs[0].set.modified = false;
        h.click(ch_cell(h.ch_origin(), None, CURVE_COLOR_COL));
        assert!(h.app.slots.color_dialog.is_none(), "the header opens nothing");
        assert_eq!((h.app.docs[0].undo.len(), h.app.docs[0].set.modified), (undo0, false), "and changes nothing");
        // An analog channel: the dialog on its automatic colour; the OK as the menu's.
        h.click(ch_cell(h.ch_origin(), Some(ub), CURVE_COLOR_COL));
        assert_eq!((h.app.slots.color_dialog, h.app.slots.color_target), (Some(auto), crate::app::ColorTarget::CurveOf(ChanKey::Analog(1))), "the dialog on Ub's curve colour");
        let new = Color32::from_rgb(200, 0, 100);
        // The same record recoloured through the channel menu's OK.
        let mut menu_app = Harness::new().app;
        let menu = &mut menu_app.docs[0];
        menu.selection = [ChanKey::Analog(1)].into_iter().collect();
        menu.set_color_selected(new);
        colour_ok(&mut h, new);
        let d = &h.app.docs[0];
        assert_eq!((d.chans[1].color, d.chans[1].custom_color), (new, true), "its colour, its own");
        assert_eq!((d.chans[1].color, d.chans[1].custom_color), (menu.chans[1].color, menu.chans[1].custom_color), "as the menu sets it");
        assert_eq!(d.selection, [ChanKey::Analog(0), ChanKey::Digital(0)].into_iter().collect(), "the selection untouched");
        assert_eq!((d.curve_color_of(ChanKey::Analog(0)), d.dig(0).color), (menu.curve_color_of(ChanKey::Analog(0)), None), "the selected channels keep theirs");
        assert_eq!(d.undo.len(), undo0 + 1, "one step");
        // The cell shows the new colour.
        h.frame(vec![]);
        let swatch = h.app.dlg.channels.as_ref().unwrap().marks.iter().map(|m| m.1).find(|b| b.contains(ch_cell(h.ch_origin(), Some(ub), CURVE_COLOR_COL))).expect("Ub's swatch");
        assert!(fills_at(&h, swatch).contains(&new), "the swatch in the new colour");
        // The same colour again: no step.
        h.click(ch_cell(h.ch_origin(), Some(ub), CURVE_COLOR_COL));
        assert_eq!(h.app.slots.color_dialog, Some(new));
        colour_ok(&mut h, new);
        assert_eq!(h.app.docs[0].undo.len(), undo0 + 1, "no step for the same colour");
        // A discrete channel: its bar colour (grey until it has one), then the bar recoloured.
        h.click(ch_cell(h.ch_origin(), Some(trip), CURVE_COLOR_COL));
        assert_eq!((h.app.slots.color_dialog, h.app.slots.color_target), (Some(crate::app::BAR_COLOR), crate::app::ColorTarget::CurveOf(ChanKey::Digital(0))), "the dialog on the bar's colour");
        let blue = Color32::from_rgb(10, 60, 200);
        colour_ok(&mut h, blue);
        assert_eq!((h.app.docs[0].dig(0).color, h.app.docs[0].bar_color_of(ChanKey::Digital(0))), (Some(blue), blue), "the bar's colour");
        assert_eq!(h.app.docs[0].undo.len(), undo0 + 2);
        // A formula channel: its own colour.
        h.click(ch_cell(h.ch_origin(), Some(x), CURVE_COLOR_COL));
        assert_eq!((h.app.slots.color_dialog, h.app.slots.color_target), (Some(Color32::RED), crate::app::ColorTarget::CurveOf(ChanKey::Computed(0))));
        let green = Color32::from_rgb(0, 150, 0);
        colour_ok(&mut h, green);
        assert_eq!((h.app.docs[0].computed[0].color, h.app.docs[0].computed[0].custom_color), (green, true));
        assert_eq!(h.app.docs[0].undo.len(), undo0 + 3);
        // Each change undoes on its own.
        h.app.dispatch(Command::Undo);
        assert_eq!(h.app.docs[0].computed[0].color, Color32::RED, "the formula channel's undone");
        h.app.dispatch(Command::Undo);
        assert_eq!(h.app.docs[0].dig(0).color, None, "the bar's undone");
        h.app.dispatch(Command::Undo);
        assert_eq!((h.app.docs[0].chans[1].color, h.app.docs[0].chans[1].custom_color), (auto, false), "Ub's undone");
        h.app.dispatch(Command::Redo);
        assert_eq!(h.app.docs[0].chans[1].color, new, "redone");
        assert_eq!(cell(&h.app.docs[0], ChanKey::Analog(1), CURVE_COLOR_COL), None, "not a check cell");
    }

    /// The fills of the shapes drawn exactly over `r`.
    fn fills_at(h: &Harness, r: Rect) -> Vec<Color32> {
        h.shapes.iter().filter_map(|c| crate::outline::read(&c.shape)).filter(|b| b.0 == r && b.1 != Color32::TRANSPARENT).map(|b| b.1).collect()
    }

    /// #469: the «Форматування» toggle on the strip above the headers shows (pressed: `checked`) or hides (not
    /// pressed) the formatting columns «Ж К П», the curve colour and the name colour together; shown the first time,
    /// then as last left — the state kept in the program's settings (not the record's `.set`); a Tab stop that Space
    /// and Enter toggle.
    #[test]
    fn the_formatting_toggle_shows_and_hides_the_formatting_columns() {
        let mut h = Harness::new();
        assert!(!h.app.store.view.contains_key(FORMATTING_KEY), "no setting yet");
        h.app.dispatch(Command::ChannelsDialog);
        h.idle(3);
        let st = h.app.dlg.channels.as_ref().unwrap();
        assert!(st.formatting, "shown the first time");
        let rows = dlg_rows(&h.app.docs[0]).len();
        assert_eq!(st.marks.len(), rows * (COLS - 1), "every column");
        let toggle = st.toggle_rect.expect("the toggle drawn");
        let origin = h.ch_origin();
        assert!(toggle.bottom() <= origin.y, "on the strip above the headers: {toggle:?}, headers at {origin:?}");
        let client: Vec2 = h.ctx.data(|d| d.get_temp(egui::Id::new(tr("chan-title")).with("fv_dlg_client_size"))).unwrap();
        assert!((toggle.right() - (origin.x + client.x)).abs() <= 6.0, "at the strip's right edge");
        assert!(fills_at(&h, toggle).contains(&crate::theme::CHECKED), "pressed while shown");
        let set_before = h.app.docs[0].set.tree.clone();
        let modified = h.app.docs[0].set.modified;
        // A click hides them: fewer marks, a narrower dialog, the setting kept.
        h.click(toggle.center());
        h.idle(3);
        let st = h.app.dlg.channels.as_ref().unwrap();
        assert!(!st.formatting);
        assert_eq!(st.marks.len(), rows * (FORMAT_COLS - 1), "the diagram columns only");
        assert_eq!(h.app.store.view.get(FORMATTING_KEY).map(String::as_str), Some("0"));
        let narrow: Vec2 = h.ctx.data(|d| d.get_temp(egui::Id::new(tr("chan-title")).with("fv_dlg_client_size"))).unwrap();
        assert!((client.x - narrow.x - 5.0 * 32.0).abs() <= 0.5, "the width follows the columns: {client:?} → {narrow:?}");
        let toggle = h.app.dlg.channels.as_ref().unwrap().toggle_rect.unwrap();
        let fills = fills_at(&h, toggle);
        assert!(!fills.contains(&crate::theme::CHECKED) && !fills.is_empty(), "not pressed while hidden: {fills:?}");
        assert_eq!((&h.app.docs[0].set.tree, h.app.docs[0].set.modified), (&set_before, modified), "nothing in the record");
        // Closed and opened again: as it was left.
        h.app.dlg.channels = None;
        h.frame(vec![]);
        h.app.dispatch(Command::ChannelsDialog);
        h.idle(3);
        assert!(!h.app.dlg.channels.as_ref().unwrap().formatting, "opens hidden");
        // The keyboard: Tab to the toggle, Space shows them, Enter hides them again.
        h.key(egui::Key::Tab);
        let id = h.ctx.memory(|m| m.focused());
        assert_eq!(id, h.app.dlg.channels.as_ref().unwrap().toggle_id, "the toggle takes the focus");
        h.key(egui::Key::Space);
        assert!(h.app.dlg.channels.as_ref().unwrap().formatting, "Space");
        assert_eq!(h.app.store.view.get(FORMATTING_KEY).map(String::as_str), Some("1"));
        h.key(egui::Key::Enter);
        assert!(!h.app.dlg.channels.as_ref().unwrap().formatting, "Enter");
        assert!(h.app.dlg.channels.is_some(), "Enter leaves the dialog open");
        assert_eq!(h.ctx.memory(|m| m.focused()), id, "the focus stays on the toggle");
    }

    /// #469 review, Minor 1: a click on the toggle saves the program's settings at once (a crash after it keeps the
    /// state); frames without a click save nothing.
    #[test]
    fn the_formatting_toggle_saves_the_settings_at_once() {
        let mut h = Harness::new();
        h.app.persist = true;
        h.app.dispatch(Command::ChannelsDialog);
        h.idle(3);
        let saves = || crate::persist::SAVES.with(std::cell::Cell::get);
        let before = saves();
        h.idle(3);
        assert_eq!(saves(), before, "nothing saved without a click");
        let toggle = h.app.dlg.channels.as_ref().unwrap().toggle_rect.unwrap();
        h.click(toggle.center());
        assert!(!h.app.dlg.channels.as_ref().unwrap().formatting);
        assert_eq!(saves(), before + 1, "saved once, at the click");
        assert_eq!(h.app.store.view.get(FORMATTING_KEY).map(String::as_str), Some("0"));
    }

    /// #469 review, Minor 5: the window keeps its right edge when the columns are shown or hidden, so the toggle stays
    /// under the pointer — two clicks at one place hide the columns, then show them again (100 % and 165 %).
    #[test]
    fn the_formatting_toggle_stays_under_the_pointer() {
        for dpi in [96, 158] {
            crate::dpi::set(dpi);
            let mut h = Harness::new();
            h.app.dispatch(Command::ChannelsDialog);
            h.idle(3);
            let win = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::new(tr("chan-title")))).expect("the dialog");
            let at = h.app.dlg.channels.as_ref().unwrap().toggle_rect.unwrap().center();
            let right = win(&h).right();
            for shown in [false, true] {
                h.click(at);
                let st = h.app.dlg.channels.as_ref().unwrap();
                assert_eq!(st.formatting, shown, "{dpi} dpi: the click at {at:?} hit the toggle");
                assert!(st.toggle_rect.unwrap().contains(at), "{dpi} dpi: the toggle {:?} still under {at:?}", st.toggle_rect);
                assert!((win(&h).right() - right).abs() <= 0.5, "{dpi} dpi: the right edge kept: {:?}", win(&h));
            }
        }
        crate::dpi::set(96);
    }

    /// #469 re-review 2, Minor B: with the columns hidden and the window against the work area's left edge, showing
    /// them would push it past that edge: it is moved back inside, against the edge (as at its opening,
    /// `dialogs::work_area_fit`), and its right edge goes right by the columns instead of staying (100 % and 165 %).
    #[test]
    fn showing_the_columns_at_the_left_edge_keeps_the_window_inside() {
        for dpi in [96, 158] {
            crate::dpi::set(dpi);
            let mut h = Harness::new();
            h.app.dispatch(Command::ChannelsDialog);
            h.app.dlg.channels.as_mut().unwrap().formatting = false;
            h.idle(3);
            let win = |h: &Harness| h.ctx.memory(|m| m.area_rect(egui::Id::new(tr("chan-title")))).expect("the dialog");
            let screen = h.ctx.screen_rect();
            // Against the left edge: the visible window 2 px in (Windows 11's invisible frame), where `work_area_fit`
            // puts a window that reaches the edge.
            let top = win(&h).top();
            crate::dialogs::move_dialog(&h.ctx, &tr("chan-title"), Pos2::new(screen.left() + 2.0, top));
            h.idle(3);
            let narrow = win(&h);
            assert_eq!(narrow.left(), screen.left() + 2.0, "{dpi} dpi: at the left edge");
            h.click(h.app.dlg.channels.as_ref().unwrap().toggle_rect.unwrap().center());
            assert!(h.app.dlg.channels.as_ref().unwrap().formatting, "{dpi} dpi: shown");
            let w = win(&h);
            let five = 5.0 * crate::dpi::dx(32.0);
            assert!(screen.contains_rect(w), "{dpi} dpi: inside the work area: {w:?}");
            assert_eq!(w.left(), screen.left() + 2.0, "{dpi} dpi: against the left edge: {w:?}");
            assert!((w.right() - narrow.right() - five).abs() <= 0.5, "{dpi} dpi: the right edge went right by the columns: {w:?} (was {narrow:?})");
        }
        crate::dpi::set(96);
    }

    /// #469 review, Minor 3: an OK on the colour a channel already shows changes nothing — from the «Канали» cell and
    /// from the channel menu alike, for an analog channel's automatic colour, a discrete channel's grey bar, a
    /// formula channel's colour and a pasted discrete channel's grey bar (re-review 2, Minor A): no custom mark (the automatic colour keeps following the channel's place), nothing
    /// for the `.set`, no undo step.
    #[test]
    fn an_ok_on_the_colour_shown_changes_nothing() {
        // Every kind is checked, and every kind that changed is reported: one failing kind does not hide the others.
        let mut failures: Vec<String> = Vec::new();
        for via_menu in [false, true] {
            let mut h = Harness::new();
            h.app.docs[0].computed.push(crate::app::Computed::new("X".into(), "Ua".into(), vec![].into(), Color32::RED));
            h.app.docs[0].computed[0].custom_color = false;
            // A pasted discrete channel pending its merge (a computed record of the discrete kind), grey.
            h.app.docs[0].selection = [ChanKey::Digital(0)].into_iter().collect();
            h.app.copy_channels_for_merge();
            h.app.paste_channels_for_merge();
            let d = &h.app.docs[0];
            let pend = (0..d.computed.len()).find(|&j| d.pending_digital(j)).expect("a pasted discrete lane");
            assert_eq!(d.bar_color_of(ChanKey::Computed(pend)), crate::app::BAR_COLOR, "its bar grey");
            h.app.dispatch(Command::ChannelsDialog);
            h.frame(vec![]);
            h.frame(vec![]);
            let grid = dlg_rows(&h.app.docs[0]);
            // Every colour field the `.set` and the clipboard carry.
            let fields = |d: &Doc| {
                (
                    d.chans.iter().map(|c| (c.color, c.custom_color)).collect::<Vec<_>>(),
                    (0..d.osc.digital.len()).map(|i| d.dig(i).color).collect::<Vec<_>>(),
                    d.computed.iter().map(|c| (c.color, c.custom_color)).collect::<Vec<_>>(),
                )
            };
            for k in [ChanKey::Analog(1), ChanKey::Digital(0), ChanKey::Computed(0), ChanKey::Computed(pend)] {
                let at = format!("{k:?}, menu {via_menu}");
                let shown = h.app.docs[0].curve_color_of(k);
                let (was, undo0) = (fields(&h.app.docs[0]), h.app.docs[0].undo.len());
                if via_menu {
                    h.app.docs[0].selection = [k].into_iter().collect();
                    h.app.slots.color_target = crate::app::ColorTarget::Curve;
                    h.app.slots.color_dialog = h.app.docs[0].first_selected_color();
                } else {
                    let row = grid.iter().position(|&r| r == DlgRow::Chan(k)).expect("a row");
                    h.click(ch_cell(h.ch_origin(), Some(row), CURVE_COLOR_COL));
                }
                if h.app.slots.color_dialog != Some(shown) {
                    failures.push(format!("{at}: the dialog on {:?}, not on the colour shown {shown:?}", h.app.slots.color_dialog));
                }
                colour_ok(&mut h, shown);
                let d = &h.app.docs[0];
                if fields(d) != was {
                    failures.push(format!("{at}: a colour field changed"));
                }
                if d.undo.len() != undo0 {
                    failures.push(format!("{at}: an undo step"));
                }
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// Round 3 (the maintainer): every mark of the «Канали» grid — the check boxes of the diagram columns, of «Ж К П»,
    /// the greyed ones, and the name-colour swatches — has one size and sits centred in its cell (within half a pixel,
    /// both ways), at 100 % and at 165 % (the boxes as the painters returned them).
    /// #469: the curve-colour swatches too, with the formatting columns shown and hidden.
    #[test]
    fn every_mark_is_one_size_and_centred_in_its_cell() {
        for (dpi, formatting) in [(96, true), (96, false), (158, true), (158, false)] {
            crate::dpi::set(dpi);
            let mut h = Harness::new();
            h.app.docs[0].chans[0].name_style.bold = true;
            h.app.docs[0].chans[1].name_style.underline = true;
            h.app.docs[0].chans[2].color = Color32::from_rgb(10, 20, 30);
            h.app.dispatch(Command::ChannelsDialog);
            h.app.dlg.channels.as_mut().unwrap().formatting = formatting;
            h.frame(vec![]);
            h.frame(vec![]);
            let marks = h.app.dlg.channels.as_ref().unwrap().marks.clone();
            let rows = dlg_rows(&h.app.docs[0]).len();
            assert_eq!(marks.len(), rows * (shown_cols(formatting) - 1), "{dpi} dpi, formatting {formatting}: a mark in every cell but the names");
            let side = marks[0].1.size();
            assert!(side.x == side.y && side.x >= crate::dpi::dx(13.0).min(marks[0].0.height() - 2.0).round() - 0.01, "{dpi} dpi: {side:?}");
            if dpi == 158 {
                assert!(side.x > 13.0, "scaled with the dialog: {side:?}");
            }
            for (cell, b) in &marks {
                assert_eq!(b.size(), side, "{dpi} dpi: one size");
                let d = b.center() - cell.center();
                assert!(d.x.abs() <= 0.5 && d.y.abs() <= 0.5, "{dpi} dpi: centred: {b:?} in {cell:?}");
            }
        }
        crate::dpi::set(96);
    }

    /// A right click on a row offers the deletion of its channel, or of the lanes' selected ones when it is one of them; Esc
    /// closes the menu, not the window (#584).
    #[test]
    fn a_rows_menu_deletes_its_channel() {
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let menu = |h: &Harness| h.app.dlg.channels.as_ref().and_then(|s| s.menu.clone());
        let right = |h: &mut Harness, row: usize, col: usize| {
            let p = ch_cell(h.ch_origin(), Some(row), col);
            h.frame(vec![egui::Event::PointerMoved(p), event::button(p, egui::PointerButton::Secondary, true)]);
            h.frame(vec![event::button(p, egui::PointerButton::Secondary, false)]);
            h.frame(vec![]);
        };
        let names = |h: &Harness| rows(&h.app.docs[0]).into_iter().map(|k| row_name(&h.app.docs[0], k)).collect::<Vec<_>>();
        let was = names(&h);
        h.app.docs[0].selection = [ChanKey::Analog(0), ChanKey::Analog(2)].into();
        for (row, col, keys) in [(1, 0, vec![ChanKey::Analog(1)]), (2, 1, vec![ChanKey::Analog(0), ChanKey::Analog(2)])] {
            right(&mut h, row, col);
            assert_eq!(menu(&h).map(|m| m.1), Some(keys));
            h.frame(vec![event::key(egui::Key::Escape)]);
            h.frame(vec![]);
            assert!(menu(&h).is_none() && h.app.dlg.channels.is_some());
        }
        assert!(h.app.docs[0].chans[2].visible, "a right click ticks nothing");
        right(&mut h, 1, 0);
        h.frame(vec![event::key(egui::Key::ArrowDown)]);
        h.frame(vec![event::key(egui::Key::Enter)]);
        h.frame(vec![]);
        assert_eq!(names(&h), [&was[..2], &["Ub (2)".to_string()], &was[2..]].concat());
        h.app.undo();
        right(&mut h, 1, 0);
        h.frame(vec![event::key(egui::Key::ArrowDown)]);
        h.frame(vec![event::key(egui::Key::ArrowDown)]);
        h.frame(vec![event::key(egui::Key::Enter)]);
        h.frame(vec![]);
        assert_eq!(names(&h), [&was[..1], &was[2..]].concat());
        assert!(h.app.dlg.channels.is_some());
        // Without room for one more copy the first row picks nothing, and the menu stays.
        crate::setfile::MOST_VALUES.with(|m| m.set(0));
        let all = rows(&h.app.docs[0]);
        h.app.duplicate_channels(0, &all);
        let full = names(&h);
        assert_eq!(full.len(), 2 * all.len());
        right(&mut h, 1, 0);
        h.frame(vec![event::key(egui::Key::ArrowDown)]);
        h.frame(vec![event::key(egui::Key::Enter)]);
        h.frame(vec![]);
        assert!(menu(&h).is_some() && names(&h) == full);
    }

    #[test]
    fn channels_grid_header_cell_and_rename_clicks() {
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        assert!(h.app.dlg.channels.as_ref().and_then(|s| s.origin).is_some(), "dialog drawn");
        // Header «frequency» with one channel off → all on.
        h.app.docs[0].chans[2].on_freq = false;
        h.click(ch_cell(h.ch_origin(), None, 2));
        assert!(h.app.docs[0].chans.iter().all(|c| c.on_freq));
        // Cell (row 0, visible) hides Ua.
        h.click(ch_cell(h.ch_origin(), Some(0), 1));
        assert!(!h.app.docs[0].chans[0].visible);
        h.app.dispatch(Command::Undo);
        assert!(h.app.docs[0].chans[0].visible && h.app.docs[0].undo.is_empty(), "one step, the flag's column none");
        // Name cell → in-place edit; a name Ub already has, Enter → [`MSG_NAME_TAKEN`].
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        assert!(h.app.dlg.channels.as_ref().unwrap().rename.is_some());
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Ub".into();
        let enter = event::key(egui::Key::Enter);
        h.frame(vec![enter]);
        h.frame(vec![]);
        assert_eq!(h.app.dlg.alert(), Some(tr(MSG_NAME_TAKEN).as_str()));
        assert_eq!(h.app.docs[0].osc.analog[0].id, "Ua");
    }

    /// #633: a computed channel's name is edited here as the others'; a name like another one says which (#717).
    #[test]
    fn a_computed_channel_is_renamed_in_the_list() {
        let mut h = Harness::new();
        h.app.append_computed(&[("X".into(), "Ua*2".into())]).unwrap();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        let row = dlg_rows(&h.app.docs[0]).iter().position(|r| *r == DlgRow::Chan(ChanKey::Computed(0))).unwrap();
        for (name, shown) in [("uB", "X"), ("Sum", "Sum")] {
            h.click(ch_cell(h.ch_origin(), Some(row), 0));
            h.app.dlg.channels.as_mut().unwrap().rename.as_mut().expect("the edit opens").1 = name.into();
            h.frame(vec![event::key(egui::Key::Enter)]);
            h.frame(vec![]);
            assert_eq!(h.app.docs[0].computed[0].name, shown);
            let said = (name == "uB").then(|| crate::setfile::refusal(crate::setfile::MSG_NAME_ALIKE, "Ub"));
            assert_eq!(h.app.dlg.alert().map(String::from), said);
            h.app.dlg.alerts.clear();
            h.frame(vec![]);
            h.frame(vec![]);
        }
        assert_eq!(h.app.docs[0].original_name(ChanKey::Computed(0)).as_deref(), Some("X"));
    }

    /// The rename edit opens with its caret at the start of the text, each time (typing "Pren" in
    /// the edit of a row named "Ua" gives "PrenUa").
    #[test]
    fn the_rename_edit_opens_with_the_caret_at_the_start() {
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        for _ in 0..2 {
            h.click(ch_cell(h.ch_origin(), Some(0), 0));
            h.frame(vec![]);
            h.frame(vec![egui::Event::Text("Pren".into())]);
            h.frame(vec![]);
            let text = h.app.dlg.channels.as_ref().unwrap().rename.as_ref().unwrap().1.clone();
            assert!(text.starts_with("Pren") && text.ends_with("Ua"), "{text}");
            // The edit ends (Enter would commit the typed name).
            h.app.dlg.channels.as_mut().unwrap().rename = None;
            h.frame(vec![]);
            h.frame(vec![]);
        }
    }

    /// A click on another name commits the running rename, then starts
    /// that row's (IA → «X», IB's edit open).
    #[test]
    fn a_click_on_another_name_commits_the_rename() {
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "X".into();
        h.click(ch_cell(h.ch_origin(), Some(1), 0));
        assert_eq!(h.app.docs[0].osc.analog[0].id, "X");
        assert_eq!(h.app.dlg.channels.as_ref().unwrap().rename.as_ref().map(|r| r.0), Some(ChanKey::Analog(1)));
    }

    /// The channel display dialog has no OK: Enter only commits a rename, Esc closes the
    /// dialog and drops a running one.
    #[test]
    fn channels_enter_commits_esc_closes() {
        let key = |key| event::key(key);
        let mut h = Harness::new();
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Ua1".into();
        h.frame(vec![key(egui::Key::Enter)]);
        h.frame(vec![]);
        assert_eq!(h.app.docs[0].osc.analog[0].id, "Ua1");
        assert!(h.app.dlg.channels.is_some(), "Enter keeps the dialog");
        for (cmd, name) in [(Command::Undo, "Ua"), (Command::Redo, "Ua1")] {
            h.app.dispatch(cmd);
            assert_eq!((h.app.docs[0].osc.analog[0].id.as_str(), h.app.docs[0].undo.len()), (name, usize::from(name == "Ua1")), "one step");
        }
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Ux".into();
        h.frame(vec![key(egui::Key::Escape)]);
        h.frame(vec![]);
        assert!(h.app.dlg.channels.is_none(), "Esc closes");
        assert_eq!(h.app.docs[0].osc.analog[0].id, "Ua1", "the rename is dropped");
    }

    /// Review of 0.9.0, Minor 3: a channel renamed in «Канали» — by Enter or by a press elsewhere — keeps its place
    /// on every copy: a vector copy's choice and a circle copy's pair follow the new name. Before, it left the copies
    /// (№1 kept it).
    #[test]
    fn a_rename_in_the_channels_dialog_keeps_the_channel_on_every_copy() {
        use crate::app::Pane;
        let key = |key| event::key(key);
        let mut h = Harness::new();
        let (a, b) = (h.app.docs[0].osc.analog[0].id.clone(), h.app.docs[0].osc.analog[1].id.clone());
        let (v, c) = (h.app.add_copy(Pane::Vector), h.app.add_copy(Pane::Circle));
        h.app.choice_mut(v).unwrap().on.insert(a.clone(), true);
        h.app.choice_mut(c).unwrap().rx_pairs.push(crate::diagram::ChanPair::new(a.clone(), b.clone()));
        let check = |h: &mut Harness, name: &str| {
            assert_eq!(h.app.docs[0].osc.analog[0].id, name);
            assert!(h.app.shown(v).unwrap().analog(0), "{name}: the vector copy still shows it");
            let pairs: Vec<(String, String)> = h.app.choice_mut(c).unwrap().rx_pairs.iter().map(|p| (p.a.clone(), p.b.clone())).collect();
            assert_eq!(pairs, [(name.to_string(), b.clone())], "{name}: the circle copy's pair names it");
        };
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Qa1".into();
        h.frame(vec![key(egui::Key::Enter)]);
        h.frame(vec![]);
        check(&mut h, "Qa1");
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Qa2".into();
        h.click(ch_cell(h.ch_origin(), Some(2), 0));
        check(&mut h, "Qa2");
    }

    /// A channel renamed in «Канали» — by Enter or by a press elsewhere — stays in diagram №1's pairs (the record's
    /// own R/X and differential pairs) and in every diagram's vector angle reference, №1's and a copy's, as after a
    /// code page switch. Before, the record's pairs naming it were dropped and the angle references named no channel.
    #[test]
    fn a_rename_in_the_channels_dialog_keeps_no1s_pairs_and_the_angle_references() {
        use crate::app::{Pane, PaneId};
        use crate::diagram::ChanPair;
        let key = |key| event::key(key);
        let mut h = Harness::new();
        let (a, b) = (h.app.docs[0].osc.analog[0].id.clone(), h.app.docs[0].osc.analog[1].id.clone());
        let v = h.app.add_copy(Pane::Vector);
        let d = &mut h.app.docs[0];
        (d.rx_pairs, d.dif_pairs) = (vec![ChanPair::new(a.clone(), b.clone())], vec![ChanPair::new(b.clone(), a.clone())]);
        for p in [PaneId::VECTOR, v] {
            h.app.opts_mut(p).vec_angle_ref = Some(a.clone());
        }
        let check = |h: &Harness, name: &str| {
            let d = &h.app.docs[0];
            assert_eq!(d.osc.analog[0].id, name);
            assert_eq!((d.rx_pairs.clone(), d.dif_pairs.clone()), (vec![ChanPair::new(name, b.clone())], vec![ChanPair::new(b.clone(), name)]), "{name}: №1's pairs");
            for p in [PaneId::VECTOR, v] {
                assert_eq!(h.app.opts(p).vec_angle_ref.as_deref(), Some(name), "{name}: {p:?}'s angle reference");
            }
        };
        h.app.dispatch(Command::ChannelsDialog);
        h.frame(vec![]);
        h.frame(vec![]);
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Qa1".into();
        h.frame(vec![key(egui::Key::Enter)]);
        h.frame(vec![]);
        check(&h, "Qa1");
        h.click(ch_cell(h.ch_origin(), Some(0), 0));
        h.app.dlg.channels.as_mut().unwrap().rename.as_mut().unwrap().1 = "Qa2".into();
        h.click(ch_cell(h.ch_origin(), Some(2), 0));
        check(&h, "Qa2");
    }

    const NONE: egui::Modifiers = egui::Modifiers::NONE;
    const CTRL: egui::Modifiers = egui::Modifiers::CTRL;

    /// #214: a click selects one cell; a click elsewhere resets the selection to that cell.
    #[test]
    fn a_click_selects_one_cell_and_a_click_elsewhere_resets_it() {
        let mut h = Harness::coef_open();
        let at = h.at(1, 0);
        h.click(at);
        assert_eq!(h.sel(), [(1, 0)]);
        let at = h.at(2, 1);
        h.click(at);
        assert_eq!(h.sel(), [(2, 1)]);
    }

    /// #214: press and drag selects the rectangle the pointer spans, a column,
    /// or (over the name column) the whole rows' value cells.
    #[test]
    fn a_drag_selects_the_rectangle_the_pointer_spans() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 0), h.at(2, 1));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), [(0, 0), (0, 1), (1, 0), (1, 1), (2, 0), (2, 1)]);
        let (a, b) = (h.at(0, 1), h.at(3, 1));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), [(0, 1), (1, 1), (2, 1), (3, 1)]);
        let (a, b) = (h.at(3, 1), h.at(1, 1));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), [(1, 1), (2, 1), (3, 1)], "upwards too");
        let (a, b) = (h.at(1, 1), h.name_at(3));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), [(1, 0), (1, 1), (2, 0), (2, 1), (3, 0), (3, 1)], "over the name column: whole rows");
    }

    /// #214: a double-click on a cell of the selection edits it without resetting the
    /// selection; the value typed goes into every selected cell on Enter; the dialog stays.
    #[test]
    fn a_double_click_edits_and_the_value_goes_into_every_selected_cell() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 0), h.at(2, 0));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel().len(), 3);
        let at = h.at(1, 0);
        h.double_click(at);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert_eq!(st.edit.as_ref().map(|e| e.0), Some((1, 0)));
        assert_eq!(st.sel.len(), 3, "the first click of the double-click did not reset the selection");
        h.app.dlg.coef.as_mut().unwrap().edit.as_mut().unwrap().1 = "1234".into();
        h.key(egui::Key::Enter);
        let st = h.app.dlg.coef.as_ref().expect("Enter in the edit keeps the dialog");
        assert!(st.edit.is_none() && st.dirty);
        assert_eq!((0..4).map(|r| st.cells[r][0].as_str()).collect::<Vec<_>>(), ["1234", "1234", "1234", "1"]);
        assert!(st.cells.iter().all(|c| c[1] == "1"));
        assert_eq!(st.sel.len(), 3, "the selection stays after the commit");
    }

    /// #214: a click elsewhere commits the edit into every selected cell and resets the selection to it.
    #[test]
    fn a_click_elsewhere_commits_the_group_edit_and_resets() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 1), h.at(2, 1));
        h.drag_mod(a, b, NONE);
        let at = h.at(2, 1);
        h.double_click(at);
        h.app.dlg.coef.as_mut().unwrap().edit.as_mut().unwrap().1 = "77".into();
        let at = h.at(4, 0);
        h.click(at);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert!(st.edit.is_none());
        assert_eq!((0..4).map(|r| st.cells[r][1].as_str()).collect::<Vec<_>>(), ["77", "77", "77", "1"]);
        assert_eq!(h.sel(), [(4, 0)]);
    }

    /// #214: Esc cancels the edit and keeps the selection and the dialog.
    #[test]
    fn esc_cancels_the_edit_and_keeps_the_selection() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 0), h.at(1, 1));
        h.drag_mod(a, b, NONE);
        let at = h.at(0, 0);
        h.double_click(at);
        h.app.dlg.coef.as_mut().unwrap().edit.as_mut().unwrap().1 = "9".into();
        h.key(egui::Key::Escape);
        let st = h.app.dlg.coef.as_ref().expect("Esc in the edit keeps the dialog");
        assert!(st.edit.is_none() && !st.dirty);
        assert_eq!(st.cells[0][0], "1");
        assert_eq!(st.sel.len(), 4);
    }

    /// #214: a single click on a selected cell resets the selection to it once
    /// no second click follows.
    #[test]
    fn a_lone_click_inside_the_selection_resets_it_after_the_double_click_delay() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 0), h.at(2, 0));
        h.drag_mod(a, b, NONE);
        let at = h.at(1, 0);
        h.click(at);
        h.idle(10);
        assert_eq!(h.sel(), [(1, 0)]);
    }

    /// #214: Shift + click extends the rectangle from the anchor.
    #[test]
    fn shift_click_extends_from_the_anchor() {
        let mut h = Harness::coef_open();
        let at = h.at(1, 0);
        h.click(at);
        let at = h.at(3, 1);
        h.click_mod(at, egui::Modifiers::SHIFT);
        assert_eq!(h.sel(), [(1, 0), (1, 1), (2, 0), (2, 1), (3, 0), (3, 1)]);
        let at = h.at(0, 0);
        h.click_mod(at, egui::Modifiers::SHIFT);
        assert_eq!(h.sel(), [(0, 0), (1, 0)], "re-spanned from the same anchor");
    }

    /// #214: Ctrl + click toggles a cell; Ctrl + drag adds a rectangle.
    #[test]
    fn ctrl_click_toggles_and_ctrl_drag_adds() {
        let mut h = Harness::coef_open();
        let at = h.at(0, 0);
        h.click(at);
        let at = h.at(2, 1);
        h.click_mod(at, CTRL);
        assert_eq!(h.sel(), [(0, 0), (2, 1)]);
        h.click_mod(at, CTRL);
        assert_eq!(h.sel(), [(0, 0)], "toggled off");
        let (a, b) = (h.at(3, 0), h.at(4, 1));
        h.drag_mod(a, b, CTRL);
        assert_eq!(h.sel(), [(0, 0), (3, 0), (3, 1), (4, 0), (4, 1)]);
    }

    /// #214: the arrows move the single selection, Shift + arrows extend it, F2 / Enter open the
    /// edit on the anchor cell, a typed digit starts an edit replacing the text.
    #[test]
    fn the_keyboard_moves_extends_and_edits() {
        let mut h = Harness::coef_open();
        let at = h.at(1, 0);
        h.click(at);
        h.key(egui::Key::ArrowDown);
        assert_eq!(h.sel(), [(2, 0)]);
        h.key(egui::Key::ArrowRight);
        assert_eq!(h.sel(), [(2, 1)]);
        h.key(egui::Key::ArrowRight);
        assert_eq!(h.sel(), [(2, 1)], "stops at the last column");
        h.key_mod(egui::Key::ArrowDown, egui::Modifiers::SHIFT);
        h.key_mod(egui::Key::ArrowDown, egui::Modifiers::SHIFT);
        assert_eq!(h.sel(), [(2, 1), (3, 1), (4, 1)]);
        h.key_mod(egui::Key::ArrowLeft, egui::Modifiers::SHIFT);
        assert_eq!(h.sel(), [(2, 0), (2, 1), (3, 0), (3, 1), (4, 0), (4, 1)]);
        h.key(egui::Key::F2);
        assert_eq!(h.app.dlg.coef.as_ref().unwrap().edit.as_ref().map(|e| e.0), Some((2, 1)), "the anchor's edit");
        h.key(egui::Key::Escape);
        assert!(h.app.dlg.coef.as_ref().unwrap().edit.is_none());
        h.frame(vec![egui::Event::Text("7".into())]);
        h.frame(vec![]);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert_eq!(st.edit.as_ref().map(|e| e.1.as_str()), Some("7"), "typing replaces the text");
        h.key(egui::Key::Enter);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert!(st.edit.is_none());
        assert_eq!((2..5).map(|r| (st.cells[r][0].as_str(), st.cells[r][1].as_str())).collect::<Vec<_>>(), [("7", "7"); 3]);
        // With no edit open Enter is the dialog's OK (#214): it closes the dialog.
        h.key(egui::Key::Enter);
        assert!(h.app.dlg.coef.is_none(), "Enter with no edit open presses OK");
    }

    /// A list of 40 rows (taller than its view), opened and settled.
    fn long_list() -> Harness {
        let mut h = Harness::coef_open();
        let st = h.app.dlg.coef.as_mut().unwrap();
        for i in st.cells.len()..40 {
            st.keys.push((ChanKey::Analog(0), i));
            st.names.push(format!("Ch{i}"));
            st.cells.push(["1".into(), "1".into()]);
        }
        h.idle(4);
        h
    }

    /// The rows drawn inside the list's view, from the cells' places.
    fn visible_rows(h: &Harness) -> Vec<usize> {
        let st = h.app.dlg.coef.as_ref().unwrap();
        let view = st.list_rect.unwrap();
        st.cell_rects.iter().filter(|((_, c), r)| *c == 0 && r.top() >= view.top() && r.bottom() <= view.bottom()).map(|((r, _), _)| *r).collect()
    }

    /// #268 review: on a list taller than its view a drag upwards selects the rows spanned
    /// (egui's drag-to-scroll must not move the list under the pointer).
    #[test]
    fn a_drag_up_on_a_long_list_selects_the_rows_spanned() {
        let mut h = long_list();
        let (a, b) = (h.at(8, 0), h.at(2, 0));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), (2..=8).map(|r| (r, 0)).collect::<Vec<_>>());
    }

    /// After the list scrolled, a drag between two visible rows spans exactly those.
    #[test]
    fn a_drag_on_a_scrolled_long_list_selects_the_rows_spanned() {
        let mut h = long_list();
        let at = h.at(1, 0);
        h.click(at);
        for _ in 0..28 {
            h.key(egui::Key::ArrowDown);
        }
        h.idle(6);
        let vis = visible_rows(&h);
        assert!(vis[0] > 3, "the list scrolled: {vis:?}");
        let (r0, r1) = (vis[2], vis[6]);
        let (a, b) = (h.at(r0, 1), h.at(r1, 1));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), (r0..=r1).map(|r| (r, 1)).collect::<Vec<_>>());
    }

    /// A press on the scroll bar selects nothing and a drag of its thumb leaves the selection.
    #[test]
    fn the_scroll_bar_does_not_select_cells() {
        let mut h = long_list();
        let at = h.at(1, 0);
        h.click(at);
        let view = h.app.dlg.coef.as_ref().unwrap().list_rect.unwrap();
        let (a, b) = (Pos2::new(view.right() - 4.0, view.top() + 30.0), Pos2::new(view.right() - 4.0, view.top() + 150.0));
        h.drag_mod(a, b, NONE);
        assert_eq!(h.sel(), [(1, 0)]);
    }

    /// Dragging past the bottom of the view scrolls the list and the rectangle grows into rows the
    /// user then sees; the rows hidden below are not taken in unseen.
    #[test]
    fn a_drag_past_the_view_autoscrolls_the_list() {
        let mut h = long_list();
        let vis = visible_rows(&h);
        let last = *vis.last().unwrap();
        let (a, view) = (h.at(2, 0), h.app.dlg.coef.as_ref().unwrap().list_rect.unwrap());
        let below = Pos2::new(a.x, view.bottom() + 30.0);
        h.idle(7);
        h.ptr(a, None, NONE);
        h.ptr(a, Some(true), NONE);
        h.ptr(Pos2::new(a.x, view.bottom() - 5.0), None, NONE);
        let early = h.sel().iter().map(|c| c.0).max().unwrap();
        assert!(early <= last + 1, "hidden rows are not selected by geometry");
        // The pointer below the view, before the list has scrolled (one frame): the hit is
        // clamped to the visible rows, so a row hidden under the edge is not selected.
        h.ptr(below, None, NONE);
        let clamped = h.sel().iter().map(|c| c.0).max().unwrap();
        assert!(clamped <= last + 1, "a pointer below the view clamps to the visible rows: {clamped} vs {last}");
        for _ in 0..30 {
            h.ptr(below, None, NONE);
        }
        let max = h.sel().iter().map(|c| c.0).max().unwrap();
        assert!(max > last + 3, "the rectangle grew into rows scrolled into view: {max} vs {last}");
        h.ptr(below, Some(false), NONE);
        assert!(visible_rows(&h).contains(&max) || visible_rows(&h).iter().any(|r| *r + 2 >= max));
    }

    /// Dragging back onto the press cell inside a group leaves the single cell.
    #[test]
    fn dragging_back_onto_the_press_cell_in_a_group_leaves_the_cell() {
        let mut h = Harness::coef_open();
        let (a, b) = (h.at(0, 0), h.at(3, 0));
        h.drag_mod(a, b, NONE);
        let (p, away) = (h.at(1, 0), h.at(1, 1));
        h.idle(7);
        h.ptr(p, None, NONE);
        h.ptr(p, Some(true), NONE);
        h.ptr(away, None, NONE);
        h.ptr(p, None, NONE);
        h.ptr(p, Some(false), NONE);
        assert_eq!(h.sel(), [(1, 0)]);
    }

    /// A Ctrl toggle-off leaves the anchor on a selected cell: F2 edits it, the selection stays.
    #[test]
    fn a_ctrl_toggle_off_does_not_leave_the_anchor_on_an_unselected_cell() {
        let mut h = Harness::coef_open();
        let at = h.at(0, 0);
        h.click(at);
        let at = h.at(2, 1);
        h.click_mod(at, CTRL);
        h.idle(7);
        h.click_mod(at, CTRL);
        assert_eq!(h.sel(), [(0, 0)]);
        h.idle(7);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert_eq!(st.anchor, Some((0, 0)));
    }

    /// With several cells selected the typed value goes into every one whose own text differs,
    /// also when the edited cell already holds it.
    #[test]
    fn a_group_commit_fills_the_cells_that_differ_even_if_the_edited_one_has_the_value() {
        let mut h = Harness::coef_open();
        h.app.dlg.coef.as_mut().unwrap().cells[1][0] = "5".into();
        let (a, b) = (h.at(0, 0), h.at(2, 0));
        h.drag_mod(a, b, NONE);
        let at = h.at(1, 0);
        h.double_click(at);
        h.key(egui::Key::Enter);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert_eq!((0..3).map(|r| st.cells[r][0].as_str()).collect::<Vec<_>>(), ["5", "5", "5"]);
        assert!(st.dirty);
    }

    /// The edit opens with its caret at the start; a press below the rows
    /// commits it (a «5» typed in front of the old ratio text stays there).
    #[test]
    fn a_coefficient_edit_types_at_the_start_and_a_press_elsewhere_commits() {
        let mut h = Harness::new();
        h.app.dispatch(Command::Coefficients);
        h.idle(7);
        let st = h.app.dlg.coef.as_ref().expect("dialog drawn");
        let (at, below) = {
            let r = st.cell_rects.iter().find(|(c, _)| *c == (0, 0)).map(|(_, r)| *r).unwrap();
            let last = st.cell_rects.iter().map(|(_, r)| r.bottom()).fold(0.0, f32::max);
            (r.center(), Pos2::new(r.center().x, last + 30.0))
        };
        let old = st.cells[0][0].clone();
        h.double_click(at);
        h.frame(vec![]);
        h.frame(vec![egui::Event::Text("5".into())]);
        h.click(below);
        let st = h.app.dlg.coef.as_ref().unwrap();
        assert!(st.edit.is_none(), "committed");
        assert_eq!(st.cells[0][0], format!("5{old}"));
    }
}
