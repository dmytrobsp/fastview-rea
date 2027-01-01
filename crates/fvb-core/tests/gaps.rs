//! Samples that a file marks as missing (#587): what is worked out from one of them is no value, and nothing else changes.
//! What a value is worked out from is asked of the values themselves: other numbers are put in the place of the missing
//! samples, and a value that stays the same to the last bit is not over them.

use fvb_core::comtrade::{self, Oscillogram};
use fvb_core::quick::{evaluate_batch, ComputedChannel};

const N: usize = 260;

/// A record of 50 Hz and 1000 Hz with Ua, Ub, Uc, Ia, Ib, Ic and, with `f`, a frequency channel of these values; `missing`
/// says which samples (channel, sample) are marked.
fn record(f: Option<f64>, missing: &dyn Fn(usize, usize) -> bool) -> Oscillogram {
    let names = ["Ua", "Ub", "Uc", "Ia", "Ib", "Ic", "F"];
    let count = if f.is_some() { 7 } else { 6 };
    let mut cfg = format!("S,D,1999\n{count},{count}A,0D\n");
    for (i, name) in names.iter().enumerate().take(count) {
        let unit = if i < 3 { "V" } else if i < 6 { "A" } else { "Hz" };
        cfg += &format!("{},{name},,,{unit},0.01,0,0,-99999,99999,100,1,S\n", i + 1);
    }
    cfg += &format!("50\n1\n1000,{N}\n01/01/2024,00:00:00.000000\n01/01/2024,00:00:00.000000\nASCII\n1\n");
    let mut dat = String::new();
    for k in 0..N {
        dat += &format!("{},{}", k + 1, k * 1000);
        for c in 0..count {
            let a = std::f64::consts::TAU * (k as f64 / 20.0 - (c % 3) as f64 / 3.0);
            let v = if c == 6 { f.unwrap_or(0.0) + 0.003 * k as f64 } else { (if c < 3 { 100.0 } else { 5.0 }) * ((a - 0.4 * (c / 3) as f64).sin() + 0.1 * (3.0 * a).sin() + 0.05) };
            dat += &if missing(c, k) { ",99999".to_string() } else { format!(",{}", (v * 100.0).round() as i64) };
        }
        dat += "\n";
    }
    comtrade::parse(&cfg, dat.as_bytes()).unwrap()
}

fn formulas(list: &[&str]) -> Vec<(String, String)> {
    list.iter().enumerate().map(|(i, f)| (format!("f{i}"), f.to_string())).collect()
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan()
}

/// The samples of each of `n` computed channels, and of their complex series, that some other numbers in the place of the
/// missing samples change.
fn over_missing(osc: &Oscillogram, batch: &[(String, String)], primary: bool) -> Vec<[Vec<usize>; 2]> {
    let of = |osc: &Oscillogram| evaluate_batch(osc, &[], batch, primary).unwrap();
    let was = of(osc);
    let mut over = vec![[vec![false; N], vec![false; N]]; was.len()];
    for turn in 1..4 {
        let mut other = osc.clone();
        for (i, c) in other.analog.iter_mut().enumerate() {
            for k in 0..N {
                if c.is_missing(k) {
                    c.samples[k] = f64::from(turn) * 37.7 + (i * 7 + k % 11) as f64;
                }
            }
        }
        for (o, (a, b)) in over.iter_mut().zip(was.iter().zip(&of(&other))) {
            for k in 0..N {
                o[0][k] |= !same(a.samples[k], b.samples[k]);
                if let (Some(a), Some(b)) = (&a.phasors, &b.phasors) {
                    o[1][k] |= !same(a[k].re, b[k].re) || !same(a[k].im, b[k].im);
                }
            }
        }
    }
    over.into_iter().map(|o| o.map(|o| (0..N).filter(|&k| o[k]).collect())).collect()
}

/// Every function of the formulas, over channels with gaps of one sample, of several and at the record's ends.
#[test]
fn a_formula_has_no_value_where_it_is_worked_out_from_a_missing_sample() {
    let all = [
        "Ua + Ub", "2 * Ua - 1", "-Ia", "Ua * Ia", "Ua / Ib", "Ua ^ 2", "sin: (Ua)", "sqrt: (Ua * Ua)", "exp: (Ia)", "ctg: (Ia)",
        "Rms: (Ua)", "A0: (Ia)", "Fourie: (Ua, 3)", "Fourie: (Ua, 0)", "Fault: (Ia)", "Re: (Ua)", "Im: (Ua)", "Mod: (Ua)", "Arg: (Ua)", "CosUI: (Ua, Ia)", "ABSig: (Ua, Ib)",
        "Ib: (Ia, Ic, 0)", "3I0: (Ia, Ib, Ic)", "I1: (Ia, Ib, Ic)", "I2: (Ia, Ib, Ic)", "Ulf: (Ua, Ub)", "Ull: (Ua, Ub)", "Ua: (Ua, Ub, Uc, 1, 2)", "3U0: (Ua, Ub, Uc)",
        "U1f: (Ua, Ub, Uc)", "U2f: (Ua, Ub, Uc)", "U1l: (Ua, Ub)", "U2l: (Ua, Ub)", "UnCn: (Ua, Ub, Uc, Ia, Ib)", "Pk: (Ua)", "Re: (Pf: (Ia, Ua))", "Mod: (Pf: (Ia, Ua))",
        "Im: (Pf3WM: (Ua, Ia, Ub, Ib, Uc, Ic))", "Mod: (Pf2WM: (Ua, Ia, Ub, Ib))", "Mod: (Zf: (Ua, Ia, Ib, Ic, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.01))",
        "Mod: (Zk: (Ua, Ia, Ib, Ic, 0.1, 0.2, 3, 4, 0.01))", "Mod: (Zl: (Ua, Ia, Ib, 0.01))", "Chan: (Ua)", "UniIk: (Ua, Ub)", "CoeffPriv: (Ia, 3)", "CoeffTT: (Ia, 3, 2)",
        "CoeffPowerPriv: (Ia, 3, 2, 5)", "CoeffAmpPriv: (Ia, 3, 2)", "CoeffPriv: (Ia, Ib)", "GrsTriangleIa: (Ia, Ib, Ic, 1)", "GrsTriangleIb: (Ia, Ib, Ic, 11)", "GrsTriangleIc: (Ia, Ib, Ic, 0)",
        "GrsTriangleIc: (Ia, Ib, Ic, 5)", "Mod: (GrsPoslIa: (Ia, Ib, Ic, 2, 0))", "GrsPoslIb: (Ia, Ib, Ic, 2, 1)",
        "Mod: (GrsSumCur: (Ia, Ib, Ic, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0))", "TormSubCur: (Ia, Ib, 2)",
        "TormSumCur: (2, Ia, Ib, Ic, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)", "Frequency: ()",
        // Of computed channels.
        "f10 + Ic", "Rms: (f0)", "Mod: (f0)", "Rms: (f10)", "Re: (f41)", "Fault: (f2)",
    ];
    let batch = formulas(&all);
    let gaps: [&dyn Fn(usize, usize) -> bool; 3] = [
        &|c, k| matches!((c, k), (0, 50) | (0, 120..=127) | (3, 90) | (4, 200..=219) | (3, 259)),
        &|c, k| matches!((c, k), (0, 0) | (3, 21) | (5, 130) | (1, 170..=180)),
        &|c, k| c < 6 && (k * 37 + c * 101) % 173 == 5,
    ];
    for (g, missing) in gaps.iter().enumerate() {
        for (f, primary) in [(None, false), (None, true), (Some(50.0), false), (Some(48.7), false)] {
            let osc = record(f, missing);
            let got = evaluate_batch(&osc, &[], &batch, primary).unwrap();
            for ((c, over), formula) in got.iter().zip(over_missing(&osc, &batch, primary)).zip(all) {
                // (A missing sample may weigh next to nothing at one place of the window, and a part of a phasor does so at
                // the window's end too: the value has no other bits then, and is none all the same.)
                let part = formula.starts_with("Re:") || formula.starts_with("Im:");
                for (gaps, over, part) in [(&c.gaps, &over[0], part), (&c.phasor_gaps, &over[1], false)] {
                    let told = |k: usize| over.contains(&(k - 1)) && over.contains(&(k + 1)) || part && (over.contains(&(k - 1)) || over.contains(&(k + 1)));
                    let odd = |k: &usize| gaps.at(*k) != over.contains(k) && !(gaps.at(*k) && told(*k));
                    let odd: Vec<usize> = (0..N).filter(odd).collect();
                    assert!(odd.is_empty(), "{formula}, gaps {g}, {f:?} Hz, primary {primary}: {odd:?} of {:?}", gaps.runs());
                }
            }
        }
    }
}

/// The maximum does not say which of its currents it is, and the largest may be the missing one.
#[test]
fn a_maximum_over_a_missing_current_is_none() {
    let osc = record(None, &|c, k| c == 4 && k == 100);
    let none = "0, ".repeat(20) + "0";
    let max = evaluate_batch(&osc, &[], &formulas(&[&format!("TormMaxCur: (Ia, Ib, Ic, {none})")]), false).unwrap();
    assert_eq!(max[0].gaps.runs(), [(100, 120)]);
}

/// A window under the correction is the measured period: at exactly 50 Hz 21 samples, its far one weighing half a step.
#[test]
fn the_window_of_a_corrected_value_ends_where_its_integral_does() {
    let osc = record(None, &|c, k| c == 0 && k == 100);
    let rms = |osc: &Oscillogram| evaluate_batch(osc, &[], &formulas(&["Rms: (Ua)"]), false).unwrap()[0].gaps.runs().to_vec();
    assert_eq!(rms(&osc), [(100, 120)]);
    let mut osc = record(Some(50.0), &|c, k| c == 0 && k == 100);
    osc.analog[6].samples.fill(50.0);
    assert_eq!(rms(&osc), [(100, 121)]);
    osc.analog[6].samples.fill(49.9);
    assert_eq!(rms(&osc), [(100, 122)]);
    osc.analog[6].samples.fill(40.0);
    assert_eq!(rms(&osc), [(100, 126)]);
}

/// Where the frequency channel lacks a sample the period is the network's, as where it reads 0: the value held there is no
/// measured one.
#[test]
fn a_missing_frequency_is_the_networks() {
    let mut osc = record(Some(47.0), &|c, k| c == 6 && (100..140).contains(&k));
    let batch = formulas(&["Rms: (Ua)", "Mod: (Ua)", "A0: (Ua)", "Fault: (Ua)", "Fourie: (Ua, 3)"]);
    let got = evaluate_batch(&osc, &[], &batch, false).unwrap();
    osc.analog[6].missing.clear();
    let held = evaluate_batch(&osc, &[], &batch, false).unwrap();
    (100..140).for_each(|k| osc.analog[6].samples[k] = 0.0);
    let zero = evaluate_batch(&osc, &[], &batch, false).unwrap();
    for (c, (held, zero)) in got.iter().zip(held.iter().zip(&zero)) {
        assert!(c.gaps.is_empty(), "{}: the channel itself lacks nothing", c.formula);
        assert_eq!(c.samples, zero.samples, "{}", c.formula);
        assert!((100..140).all(|k| c.samples[k] != held.samples[k]), "{}", c.formula);
    }
}

/// The numbers themselves are those of before, held ones and all; a file of 0.11.0 is told by them.
#[test]
fn the_numbers_stay() {
    let batch = formulas(&["Ua + Ub", "Rms: (Ua)", "Mod: (Zl: (Ua, Ia, Ib, 0.01))", "Fault: (Ia)", "Rms: (f0)"]);
    for f in [None, Some(48.7)] {
        let osc = record(f, &|c, k| c < 6 && (k + c * 31) % 97 < 3);
        let mut plain = osc.clone();
        plain.analog.iter_mut().for_each(|c| c.missing.clear());
        let mut old = osc.clone();
        old.as_0_11 = true;
        let values = |osc: &Oscillogram| evaluate_batch(osc, &[], &batch, false).unwrap();
        let bits = |all: &[ComputedChannel]| all.iter().map(|c| c.samples.iter().map(|v| v.to_bits()).collect::<Vec<_>>()).collect::<Vec<_>>();
        assert_eq!(bits(&values(&osc)), bits(&values(&plain)));
        assert!(values(&osc).iter().all(|c| !c.gaps.is_empty()) && values(&plain).iter().chain(&values(&old)).all(|c| c.gaps.is_empty() && c.phasor_gaps.is_empty()));
    }
}
