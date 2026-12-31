//! What every Save As of the tests is held to: a channel has the values in the file, in the tab and in the record opened
//! again that it was shown with before the save. Called by [`super::App::save_doc_as`] itself, so no test can leave it out.

use super::complex::ComplexAs;
use super::new_record::NewRecord;
use crate::app::{ChanKey, Doc};
use fvb_core::comtrade::AnalogChannel;
use fvb_core::units;
use std::path::Path;

/// A channel before the save: its name, whether it is a computed one, its values in the unit without a prefix.
struct Was {
    name: String,
    computed: bool,
    at: usize,
    values: Vec<f64>,
    /// Of a channel of the record that no merge has resampled: its `a`, `b` and unit in the file, which stay.
    scale: Option<(f64, f64, String)>,
    /// Of a computed channel in ohms.
    ohms: Option<Ohms>,
}

/// What an impedance may lack in the file: its magnitude at each sample, and the limit of the file ([`Doc::kept_curve`]).
#[derive(Clone)]
struct Ohms {
    levels: Vec<f64>,
    limit: f64,
    /// It is one of the two parts.
    part: bool,
    /// It has been pasted: its own scale may hold what is beyond the limit.
    foreign: bool,
    period: usize,
}

impl Ohms {
    /// Whether the value `v` at sample `k` is beyond the limit.
    fn beyond(&self, k: usize, v: f64) -> bool {
        self.levels.get(k).is_some_and(|z| *z > self.limit) || v.abs() > self.limit
    }

    /// What stands for the value `v` at sample `k` in a file that cannot mark a missing one.
    fn instead(&self, k: usize, v: f64) -> f64 {
        if self.part { v * (self.limit / self.levels[k]).min(1.0) } else { v.clamp(-self.limit, self.limit) }
    }

    /// The least and the largest value of each window of a period in which it is steady, with the window's first sample.
    fn steady(&self) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
        let ends = |w: &[f64]| w.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &v| if v.is_finite() { (a.min(v), b.max(v)) } else { (0.0, 0.0) });
        self.levels.windows(self.period).enumerate().map(move |(k, w)| (k, ends(w))).filter(|(_, (a, b))| *a > 0.0 && *b <= 1.2 * a).map(|(k, (a, b))| (k, a, b))
    }

    /// The smallest level that lasts a period.
    fn smallest(&self) -> Option<f64> {
        self.steady().map(|s| s.1).min_by(f64::total_cmp)
    }

    /// Which samples have to be in any file, whatever the program finds the limit to be: those of a level under 100 Ohm that
    /// is steady for a period.
    fn needed(&self) -> Vec<bool> {
        let mut all = vec![false; self.levels.len()];
        self.steady().filter(|s| s.2 < 100.0).for_each(|(k, _, _)| all[k..k + self.period].fill(true));
        all
    }
}

/// The analog channels of a document and its computed ones, before it is saved as `new`.
pub(super) struct Shown {
    was: Vec<Was>,
    /// The samples that a merge has added to the record's own.
    added: Vec<bool>,
}

impl Shown {
    pub fn of(d: &Doc, new: &NewRecord, complex: ComplexAs) -> Shown {
        let whole = |c: &AnalogChannel| c.samples.iter().enumerate().map(|(k, v)| if c.is_missing(k) { f64::NAN } else { *v }).collect();
        let mut was: Vec<Was> = d.osc.analog.iter().enumerate().map(|(at, c)| Was {
                name: c.id.clone(),
                computed: false,
                at,
                values: whole(c),
                scale: (!d.rec_diff.resampled && !d.chans[at].foreign).then(|| (c.a, c.b, c.raw_unit.clone())),
                ohms: (d.chans[at].foreign && c.unit == "Ohm").then(|| {
                    let values: Vec<f64> = whole(c);
                    let limit = fvb_core::comtrade::ohm_curve(&d.osc, &values, None, 1.0, d.period_of(at)).1;
                    Ohms { levels: values.iter().map(|v| v.abs()).collect(), limit: limit.map_or(f64::INFINITY, |l| l.ohms), part: false, foreign: true, period: d.period_of(at) }
                }),
            })
            .collect();
        let complex_ones = d.complex_formulas();
        let two = if complex == ComplexAs::Two { complex_ones.clone() } else { Vec::new() };
        for (j, c) in d.computed.iter().enumerate() {
            let ChanKey::Analog(at) = new.key(ChanKey::Computed(j)) else { continue };
            let k = units::normalize(c.unit.trim()).mult;
            let part = two.contains(&j);
            let limit = if part { d.kept_parts(j).1 } else { d.kept_curve(j, complex_ones.contains(&j)).1 };
            let levels: Vec<f64> = match c.raw_phasors.as_ref().filter(|_| complex_ones.contains(&j)) {
                Some(z) => z.iter().map(|z| z.norm() * k).collect(),
                None => c.raw.iter().map(|v| (v * k).abs()).collect(),
            };
            let ohms = super::new_record::is_ohm(&c.unit).then(|| Ohms { levels, limit: limit.map_or(f64::INFINITY, |l| l.ohms), part, foreign: false, period: d.computed_period(j) });
            let one = |name: String, at, values: Vec<f64>| Was { name, computed: true, at, values: values.into_iter().map(|v| v * k).collect(), scale: None, ohms: ohms.clone() };
            if part {
                let z = c.raw_phasors.as_deref().unwrap();
                was.push(one(format!("{}, the real part", c.name), at, z.iter().map(|z| z.re).collect()));
                was.push(one(format!("{}, the imaginary part", c.name), at + 1, z.iter().map(|z| z.im).collect()));
            } else {
                was.push(one(c.name.clone(), at, c.raw.clone()));
            }
        }
        // What a channel lacks at the end is missing.
        was.iter_mut().for_each(|w| w.values.resize(d.osc.time.len(), f64::NAN));
        let own = |t: f64| d.own_grid.as_ref().is_none_or(|g| g.time.iter().any(|x| (x + g.shift - t).abs() < 1e-9));
        Shown { was, added: d.osc.time.iter().map(|&t| !own(t)).collect() }
    }

    /// They are the channels of `tab` and of the file `target` within half a step of the file; a channel that no merge has
    /// resampled has the very scale and samples it had. One thing may differ: such a channel holds the nearest value that its
    /// scale can say in the time added to it, where that is not 0. An impedance beyond the limit of the file is no data there, and
    /// a step of it is small against its smallest level.
    pub fn check(&self, tab: &Doc, target: &Path) {
        let file = crate::app::open_file(target, tab.read_enc, None).unwrap_or_else(|e| panic!("{e}"));
        let float = file.osc.format.trim().eq_ignore_ascii_case("FLOAT32");
        for (what, d) in [("the tab", tab), ("the file", &*file)] {
            for w in &self.was {
                let c = &d.osc.analog[w.at];
                assert_eq!(c.samples.len(), w.values.len(), "{} in {what}", w.name);
                if let Some(scale) = &w.scale {
                    assert_eq!(&(c.a, c.b, c.raw_unit.clone()), scale, "{} in {what}", w.name);
                }
                let marks = d.osc.rev_year >= 1999;
                if let Some(s) = w.ohms.as_ref().filter(|_| !float && !d.osc.format.eq_ignore_ascii_case("BINARY32")).and_then(Ohms::smallest) {
                    assert!(c.step() <= (0.11 * s).max(0.05) || !c.samples.iter().any(|x| *x != c.samples[0]), "{} in {what}: a step is {} for {s}", w.name, c.step());
                }
                let needed = w.ohms.as_ref().map(Ohms::needed).unwrap_or_default();
                for (k, (&x, &v)) in c.samples.iter().zip(&w.values).enumerate() {
                    let missing = c.is_missing(k);
                    // (The curve of a quotient has its poles there too.)
                    if needed.get(k) == Some(&true) && v.abs() < 100.0 {
                        assert!(!missing && (x - v).abs() <= c.step().abs() * 0.5 + 1e-6 * v.abs(), "{} in {what} at {k}: {x} for {v} of a steady level", w.name);
                    }
                    let as_it_is = |o: &Ohms| o.foreign && !missing && (x - v).abs() <= c.step().abs() * 0.5 + 1e-6 * v.abs();
                    let ohms = w.ohms.as_ref().filter(|o| v.is_finite() && o.beyond(k, v) && !as_it_is(o));
                    if ohms.is_some() && marks {
                        assert!(missing, "{} in {what} at {k}: {x} for {v}, beyond the limit", w.name);
                        continue;
                    }
                    let v = ohms.map_or(v, |o| o.instead(k, v));
                    if !v.is_finite() {
                        if w.ohms.is_some() && !marks && w.values[..k].iter().any(|v| v.is_finite()) {
                            continue;
                        }
                        assert!(missing || x == 0.0, "{} in {what} at {k}: {x} for none", w.name);
                        continue;
                    }
                    if w.scale.is_some() {
                        if self.added[k] && v == 0.0 && is_nearest(&d.osc.format, c, x) {
                            continue;
                        }
                        if !self.added[k] {
                            assert!(!missing && x == v, "{} in {what} at {k}: {x} for {v}", w.name);
                            continue;
                        }
                    }
                    let off = if float { 1e-7 * v.abs() } else { c.step().abs() * 0.5 + 1e-9 * v.abs() };
                    assert!(!missing && (x - v).abs() <= off * (1.0 + 1e-6) + 1e-12, "{} ({}) in {what} at {k}: {x} for {v}, a step is {}", w.name, if w.computed { "computed" } else { "own" }, c.step());
                }
            }
        }
    }
}

/// Whether 0 is outside the numbers of the data-file type `format` on the scale of `c`, and `x` the end it is beyond.
fn is_nearest(format: &str, c: &AnalogChannel, x: f64) -> bool {
    let most = match format.trim().to_ascii_uppercase().as_str() {
        "BINARY" => f64::from(i16::MAX),
        "BINARY32" => f64::from(i32::MAX),
        "ASCII" => 99_998.0,
        _ => return false,
    };
    let (zero, x) = (c.number(0.0), c.number(x));
    // (Without a marker for missing samples the lowest number is one more.)
    zero.abs() > most && zero.signum() == x.signum() && (x.abs() - most).abs() < 1.5
}
