//! «Границі відображення» (#533): the upper and the lower limit of the selected channels, a pair of fields per quantity
//! among them. The fields start from the channel drawn in the widest range, in its unit; OK draws every selected
//! channel of the quantity in the limits given, as one undo step.

use crate::app::{App, ChanKey, Doc};
use crate::i18n::{tr, tr_args};
use crate::limits::Quantity;
use crate::widgets::text::bold_id;
use eframe::egui;
use fvb_core::units::Shown;
use fvb_core::views::{fmt_g, from_prefix, prefix_text, si_prefix, si_unit, to_prefix};

/// The window's state.
#[derive(Debug, Clone)]
pub struct LimitsDlg {
    /// The document it is about ([`Doc::serial`]).
    doc: u64,
    /// How many channels are selected.
    count: usize,
    groups: Vec<Group>,
    /// Its first pass: the first field takes the focus.
    fresh: bool,
}

/// One quantity: its channels and its two fields.
#[derive(Debug, Clone)]
struct Group {
    heading: String,
    /// The unit beside the fields, and the key of the SI prefix in it.
    unit: String,
    prefix: &'static str,
    channels: Vec<ChanKey>,
    /// The scale ([`Doc::quantity_scale`]) of the channel the fields are filled from.
    scale: f64,
    upper: Field,
    lower: Field,
}

/// A field: its text, and the number it was filled from, which stands while the text is as it was.
#[derive(Debug, Clone)]
struct Field {
    text: String,
    filled: (String, f64),
}

impl Field {
    fn of(v: f64, prefix: &str) -> Field {
        let text = if v.is_finite() { fmt_g(to_prefix(v, prefix)) } else { String::new() };
        Field { text: text.clone(), filled: (text, v) }
    }

    fn value(&self, prefix: &str) -> Option<f64> {
        if self.text == self.filled.0 && self.filled.1.is_finite() {
            return Some(self.filled.1);
        }
        number(&self.text).map(|v| from_prefix(v, prefix)).filter(|v| v.is_finite())
    }
}

/// A typed number: a comma or a dot is the decimal mark, nothing groups the digits; `None` for anything else.
fn number(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".").replace('−', "-");
    let known = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    known.then(|| t.parse::<f64>().ok()).flatten().filter(|v| v.is_finite())
}

impl Group {
    /// The limits given, in the values of the channel the fields are filled from; `None` while one is no number or the
    /// upper is not above the lower.
    fn range(&self) -> Option<(f64, f64)> {
        let (lo, hi) = (self.lower.value(self.prefix)?, self.upper.value(self.prefix)?);
        (lo < hi).then_some((lo, hi))
    }
}

/// A quantity's heading: a voltage's and a current's name, another one's unit.
fn heading(q: &Quantity) -> String {
    match q {
        Quantity::Unit { canon, per_second: false } if canon == "V" => tr("quantity-voltage"),
        Quantity::Unit { canon, per_second: false } if canon == "A" => tr("quantity-current"),
        Quantity::Unit { canon, per_second } => Shown::file(canon, *per_second).text(&tr),
        Quantity::None => tr("quantity-none"),
        Quantity::Adc => tr("quantity-adc"),
    }
}

impl LimitsDlg {
    /// The window for the selected channels of `doc`; `None` when none of them can have limits.
    pub fn of(doc: &Doc) -> Option<LimitsDlg> {
        let mut found: Vec<(Quantity, Vec<ChanKey>)> = Vec::new();
        for k in doc.limit_targets() {
            let Some(q) = doc.quantity_of(k) else { continue };
            match found.iter_mut().find(|f| f.0 == q) {
                Some((_, channels)) => channels.push(k),
                None => found.push((q, vec![k])),
            }
        }
        // Voltages first, then currents, then the others as they come.
        let place = |q: &Quantity| match q {
            Quantity::Unit { canon, per_second: false } if canon == "V" => 0,
            Quantity::Unit { canon, per_second: false } if canon == "A" => 1,
            _ => 2,
        };
        found.sort_by_key(|(q, _)| place(q));
        let count = found.iter().map(|f| f.1.len()).sum();
        let groups = found.into_iter().map(|(q, channels)| {
            // The widest range, in the quantity's unit; one with an infinite end only when there is no other.
            let width = |k: ChanKey| {
                let (lo, hi) = doc.range_in_effect(k);
                Some((hi - lo) * doc.quantity_scale(k)).filter(|w| w.is_finite()).unwrap_or(-1.0)
            };
            let mut widest = (channels[0], width(channels[0]));
            for &k in &channels[1..] {
                let w = width(k);
                if w > widest.1 {
                    widest = (k, w);
                }
            }
            let from = widest.0;
            let ((lo, hi), unit) = (doc.range_in_effect(from), doc.shown_unit_of(from));
            let prefix = if si_unit(&unit.canon) && lo.is_finite() && hi.is_finite() { si_prefix(lo, hi) } else { "" };
            let text = if q == Quantity::None { String::new() } else { format!("{}{}", prefix_text(prefix, &tr), unit.text(&tr)) };
            Group { heading: heading(&q), unit: text, prefix, channels, scale: doc.quantity_scale(from), upper: Field::of(hi, prefix), lower: Field::of(lo, prefix) }
        });
        let groups: Vec<Group> = groups.collect();
        (!groups.is_empty()).then_some(LimitsDlg { doc: doc.serial, count, groups, fresh: true })
    }

    /// Whether every field holds a number and every upper limit is above its lower one.
    fn valid(&self) -> bool {
        self.groups.iter().all(|g| g.range().is_some())
    }

    /// Draws every channel, with its combined lane, in the limits given.
    fn apply(&self, doc: &mut Doc) {
        for g in &self.groups {
            let Some((lo, hi)) = g.range() else { continue };
            for k in doc.with_groups(&g.channels) {
                // The same number for a channel of the same scale: nothing is rounded.
                let scale = doc.quantity_scale(k);
                let to = |v: f64| if scale == g.scale { v } else { v * g.scale / scale };
                doc.set_shown_window(k, to(lo), to(hi));
            }
        }
    }
}

/// The sizes of the window at 100 %: a quantity's height, and the client's with one quantity.
const GROUP_H: f32 = 96.0;
const CLIENT: (f32, f32) = (360.0, 183.0);

impl App {
    /// «Границі відображення». OK is off, and Enter does nothing, while a field holds no number or an upper limit is not
    /// above its lower one; Esc and the caption's ✕ cancel.
    pub(crate) fn limits_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.limits.take() else { return };
        let Some(ai) = self.doc_by_serial(st.doc) else { return };
        let (mut open, mut result) = (true, None);
        // The field Enter took the focus from.
        let mut left = None;
        let more = GROUP_H * (st.groups.len() - 1) as f32;
        crate::dialogs::dlg(ctx, tr("limits-title")).id(egui::Id::new("fv_limits")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{dp, dp_size, fit_dlg, win_button, win_button_en, win_edit_number, win_label, win_label_fit};
            let (client, _) = ui.allocate_exact_size(dp_size(CLIENT.0, CLIENT.1 + more), egui::Sense::hover());
            let line = if st.count > 1 { "limits-channels-widest" } else { "limits-channels" };
            let (shown, font) = fit_dlg(ui, &tr_args(line, &[("count", st.count.into())]), crate::dpi::dlg_x(328.0));
            ui.painter().text(dp(client, 16.0, 12.0, 0.0, 0.0).min, egui::Align2::LEFT_TOP, shown, font, crate::theme::MUTED);
            for (n, g) in st.groups.iter_mut().enumerate() {
                let y = GROUP_H * n as f32;
                let width = |t: &str, size: f32| ui.painter().layout_no_wrap(t.to_owned(), bold_id(ui.ctx(), size), crate::theme::TEXT).size().x;
                let head = crate::i18n::fit::fit_with(width, &g.heading, crate::dpi::dlg_font(12.0), crate::dpi::dlg_x(328.0));
                ui.painter().text(dp(client, 16.0, y + 38.0, 0.0, 0.0).min, egui::Align2::LEFT_TOP, head.text, bold_id(ui.ctx(), head.size), crate::theme::TEXT);
                for (row, field, label) in [(0, &mut g.upper, "limits-upper"), (1, &mut g.lower, "limits-lower")] {
                    let y = y + 60.0 + 34.0 * row as f32;
                    win_label_fit(ui, dp(client, 16.0, y + 7.0, 166.0, 14.0), &tr(label), false, true);
                    let edit = win_edit_number(ui, dp(client, 190.0, y, 130.0, 28.0), egui::Id::new(("fv_limits_field", n, row)), &mut field.text, st.fresh && n == 0 && row == 0);
                    left = left.or(edit.lost_focus().then_some(edit.id));
                    win_label(ui, dp(client, 328.0, y + 7.0, 30.0, 14.0), &g.unit, false, true);
                }
            }
            st.fresh = false;
            let valid = st.valid();
            if win_button_en(ui, dp(client, 154.0, 142.0 + more, 90.0, 28.0), &tr("btn-ok"), true, valid).clicked() {
                result = Some(true);
            }
            if win_button(ui, dp(client, 252.0, 142.0 + more, 92.0, 28.0), &tr("btn-cancel"), false).clicked() {
                result = Some(false);
            }
        });
        match result.or_else(|| self.dialog_keys(ctx)) {
            Some(true) if st.valid() => {
                let serial = self.docs[ai].serial;
                self.lane_step(serial, |d| st.apply(d));
            }
            Some(false) => {}
            refused if open => {
                if let (Some(_), Some(id)) = (refused, left) {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
                self.dlg.limits = Some(st);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Command, ValueMode};
    use crate::testkit::{self, demo_app, event};
    use eframe::egui::{Key, Modifiers, Vec2};

    struct Dialog;

    impl testkit::Frame for Dialog {
        fn ui(&mut self, app: &mut App, ctx: &egui::Context) {
            app.record_dialogs_ui(ctx);
        }

        fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
            crate::dialogs::take_dialog_tabs(ctx, raw);
        }
    }

    type Harness = testkit::Harness<Dialog>;

    const A: ChanKey = ChanKey::Analog(0);
    const B: ChanKey = ChanKey::Analog(1);
    const C: ChanKey = ChanKey::Analog(2);

    /// The demo record with its first three channels in volts and the next two in amperes, `selected` ones selected.
    fn app(selected: &[ChanKey]) -> App {
        let mut app = demo_app();
        let d = app.active_doc_mut().unwrap();
        for (i, u) in ["V", "V", "V", "A", "A"].into_iter().enumerate() {
            (d.osc.analog[i].unit, d.osc.analog[i].per_second) = (u.into(), false);
        }
        d.selection = selected.iter().copied().collect();
        app
    }

    fn open(app: &App) -> LimitsDlg {
        LimitsDlg::of(app.active_doc().unwrap()).expect("the window")
    }

    fn harness(mut app: App) -> Harness {
        app.dlg.limits = Some(open(&app));
        let mut h = Harness::of(app, Vec2::new(1200.0, 800.0), Dialog);
        h.idle(3);
        h
    }

    /// The groups as (heading, upper, lower, unit).
    fn groups(st: &LimitsDlg) -> Vec<[&str; 4]> {
        st.groups.iter().map(|g| [g.heading.as_str(), g.upper.text.as_str(), g.lower.text.as_str(), g.unit.as_str()]).collect()
    }

    fn windows(app: &App) -> Vec<Option<(f64, f64)>> {
        let d = app.active_doc().unwrap();
        (0..5).map(|i| d.shown_window(ChanKey::Analog(i))).collect()
    }

    /// The fields start from the widest range of each quantity, in one prefix; voltages stand before currents, whatever
    /// is selected first; ADC counts, no unit and other units are quantities of their own.
    #[test]
    fn a_pair_of_fields_per_quantity_from_the_widest_range() {
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language("uk"));
        let mut app = app(&[A, B, C, ChanKey::Analog(3), ChanKey::Digital(0)]);
        let d = app.active_doc_mut().unwrap();
        d.set_shown_window(A, -100.0, 100.0);
        d.set_shown_window(B, -120.0, 75_000.0);
        d.set_shown_window(C, 0.0, 70_000.0);
        d.set_shown_window(ChanKey::Analog(3), -10.0, 30.0);
        let st = open(&app);
        assert_eq!((st.count, groups(&st)), (4, vec![["Напруга", "75", "-0.12", "кВ"], ["Струм", "30", "-10", "А"]]));
        assert!(st.valid());
        let d = app.active_doc_mut().unwrap();
        d.chans[0].adc_counts = true;
        d.osc.analog[1].per_second = true;
        d.osc.analog[2].unit = String::new();
        d.osc.analog[3].unit = "Hz".into();
        let headings = |app: &App| open(app).groups.iter().map(|g| (g.heading.clone(), g.unit.clone())).collect::<Vec<_>>();
        assert_eq!(headings(&app), [("Відліки АЦП", ""), ("В/с", "кВ/с"), ("Без одиниці виміру", ""), ("Гц", "Гц")].map(|(a, b)| (a.to_owned(), b.to_owned())));
        let d = app.active_doc_mut().unwrap();
        d.selection = [ChanKey::Digital(0)].into();
        assert!(LimitsDlg::of(d).is_none());
    }

    /// The range shown is the one after the display mode's rule, and a combined lane's is the lane's.
    #[test]
    fn the_fields_hold_the_range_in_effect() {
        let mut app = app(&[A]);
        let d = app.active_doc_mut().unwrap();
        d.set_shown_window(A, -40.0, 30.0);
        d.chans[0].mode = ValueMode::Rms;
        assert_eq!(groups(&open(&app))[0][1..3], ["40", "0"]);
        let d = app.active_doc_mut().unwrap();
        d.selection = [A, B].into();
        assert!(d.combine_selected());
        d.set_shown_window(A, 0.0, 10.0);
        d.set_shown_window(B, 0.0, 50.0);
        d.selection = [A].into();
        let st = open(&app);
        assert_eq!((st.count, &groups(&st)[0][1..3]), (1, &["50", "0"][..]));
        st.apply(app.active_doc_mut().unwrap());
        assert_eq!(windows(&app)[..3], [Some((0.0, 50.0)), Some((0.0, 50.0)), None], "OK acts on the whole lane");
    }

    /// Volts and kilovolts are one quantity, a formula channel's kilovolts too: each gets the limits in its own values.
    #[test]
    fn kilovolts_and_volts_are_one_quantity() {
        let mut app = app(&[]);
        app.append_computed(&[("K".into(), "Ua/1000".into())]).unwrap();
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = "kV".into();
        let k = ChanKey::Computed(0);
        d.selection = [A, k].into();
        d.set_shown_window(A, -5.0, 5.0);
        d.set_shown_window(k, -1.0, 75.0);
        let mut st = open(&app);
        assert_eq!((st.groups.len(), st.groups[0].channels.len()), (1, 2));
        assert_eq!((st.groups[0].upper.text.as_str(), st.groups[0].prefix), ("75", ""), "the formula's own unit, without a prefix");
        st.groups[0].lower.text = "-0,5".into();
        let d = app.active_doc_mut().unwrap();
        st.apply(d);
        assert_eq!((d.shown_window(k), d.shown_window(A)), (Some((-0.5, 75.0)), Some((-500.0, 75_000.0))));
    }

    /// A comma or a dot is the decimal mark; OK is off while a field is no number or the upper is not above the lower.
    #[test]
    fn typed_numbers_and_when_ok_is_off() {
        for (text, want) in [("0,12", Some(0.12)), ("-0.12", Some(-0.12)), (" 75 ", Some(75.0)), ("−3", Some(-3.0)), ("+1e3", Some(1000.0)), (".5", Some(0.5)), ("", None), ("-", None), ("1,234.5", None), ("1 000", None), ("5 V", None), ("inf", None), ("NaN", None), ("1e999", None)] {
            assert_eq!(number(text), want, "{text:?}");
        }
        let mut st = open(&app(&[A, ChanKey::Analog(3)]));
        assert!(st.valid());
        for (hi, lo, valid) in [("2", "1", true), ("1", "1", false), ("1", "2", false), ("x", "1", false), ("1", "", false)] {
            (st.groups[1].upper.text, st.groups[1].lower.text) = (hi.into(), lo.into());
            assert_eq!(st.valid(), valid, "{hi:?} over {lo:?}");
        }
    }

    /// OK with the text untouched keeps the exact numbers behind it: the channel the fields came from is drawn as
    /// before, to the last bit, and no undo step is made for limits it already has; one field changed leaves the other.
    #[test]
    fn untouched_fields_keep_the_exact_numbers() {
        let mut app = app(&[A]);
        let own = app.active_doc().unwrap().range_in_effect(A);
        let mut h = harness(app);
        h.frame(vec![event::key(Key::Enter)]);
        assert!(h.app.dlg.limits.is_none());
        assert_eq!(windows(&h.app)[0], Some(own));
        app = h.app;
        assert_eq!(app.active_doc().unwrap().undo.len(), 1);
        let exact = (-100.0 / 3.0, 200_000.0 / 7.0);
        app.active_doc_mut().unwrap().set_shown_window(A, exact.0, exact.1);
        app.active_doc_mut().unwrap().chans[0].mode = ValueMode::Rms;
        let kept = app.active_doc().unwrap().chans[0].window;
        let mut h = harness(app);
        h.frame(vec![event::key(Key::Enter)]);
        assert_eq!((h.app.active_doc().unwrap().chans[0].window, h.app.active_doc().unwrap().undo.len()), (kept, 1), "nothing changed");
        app = h.app;
        app.active_doc_mut().unwrap().chans[0].mode = ValueMode::Instant;
        let mut st = open(&app);
        st.groups[0].upper.text = "30".into();
        st.apply(app.active_doc_mut().unwrap());
        assert_eq!(windows(&app)[0], Some((exact.0, 30_000.0)));
    }

    /// Through the window: the first field is focused with its text selected, Tab goes to the next, Enter is OK for
    /// every selected channel of the quantity, all one undo step; while the fields are wrong Enter leaves the window;
    /// Esc cancels.
    #[test]
    fn typing_the_limits_and_enter() {
        let mut a = app(&[A, B, ChanKey::Analog(3)]);
        a.active_doc_mut().unwrap().set_shown_window(ChanKey::Analog(3), -1.0, 1.0);
        let before = windows(&a);
        let mut h = harness(a);
        let typed = |h: &mut Harness, t: &str| {
            h.frame(vec![egui::Event::Text(t.into())]);
        };
        typed(&mut h, "7");
        h.frame(vec![event::key(Key::Tab)]);
        typed(&mut h, "9");
        h.idle(1);
        h.frame(vec![event::key(Key::Enter)]);
        assert!(h.app.dlg.limits.is_some(), "9 over 7: refused");
        assert_eq!(windows(&h.app), before);
        h.frame(vec![event::key_mod(Key::A, Modifiers::COMMAND)]);
        typed(&mut h, "-0,5");
        let st = h.app.dlg.limits.as_ref().unwrap();
        assert_eq!((st.groups[0].upper.text.as_str(), st.groups[0].lower.text.as_str()), ("7", "-0,5"));
        h.frame(vec![event::key(Key::Enter)]);
        assert!(h.app.dlg.limits.is_none());
        let k = from_prefix(1.0, open(&app(&[A, B])).groups[0].prefix);
        assert_eq!(windows(&h.app), [Some((-0.5 * k, 7.0 * k)), Some((-0.5 * k, 7.0 * k)), None, Some((-1.0, 1.0)), None]);
        assert_eq!(h.app.active_doc().unwrap().undo.len(), 1);
        h.app.dispatch(Command::Undo);
        assert_eq!(windows(&h.app), before);
        let mut h = harness(h.app);
        typed(&mut h, "8");
        h.frame(vec![event::key(Key::Escape)]);
        assert!(h.app.dlg.limits.is_none());
        assert_eq!(windows(&h.app), before, "Esc changes nothing");
    }
}
