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
        if self.levels.get(k).is_some_and(|z| *z > self.limit) { self.limit.copysign(v) } else { v.clamp(-self.limit, self.limit) }
    }

    /// The least and the largest value of each window of a period in which it is steady, with the window's first sample.
    fn steady(&self) -> impl Iterator<Item = (usize, f64, f64)> + '_ {
        let ends = |w: &[f64]| w.iter().fold((f64::INFINITY, 0.0f64), |(a, b), &v| if v.is_finite() { (a.min(v), b.max(v)) } else { (0.0, 0.0) });
        self.levels.windows(self.period).enumerate().map(move |(k, w)| (k, ends(w))).filter(|(_, (a, b))| *a > 1e-12 && *b <= 1.2 * a).map(|(k, (a, b))| (k, a, b))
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
    /// The record with the header of its file, without its analog channels.
    record: fvb_core::Oscillogram,
    /// Its start and trigger as seconds.
    moments: [Option<f64>; 2],
}

/// Whether a file of `d`'s type can have every number of the channel `c`, told apart from the program's own answer.
fn holds(d: &Doc, c: &AnalogChannel, from: fvb_core::comtrade::DataFormat) -> bool {
    use fvb_core::comtrade::DataFormat as F;
    let t = d.osc.file_type();
    let numbers = || c.samples.iter().enumerate().filter(|(k, _)| !c.is_missing(*k)).map(|(_, v)| c.number(*v));
    let near = |x: f64| if c.offset() == 0.0 { 1e-15 * x.abs() } else { 1e-9 + 1e-13 * (x.abs() + (c.offset() / c.step()).abs()) };
    let whole = |x: f64| (x - x.round()).abs() <= near(x);
    let most = match t.data {
        F::Float32 => return true,
        // (Another type's numbers have five digits there.)
        F::Ascii if t.rev < 2013 && c.decimals && from != F::Ascii && numbers().any(|x| x.round().abs() > 99_999.0) => return false,
        F::Ascii if t.rev == 2013 || c.decimals => return !numbers().any(|x| t.rev > 1991 && x.round() == 99_999.0 && whole(x)),
        F::Ascii if from == F::Ascii => f64::INFINITY,
        F::Ascii => 99_999.0,
        F::Int16 => 32_767.0,
        F::Int32 => 2_147_483_647.0,
    };
    let least = if t.rev > 1991 || t.data == F::Ascii { -most } else { -most - 1.0 };
    c.step() == 0.0 || numbers().all(|x| whole(x) && (least..=most).contains(&x.round()) && !(t.data == F::Ascii && t.rev > 1991 && x.round() == 99_999.0))
}

impl Shown {
    /// `converted`: `d` has the header of another file type than the record had (that one), `new` is made for it.
    pub fn of(d: &Doc, new: &NewRecord, complex: ComplexAs, converted: Option<fvb_core::comtrade::FileType>) -> Shown {
        let marks = d.osc.file_type().rev > 1991;
        let whole = |c: &AnalogChannel| c.samples.iter().enumerate().map(|(k, v)| if c.is_missing(k) { f64::NAN } else { *v }).collect();
        let mut was: Vec<Was> = d.osc.analog.iter().enumerate().map(|(at, c)| {
                let ohm = c.unit == "Ohm" && !c.per_second;
                // Without a mark an R / X pair lacks a value where one of the two does.
                let other = d.other_part(at).filter(|_| !marks && converted.is_some()).map(|(j, _)| &d.osc.analog[j]);
                let both = AnalogChannel { samples: c.samples.clone(), missing: (0..c.samples.len()).map(|k| c.is_missing(k) || other.is_some_and(|o| o.is_missing(k))).collect(), angle: c.angle.clone(), ..c.header() };
                let c = if other.is_some() { &both } else { c };
                let unmarked = !marks && c.missing.contains(&true);
                let stood = converted.filter(|from| ohm && marks && from.rev < 1999).and_then(|_| super::complex::limit_of(&d.set.tree, &d.file_keys(), at));
                let kept = if let Some(from) = converted { holds(d, c, from.data) && !(ohm && unmarked) } else { !d.rec_diff.resampled && !d.chans[at].foreign };
                Was {
                    name: c.id.clone(),
                    computed: false,
                    at,
                    // (Without a mark a sample that is missing is the one before it; what stood for one in such a file is
                    // none again.)
                    values: match stood {
                        Some(l) => c.samples.iter().map(|v| if v.abs() >= l - c.step().abs() { f64::NAN } else { *v }).collect(),
                        None if unmarked && !ohm => c.samples.to_vec(),
                        None => whole(c),
                    },
                    scale: kept.then(|| (c.a, c.b, c.raw_unit.clone())),
                    ohms: (ohm && (d.chans[at].foreign || converted.is_some() && !kept)).then(|| {
                        // (What stood for no value is none for the limit either.)
                        let values: Vec<f64> = match stood {
                            Some(l) => c.samples.iter().map(|v| if v.abs() >= l - c.step().abs() { f64::NAN } else { *v }).collect(),
                            None => whole(c),
                        };
                        let pair = d.other_part(at).filter(|_| converted.is_some()).map(|(j, _)| {
                            let z = values.iter().zip(whole(&d.osc.analog[j])).map(|(a, b): (&f64, f64)| num_complex::Complex64::new(*a, b));
                            z.map(|z| if z.is_finite() { z } else { num_complex::Complex64::new(f64::NAN, f64::NAN) }).collect::<Vec<_>>()
                        });
                        let z = pair.as_deref().or(c.known_phasors());
                        let limit = fvb_core::comtrade::ohm_curve(&d.osc, &values, z, 1.0, d.period_of(at), super::complex::limit_of(&d.set.tree, &d.file_keys(), at)).1.filter(|l| l.cut);
                        let levels = z.map_or_else(|| values.iter().map(|v| v.abs()).collect(), |z| z.iter().map(|z| z.norm()).collect());
                        Ohms { levels, limit: limit.map_or(f64::INFINITY, |l| l.ohms), foreign: true, period: d.period_of(at) }
                    }),
                }
            })
            .collect();
        let complex_ones = d.complex_formulas();
        let two = if complex == ComplexAs::Two { d.angle_used(&complex_ones) } else { Vec::new() };
        for (j, c) in d.computed.iter().enumerate() {
            let ChanKey::Analog(at) = new.key(ChanKey::Computed(j)) else { continue };
            let k = units::normalize(c.unit.trim()).mult;
            let part = two.contains(&j);
            let limit = if part { d.kept_parts(j).1 } else { d.kept_curve(j, complex_ones.contains(&j)).1 }.filter(|l| l.cut);
            // (Where samples are missing that it would be worked out from it has no value; without a mark it has the one over those
            // held, but for an impedance.)
            let held = !marks && !super::new_record::is_ohm(&c.unit);
            let (raw, z) = if held { (c.raw.to_vec(), c.raw_phasors.as_ref().map(|z| z.to_vec())) } else { (c.known_raw(), c.known_phasors()) };
            let levels: Vec<f64> = match z.as_ref().filter(|_| complex_ones.contains(&j)) {
                Some(z) => z.iter().map(|z| z.norm() * k).collect(),
                None => raw.iter().map(|v| (v * k).abs()).collect(),
            };
            let ohms = super::new_record::is_ohm(&c.unit).then(|| Ohms { levels, limit: limit.map_or(f64::INFINITY, |l| l.ohms), foreign: false, period: d.computed_period(j) });
            let one = |name: String, at, values: Vec<f64>| Was { name, computed: true, at, values: values.into_iter().map(|v| v * k).collect(), scale: None, ohms: ohms.clone() };
            if part {
                let z = z.as_deref().unwrap();
                was.push(one(format!("{}, the real part", c.name), at, z.iter().map(|z| z.re).collect()));
                was.push(one(format!("{}, the imaginary part", c.name), at + 1, z.iter().map(|z| z.im).collect()));
            } else {
                was.push(one(c.name.clone(), at, raw));
            }
        }
        // What a channel lacks at the end is missing.
        was.iter_mut().for_each(|w| w.values.resize(d.osc.time.len(), f64::NAN));
        let own = |t: f64| d.own_grid.as_ref().is_none_or(|g| g.time.iter().any(|x| (x + g.shift - t).abs() < 1e-9));
        let mut record = d.osc.clone();
        record.analog.clear();
        Shown { was, added: d.osc.time.iter().map(|&t| !own(t)).collect(), record, moments: moments(d) }
    }

    /// They are the channels of `tab` and of the file `target` within half a step of the file; a channel that no merge has
    /// resampled has the very scale and samples it had. One thing may differ: such a channel holds the nearest value that its
    /// scale can say in the time added to it, where that is not 0. An impedance beyond the limit of the file is no data there, and
    /// a step of it is small against its smallest level.
    pub fn check(&self, tab: &Doc, target: &Path) {
        let file = crate::app::open_file(target, tab.read_enc, None).unwrap_or_else(|e| panic!("{e}"));
        let float = file.osc.format.trim().eq_ignore_ascii_case("FLOAT32");
        for (what, d) in [("the tab", tab), ("the file", &*file)] {
            self.check_record(d, what);
            for w in &self.was {
                let c = &d.osc.analog[w.at];
                assert_eq!(c.samples.len(), w.values.len(), "{} in {what}", w.name);
                if let Some(scale) = &w.scale {
                    assert_eq!(&(c.a, c.b, c.raw_unit.clone()), scale, "{} in {what}", w.name);
                }
                let marks = d.osc.rev_year >= 1999;
                // (A scale that has each value exactly is fine enough, whatever its step is.)
                let exact = w.values.iter().filter(|v| v.is_finite()).all(|v| (c.number(*v) - c.number(*v).round()).abs() < 1e-9);
                if let Some(s) = w.ohms.as_ref().filter(|_| !exact && !float && !c.decimals && !d.osc.format.eq_ignore_ascii_case("BINARY32")).and_then(Ohms::smallest) {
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
                        if let Some(o) = w.ohms.as_ref().filter(|_| !marks) {
                            // What stands for it is no less than any value there is.
                            let most = w.values.iter().filter(|v| v.is_finite()).fold(0.0f64, |m, v| m.max(v.abs())).min(o.limit);
                            assert!(x.abs() >= most - c.step().abs(), "{} in {what} at {k}: {x} for none, among values up to {most}", w.name);
                            continue;
                        }
                        assert!(missing || x == 0.0, "{} in {what} at {k}: {x} for none", w.name);
                        continue;
                    }
                    // (A FLOAT32 file has the nearest of its numbers.)
                    if float && !missing && (x - v).abs() <= 6.1e-8 * (c.number(v) * c.step()).abs() + 1e-12 * v.abs() {
                        continue;
                    }
                    if w.scale.is_some() {
                        if self.added[k] && v == 0.0 && is_nearest(&d.osc.format, c, x) {
                            continue;
                        }
                        if !self.added[k] {
                            // (But for the last bits of a sum with an offset.)
                            let same = (x - v).abs() <= 1e-13 * (v.abs() + c.offset().abs());
                            assert!(!missing && same, "{} in {what} at {k}: {x} for {v}", w.name);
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

/// The start and the trigger of the record as seconds.
fn moments(d: &Doc) -> [Option<f64>; 2] {
    let (s, rev) = (&d.osc.stamps, d.osc.rev_year);
    [(&s.start_date, &s.start_time), (&s.trigger_date, &s.trigger_time)].map(|(date, time)| fvb_core::comtrade::stamp_seconds(date, time, rev))
}

impl Shown {
    /// What is no analog channel: the file type, the times, the discrete channels, the texts and the moments of the record.
    fn check_record(&self, d: &Doc, what: &str) {
        let (was, now) = (&self.record, &d.osc);
        assert_eq!(now.file_type(), was.file_type(), "{what}");
        // (A field of the file has no blanks at its ends.)
        // (KOI8-R has not every letter that another page showed; a channel's name is whole in the settings.)
        let texts = |o: &fvb_core::Oscillogram| [&o.station, &o.device].map(|t| fvb_core::comtrade::field(t));
        assert!(d.read_enc == fvb_core::comtrade::Encoding::Koi8r || texts(now) == texts(was), "{what}: {:?} for {:?}", texts(now), texts(was));
        assert_eq!(now.digital.len(), was.digital.len(), "{what}");
        for (a, b) in now.digital.iter().zip(&was.digital) {
            assert!((&a.id, a.normal) == (&b.id, b.normal) && a.samples == b.samples, "{what}: {}", b.id);
        }
        assert_eq!(now.time.len(), was.time.len(), "{what}");
        let step = was.time.windows(2).map(|w| w[1] - w[0]).filter(|s| *s > 0.0).fold(f64::INFINITY, f64::min);
        for (k, (a, b)) in now.time.iter().zip(&was.time).enumerate() {
            assert!((a - b).abs() <= 1.001e-6f64.max(step / 100.0), "{what}: sample {k} is at {a}, not at {b}");
        }
        for (a, b) in moments(d).into_iter().zip(self.moments) {
            assert!(a == b || a.zip(b).is_some_and(|(a, b)| (a - b).abs() < 1.5e-6), "{what}: {a:?} for {b:?}");
        }
        let period = |o: &fvb_core::Oscillogram| o.samples_per_cycle();
        assert_eq!(period(now), period(was), "{what}: samples in a period");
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
    let zero = c.number(0.0);
    // (Without a marker for missing samples the lowest number is one more.)
    // (By its value: a step may be less than what an offset leaves of a number.)
    zero.abs() > most && (x - c.value(most.copysign(zero))).abs() <= 1.5 * c.step().abs() + 1e-14 * c.offset().abs()
}
