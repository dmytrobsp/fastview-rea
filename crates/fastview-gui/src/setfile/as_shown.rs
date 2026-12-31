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
}

/// The analog channels of a document and its computed ones, before it is saved as `new`.
pub(super) struct Shown(Vec<Was>);

impl Shown {
    pub fn of(d: &Doc, new: &NewRecord, complex: ComplexAs) -> Shown {
        let whole = |c: &AnalogChannel| c.samples.iter().enumerate().map(|(k, v)| if c.missing.get(k) == Some(&true) { f64::NAN } else { *v }).collect();
        let mut was: Vec<Was> = d.osc.analog.iter().enumerate().map(|(at, c)| Was { name: c.id.clone(), computed: false, at, values: whole(c) }).collect();
        let two = if complex == ComplexAs::Two { d.complex_formulas() } else { Vec::new() };
        for (j, c) in d.computed.iter().enumerate() {
            let ChanKey::Analog(at) = new.key(ChanKey::Computed(j)) else { continue };
            let k = units::normalize(c.unit.trim()).mult;
            let one = |name: String, at, values: Vec<f64>| Was { name, computed: true, at, values: values.into_iter().map(|v| v * k).collect() };
            if two.contains(&j) {
                let z = c.raw_phasors.as_deref().unwrap();
                was.push(one(format!("{}, the real part", c.name), at, z.iter().map(|z| z.re).collect()));
                was.push(one(format!("{}, the imaginary part", c.name), at + 1, z.iter().map(|z| z.im).collect()));
            } else {
                was.push(one(c.name.clone(), at, c.raw.clone()));
            }
        }
        // What a channel lacks at the end is missing.
        was.iter_mut().for_each(|w| w.values.resize(d.osc.time.len(), f64::NAN));
        Shown(was)
    }

    /// They are the channels of `tab` and of the file `target` within half a step of the file.
    pub fn check(&self, tab: &Doc, target: &Path) {
        let file = crate::app::open_file(target, tab.read_enc, None).unwrap_or_else(|e| panic!("{e}"));
        let float = file.osc.format.trim().eq_ignore_ascii_case("FLOAT32");
        for (what, d) in [("the tab", tab), ("the file", &*file)] {
            for w in &self.0 {
                let c = &d.osc.analog[w.at];
                assert_eq!(c.samples.len(), w.values.len(), "{} in {what}", w.name);
                for (k, (&x, &v)) in c.samples.iter().zip(&w.values).enumerate() {
                    let missing = c.missing.get(k) == Some(&true);
                    if !v.is_finite() {
                        assert!(missing || x == 0.0, "{} in {what} at {k}: {x} for none", w.name);
                        continue;
                    }
                    let off = if float { 1e-7 * v.abs() } else { c.step().abs() * 0.5 + 1e-9 * v.abs() };
                    assert!(!missing && (x - v).abs() <= off * (1.0 + 1e-6) + 1e-12, "{} ({}) in {what} at {k}: {x} for {v}, a step is {}", w.name, if w.computed { "computed" } else { "own" }, c.step());
                }
            }
        }
    }
}
