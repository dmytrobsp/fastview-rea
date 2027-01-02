//! Tests of the ticks: a model that knows only what the scale is to show, and each rule by itself.

use super::*;
use crate::timeaxis::{place_labels, Label};

/// Numbers by a seed (splitmix64).
struct Dice(u64);

impl Dice {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
    /// From `a` to `b`, as many in each power of ten.
    fn between(&mut self, a: f64, b: f64) -> f64 {
        a * (b / a).powf(self.below(1 << 20) as f64 / f64::from(1 << 20))
    }
}

/// The times of the samples of the sections `(Hz, samples)`, whole µs as a file has them.
fn times(sections: &[(f64, usize)]) -> Vec<f64> {
    let (mut t, mut out) = (0.0, Vec::new());
    for &(hz, n) in sections {
        for _ in 0..n {
            out.push((t * 1e6f64).round() / 1e6);
            t += 1.0 / hz;
        }
    }
    out
}

fn scale(unit: TimeUnit, step: Step) -> Scale {
    Scale { unit, step, like: None, zero: None, trigger: 0, start: 36_000_000_000.0, freq: 50.0 }
}

fn labels(s: &Scale, v: &TimeView) -> Vec<(f32, String)> {
    ticks(s, v).into_iter().filter_map(|t| Some((t.x, t.label?))).collect()
}

fn texts(s: &Scale, v: &TimeView) -> String {
    labels(s, v).into_iter().map(|l| l.1).collect::<Vec<_>>().join(", ")
}

/// What the scale is to show, by a plain search: the samples one by one, the steps one by one.
struct Model<'a> {
    t: &'a [f64],
    rate: f64,
    first: usize,
    px: f64,
    width: f64,
}

impl Model<'_> {
    fn us(&self, k: usize) -> f64 {
        let n = self.t.len();
        if k < n { (self.t[k] * 1e6).round() } else { (self.t[n - 1] * 1e6).round() + (k + 1 - n) as f64 * 1e6 / self.rate }
    }

    /// The pixel of the moment `us`, from the record's first sample.
    fn x(&self, us: f64, from: usize) -> f64 {
        let mut k = from;
        while self.us(k + 1) < us {
            k += 1;
        }
        while k > 0 && self.us(k) > us {
            k -= 1;
        }
        (k as f64 + (us - self.us(k)) / (self.us(k + 1) - self.us(k))) * self.px
    }

    /// The least distance, in pixels, between two moments `step` µs apart of which the first is in view, or up to `more` samples
    /// beside it.
    fn least(&self, step: f64, more: usize) -> f64 {
        let to = (self.first as f64 + self.width / self.px).ceil() as usize + more;
        let mut least = f64::INFINITY;
        for k in self.first..=to {
            least = least.min(self.x(self.us(k) + step, k) - k as f64 * self.px);
        }
        let mut k = self.first + 1;
        loop {
            let at = self.us(k) - step;
            if at >= self.us(self.first) {
                let x = self.x(at, k);
                if x > to as f64 * self.px {
                    return least;
                }
                least = least.min(k as f64 * self.px - x);
            }
            k += 1;
        }
    }
}

/// The value of a label in the scale's unit, its unit off.
fn value(t: &str, unit: TimeUnit) -> f64 {
    if unit == TimeUnit::Absolute && !t.contains(' ') {
        return t.split(':').fold(0.0, |s, p| s * 60.0 + p.parse::<f64>().unwrap());
    }
    t.chars().filter(|c| c.is_ascii_digit() || matches!(c, '.' | '-')).collect::<String>().parse().unwrap()
}

/// Random records of one to three rates, views, zeros, units and steps. The labels are multiples of one step, all of them
/// that are in view, each at the pixel of its moment; the step is the smallest of its kind that has room; what is painted
/// does not touch; and another scroll of a record of one rate has the same step.
#[test]
fn the_labels_are_those_of_a_plain_search() {
    let _iso = crate::i18n::isolate();
    let mut dice = Dice(645);
    let mut seen = 0;
    for round in 0..1500 {
        let sections: Vec<(f64, usize)> = (0..[1, 1, 2, 3][dice.below(4)]).map(|_| (dice.of(&[200.0, 600.0, 1000.0, 1200.0, 1234.0, 4000.0, 12800.0]), 2 + dice.below(400))).collect();
        let t = times(&sections);
        let (dpi, zoom) = dice.of(&[(96, 1.0f32), (96, 1.0), (144, 1.0), (96, 0.75), (96, 2.0), (158, 1.5)]);
        let freq = dice.of(&[50.0, 60.0, 0.0]);
        let unit = dice.of(&[TimeUnit::Micro, TimeUnit::Milli, TimeUnit::Sec, TimeUnit::Samples, TimeUnit::Absolute]);
        let step = match dice.below(4) {
            0 | 1 => Step::Auto,
            2 => Step::Periods,
            _ if unit == TimeUnit::Samples => Step::Samples(1 + dice.below(300) as u64),
            _ => Step::Time(dice.between(50.0, 200_000.0) as u64),
        };
        let zero = (dice.below(2) == 0).then(|| dice.below(t.len() - 1) as f64 + dice.of(&[0.0, 0.0, 0.5]));
        let (px, width) = (dice.between(0.3, 260.0), 200.0 + dice.below(1800) as f32);
        let first = dice.below(t.len());
        let what = format!("round {round}: {sections:?}, {dpi} dpi x {zoom}, {freq} Hz, {unit:?}, {step:?}, zero {zero:?}, {px} px a sample from {first}, {width} wide");
        crate::dpi::with_dpi_zoom(dpi, zoom, || {
            let k = f64::from(kz());
            let view = TimeView::new(&t, sections[0].0, first, px, (100.0, 100.0 + width));
            let m = Model { t: &t, rate: sections[0].0, first, px, width: f64::from(width) };
            let zero_us = |s: f64| m.us(s as usize) + (m.us(s as usize + 1) - m.us(s as usize)) * s.fract();
            let s = Scale { zero: zero.filter(|_| unit != TimeUnit::Absolute).map(|sample| Origin { sample, us: zero_us(sample) }), freq, ..scale(unit, step) };
            let periods = step == Step::Periods && freq > 0.0;
            let got = labels(&s, &view);
            // The unit in µs or samples, and where the scale's 0 is.
            let samples = unit == TimeUnit::Samples && !periods;
            let size = if periods { 1e6 / freq } else { [1.0, 1e3, 1e6, 1e6, 1.0][[TimeUnit::Micro, TimeUnit::Milli, TimeUnit::Sec, TimeUnit::Absolute, TimeUnit::Samples].iter().position(|u| *u == unit).unwrap()] };
            let origin = match s.zero {
                _ if unit == TimeUnit::Absolute && !periods => -s.start,
                Some(o) => if samples { o.sample } else { o.us },
                None => if samples { -1.0 } else { 0.0 },
            };
            // The steps there are, from the smallest.
            let round = |from: i32| (from..14).flat_map(|e| [1.0, 2.0, 5.0].map(|d| d * 10f64.powi(e)));
            let steps: Vec<f64> = match s.step {
                Step::Time(us) => round(0).map(|d| d * us as f64).collect(),
                Step::Samples(n) => round(0).map(|d| d * n as f64).collect(),
                _ if samples || periods => round(0).map(|d| d * size).collect(),
                _ if unit == TimeUnit::Absolute => round(-3).take_while(|d| *d < 1e6).chain([1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0, 1800.0, 3600.0].map(|d| d * 1e6)).collect(),
                _ => round(-3).collect(),
            };
            let room = |step: f64, text: f64, more: usize| {
                let apart = if samples { step * px } else { m.least(step, more) };
                (apart - (70.0 * k).max(text + 10.0 * k)) / (70.0 * k)
            };
            // (A whole µs in the times is some of a short step.)
            let about = |step: f64| 0.02 + if samples { 0.0 } else { 1.5 / step };
            let char_w = f64::from(crate::dpi::zfont(10.0)) * 0.6;
            let place = |u: f64| if samples { (u - first as f64) * px } else { m.x(u, first) - first as f64 * px };
            // The step it has, by two labels beside each other.
            let of_text = |t: &str| value(t, unit) * size;
            if got.len() > 1 {
                seen += 1;
                let has = of_text(&got[1].1) - of_text(&got[0].1);
                let widest = got.iter().map(|l| l.1.chars().count()).max().unwrap() as f64 * char_w;
                let at = steps.iter().position(|s| (s / has - 1.0).abs() < 1e-6).unwrap_or_else(|| panic!("{what}: a step of {has}"));
                assert!(room(steps[at], widest, 0) > -about(steps[at]), "{what}: {has} is too tight, {}", room(steps[at], widest, 0));
                if at > 0 {
                    // (The widest label is the record's, which need not be in view.)
                    let unit_step = steps[at - 1] / size;
                    let dec = (0..9).find(|d| { let v = unit_step * 10f64.powi(*d); (v - v.round()).abs() < 1e-6 * v }).unwrap();
                    let pace = Pace::of((unit_step * 10f64.powi(dec)).round() as i64, -dec, 1);
                    let end = (t.len() + 3).max(first + (f64::from(width) / px) as usize);
                    let ends = [((0.0 - origin) / steps[at - 1]).ceil(), ((if samples { end as f64 } else { m.us(end) }) - origin) / steps[at - 1]];
                    let all = ends.map(|m| s.text(&pace, m as i64).chars().count() as f64).into_iter().fold(0.0, f64::max) * char_w;
                    assert!(room(steps[at - 1], widest.max(all), 2) < about(steps[at - 1]), "{what}: {} has room too", steps[at - 1]);
                }
                // Every multiple in view, and no other.
                let (from, to) = if samples { (first as f64, first as f64 + f64::from(width) / px) } else { (m.us(first), { let e = first as f64 + f64::from(width) / px; let k = e as usize; m.us(k) + (m.us(k + 1) - m.us(k)) * e.fract() }) };
                let count = ((to - origin) / has + 1e-5).floor() - ((from - origin) / has - 1e-5).ceil() + 1.0;
                assert!((count - got.len() as f64).abs() <= 1.0, "{what}: {count} in view, not {got:?}");
                for w in got.windows(2) {
                    assert!(((of_text(&w[1].1) - of_text(&w[0].1)) / has - 1.0).abs() < 1e-5, "{what}: {got:?}");
                }
            }
            for (x, text) in &got {
                let at = place(origin + of_text(text));
                assert!((f64::from(*x) - 100.0 - at).abs() <= 1.01, "{what}: {text} at {x}, its moment at {}", 100.0 + at);
            }
            // What is painted: every label that is whole in the plot, and none touches another.
            let sizes: Vec<Label> = got.iter().map(|(x, t)| Label { x: *x, w: (t.chars().count() as f64 * char_w) as f32, zero: false, line: None }).collect();
            let at = place_labels(&sizes, 103.0, 97.0 + width, zs(4.0));
            for (l, a) in sizes.iter().zip(&at) {
                let whole = l.x - l.w / 2.0 >= 103.0 && l.x + l.w / 2.0 <= 97.0 + width;
                assert!(!whole || *a == Some(l.x - l.w / 2.0), "{what}: {l:?} {a:?}");
            }
            // No tick is on another.
            let all = ticks(&s, &view);
            assert!(all.windows(2).all(|w| w[1].x - w[0].x >= zs(3.0)), "{what}: {all:?}");
            // Another scroll, both within the record.
            let most = t.len().saturating_sub((f64::from(width) / px) as usize);
            if sections.len() == 1 && first <= most {
                let other = TimeView::new(&t, sections[0].0, dice.below(most + 1), px, (100.0, 100.0 + width));
                assert_eq!(s.pace(&view), s.pace(&other), "{what}: another step at {}", other.first);
            }
        });
    }
    assert!(seen > 900, "{seen} views with two labels");
}

/// A view of `px` pixels a sample from `first` on, `width` wide from 0.
fn view(t: &[f64], first: usize, px: f64, width: f32) -> TimeView<'_> {
    TimeView::new(t, 1000.0, first, px, (0.0, width))
}

/// The approved drawing's four scales at 1 kHz.
#[test]
fn the_drawings_scales() {
    let _iso = crate::i18n::isolate();
    let t = times(&[(1000.0, 8000)]);
    let ms = scale(TimeUnit::Milli, Step::Auto);
    assert_eq!(texts(&ms, &view(&t, 0, 25.0, 640.0)), "0 мс, 5 мс, 10 мс, 15 мс, 20 мс, 25 мс");
    assert_eq!(texts(&ms, &view(&t, 37, 1.5625, 640.0)), "50 мс, 100 мс, 150 мс, 200 мс, 250 мс, 300 мс, 350 мс, 400 мс");
    assert_eq!(texts(&ms, &view(&t, 0, 0.390625, 640.0)), "0 мс, 200 мс, 400 мс, 600 мс, 800 мс, 1 000 мс, 1 200 мс, 1 400 мс, 1 600 мс");
    assert_eq!(texts(&ms, &view(&t, 0, 0.09765625, 640.0)), "0 мс, 1 000 мс, 2 000 мс, 3 000 мс, 4 000 мс, 5 000 мс, 6 000 мс");
    // Five small ticks in a step of 5 and 1, four in one of 2, half as long.
    for (px, parts) in [(25.0, 5), (0.390625, 4), (0.09765625, 5)] {
        let all = ticks(&ms, &view(&t, 0, px, 640.0));
        assert!(all.iter().enumerate().all(|(i, t)| (t.label.is_some(), t.len) == if i % parts == 0 { (true, 10.0) } else { (false, 5.0) }), "{all:?}");
    }
}

/// The decimals are the step's, the samples are numbered from 1, a long number has its room.
#[test]
fn the_labels_of_each_unit() {
    let _iso = crate::i18n::isolate();
    let t = times(&[(1000.0, 8000)]);
    let auto = |unit, first, px| texts(&scale(unit, Step::Auto), &view(&t, first, px, 300.0));
    assert_eq!(auto(TimeUnit::Milli, 2, 200.0), "2.0 мс, 2.5 мс, 3.0 мс, 3.5 мс");
    assert_eq!(auto(TimeUnit::Sec, 2, 200.0), "0.0020 с, 0.0025 с, 0.0030 с, 0.0035 с");
    assert_eq!(auto(TimeUnit::Milli, 0, 0.016), "0 мс, 5 000 мс, 10 000 мс, 15 000 мс");
    assert_eq!(auto(TimeUnit::Micro, 0, 0.016), "0 мкс, 10 000 000 мкс");
    assert_eq!(auto(TimeUnit::Samples, 0, 25.0), "5, 10");
    assert_eq!(auto(TimeUnit::Samples, 0, 0.75), "100, 200, 300, 400");
    // A sample is not divided: its next one is the next tick.
    let all = ticks(&scale(TimeUnit::Samples, Step::Auto), &view(&t, 0, 150.0, 600.0));
    assert_eq!(all.iter().map(|t| (t.x, t.label.as_deref())).collect::<Vec<_>>(), [(0.0, Some("1")), (150.0, Some("2")), (300.0, Some("3")), (450.0, Some("4")), (600.0, Some("5"))]);
}

/// Absolute time: round times of the clock, not of the record, which began at some time between.
#[test]
fn absolute_time_has_the_clocks_round_times() {
    let t = times(&[(100.0, 60_000)]);
    let clock = |start: f64, px| texts(&Scale { start: start * 1e6, ..scale(TimeUnit::Absolute, Step::Auto) }, &view(&t, 0, px, 300.0));
    assert_eq!(clock(36_000.012, 50.0), "10:00:00.020, 10:00:00.040, 10:00:00.060");
    assert_eq!(clock(36_003.7, 0.5), "10:00:04, 10:00:06, 10:00:08");
    assert_eq!(clock(36_003.7, 0.2), "10:00:05, 10:00:10, 10:00:15");
    assert_eq!(clock(36_003.7, 0.05), "10:00:15, 10:00:30, 10:00:45, 10:01:00");
    assert_eq!(clock(36_003.7, 0.03), "10:00:30, 10:01:00, 10:01:30");
    assert_eq!(clock(86_399.0, 0.01), "00:00:00, 00:02:00, 00:04:00");
}

/// By periods of the frequency in the file, in whatever unit: lines exactly at them, and while one is wider than the view, its
/// parts, closer together, without a label.
#[test]
fn a_scale_by_periods() {
    let _iso = crate::i18n::isolate();
    let t = times(&[(1200.0, 8000)]);
    let at = |unit, px| Scale { freq: 60.0, ..scale(unit, Step::Periods) }.pace(&view(&t, 0, px, 1000.0)).map(|p| (p.n, p.parts));
    let of = |unit, px| labels(&Scale { freq: 60.0, ..scale(unit, Step::Periods) }, &view(&t, 0, px, 300.0));
    let want = |v: &[(f32, &str)]| v.iter().map(|(x, t)| (*x, t.to_string())).collect::<Vec<_>>();
    for unit in [TimeUnit::Milli, TimeUnit::Samples, TimeUnit::Absolute] {
        assert_eq!(of(unit, 6.0), want(&[(0.0, "0 Т"), (120.0, "1 Т"), (240.0, "2 Т")]));
        assert_eq!(of(unit, 2.0), want(&[(0.0, "0 Т"), (80.0, "2 Т"), (160.0, "4 Т"), (240.0, "6 Т")]));
        assert_eq!(of(unit, 1.0), want(&[(0.0, "0 Т"), (100.0, "5 Т"), (200.0, "10 Т"), (300.0, "15 Т")]));
        // A fifth of a period apart, then a tenth, a twentieth …, never 70 pixels.
        assert_eq!([6.0, 25.0, 60.0, 200.0].map(|px| at(unit, px)), [Some((1, 5)), Some((1, 10)), Some((1, 20)), Some((1, 100))]);
    }
    // Without a frequency: automatic.
    let none = |step| texts(&Scale { freq: 0.0, ..scale(TimeUnit::Milli, step) }, &view(&t, 0, 6.0, 300.0));
    assert_eq!(none(Step::Periods), none(Step::Auto));
}

/// One's own step: its labels, and where they are too tight every 2nd, 5th, 10th of them.
#[test]
fn a_step_of_ones_own() {
    let _iso = crate::i18n::isolate();
    let t = times(&[(1000.0, 8000)]);
    let own = |px| texts(&scale(TimeUnit::Milli, Step::Time(7000)), &view(&t, 0, px, 300.0));
    assert_eq!(own(12.0), "0 мс, 7 мс, 14 мс, 21 мс");
    assert_eq!(own(6.0), "0 мс, 14 мс, 28 мс, 42 мс");
    assert_eq!(own(3.0), "0 мс, 35 мс, 70 мс");
    assert_eq!(own(1.5), "0 мс, 70 мс, 140 мс");
    assert_eq!(texts(&scale(TimeUnit::Milli, Step::Time(2500)), &view(&t, 0, 40.0, 300.0)), "0.0 мс, 2.5 мс, 5.0 мс, 7.5 мс");
    assert_eq!(texts(&scale(TimeUnit::Samples, Step::Samples(12)), &view(&t, 0, 10.0, 300.0)), "12, 24");
    // Of samples only whole ones have a tick.
    assert_eq!(ticks(&scale(TimeUnit::Samples, Step::Samples(7)), &view(&t, 0, 20.0, 300.0)).len(), 2);
}

/// Several rates: the step is that of the part in view where the samples are the farthest apart.
#[test]
fn a_record_of_several_rates_has_the_step_of_its_narrowest_part_in_view() {
    let _iso = crate::i18n::isolate();
    // 0.2 s at 1 kHz, 0.2 s at 200 Hz, and again at 1 kHz.
    let t = times(&[(1000.0, 200), (200.0, 40), (1000.0, 200)]);
    let ms = |first, width| labels(&scale(TimeUnit::Milli, Step::Auto), &view(&t, first, 5.0, width));
    let want = |v: &[(f32, &str)]| v.iter().map(|(x, t)| (*x, t.to_string())).collect::<Vec<_>>();
    assert_eq!(ms(0, 300.0), want(&[(0.0, "0 мс"), (100.0, "20 мс"), (200.0, "40 мс"), (300.0, "60 мс")]));
    assert_eq!(ms(120, 600.0), want(&[(400.0, "200 мс"), (500.0, "300 мс"), (600.0, "400 мс")]));
}

/// Times in whole µs: 78.125 µs is 78 or 79 in the file, and a view of a few samples has now the one, now the other. Its step is
/// the same.
#[test]
fn the_rounding_of_the_times_changes_no_step() {
    let t = times(&[(12_800.0, 66)]);
    let steps: Vec<_> = (0..60).map(|first| scale(TimeUnit::Milli, Step::Auto).pace(&view(&t, first, 108.72, 437.0))).collect();
    assert!(steps.iter().all(|p| *p == steps[0]), "{steps:?}");
}

/// Six samples of 30 ms beside hundreds of 0.1 ms: the small ticks do not crowd there.
#[test]
fn a_few_long_samples_do_not_crowd_the_ticks() {
    let t = times(&[(10_000.0, 400), (200.0, 6), (10_000.0, 400)]);
    for first in 300..406 {
        let all = ticks(&scale(TimeUnit::Milli, Step::Auto), &view(&t, first, 0.5, 300.0));
        assert!(all.len() > 3 && all.windows(2).all(|w| w[1].x - w[0].x >= 3.0), "{first}: {all:?}");
    }
}

/// Time stamps with a hole, or that go back, or stand still: the rest of the record keeps its labels, nothing stands in the
/// hole, and no two are too near over it.
#[test]
fn damaged_times_leave_the_labels_apart() {
    let _iso = crate::i18n::isolate();
    let even = |n: usize| (0..n).map(|k| k as f64 * 0.001).collect::<Vec<_>>();
    let ms = scale(TimeUnit::Milli, Step::Auto);
    for hole in [5.0, -0.3, 60.0] {
        let mut t = even(1000);
        t[412..].iter_mut().for_each(|v| *v += hole);
        let got = labels(&ms, &view(&t, 300, 5.0, 1200.0));
        assert!(got.len() >= 9, "{hole}: {got:?}");
        assert!(got.windows(2).all(|w| w[1].0 - w[0].0 >= 70.0), "{hole}: {got:?}");
        // On both sides; right is shifted by the hole.
        assert!(got.contains(&(0.0, "300 мс".into())) && got.contains(&(400.0, "380 мс".into())), "{hole}: {got:?}");
        assert!(got.iter().all(|(x, t)| (value(t, TimeUnit::Milli) - if *x > 560.0 { hole * 1e3 } else { 0.0 } - 300.0 - f64::from(*x) / 5.0).abs() < 0.11), "{hole}: {got:?}");
    }
    // No time passes at all, one sample, none.
    assert!(ticks(&ms, &view(&[0.0; 100], 0, 5.0, 300.0)).is_empty());
    assert_eq!(texts(&ms, &view(&[0.0], 0, 25.0, 300.0)), "0 мс, 5 мс, 10 мс");
    assert_eq!(texts(&ms, &view(&[], 0, 25.0, 300.0)), "0 мс, 5 мс, 10 мс");
    assert_eq!(texts(&ms, &TimeView::new(&even(100), 0.0, 90, 5.0, (0.0, 300.0))), "100 мс, 120 мс, 140 мс");
    // Times that mean nothing: no endless work, and no label on another.
    let mut dice = Dice(7);
    for _ in 0..200 {
        let t: Vec<f64> = (0..300).map(|_| dice.between(1e-6, 1e9) * dice.of(&[1.0, -1.0])).collect();
        for s in [Step::Auto, Step::Periods, Step::Time(1)] {
            for unit in [TimeUnit::Milli, TimeUnit::Absolute] {
                let got = ticks(&scale(unit, s), &view(&t, dice.below(300), dice.between(0.01, 300.0), 1000.0));
                assert!(got.len() <= 2000);
            }
        }
    }
}

/// A view of any scale, one of the whole of a very long record too, is worked out at once.
#[test]
fn extreme_scales_end() {
    let t = times(&[(1000.0, 500)]);
    for px in [1e-12, 1e-6, 1e-3, 1e3, 1e6, 1e9] {
        for unit in [TimeUnit::Micro, TimeUnit::Milli, TimeUnit::Sec, TimeUnit::Samples, TimeUnit::Absolute] {
            for step in [Step::Auto, Step::Periods, Step::Time(1), Step::Time(MOST), Step::Samples(MOST)] {
                assert!(ticks(&scale(unit, step), &view(&t, 250, px, 1000.0)).len() < 200, "{px} {unit:?} {step:?}");
            }
        }
    }
}

#[test]
fn a_step_is_a_number_in_each_unit_and_a_text() {
    use TimeUnit::*;
    let own = Step::own(Milli, 2.5);
    assert_eq!(own, Step::Time(2500));
    assert_eq!([Micro, Milli, Sec, Absolute].map(|u| own.digits(u).unwrap()), ["2500", "2.5", "0.0025", "0.0025"]);
    assert_eq!([Micro, Milli, Sec, Absolute].map(|u| Step::own(u, own.number(u).unwrap())), [own; 4]);
    assert_eq!((own.in_unit(Sec), own.in_unit(Samples), Step::Samples(40).in_unit(Milli), Step::Samples(40).in_unit(Samples)), (own, Step::Auto, Step::Auto, Step::Samples(40)));
    assert_eq!((Step::Periods.in_unit(Samples), Step::own(Samples, 40.0).digits(Samples)), (Step::Periods, Some("40".into())));
    assert_eq!((Step::own(Milli, 0.0), Step::own(Sec, 1e9), Step::own(Milli, f64::NAN)), (Step::Time(1), Step::Time(MOST), Step::Time(1)));
    for s in [Step::Auto, Step::Periods, own, Step::Samples(7)] {
        assert_eq!(Step::of_code(&s.code()), Some(s));
    }
    assert_eq!(["", "5", "0 us", "-3 us", "2.5 us", "1e9 us", "99999999999 us", "us", "x"].map(Step::of_code), [None; 9]);
}
