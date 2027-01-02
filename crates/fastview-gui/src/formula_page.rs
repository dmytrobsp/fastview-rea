//! «Редактор формул»: the
//! last page of «Швидкий аналіз». It edits a copy of the record's formula
//! list (made when the page opens) — but deleting rows, «Видалити все» and «Завантажити»
//! remove the record's channels at once, and «Скасувати» undoes nothing.
//! «Розрахувати» with this page active applies the list: a
//! channel with the row's name is updated in place (flags and colour kept),
//! a new name becomes a new channel after the analog ones.

use crate::outline::Outline;
use crate::app::App;
use crate::i18n::tr;
use eframe::egui;
use fvb_core::addformula as af;

/// The page while the sheet is up.
#[derive(Debug, Clone, Default)]
pub struct FormulaPage {
    /// (name, formula) rows, the list view's content.
    pub rows: Vec<(String, String)>,
    pub selected: Option<usize>,
    /// The list was changed.
    pub dirty: bool,
    /// The in-place edit: row, column, text.
    pub edit: Option<(usize, usize, String)>,
    /// A message box over the sheet (`MSG_BAD_NAME` / `MSG_NAME_TAKEN`, MB_ICONERROR).
    pub alert: Option<&'static str>,
    /// The name the refused one is like, for the box.
    pub alike: String,
}

/// The `.frm` filter (`formula-filter-frm`): the file dialog's name for `.frm` files (the pattern is file syntax).
fn frm_filter() -> String {
    tr("formula-filter-frm")
}

impl App {
    /// The page's copy of the record's formula channels.
    pub fn formula_page_open(&mut self) {
        // The definitions: the formula channels' own, then the rows kill-active kept without a channel.
        let rows = self
            .active_doc()
            .map(|d| {
                let mut rows: Vec<(String, String)> = d.computed.iter().filter(|c| crate::setfile::is_formula(c)).map(|c| (c.def_name().to_string(), c.formula.clone())).collect();
                let loose = d.loose_defs.iter().filter(|(n, _)| !rows.iter().any(|r| r.0 == *n)).cloned().collect::<Vec<_>>();
                rows.extend(loose);
                // In the order the list was last written in (rows it does not know keep theirs, after).
                let pos = |n: &String| d.def_order.iter().position(|o| o == n).unwrap_or(usize::MAX);
                rows.sort_by_key(|r| pos(&r.0));
                rows
            })
            .unwrap_or_default();
        self.formula_page = FormulaPage { rows, ..Default::default() };
    }

    /// `UpdateData(TRUE)` with the list changed: every formula channel of the
    /// record whose name is no longer a row is deleted at once.
    pub fn fp_update(&mut self) {
        if !self.formula_page.dirty {
            return;
        }
        let names: Vec<String> = self.formula_page.rows.iter().map(|r| r.0.clone()).collect();
        if let Some(d) = self.active_doc_mut() {
            d.removing_channels(|d| d.computed.retain(|c| !crate::setfile::is_formula(c) || names.contains(&c.def_name().to_string())));
            d.channels_changed();
        }
    }

    /// The name check of an in-place edit of column 0: a
    /// leading letter (`MSG_BAD_NAME`), not a channel of the record nor another row
    /// (`MSG_NAME_TAKEN`, case-sensitive — so re-confirming a computed channel's own
    /// name is refused too), nor one of these in another letter case, but for the row's own channel
    /// ([`crate::setfile::MSG_NAME_ALIKE`], with the other name), nor the one a renamed or deleted channel of the record has in the file ([`MSG_NAME_IN_FILE`]
    /// of `setfile`).
    fn fp_name_error(&self, row: usize, name: &str) -> Option<(&'static str, String)> {
        if !name.chars().next().is_some_and(char::is_alphabetic) {
            return Some((af::MSG_BAD_NAME, String::new()));
        }
        let d = self.active_doc()?;
        let of_record = d.osc.analog.iter().map(|c| c.id.as_str()).chain(d.osc.digital.iter().map(|c| c.id.as_str()));
        let computed = d.computed.iter().flat_map(|c| [(c.name.as_str(), c.def_name()), (c.def_name(), c.def_name())]);
        let rows = self.formula_page.rows.iter().enumerate().filter(|(i, _)| *i != row).map(|(_, r)| r.0.as_str());
        if of_record.clone().chain(computed.clone().map(|c| c.0)).chain(rows.clone()).any(|n| n == name) {
            return Some((af::MSG_NAME_TAKEN, String::new()));
        }
        let own = self.formula_page.rows.get(row).map(|r| r.0.as_str());
        if let Some(n) = of_record.chain(computed.filter(|c| Some(c.1) != own).map(|c| c.0)).chain(rows).find(|n| crate::setfile::same_name(n, name)) {
            return Some((crate::setfile::MSG_NAME_ALIKE, n.to_string()));
        }
        d.hidden_file_names().iter().any(|n| crate::setfile::same_name(n, name)).then(|| (crate::setfile::MSG_NAME_IN_FILE, String::new()))
    }

    /// End the in-place edit: the text goes into the cell (a
    /// name only when it passes the check), dirty when it changed.
    pub fn fp_commit_edit(&mut self) {
        let Some((row, col, text)) = self.formula_page.edit.take() else { return };
        if row >= self.formula_page.rows.len() {
            return;
        }
        if col == 0 {
            if let Some((e, alike)) = self.fp_name_error(row, &text) {
                (self.formula_page.alert, self.formula_page.alike) = (Some(e), alike);
                return;
            }
        }
        let cell = if col == 0 { &mut self.formula_page.rows[row].0 } else { &mut self.formula_page.rows[row].1 };
        if *cell != text {
            *cell = text;
            self.formula_page.dirty = true;
        }
    }

    /// Kill-active: end the edit and update; with the list
    /// changed the copy is written into the record's definition list without
    /// computing it (#31): a channel of a row's name takes the row's formula
    /// text and keeps its values until the next calculation, the other rows
    /// are kept as definitions without a channel.
    pub fn fp_kill_active(&mut self) {
        self.fp_commit_edit();
        self.fp_update();
        if !self.formula_page.dirty {
            return;
        }
        let rows = self.formula_page.rows.clone();
        let names: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        let Some(d) = self.active_doc_mut() else { return };
        let mut loose = Vec::new();
        for (name, formula) in rows {
            match d.computed.iter_mut().find(|c| c.def_name() == name && crate::setfile::is_formula(c)) {
                Some(c) => c.formula = formula,
                None => loose.push((name, formula)),
            }
        }
        d.loose_defs = loose;
        d.def_order = names;
    }

    /// ↑ / ↓: move the selected row, keep it selected.
    pub fn fp_move(&mut self, up: bool) {
        let p = &mut self.formula_page;
        let Some(i) = p.selected.filter(|&i| i < p.rows.len()) else { return };
        let j = if up { i.checked_sub(1) } else { Some(i + 1).filter(|&j| j < p.rows.len()) };
        let Some(j) = j else { return };
        p.rows.swap(i, j);
        p.selected = Some(j);
        p.dirty = true;
        self.fp_update();
    }

    /// «Видалити»: no confirmation; the same index (or the new
    /// last row) stays selected; the channel goes at once.
    pub fn fp_delete(&mut self) {
        let p = &mut self.formula_page;
        let Some(i) = p.selected.filter(|&i| i < p.rows.len()) else { return };
        p.rows.remove(i);
        p.selected = (!p.rows.is_empty()).then(|| i.min(p.rows.len() - 1));
        p.dirty = true;
        self.fp_update();
    }

    /// «Видалити все»: no confirmation.
    pub fn fp_delete_all(&mut self) {
        self.formula_page.rows.clear();
        self.formula_page.selected = None;
        self.formula_page.dirty = true;
        self.fp_update();
    }

    /// The add-formula dialog's OK (`AddFormulaDlg`): the row appended and selected.
    pub fn fp_add_row(&mut self, name: String, formula: String) {
        let p = &mut self.formula_page;
        p.rows.push((name, formula));
        p.selected = Some(p.rows.len() - 1);
        p.dirty = true;
        self.fp_update();
    }

    /// «Завантажити»: the rows' channels are deleted from the
    /// record first, then the list is the file's; the record is modified.
    pub fn fp_load_rows(&mut self, rows: Vec<(String, String)>) {
        let names: Vec<String> = self.formula_page.rows.iter().map(|r| r.0.clone()).collect();
        if let Some(d) = self.active_doc_mut() {
            d.removing_channels(|d| d.computed.retain(|c| !crate::setfile::is_formula(c) || !names.contains(&c.def_name().to_string())));
            d.set.modified = true;
            d.channels_changed();
        }
        let rows = match self.active_doc_mut() {
            Some(d) => {
                let new = d.rows_beside_channels(rows.clone());
                d.note_names(rows.iter().zip(&new).map(|(a, b)| (a.0.as_str(), b.0.as_str())));
                new
            }
            None => rows,
        };
        let p = &mut self.formula_page;
        p.rows = rows;
        p.selected = None;
        p.dirty = true;
    }

    /// «Розрахувати» on this page: each row in order — the
    /// record's channel of that name (exact, else case-insensitive) gets the
    /// formula and is recomputed in place, a new name goes to the end of the
    /// analog-kind block. No diagram flags.
    /// On an error the record's formula channels are left as before and the
    /// message is shown.
    pub fn fp_apply(&mut self) {
        let rows = self.formula_page.rows.clone();
        let show_primary = self.active_doc().is_some_and(crate::app::Doc::primary_values);
        let Some(d) = self.active_doc_mut() else { return };
        d.sync_flagged_names();
        let before = d.computed.clone();
        let hidden = d.hidden_file_names();
        let mut named: Vec<(String, String)> = Vec::new();
        for (ri, (name, formula)) in rows.iter().enumerate() {
            let found = d.computed.iter().position(|c| c.def_name() == *name).or_else(|| {
                let l = name.to_lowercase();
                d.computed.iter().position(|c| c.def_name().to_lowercase() == l)
            });
            // An aliased formula channel is there under its definition's name too (the later rows name it so).
            let existing: Vec<_> = d
                .computed
                .iter()
                .enumerate()
                .filter(|(i, _)| Some(*i) != found)
                .flat_map(|(_, c)| {
                    let core = c.as_core();
                    let key = c.key.clone().map(|k| fvb_core::quick::ComputedChannel { name: k, ..core.clone() });
                    std::iter::once(core).chain(key)
                })
                .collect();
            let batch = [(name.clone(), formula.clone())];
            // The list's later rows follow this definition (#30).
            let tail: Vec<String> = rows[ri + 1..].iter().map(|r| r.0.clone()).collect();
            match d.eval_formulas_before(&existing, &batch, &tail, show_primary) {
                Ok(mut added) => {
                    let mut c = added.remove(0);
                    if found.is_none() {
                        c.name = d.beside_file_names(c.name, &hidden);
                        named.push((name.clone(), c.name.clone()));
                    }
                    match found {
                        Some(i) => {
                            let cc = &mut d.computed[i];
                            cc.formula.clone_from(&c.formula);
                            cc.unit.clone_from(&c.unit);
                            cc.take_values(c);
                            d.reflag_computed(i);
                        }
                        None => {
                            // At the analog-kind block's end: after every
                            // channel before it.
                            let place = d.kind0_order().len();
                            let color = crate::app::channel_color(&c.name, "", place);
                            let mut cc = crate::app::Computed::new(c.name.clone(), c.formula.clone(), Default::default(), color);
                            cc.unit.clone_from(&c.unit);
                            cc.take_values(c);
                            cc.order = d.new_lane_number();
                            d.computed.push(cc);
                        }
                    }
                }
                Err(e) => {
                    d.computed = before;
                    self.dlg.push_alert(e.text(&crate::i18n::tr_with));
                    return;
                }
            }
        }
        d.note_names(named.iter().map(|(a, b)| (a.as_str(), b.as_str())));
        // The rows are channels now.
        d.loose_defs.clear();
        // The batch done, groups whose member is gone dissolve.
        d.prune_groups();
        d.channels_changed();
        d.settle_formula_limits(&[]);
    }

    /// The page: the two-column list (25 % / 70 %, full-row
    /// selection, grid lines, no sorting), a double click on the selected
    /// row edits the cell under the pointer, and the seven buttons (never
    /// greyed).
    /// «Редактор формул» on its 337 × 257 DLU template from the
    /// page's origin `o` (the list at 7, 7 — 316 × 203 — in a `border`
    /// frame, a 25 px header with `border` separators 2 px inside
    /// each column, columns 120 and 331 px, 17 px rows ruled in `sunken`
    /// down the whole list; the buttons at 218).
    pub(crate) fn formula_page_ui(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        use crate::dialogs::{dlu, win_button, dlg_font};
        use egui::{Rect, Stroke};
        let origin = Rect::from_min_size(o, egui::Vec2::ZERO);
        let list = dlu(origin, 7, 7, 316, 203);
        let inner = list.shrink(1.0);
        let p = ui.painter().clone();
        p.boxed(list, 0.0, crate::theme::WINDOW, egui::Stroke::new(1.0f32, crate::theme::BORDER));
        // At > 100 % the rows the font's height + 4 (125 %: 20 px; the
        // header stays 25), the columns in dialog units (140 / 386 px).
        let (hdr_h, row_h) = (25.0, crate::dpi::base_units().1 as f32 + 4.0);
        let (c0, c1) = (crate::dpi::dx(120.0), crate::dpi::dx(331.0));
        let cols = [(0.0, c0), (c0, c1)];
        let grid = Stroke::new(1.0f32, crate::theme::SUNKEN);
        for (x, w) in cols {
            p.vline(inner.left() + x + w - 0.5, inner.top() + hdr_h..=inner.bottom(), grid);
        }
        let mut y = inner.top() + hdr_h + row_h - 0.5;
        while y < inner.bottom() {
            p.hline(inner.x_range(), y, grid);
            y += row_h;
        }
        for ((x, w), t) in cols.into_iter().zip([tr("formula-col-name"), tr("formula-col-formula")]) {
            let r = Rect::from_min_size(inner.min + egui::vec2(x, 0.0), egui::vec2(w, hdr_h));
            p.vline(r.right() - 1.5, r.y_range(), Stroke::new(1.0f32, crate::theme::BORDER));
            // The header's room: the column less the text's 6 px inset and the separator (registered as a slot).
            let (shown, font) = crate::dialogs::fit_dlg(ui, &t, r.width() - crate::dpi::s(6.0) - crate::dpi::s(2.0));
            p.with_clip_rect(r).text(r.left_center() + egui::vec2(crate::dpi::s(6.0), 0.0), egui::Align2::LEFT_CENTER, shown, font, crate::theme::TEXT);
        }
        let mut double = None;
        let mut pressed_outside = false;
        let rows_rect = Rect::from_min_max(egui::pos2(inner.left(), inner.top() + hdr_h), inner.max);
        // The list draws its selection only with the focus (no
        // LVS_SHOWSELALWAYS): not under «Додати нову формулу» or a
        // message box (e.g. «X1» unmarked behind the name-taken box).
        let list_focus = self.slots.formula_dlg.is_none() && !crate::dialogs::under_message(ui.ctx());
        // A click below the rows clears the selection (as a ListView's does).
        let blank = ui.interact(rows_rect, ui.id().with("fp_blank"), egui::Sense::click());
        if blank.clicked() {
            self.formula_page.selected = None;
        }
        // The list is the first tab stop (the template's order: the list,
        // «Завантажити», «Зберегти», «Додати», «Видалити», ▲, ▼, «Видалити
        // все»).
        crate::dialogs::tab_index(ui, 0);
        crate::dialogs::tab_stop(ui, blank.id, crate::dialogs::StopKind::Other);
        let fp = &mut self.formula_page;
        for i in 0..fp.rows.len() {
            let top = rows_rect.top() + row_h * i as f32;
            if top + row_h > rows_rect.bottom() {
                break;
            }
            let sel = fp.selected == Some(i) && list_focus;
            let row = Rect::from_min_size(egui::pos2(inner.left(), top), egui::vec2(cols[1].0 + cols[1].1 - 1.0, row_h - 1.0));
            if sel {
                p.rect_filled(row, 3.0, crate::theme::CHECKED);
            }
            for (col, (x, w)) in cols.into_iter().enumerate() {
                let r = Rect::from_min_size(egui::pos2(inner.left() + x, top), egui::vec2(w - 1.0, row_h - 1.0));
                let editing = matches!(&fp.edit, Some((er, ec, _)) if *er == i && *ec == col);
                if editing {
                    let Some((_, _, text)) = fp.edit.as_mut() else { continue };
                    let resp = ui.put(r, egui::TextEdit::singleline(text).frame(false).font(dlg_font()).margin(egui::Margin::symmetric(crate::dpi::s(5.0), 1.0)));
                    resp.request_focus();
                    if ui.input(|inp| inp.pointer.any_pressed()) && !resp.hovered() {
                        pressed_outside = true;
                    }
                    continue;
                }
                let text = if col == 0 { &fp.rows[i].0 } else { &fp.rows[i].1 };
                p.with_clip_rect(r).text(r.left_center() + egui::vec2(crate::dpi::s(6.0), 0.0), egui::Align2::LEFT_CENTER, text, dlg_font(), if sel { crate::theme::ACCENT } else { crate::theme::TEXT });
                let resp = ui.interact(r, ui.id().with(("fp_cell", i, col)), egui::Sense::click());
                if resp.clicked() {
                    fp.selected = Some(i);
                }
                if resp.double_clicked() {
                    double = Some(col);
                }
            }
        }
        // The edit starts on the selection mark's row, in the clicked column.
        if let (Some(col), Some(row)) = (double, self.formula_page.selected) {
            self.fp_commit_edit();
            let text = if col == 0 { self.formula_page.rows[row].0.clone() } else { self.formula_page.rows[row].1.clone() };
            self.formula_page.edit = Some((row, col, text));
        }
        // Enter and Esc both commit (Esc does not close the sheet).
        if self.formula_page.edit.is_some() && (pressed_outside || ui.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Escape))) {
            self.fp_commit_edit();
        }
        // The buttons follow the list in its span (the template, no WS_GROUP).
        crate::dialogs::group_continue(ui);
        crate::dialogs::tab_index(ui, 1);
        if win_button(ui, dlu(origin, 7, 218, 52, 14), &tr("formula-load"), false).clicked() {
            let dlg = crate::dialogs::file_dialog().add_filter(frm_filter(), &["frm"]).add_filter(tr("formula-filter-all"), &["*"]);
            self.pick(crate::sysdlg::Job::Open(dlg), |app, _, picked| {
                if let Some((path, _)) = picked {
                    if let Ok(bytes) = std::fs::read(&path) {
                        let text = fvb_core::comtrade::decode_bytes(&bytes, app.encoding);
                        app.fp_load_rows(fvb_core::quick::parse_frm(&text));
                    }
                }
            });
        }
        crate::dialogs::tab_index(ui, 2);
        if win_button(ui, dlu(origin, 63, 218, 52, 14), &tr("formula-save"), false).clicked() {
            self.fp_update();
            let dlg = crate::dialogs::file_dialog().add_filter(frm_filter(), &["frm"]).add_filter(tr("formula-filter-all"), &["*"]).set_file_name("*.frm");
            self.pick(crate::sysdlg::Job::Save(dlg), |app, _, picked| {
                if let Some((path, _)) = picked {
                    let text = fvb_core::quick::write_frm(&app.formula_page.rows);
                    let _ = std::fs::write(path, fvb_core::comtrade::encode_text(&text, fvb_core::comtrade::Encoding::Cp1251));
                }
            });
        }
        crate::dialogs::tab_index(ui, 5);
        if tri_button(ui, dlu(origin, 120, 218, 16, 14), true).clicked() {
            self.fp_move(true);
        }
        crate::dialogs::tab_index(ui, 6);
        if tri_button(ui, dlu(origin, 140, 218, 16, 14), false).clicked() {
            self.fp_move(false);
        }
        crate::dialogs::tab_index(ui, 3);
        if win_button(ui, dlu(origin, 159, 218, 52, 14), &tr("formula-add"), false).clicked() {
            self.open_formula_dlg();
        }
        crate::dialogs::tab_index(ui, 4);
        if win_button(ui, dlu(origin, 215, 218, 52, 14), &tr("formula-delete"), false).clicked() {
            self.fp_delete();
        }
        crate::dialogs::tab_index(ui, 7);
        if win_button(ui, dlu(origin, 271, 218, 52, 14), &tr("formula-delete-all"), false).clicked() {
            self.fp_delete_all();
        }
    }
}

/// ↑ / ↓: the move buttons' triangle icons on a push
/// button — a flat `icon` triangle 9 px at the base and 5 rows tall,
/// centred at +11, rows 9–13 of the 24 × 23 button.
fn tri_button(ui: &mut egui::Ui, r: egui::Rect, up: bool) -> egui::Response {
    let resp = crate::dialogs::win_button(ui, r, "", false);
    let ink = crate::theme::ICON;
    // The bitmap's 9 × 5 triangle (unscaled), centred as on the 24 × 23
    // button at 100 %.
    let (cx, top) = ((r.left() + r.width() / 2.0 - 1.0).round(), (r.top() + r.height() / 2.0 - 2.5).round());
    for k in 0..5 {
        let half = if up { k } else { 4 - k } as f32;
        let row = egui::Rect::from_min_size(egui::pos2(cx - half, top + k as f32), egui::vec2(2.0 * half + 1.0, 1.0));
        ui.painter().rect_filled(row, 0.0, ink);
    }
    resp
}
