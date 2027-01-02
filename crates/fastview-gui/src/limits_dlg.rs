//! «Границі відображення» (#533): the upper and the lower limit of the selected channels, a pair of fields per quantity
//! among them. The fields start from the greatest upper and the smallest lower end of the ranges its channels are drawn in,
//! so that OK alone cuts none of them; OK draws every selected channel of the quantity in the limits given, as one undo
//! step.

use crate::app::{App, ChanKey, Doc};
use crate::i18n::tr;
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
    /// The scale ([`Doc::quantity_scale`]) of the unit beside the fields.
    scale: f64,
    upper: Field,
    lower: Field,
    /// One of its channels shows a harmonic that is still being worked out: its range, and the fields with it, come later.
    waits: bool,
}

/// A limit in the values of a channel of the scale `scale` ([`Doc::quantity_scale`]).
#[derive(Debug, Clone, Copy)]
struct Limit {
    v: f64,
    scale: f64,
}

impl Limit {
    /// In the values of a channel of another scale; the same number for one of its own: nothing is rounded.
    fn at(self, scale: f64) -> f64 {
        if scale == self.scale { self.v } else { self.v * self.scale / scale }
    }
}

/// A field: its text, and the limit it was filled from, which stands while the text is as it was.
#[derive(Debug, Clone)]
struct Field {
    text: String,
    filled: (String, Limit),
}

impl Field {
    /// Shown in a unit of the scale `scale` with the prefix `prefix`.
    fn of(limit: Limit, scale: f64, prefix: &str) -> Field {
        let v = limit.at(scale);
        let text = if v.is_finite() { fmt_g(to_prefix(v, prefix)) } else { String::new() };
        Field { text: text.clone(), filled: (text, limit) }
    }

    fn value(&self, scale: f64, prefix: &str) -> Option<Limit> {
        if self.text == self.filled.0 && self.filled.1.v.is_finite() {
            return Some(self.filled.1);
        }
        number(&self.text).map(|v| Limit { v: from_prefix(v, prefix), scale }).filter(|l| l.v.is_finite())
    }
}

/// A typed number: a comma or a dot is the decimal mark, nothing groups the digits; `None` for anything else.
fn number(text: &str) -> Option<f64> {
    let t = text.trim().replace(',', ".").replace('−', "-");
    let known = t.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'));
    known.then(|| t.parse::<f64>().ok()).flatten().filter(|v| v.is_finite())
}

impl Group {
    /// Whether nothing has been typed into the fields.
    fn untouched(&self) -> bool {
        [&self.upper, &self.lower].iter().all(|f| f.text == f.filled.0)
    }

    /// The limits given; `None` while one is no number or the upper is not above the lower.
    fn range(&self) -> Option<(Limit, Limit)> {
        let [lo, hi] = [&self.lower, &self.upper].map(|f| f.value(self.scale, self.prefix));
        lo.zip(hi).filter(|(lo, hi)| lo.at(self.scale) < hi.at(self.scale))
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
        let groups = found.into_iter().map(|(q, channels)| {
            // The end that lies farthest `out` (1 up, -1 down), and its channel; an infinite one only when there is no other.
            // A channel without a value has none to count, while there is another.
            let mut with: Vec<ChanKey> = channels.iter().copied().filter(|&k| doc.lane_has_values(k)).collect();
            if with.is_empty() {
                with.clone_from(&channels);
            }
            // (A lane in limits has its range already.)
            let waits = channels.iter().map(|&k| doc.with_groups(&[k])).any(|lane| !doc.limited(&lane) && lane.iter().any(|&k| doc.values_of(k).working()));
            let range = |k: ChanKey| if waits { (f64::NAN, f64::NAN) } else { doc.range_in_effect(k) };
            let ranges: Vec<(ChanKey, f64, (f64, f64))> = with.iter().map(|&k| (k, doc.quantity_scale(k), range(k))).collect();
            let farthest = |out: f64| {
                let ends = ranges.iter().map(|&(k, scale, (lo, hi))| (k, Limit { v: if out > 0.0 { hi } else { lo }, scale }));
                let far = |l: Limit| if l.v.is_finite() { out * l.at(1.0) } else { f64::NEG_INFINITY };
                ends.reduce(|a, b| if far(b.1) > far(a.1) { b } else { a }).expect("a channel")
            };
            let (upper, lower) = (farthest(1.0), farthest(-1.0));
            // The unit is that of the channel whose end is the larger number.
            let size = |l: Limit| if l.v.is_finite() { l.at(1.0).abs() } else { -1.0 };
            let from = if size(lower.1) > size(upper.1) { lower.0 } else { upper.0 };
            let (scale, unit) = (doc.quantity_scale(from), doc.shown_unit_of(from));
            let (lo, hi) = (lower.1.at(scale), upper.1.at(scale));
            let prefix = if si_unit(&unit.canon) && lo.is_finite() && hi.is_finite() { si_prefix(lo, hi) } else { "" };
            let text = if q == Quantity::None { String::new() } else { format!("{}{}", prefix_text(prefix, &tr), unit.text(&tr)) };
            Group { heading: heading(&q), unit: text, prefix, channels, scale, upper: Field::of(upper.1, scale, prefix), lower: Field::of(lower.1, scale, prefix), waits }
        });
        let groups: Vec<Group> = groups.collect();
        (!groups.is_empty()).then_some(LimitsDlg { doc: doc.serial, groups, fresh: true })
    }

    /// Takes the ranges that were still being worked out, now that they may be there; fields typed into stay.
    fn catch_up(&mut self, doc: &Doc) {
        if !self.groups.iter().any(|g| g.waits) {
            return;
        }
        let Some(now) = LimitsDlg::of(doc).filter(|now| now.groups.len() == self.groups.len()) else { return };
        for (g, now) in self.groups.iter_mut().zip(now.groups) {
            if g.waits && !now.waits && g.channels == now.channels {
                if g.untouched() {
                    *g = now;
                } else {
                    g.waits = false;
                }
            }
        }
    }

    /// Whether every field holds a number and every upper limit is above its lower one.
    fn valid(&self) -> bool {
        self.groups.iter().all(|g| g.range().is_some())
    }

    /// Draws every channel, with its combined lane, in the limits given.
    pub(crate) fn apply(&self, doc: &mut Doc) {
        let all: Vec<ChanKey> = self.groups.iter().flat_map(|g| doc.with_groups(&g.channels)).collect();
        doc.settle_formula_limits(&all);
        for g in &self.groups {
            let Some((lo, hi)) = g.range() else { continue };
            for k in doc.with_groups(&g.channels) {
                let scale = doc.quantity_scale(k);
                doc.set_shown_window(k, lo.at(scale), hi.at(scale));
            }
        }
    }
}

/// The sizes of the window at 100 %: a quantity's height, and the client's with one quantity.
const GROUP_H: f32 = 96.0;
const CLIENT: (f32, f32) = (360.0, 157.0);

impl App {
    /// «Границі відображення». OK is off, and Enter does nothing, while a field holds no number or an upper limit is not
    /// above its lower one; Esc and the caption's ✕ cancel.
    pub(crate) fn limits_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.limits.take() else { return };
        let Some(ai) = self.doc_by_serial(st.doc) else { return };
        st.catch_up(&self.docs[ai]);
        let (mut open, mut result) = (true, None);
        // The field Enter took the focus from.
        let mut left = None;
        let more = GROUP_H * (st.groups.len() - 1) as f32;
        crate::dialogs::dlg(ctx, tr("limits-title")).id(egui::Id::new("fv_limits")).margin(0.0).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            use crate::dialogs::{dp, dp_size, win_button, win_button_en, win_edit_number, win_label, win_label_fit};
            let (client, _) = ui.allocate_exact_size(dp_size(CLIENT.0, CLIENT.1 + more), egui::Sense::hover());
            for (n, g) in st.groups.iter_mut().enumerate() {
                let y = GROUP_H * n as f32;
                let width = |t: &str, size: f32| ui.painter().layout_no_wrap(t.to_owned(), bold_id(ui.ctx(), size), crate::theme::TEXT).size().x;
                let head = crate::i18n::fit::fit_with(width, &g.heading, crate::dpi::dlg_font(12.0), crate::dpi::dlg_x(328.0));
                ui.painter().text(dp(client, 16.0, y + 12.0, 0.0, 0.0).min, egui::Align2::LEFT_TOP, head.text, bold_id(ui.ctx(), head.size), crate::theme::TEXT);
                for (row, field, label) in [(0, &mut g.upper, "limits-upper"), (1, &mut g.lower, "limits-lower")] {
                    let y = y + 34.0 + 34.0 * row as f32;
                    win_label_fit(ui, dp(client, 16.0, y + 7.0, 166.0, 14.0), &tr(label), false, true);
                    let edit = win_edit_number(ui, dp(client, 190.0, y, 130.0, 28.0), egui::Id::new(("fv_limits_field", n, row)), &mut field.text, st.fresh && n == 0 && row == 0);
                    left = left.or(edit.lost_focus().then_some(edit.id));
                    win_label(ui, dp(client, 328.0, y + 7.0, 30.0, 14.0), &g.unit, false, true);
                }
            }
            st.fresh = false;
            let valid = st.valid();
            if win_button_en(ui, dp(client, 154.0, 116.0 + more, 90.0, 28.0), &tr("btn-ok"), true, valid).clicked() {
                result = Some(true);
            }
            if win_button(ui, dp(client, 252.0, 116.0 + more, 92.0, 28.0), &tr("btn-cancel"), false).clicked() {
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

    /// The fields start from the greatest upper and the smallest lower end of each quantity's ranges, in one prefix; voltages
    /// stand before currents, whatever is selected first; ADC counts, no unit and other units are quantities of their own.
    #[test]
    fn a_pair_of_fields_per_quantity_over_all_its_channels() {
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language("uk"));
        let mut app = app(&[A, B, C, ChanKey::Analog(3), ChanKey::Digital(0)]);
        let d = app.active_doc_mut().unwrap();
        d.set_shown_window(A, -3000.0, 100.0);
        d.set_shown_window(B, -120.0, 75_000.0);
        d.set_shown_window(C, 0.0, 70_000.0);
        d.set_shown_window(ChanKey::Analog(3), -10.0, 30.0);
        let st = open(&app);
        assert_eq!(groups(&st), [["Напруга", "75", "-3", "кВ"], ["Струм", "30", "-10", "А"]]);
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
        assert_eq!(groups(&st)[0][1..3], ["50", "0"]);
        st.apply(app.active_doc_mut().unwrap());
        assert_eq!(windows(&app)[..3], [Some((0.0, 50.0)), Some((0.0, 50.0)), None], "OK acts on the whole lane");
    }

    /// Opened while a harmonic is still being worked out the window has no numbers, and OK is off; it takes the range when that
    /// comes, and leaves what has been typed meanwhile.
    #[test]
    fn the_fields_wait_for_a_harmonic() {
        use fvb_core::harmonic::{Harm, Norm};
        let _lang = crate::i18n::isolate();
        for typed in [false, true] {
            let mut app = app(&[A, ChanKey::Analog(3)]);
            let _later = crate::app::Harmonics::test_all_later();
            app.dispatch(Command::SetValueMode(ValueMode::Harmonic(Harm { n: 1, periods: 2, norm: Norm::Absolute })));
            let mut h = harness(app);
            let texts = |h: &Harness| groups(h.app.dlg.limits.as_ref().expect("open")).iter().map(|g| [g[1].to_string(), g[2].to_string()]).collect::<Vec<_>>();
            assert_eq!(texts(&h), vec![[String::new(), String::new()]; 2]);
            assert!(!h.app.dlg.limits.as_ref().unwrap().valid());
            if typed {
                h.app.dlg.limits.as_mut().unwrap().groups[0].upper.text = "7".into();
            }
            h.app.active_doc().unwrap().finish_harmonics();
            h.idle(2);
            let want: Vec<[String; 2]> = groups(&open(&h.app)).iter().map(|g| [g[1].to_string(), g[2].to_string()]).collect();
            assert!(want.iter().all(|w| w[0].parse::<f64>().unwrap() > 0.0), "{want:?}");
            assert_eq!(texts(&h), [if typed { ["7".into(), String::new()] } else { want[0].clone() }, want[1].clone()], "typed {typed}");
        }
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

    /// The two ends from two channels, of volts and of a formula's kilovolts: the unit is that of the channel with the larger
    /// end. OK with the fields as they are gives every channel exactly these ends, not the rounded numbers of the texts, so that
    /// nothing of any of them is cut; with one field changed the other is still exact.
    #[test]
    fn the_ends_of_two_channels_are_kept_exactly() {
        let _lang = crate::i18n::isolate();
        assert!(crate::i18n::set_language("uk"));
        let k = ChanKey::Computed(0);
        // (Ua, the formula, the fields, whether the kilovolts give the unit)
        let (long, short) = (200_000.0 / 7.0, -100.0 / 3.0);
        for (own, formula, fields) in [
            ((-1.0, long), (short, 1.0), ["28.5714", "-33.3333", "кВ"]),
            ((long * -2.0, 1.0), (-1.0, -short), ["33.3333", "-57.1429", "кВ"]),
            ((short, 5.0), (0.0, 0.01), ["10", "-33.3333", "В"]),
        ] {
            for typed in [false, true] {
                let mut app = app(&[]);
                app.append_computed(&[("K".into(), "Ub/1000".into())]).unwrap();
                let d = app.active_doc_mut().unwrap();
                d.computed[0].unit = "kV".into();
                d.set_shown_window(A, own.0, own.1);
                d.set_shown_window(k, formula.0, formula.1);
                d.selection = [A, k].into();
                let what = format!("{own:?} {formula:?}, typed {typed}");
                let mut st = open(&app);
                assert_eq!(groups(&st), [["Напруга", fields[0], fields[1], fields[2]]], "{what}");
                let (lo, hi) = (own.0.min(formula.0 * 1000.0), own.1.max(formula.1 * 1000.0));
                if typed {
                    st.groups[0].upper.text = "1000".into();
                }
                let d = app.active_doc_mut().unwrap();
                st.apply(d);
                let (a, f) = (d.shown_window(A).unwrap(), d.shown_window(k).unwrap());
                let near = |x: f64, y: f64| (x - y).abs() <= 1e-14 * y.abs();
                assert!(near(a.0, lo) && near(f.0, lo / 1000.0), "{what}: {a:?} {f:?}");
                if !typed {
                    assert!(near(a.1, hi) && near(f.1, hi / 1000.0), "{what}: {a:?} {f:?}");
                    // The channel an end came from has it to the last bit.
                    assert!(if lo == own.0 { a.0 == own.0 } else { f.0 == formula.0 }, "{what}");
                    assert!(if hi == own.1 { a.1 == own.1 } else { f.1 == formula.1 }, "{what}");
                }
            }
        }
    }

    /// Without limits of their own the fields hold the greatest and the smallest value of all the selected channels, primary
    /// and secondary ones as they are shown, and OK shows every value of each.
    #[test]
    fn the_fields_hold_the_extremes_of_the_values() {
        let mut app = app(&[A, B, C]);
        let d = app.active_doc_mut().unwrap();
        for (i, (from, to)) in [(-3.0, 10.0), (-700.0, 2.0), (5.0, 9.0)].into_iter().enumerate() {
            let n = d.osc.analog[i].samples.len();
            d.osc.analog[i].samples = (0..n).map(|k| from + (to - from) * k as f64 / (n - 1) as f64).collect();
            (d.osc.analog[i].primary, d.osc.analog[i].secondary, d.osc.analog[i].is_primary) = (110.0, 1.0, false);
        }
        d.chans[0].primary = true;
        d.recompute_signals();
        let ranges = [A, B, C].map(|k| d.range_in_effect(k));
        assert_eq!(ranges.map(|r| (r.0.round(), r.1.round())), [(-330.0, 1100.0), (-700.0, 2.0), (5.0, 9.0)]);
        let st = open(&app);
        assert_eq!((from_prefix(number(&st.groups[0].upper.text).unwrap(), st.groups[0].prefix), from_prefix(number(&st.groups[0].lower.text).unwrap(), st.groups[0].prefix)), (1100.0, -700.0));
        let d = app.active_doc_mut().unwrap();
        st.apply(d);
        for (k, (lo, hi)) in [A, B, C].into_iter().zip(ranges) {
            let now = d.shown_window(k).unwrap();
            assert!(now.0 <= lo + 1e-12 * lo.abs() && now.1 >= hi - 1e-12 * hi.abs(), "{k:?}: {now:?} for {lo} to {hi}");
        }
    }

    /// An infinite end (a ratio of zero) counts only when no channel has a finite one.
    #[test]
    fn an_infinite_end_gives_way_to_a_finite_one() {
        let mut app = app(&[A, B]);
        let set = |app: &mut App, i: usize, v: [f64; 2]| {
            let d = app.active_doc_mut().unwrap();
            let n = d.osc.sample_count();
            d.shown.resize(d.osc.analog.len(), None);
            d.shown[i] = Some((0..n).map(|k| v[k % 2]).collect());
            d.series_gen += 1;
        };
        let (inf, texts) = (f64::INFINITY, |app: &App| groups(&open(app))[0].map(str::to_owned)[1..3].to_vec());
        set(&mut app, 0, [-inf, inf]);
        set(&mut app, 1, [-20.0, 30.0]);
        assert_eq!(texts(&app), ["30", "-20"]);
        set(&mut app, 0, [-50.0, inf]);
        assert_eq!(texts(&app), ["30", "-50"], "its finite values count");
        set(&mut app, 0, [-inf, inf]);
        set(&mut app, 1, [-inf, inf]);
        assert_eq!(texts(&app), ["", ""], "nothing to start from");
        assert!(!open(&app).valid());
    }

    /// A channel without a single value (every sample missing, 0 / 0) is drawn on a flat 0, which is no value of it: it is passed
    /// over while another selected one has values, also a formula over it; alone it is as ever. A channel that is 0 counts.
    #[test]
    fn a_channel_without_a_value_is_passed_over() {
        let mut app = app(&[A, B]);
        app.append_computed(&[("K".into(), "Ua*2".into())]).unwrap();
        let k = ChanKey::Computed(0);
        let d = app.active_doc_mut().unwrap();
        d.computed[0].unit = "V".into();
        let n = d.osc.sample_count();
        d.computed[0].set_values(vec![f64::NAN; n].into(), None);
        d.shown.resize(d.osc.analog.len(), None);
        d.shown[0] = Some(vec![f64::NAN; n].into());
        d.shown[1] = Some((0..n).map(|k| 49.0 + (k % 3) as f64).collect());
        d.series_gen += 1;
        let texts = |app: &mut App, sel: &[ChanKey]| {
            app.active_doc_mut().unwrap().selection = sel.iter().copied().collect();
            groups(&open(app))[0].map(str::to_owned)[1..3].to_vec()
        };
        assert_eq!(texts(&mut app, &[A, B, k]), ["51", "49"]);
        assert_eq!(texts(&mut app, &[A, k]), ["0", "0"], "none has a value");
        let d = app.active_doc_mut().unwrap();
        d.shown[0] = Some(vec![0.0; n].into());
        d.series_gen += 1;
        assert_eq!(texts(&mut app, &[A, B, k]), ["51", "0"], "zeros are values");
        app.active_doc_mut().unwrap().osc.analog[0].missing = vec![true; n].into();
        assert_eq!(texts(&mut app, &[A, B, k]), ["51", "49"], "but not of samples that are all missing");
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
