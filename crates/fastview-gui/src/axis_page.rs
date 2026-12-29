//! The windows of the added time axes (`timeaxis`, #357): the page «Вісь часу» of the «Створити» sheet, which adds one,
//! and the small dialog that renames one.

use crate::app::{App, Doc, TimeUnit};
use crate::i18n::tr;
use crate::timeaxis::{AxisZero, UNITS};
use crate::widgets::text::bold_id;
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};

/// The page's fields.
#[derive(Debug, Clone)]
pub struct AxisPage {
    pub name: String,
    pub unit: TimeUnit,
    pub zero: AxisZero,
    /// Below the selected row, else after the last one.
    pub below: bool,
    /// The page has just been opened, or chosen in the sheet's bar: its name takes the focus (not when ← / → in the sheet's
    /// tab control came to it, which keep the focus there).
    pub focus: bool,
}

impl Default for AxisPage {
    fn default() -> Self {
        AxisPage { name: String::new(), unit: TimeUnit::Milli, zero: AxisZero::Start, below: true, focus: false }
    }
}

impl AxisPage {
    /// The page as it opens on `doc`: the main axis' unit and zero, below the selected row.
    pub fn of(doc: &Doc) -> AxisPage {
        AxisPage { name: tr("axis-default-name"), unit: doc.time_unit, below: doc.selected_slot().is_some(), focus: true, ..AxisPage::default() }
    }

    /// An axis needs a name.
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
    }
}

/// The dialog that renames an axis: its document's `serial`, its id and the text.
#[derive(Debug, Clone)]
pub struct AxisNameDlg {
    pub doc: u64,
    pub id: u32,
    pub text: String,
    /// Not drawn yet: its field takes the focus.
    pub fresh: bool,
}

/// The page's icon on the sheet's bar: an axis with three ticks.
pub fn paint_glyph(p: &egui::Painter, c: Pos2, ink: Color32) {
    let st = Stroke::new(1.4f32, ink);
    p.line_segment([c - Vec2::new(7.0, 0.0), c + Vec2::new(7.0, 0.0)], st);
    for (x, h) in [(-5.0, 4.0), (0.0, 2.0), (5.0, 4.0)] {
        p.line_segment([c + Vec2::new(x, -h), c + Vec2::new(x, h)], st);
    }
}

impl App {
    /// The page in the sheet's page area `page`.
    pub(crate) fn axis_page_ui(&mut self, ui: &mut egui::Ui, page: Rect) {
        use crate::dialogs::{combo_h, dp, win_combo_list, win_edit, win_label_fit};
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        let (doc, f) = (&self.docs[ai], &mut self.axis_page);
        let head = dp(page, 27.0, 16.0, 0.0, 0.0).min;
        ui.painter().text(head, egui::Align2::LEFT_TOP, tr("axis-page-title"), bold_id(ui.ctx(), crate::dpi::dlg_font(13.0)), crate::theme::TEXT);
        // A row's label and the place of its field.
        let row = |ui: &egui::Ui, n: usize, key: &str, enabled: bool| {
            let field = dp(page, 177.0, 44.0 + 38.0 * n as f32, 310.0, 0.0);
            let field = Rect::from_min_size(field.min, Vec2::new(field.width(), combo_h()));
            let label = dp(page, 27.0, 0.0, 144.0, 14.0);
            let label = Rect::from_min_size(Pos2::new(label.left(), field.center().y - label.height() / 2.0), label.size());
            win_label_fit(ui, label, &tr(key), false, enabled);
            field
        };
        let r = row(ui, 0, "axis-name", true);
        win_edit(ui, r, egui::Id::new("fv_axis_name"), &mut f.name, std::mem::take(&mut f.focus));
        let r = row(ui, 1, "axis-unit", true);
        let units = UNITS.map(|(_, key)| tr(key));
        if let Some(k) = win_combo_list(ui, r, egui::Id::new("fv_axis_unit"), &units, UNITS.iter().position(|u| u.0 == f.unit).unwrap_or(1), true) {
            f.unit = UNITS[k].0;
        }
        // Absolute time has no zero; the trigger is offered while its moment is known.
        let zeros: Vec<AxisZero> = AxisZero::ALL.into_iter().filter(|z| doc.zero_known(*z)).collect();
        let relative = f.unit != TimeUnit::Absolute;
        let r = row(ui, 2, "axis-zero", relative);
        let names: Vec<String> = zeros.iter().map(|z| z.name()).collect();
        if let Some(k) = win_combo_list(ui, r, egui::Id::new("fv_axis_zero"), &names, zeros.iter().position(|z| *z == f.zero).unwrap_or(0), relative) {
            f.zero = zeros[k];
        }
        let selected = doc.selected_slot().is_some();
        let r = row(ui, 3, "axis-place", selected);
        let places = [tr("axis-place-below"), tr("axis-place-end")];
        if let Some(k) = win_combo_list(ui, r, egui::Id::new("fv_axis_place"), &places, usize::from(!f.below), selected) {
            f.below = k == 0;
        }
    }

    /// «Додати»: the axis of the page's fields, one undo step.
    pub(crate) fn add_axis_of_page(&mut self) {
        let Some(ai) = self.active else { return };
        let f = self.axis_page.clone();
        if f.valid() {
            self.axis_step(ai, |d| {
                d.add_axis(f.name.trim(), f.unit, f.zero, f.below);
            });
        }
    }

    /// The dialog that renames an axis; OK is off, and Enter does nothing, while the name is blank.
    pub(crate) fn axis_name_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.axis_name.take() else { return };
        let Some(ai) = self.doc_by_serial(st.doc).filter(|&ai| self.docs[ai].axis(st.id).is_some()) else { return };
        let (mut open, mut result) = (true, None);
        crate::dialogs::dlg(ctx, tr("axis-rename-title")).id(egui::Id::new("fv_axis_rename")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{combo_h, dp, dp_size, win_button, win_button_en, win_edit, win_label_fit};
            let (client, _) = ui.allocate_exact_size(dp_size(360.0, 98.0), egui::Sense::hover());
            let field = dp(client, 106.0, 16.0, 238.0, 0.0);
            let field = Rect::from_min_size(field.min, Vec2::new(field.width(), combo_h()));
            let label = dp(client, 16.0, 0.0, 84.0, 14.0);
            win_label_fit(ui, Rect::from_min_size(Pos2::new(label.left(), field.center().y - label.height() / 2.0), label.size()), &tr("axis-name"), false, true);
            win_edit(ui, field, egui::Id::new("fv_axis_rename_text"), &mut st.text, std::mem::take(&mut st.fresh));
            let valid = !st.text.trim().is_empty();
            if win_button_en(ui, dp(client, 154.0, 56.0, 90.0, 28.0), &tr("btn-ok"), true, valid).clicked() {
                result = Some(true);
            }
            if win_button(ui, dp(client, 252.0, 56.0, 92.0, 28.0), &tr("btn-cancel"), false).clicked() {
                result = Some(false);
            }
        });
        match result.or_else(|| self.dialog_keys(ctx)) {
            Some(true) if !st.text.trim().is_empty() => self.axis_step(ai, |d| {
                if let Some(a) = d.axis_mut(st.id) {
                    a.name = st.text.trim().to_string();
                }
            }),
            Some(false) => {}
            refused if open => {
                // Enter took the focus from the field.
                if refused.is_some() {
                    ctx.memory_mut(|m| m.request_focus(egui::Id::new("fv_axis_rename_text")));
                }
                self.dlg.axis_name = Some(st);
            }
            _ => {}
        }
    }
}
