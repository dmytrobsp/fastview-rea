//! The status bar's fields (design `2026-12-09-castor-layout` 3.5, #92): one field per **shown** visor, the intervals
//! between visors, the settings that hide a kind of field, and how the fields are laid out along the bar.
//!
//! * Vertical visors 1-3: «Верт. візор N: xxx ms», the time (or sample, or time of day) of the visor in the ruler unit.
//!   «Верт. інтервал: xxx ms» while two or more are shown: the first two shown, later minus earlier in the order of
//!   their numbers, as an absolute difference.
//! * Horizontal visors 1-2: «Г. візор N: xxx.xxx X», the stored value with the channel's unit; «Г. інтервал: ...» while
//!   both are shown on the same channel (the difference, SI-prefixed; in ADC mode rounded, neither prefix nor unit).
//!
//! The label is Inter, the value Roboto Mono (the painting is in `main.rs`). Every text is a key of the language files.
//! The settings: [`Hidden`] (seven kinds) is saved as `Workspace/StatusBar/HiddenFields`; the older
//! `Workspace/StatusBar/Hidden` (one command id for the six old panes, one for the extended element) is still read.

use crate::app::{App, ChanKey, Doc, TimeUnit};
use crate::i18n::tr_args;
use crate::oscgeom as g;

/// One field of the bar.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusField {
    pub kind: FieldKind,
    /// The label with its colon, as the language gives it («Верт. візор 1:»).
    pub label: String,
    /// The value with its unit, in the monospace face; empty when there is nothing to show.
    pub value: String,
}

/// The seven kinds of field, in the bar's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldKind {
    /// Vertical visor 0..3.
    V(usize),
    VInterval,
    /// Horizontal visor 0..2.
    H(usize),
    HInterval,
}

impl FieldKind {
    /// The kinds in the order of the bar and of the configuration menu.
    pub const ALL: [FieldKind; 7] = [FieldKind::V(0), FieldKind::V(1), FieldKind::V(2), FieldKind::VInterval, FieldKind::H(0), FieldKind::H(1), FieldKind::HInterval];

    /// The index in [`Hidden`].
    pub fn index(self) -> usize {
        match self {
            FieldKind::V(k) => k,
            FieldKind::VInterval => 3,
            FieldKind::H(k) => 4 + k,
            FieldKind::HInterval => 6,
        }
    }

    /// The word the settings file uses.
    fn setting_name(self) -> &'static str {
        ["v1", "v2", "v3", "vi", "h1", "h2", "hi"][self.index()]
    }

    /// The label with its colon (the field) or without (the configuration menu's row).
    pub fn label(self, menu: bool) -> String {
        let (key, n) = match (self, menu) {
            (FieldKind::V(k), false) => ("status-v-visor", Some(k)),
            (FieldKind::V(k), true) => ("status-menu-v-visor", Some(k)),
            (FieldKind::VInterval, false) => ("status-v-interval", None),
            (FieldKind::VInterval, true) => ("status-menu-v-interval", None),
            (FieldKind::H(k), false) => ("status-h-visor", Some(k)),
            (FieldKind::H(k), true) => ("status-menu-h-visor", Some(k)),
            (FieldKind::HInterval, false) => ("status-h-interval", None),
            (FieldKind::HInterval, true) => ("status-menu-h-interval", None),
        };
        match n {
            Some(k) => tr_args(key, &[("n", (k + 1).into())]),
            None => crate::i18n::tr(key),
        }
    }
}

/// Which kinds of field the user switched off, by [`FieldKind::index`].
pub type Hidden = [bool; 7];

const KEY_NEW: &str = "Workspace/StatusBar/HiddenFields";
/// The key of the older versions: a `32838` in it hid the six panes, a `32839` the extended element.
const KEY_OLD: &str = "Workspace/StatusBar/Hidden";

/// The hidden kinds as the settings file keeps them.
pub fn hidden_to_setting(h: &Hidden) -> String {
    FieldKind::ALL.iter().filter(|k| h[k.index()]).map(|k| k.setting_name()).collect::<Vec<_>>().join(" ")
}

/// The hidden kinds from the settings: the new key, else the old one (any of the six old panes hidden meant all six
/// hidden: every kind is hidden then; the extended element has no field now). `None` when neither key is there.
pub fn hidden_from_settings(get: impl Fn(&str) -> Option<String>) -> Option<Hidden> {
    if let Some(x) = get(KEY_NEW) {
        let mut h = [false; 7];
        for w in x.split_whitespace() {
            if let Some(k) = FieldKind::ALL.iter().find(|k| k.setting_name() == w) {
                h[k.index()] = true;
            }
        }
        return Some(h);
    }
    get(KEY_OLD).map(|x| [x.split_whitespace().any(|w| w == "32838"); 7])
}

/// Writes the hidden kinds as the new key and drops the old one.
pub fn write_hidden(view: &mut std::collections::HashMap<String, String>, h: &Hidden) {
    view.remove(KEY_OLD);
    view.insert(KEY_NEW.into(), hidden_to_setting(h));
}

/// Reads them back out of a settings map.
pub fn read_hidden(view: &std::collections::HashMap<String, String>) -> Option<Hidden> {
    hidden_from_settings(|k| view.get(k).cloned())
}

/// The fields, in the bar's order, of those not hidden, that fit between `left` and `right`: `(index into fields, x)`.
/// `widths[i]` is field `i`'s width, `gap` the space between two. Fields are placed in order and the first that does not
/// fit ends the row (the later ones are not shown either, so what is shown is always the beginning of the bar).
pub fn place_fields(widths: &[f32], left: f32, right: f32, gap: f32) -> Vec<(usize, f32)> {
    let mut out = Vec::new();
    let mut x = left;
    for (i, w) in widths.iter().enumerate() {
        if x + w > right {
            break;
        }
        out.push((i, x));
        x += w + gap;
    }
    out
}

/// The channel's shown unit; none for a key that names no channel.
fn unit_of(d: &Doc, ch: ChanKey) -> Option<fvb_core::units::Shown> {
    match ch {
        _ if d.shows_percent(ch) => Some(d.shown_unit_of(ch)),
        ChanKey::Analog(i) => d.osc.analog.get(i).map(|a| a.shown_unit()),
        ChanKey::Computed(j) => d.computed.get(j).map(|c| fvb_core::units::Shown::computed(&c.unit)),
        ChanKey::Digital(_) | ChanKey::Axis(_) => None,
    }
}

/// The channel and the value of horizontal visor `j`, when it is shown and placed.
fn level_of(d: &Doc, j: usize) -> Option<(ChanKey, f64)> {
    let h = &d.hviz[j];
    // A key that names no channel (stale after a change of the lists) shows no field.
    let chan = h.chan.filter(|&k| unit_of(d, k).is_some())?;
    // Infinite values show ("-1.#INF"); NaN is the never-placed sentinel.
    (h.shown && !h.value.is_nan()).then_some(())?;
    // (A level on the zero line may be what the rounding of the pointer's place leaves.)
    Some((chan, fvb_core::views::quiet(h.value, crate::lanes::level_scale(d, chan))))
}

/// In ADC mode: a value has no unit.
fn in_adc(d: &Doc, ch: ChanKey) -> bool {
    matches!(ch, ChanKey::Analog(i) if d.chans.get(i).is_some_and(|c| c.adc_counts) && !d.shows_percent(ch))
}

/// A lane without a single sample has no scale to read a value from.
fn no_scale(d: &Doc, ch: ChanKey) -> bool {
    !d.gaps_of(ch).is_empty() && !d.lane_has_values(ch)
}

/// What horizontal visor `j` reads, when it is shown and placed: the stored value as it is, the plain unit; none in ADC mode.
pub fn level_text(d: &Doc, j: usize) -> Option<String> {
    let (ch, v) = level_of(d, j)?;
    let unit = if in_adc(d, ch) { String::new() } else { unit_of(d, ch).map(|u| u.text(&crate::i18n::tr)).unwrap_or_default() };
    Some(if no_scale(d, ch) { crate::laneheader::NONE.into() } else { format!("{:>4} {unit}", fvb_core::views::fmt_g(v)) })
}

impl App {
    /// The fields of the active document (`None` with no document: the bar keeps what it last showed).
    pub fn cursor_status(&self) -> Option<Vec<StatusField>> {
        let d = self.active_doc()?;
        let mut out: Vec<StatusField> = Vec::new();
        // Relative to the trigger sample (0 for COMTRADE), the absolute mode too (the start's time of day plus it).
        let trig = d.osc.trigger_sample;
        let t0 = d.osc.time.first().copied().unwrap_or(0.0);
        let tz = d.osc.time.get(trig).copied().unwrap_or(t0);
        let t = |k: usize| d.osc.time.get(k).copied().unwrap_or(0.0) - tz;
        let start_tod = fvb_core::comtrade::time_of_day(&d.osc.stamps.start_time);
        // Whole µs; ms rounded half up.
        let us = |dt: f64| (dt * 1e6).round();
        let unit = |key: &str| crate::i18n::tr(key);
        let time = |dt: f64, k: i64, diff: bool| match d.time_unit {
            TimeUnit::Micro => format!("{} {}", us(dt) as i64, unit("status-unit-us")),
            TimeUnit::Milli => format!("{} {}", (us(dt) / 1000.0 + 0.5).floor() as i64, unit("status-unit-ms")),
            TimeUnit::Sec => format!("{dt:.3} {}", unit("status-unit-s")),
            TimeUnit::Absolute if diff => g::status_abs_diff(dt),
            TimeUnit::Absolute => g::time_of_day_text(start_tod + dt),
            TimeUnit::Samples => format!("{k}"),
        };
        // A start time with no ':' gives no time of day: the shown vertical fields keep their label only.
        let no_tod = d.time_unit == TimeUnit::Absolute && !d.osc.stamps.start_time.contains(':');
        let cursors = [d.main_cursor, d.aux_cursor, d.v3_cursor];
        let shown: Vec<usize> = (0..3).filter(|&k| d.v_shown[k]).collect();
        for &k in &shown {
            let v = if no_tod { String::new() } else { time(t(cursors[k]), cursors[k] as i64 - trig as i64 + 1, false) };
            out.push(StatusField { kind: FieldKind::V(k), label: FieldKind::V(k).label(false), value: v });
        }
        if let [a, b, ..] = shown[..] {
            let (ca, cb) = (cursors[a], cursors[b]);
            let v = if no_tod { String::new() } else { time((t(cb) - t(ca)).abs(), (cb as i64 - ca as i64).abs(), true) };
            out.push(StatusField { kind: FieldKind::VInterval, label: FieldKind::VInterval.label(false), value: v });
        }
        let (unit, hval, adc, empty) = (|ch| unit_of(d, ch), |j| level_of(d, j), |ch| in_adc(d, ch), |ch| no_scale(d, ch));
        for j in 0..2 {
            if let Some(value) = level_text(d, j) {
                out.push(StatusField { kind: FieldKind::H(j), label: FieldKind::H(j).label(false), value });
            }
        }
        // The difference, SI-prefixed; in ADC mode rounded half up with neither prefix nor unit.
        if let (Some((c1, a)), Some((c2, b))) = (hval(0), hval(1)) {
            if c1 == c2 {
                let dv = fvb_core::views::quiet((a - b).abs(), crate::lanes::level_scale(d, c1));
                let value = if empty(c1) {
                    crate::laneheader::NONE.into()
                } else if adc(c1) {
                    format!("{} ", fvb_core::views::fmt_g((dv + 0.5).floor()))
                } else {
                    let (v, u) = fvb_core::views::si_shown(dv, unit(c1).expect("hval checked it"), &crate::i18n::tr, fvb_core::views::fmt_g);
                    format!("{} {u}", fvb_core::views::fmt_g(v))
                };
                out.push(StatusField { kind: FieldKind::HInterval, label: FieldKind::HInterval.label(false), value });
            }
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Doc, HVizir};
    use crate::testkit::demo_record_app;
    use std::collections::HashMap;

    fn app() -> App {
        let mut app = demo_record_app();
        app.active_doc_mut().unwrap().time_unit = TimeUnit::Milli;
        app
    }

    fn kinds(app: &App) -> Vec<FieldKind> {
        app.cursor_status().unwrap().iter().map(|f| f.kind).collect()
    }

    /// #464: the time fields are in the active document's own unit: two documents, the second in samples.
    #[test]
    fn the_time_fields_follow_the_active_documents_own_unit() {
        let _l = crate::i18n::isolate();
        crate::i18n::set_language("en");
        let mut a = app();
        let osc = fvb_core::comtrade::parse(crate::app::DEMO_CFG, crate::app::DEMO_DAT).unwrap();
        a.add_doc(Doc::new(osc, "second".into()));
        a.docs[1].time_unit = TimeUnit::Samples;
        for d in &mut a.docs {
            (d.main_cursor, d.v_shown) = (20, [true, false, false]);
        }
        for (i, in_ms) in [(0, true), (1, false)] {
            a.active = Some(i);
            let v = a.cursor_status().unwrap().into_iter().find(|f| f.kind == FieldKind::V(0)).unwrap().value;
            assert_eq!((v.ends_with(" ms"), v.parse::<i64>().is_ok()), (in_ms, !in_ms), "document {i} active: {v}");
        }
    }

    fn show(app: &mut App, v: [bool; 3], h: [bool; 2]) {
        let d = app.active_doc_mut().unwrap();
        d.v_shown = v;
        d.hviz[0] = HVizir { shown: h[0], chan: Some(ChanKey::Analog(0)), value: 5.0 };
        d.hviz[1] = HVizir { shown: h[1], chan: Some(ChanKey::Analog(0)), value: 2005.0 };
    }

    /// A field per shown visor, an interval per kind while two or more are shown.
    #[test]
    fn which_fields_show_for_each_visor_combination() {
        let _l = crate::i18n::isolate();
        let mut a = app();
        let (v, vi, h, hi) = (FieldKind::V, FieldKind::VInterval, FieldKind::H, FieldKind::HInterval);
        show(&mut a, [false; 3], [false; 2]);
        assert_eq!(kinds(&a), vec![], "no visor shown, no field");
        show(&mut a, [true, false, false], [false; 2]);
        assert_eq!(kinds(&a), vec![v(0)]);
        show(&mut a, [false, false, true], [false; 2]);
        assert_eq!(kinds(&a), vec![v(2)], "the new third visor has its field");
        show(&mut a, [true, true, false], [false; 2]);
        assert_eq!(kinds(&a), vec![v(0), v(1), vi]);
        show(&mut a, [true, false, true], [false; 2]);
        assert_eq!(kinds(&a), vec![v(0), v(2), vi], "any two shown give the interval");
        show(&mut a, [true, true, true], [true, false]);
        assert_eq!(kinds(&a), vec![v(0), v(1), v(2), vi, h(0)]);
        show(&mut a, [false; 3], [false, true]);
        assert_eq!(kinds(&a), vec![h(1)]);
        show(&mut a, [false; 3], [true, true]);
        assert_eq!(kinds(&a), vec![h(0), h(1), hi]);
        // The horizontal interval needs both visors on one channel.
        a.active_doc_mut().unwrap().hviz[1].chan = Some(ChanKey::Analog(1));
        assert_eq!(kinds(&a), vec![h(0), h(1)]);
        assert!(App::new().cursor_status().is_none(), "no document: the bar keeps what it showed");
    }

    /// The values: relative to the trigger sample, in the ruler unit, the interval of the first two shown.
    #[test]
    fn values_and_intervals() {
        let _l = crate::i18n::isolate();
        crate::i18n::set_language("en");
        let mut a = app();
        let d = a.active_doc_mut().unwrap();
        d.osc.trigger_sample = 20;
        (d.main_cursor, d.aux_cursor, d.v3_cursor, d.v_shown) = (20, 30, 45, [true, true, true]);
        let by = |a: &App, k: FieldKind| a.cursor_status().unwrap().into_iter().find(|f| f.kind == k).unwrap();
        let f = by(&a, FieldKind::V(0));
        assert_eq!((f.label.as_str(), f.value.as_str()), ("Vert. visor 1:", "0 ms"));
        assert_eq!(by(&a, FieldKind::V(2)).label, "Vert. visor 3:");
        a.active_doc_mut().unwrap().time_unit = TimeUnit::Samples;
        assert_eq!(by(&a, FieldKind::V(0)).value, "1");
        assert_eq!(by(&a, FieldKind::V(1)).value, "11");
        assert_eq!(by(&a, FieldKind::V(2)).value, "26");
        assert_eq!(by(&a, FieldKind::VInterval).value, "10", "visor 2 and visor 1, not visor 3");
        a.active_doc_mut().unwrap().time_unit = TimeUnit::Micro;
        let (t1, t2) = (a.active_doc().unwrap().osc.time[20], a.active_doc().unwrap().osc.time[30]);
        assert_eq!(by(&a, FieldKind::VInterval).value, format!("{} µs", ((t2 - t1).abs() * 1e6).round() as i64));
        // Visor 1 hidden: the interval is between 2 and 3.
        a.active_doc_mut().unwrap().v_shown = [false, true, true];
        a.active_doc_mut().unwrap().time_unit = TimeUnit::Samples;
        assert_eq!(by(&a, FieldKind::VInterval).value, "15");
        // Ukrainian unit and label.
        crate::i18n::set_language("uk");
        a.active_doc_mut().unwrap().time_unit = TimeUnit::Milli;
        assert!(by(&a, FieldKind::V(1)).label.starts_with("Верт. візор 2"));
        assert!(by(&a, FieldKind::V(1)).value.ends_with(" мс"));
    }

    /// Horizontal values: the stored value padded to 4, the plain unit; the interval SI-prefixed; plain in ADC mode.
    #[test]
    fn horizontal_values() {
        let _l = crate::i18n::isolate();
        crate::i18n::set_language("en");
        let mut a = app();
        show(&mut a, [false; 3], [true, true]);
        let unit = a.active_doc().unwrap().osc.analog[0].shown_unit().text(&crate::i18n::tr);
        let s = a.cursor_status().unwrap();
        assert_eq!((s[0].label.as_str(), s[0].value.as_str()), ("Hor. visor 1:", format!("   5 {unit}").as_str()));
        assert_eq!(s[1].value, format!("2005 {unit}"));
        assert_eq!((s[2].label.as_str(), s[2].value.as_str()), ("Hor. interval:", format!("2 k{unit}").as_str()));
        // A difference that reads 1000 has the next prefix.
        a.active_doc_mut().unwrap().hviz[1].value = 1_004.999_9;
        assert_eq!(a.cursor_status().unwrap()[2].value, format!("1 k{unit}"));
        a.active_doc_mut().unwrap().hviz[1].value = 2005.0;
        a.active_doc_mut().unwrap().chans[0].adc_counts = true;
        let s = a.cursor_status().unwrap();
        assert_eq!((s[0].value.as_str(), s[2].value.as_str()), ("   5 ", "2000 "));
    }

    /// Absolute time: time of day, the interval within the minute; a start time with no ':' leaves the labels only.
    #[test]
    fn absolute_time() {
        let _l = crate::i18n::isolate();
        let mut a = app();
        a.active_doc_mut().unwrap().time_unit = TimeUnit::Absolute;
        let d = a.active_doc_mut().unwrap();
        d.osc.stamps.start_time = "12:59:59.500000".into();
        let dt = d.osc.time[10] - d.osc.time[0];
        (d.main_cursor, d.aux_cursor, d.v_shown) = (10, 0, [true, true, false]);
        let s = a.cursor_status().unwrap();
        assert_eq!(s[0].value, g::time_of_day_text(46_799.5 + dt));
        assert_eq!(s[1].value, "12:59:59.500");
        assert_eq!(s[2].value, g::status_abs_diff(dt));
        a.active_doc_mut().unwrap().osc.stamps.start_time = "125959".into();
        let s = a.cursor_status().unwrap();
        assert!(s.len() == 3 && s.iter().all(|f| f.value.is_empty()));
    }

    #[test]
    fn the_hidden_setting_round_trips_and_reads_the_old_key() {
        let mut view = HashMap::new();
        assert_eq!(read_hidden(&view), None);
        let h = [false, true, false, true, false, false, true];
        write_hidden(&mut view, &h);
        assert_eq!(view["Workspace/StatusBar/HiddenFields"], "v2 vi hi");
        assert_eq!(read_hidden(&view), Some(h));
        // An older settings file: `32838` for the six panes, `32839` the extended element.
        let mut old = HashMap::new();
        old.insert("Workspace/StatusBar/Hidden".to_string(), "32838 32839".to_string());
        assert_eq!(read_hidden(&old), Some([true; 7]));
        old.insert("Workspace/StatusBar/Hidden".to_string(), "32839".to_string());
        assert_eq!(read_hidden(&old), Some([false; 7]));
        old.insert("Workspace/StatusBar/Hidden".to_string(), String::new());
        assert_eq!(read_hidden(&old), Some([false; 7]));
        // Saving drops the old key; the new key wins when both are there.
        old.insert("Workspace/StatusBar/Hidden".to_string(), "32838".to_string());
        write_hidden(&mut old, &[false; 7]);
        assert!(!old.contains_key("Workspace/StatusBar/Hidden"));
        assert_eq!(read_hidden(&old), Some([false; 7]));
        // An unknown word is ignored.
        old.insert("Workspace/StatusBar/HiddenFields".to_string(), "h1 zz".to_string());
        assert_eq!(read_hidden(&old), Some([false, false, false, false, true, false, false]));
    }

    #[test]
    fn fields_are_placed_in_order_until_one_does_not_fit() {
        let w = [100.0, 80.0, 120.0];
        assert_eq!(place_fields(&w, 10.0, 1000.0, 20.0), vec![(0, 10.0), (1, 130.0), (2, 230.0)]);
        assert_eq!(place_fields(&w, 10.0, 350.0, 20.0).len(), 3, "ends exactly at the edge");
        assert_eq!(place_fields(&w, 10.0, 349.0, 20.0).len(), 2);
        assert_eq!(place_fields(&w, 10.0, 100.0, 20.0), vec![], "not even the first fits");
    }
}
