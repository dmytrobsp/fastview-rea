//! The ticks of a time scale (#645), without egui: the one list that the main ruler, the grid, the difference band, the
//! added axes and the printed page read.
//!
//! - **The labels** stand on multiples of a step, counted from the scale's zero, each at the x of its moment, so the view's
//!   scroll moves them and changes none. The samples are numbered from 1; absolute time has the clock's round times.
//! - **The step** is the user's ([`Step`]): chosen here (1, 2, 5 and ten times these, so close that the labels stand
//!   [`APART`] from each other and do not touch), periods of the network, or a number of the user's, of which every 2nd, 5th,
//!   10th label stays where there is no room for all.
//! - **Several rates**: a lane is even in samples, not in time, so one step has several widths. The step is chosen by the
//!   narrowest part in view.
//! - **Damaged time stamps**: a step between two samples that is far longer than those beside it, or goes back, is a break:
//!   nothing stands in it, and the labels beside it keep apart.

use crate::app::Doc;
use crate::dpi::{kz, zs};
use crate::i18n::tr;
use crate::oscgeom::{group_thousands, TimeUnit};
use crate::timeaxis::{Origin, TimeAxis};
use std::cell::{OnceCell, RefCell};

/// The least distance from label to label, and between their texts, at 100 %.
pub const APART: f64 = 70.0;
pub const BETWEEN: f64 = 10.0;
/// The advance of a character of the ruler's font (Roboto Mono), as a share of its size, and that size at 100 %.
const ADVANCE: f64 = 0.6;
pub const FONT: f32 = 10.0;
/// A step between two samples this many times longer than the mean one of so many on each side of it is a break.
const BREAK: f64 = 64.0;
const BESIDE: usize = 32;
/// A view of no more samples than this has its steps evened out ([`TimeView::evened`]), each by so many on both sides of it.
const EVEN_OUT: usize = 8192;
const AROUND: usize = 256;
/// The steps of the clock from a second on, in seconds, each with its small ticks.
const CLOCK: [(i64, i64); 18] =
    [(1, 5), (2, 4), (5, 5), (10, 5), (15, 3), (30, 3), (60, 4), (120, 4), (300, 5), (600, 5), (900, 3), (1800, 3), (3600, 4), (7200, 4), (10800, 3), (21600, 3), (43200, 4), (86400, 4)];

/// The step of a scale as the user chose it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Auto,
    /// Periods of the network frequency in the file; automatic where it has none.
    Periods,
    /// One's own, µs or samples.
    Time(u64),
    Samples(u64),
}

/// The greatest step of one's own, in µs (1000 s) or samples.
pub const MOST: u64 = 999_999_999;

/// What a unit's 1 is in µs, as a power of ten; absolute time counts in seconds.
fn power(unit: TimeUnit) -> u32 {
    match unit {
        TimeUnit::Milli => 3,
        TimeUnit::Sec | TimeUnit::Absolute => 6,
        TimeUnit::Micro | TimeUnit::Samples => 0,
    }
}

impl Step {
    /// The step of one's own of `v` in `unit`.
    pub fn own(unit: TimeUnit, v: f64) -> Step {
        let whole = |v: f64| (v.round() as u64).clamp(1, MOST);
        if unit == TimeUnit::Samples { Step::Samples(whole(v)) } else { Step::Time(whole(v * 10f64.powi(power(unit) as i32))) }
    }

    /// One's own step as a number in `unit`.
    pub fn number(self, unit: TimeUnit) -> Option<f64> {
        match self {
            Step::Time(us) if unit != TimeUnit::Samples => Some(us as f64 / 10f64.powi(power(unit) as i32)),
            Step::Samples(k) if unit == TimeUnit::Samples => Some(k as f64),
            _ => None,
        }
    }

    /// The same as it is written: no zeros at its end.
    pub fn digits(self, unit: TimeUnit) -> Option<String> {
        let t = format!("{:.*}", Step::decimals(unit), self.number(unit)?);
        Some(if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_owned() } else { t })
    }

    /// A step of one's own to begin with: 20 ms, a period at 50 Hz, or 20 samples.
    pub fn first_own(unit: TimeUnit) -> Step {
        if unit == TimeUnit::Samples { Step::Samples(20) } else { Step::Time(20_000) }
    }

    /// The least and the greatest step of one's own as numbers in `unit`.
    pub fn limits(unit: TimeUnit) -> (f64, f64) {
        let one = 10f64.powi(power(unit) as i32);
        (1.0 / one, MOST as f64 / one)
    }

    /// How many decimals a step of one's own may have in `unit`.
    pub fn decimals(unit: TimeUnit) -> usize {
        power(unit) as usize
    }

    /// The step once the scale's unit is `unit`: a time stays what it is, a time for samples or samples for a time is none.
    pub fn in_unit(self, unit: TimeUnit) -> Step {
        match self {
            Step::Time(_) if unit == TimeUnit::Samples => Step::Auto,
            Step::Samples(_) if unit != TimeUnit::Samples => Step::Auto,
            s => s,
        }
    }

    /// Its text in the settings.
    pub fn code(self) -> String {
        match self {
            Step::Auto => "auto".into(),
            Step::Periods => "periods".into(),
            Step::Time(us) => format!("{us} us"),
            Step::Samples(k) => format!("{k} samples"),
        }
    }

    /// The step of a text [`Step::code`] wrote; `None` for anything else.
    pub fn of_code(text: &str) -> Option<Step> {
        let own = |t: &str| t.trim().parse::<u64>().ok().filter(|v| (1..=MOST).contains(v));
        match text.trim() {
            "auto" => Some(Step::Auto),
            "periods" => Some(Step::Periods),
            t => t.strip_suffix("us").and_then(own).map(Step::Time).or_else(|| t.strip_suffix("samples").and_then(own).map(Step::Samples)),
        }
    }
}

/// One tick: its x, its length, and the text of a labelled one.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub x: f32,
    pub len: f32,
    pub label: Option<String>,
    /// The scale's own zero.
    pub zero: bool,
}

/// What of a record is in view: the times of its samples and where these stand.
pub struct TimeView<'a> {
    /// The samples' times in seconds, and how many µs a sample takes past the last of them.
    times: &'a [f64],
    tail: f64,
    /// The first sample in view, at `left`; the pixels from a sample to the next.
    first: usize,
    px: f64,
    left: f32,
    right: f32,
    /// The samples with a break after them, and the widths asked for with the most time each takes ([`TimeView::most`]).
    breaks: OnceCell<Vec<usize>>,
    most: RefCell<Vec<(f64, f64)>>,
}

impl<'a> TimeView<'a> {
    /// `rate`: the samples a second past the record's end.
    pub fn new(times: &'a [f64], rate: f64, first: usize, px: f64, (left, right): (f32, f32)) -> TimeView<'a> {
        let good = |v: &f64| v.is_finite() && *v > 0.0;
        let mean = || times.last().map(|l| (l - times[0]) * 1e6 / (times.len() - 1).max(1) as f64);
        let tail = Some(1e6 / rate).filter(good).or_else(|| mean().filter(good)).unwrap_or(1000.0);
        TimeView { times, tail, first, px, left, right, breaks: OnceCell::new(), most: RefCell::default() }
    }

    /// The sample at the plot's right edge, and one that no scroll brings into view.
    fn last(&self) -> f64 {
        self.first as f64 + f64::from((self.right - self.left).max(0.0)) / self.px
    }

    fn end(&self) -> f64 {
        // (The last view of a record goes up to two samples past it.)
        (self.times.len() as f64 + 2.0).max(self.last().ceil()) + 1.0
    }

    /// The whole µs from the record's start to the sample `i` of it.
    fn us(&self, i: usize) -> f64 {
        ((self.times[i] - self.times[0]) * 1e6).round()
    }

    /// The same at the place `s` among the samples, between two of them and past the last one too.
    fn us_at(&self, s: f64) -> f64 {
        let Some(last) = self.times.len().checked_sub(1) else { return s * self.tail };
        let k = s.max(0.0).floor();
        if k >= last as f64 {
            return self.us(last) + (s - last as f64) * self.tail;
        }
        let (a, b) = (self.us(k as usize), self.us(k as usize + 1));
        a + (b - a) * (s.max(0.0) - k)
    }

    /// The samples in and beside the view after which there is a break.
    fn breaks(&self) -> &[usize] {
        self.breaks.get_or_init(|| {
            let t = self.times;
            // As far as the widest label could reach.
            let beside = (3.0 * APART * f64::from(kz()) / self.px).ceil();
            let (from, to) = ((self.first as f64 - beside).max(0.0) as usize, (self.last() + beside) as usize);
            let broken = |&k: &usize| {
                let (a, b) = (k.saturating_sub(BESIDE), (k + 1 + BESIDE).min(t.len() - 1));
                let (dt, near) = ((t[k + 1] - t[k]).abs(), ((t[k] - t[a]) + (t[b] - t[k + 1])).abs());
                near > 0.0 && dt * (k - a + b - k - 1) as f64 > BREAK * near
            };
            (from..to.min(t.len().saturating_sub(1))).filter(broken).collect()
        })
    }

    /// The runs of samples without a break, first and last one; the one at the end goes on past the record (`None`).
    fn runs(&self) -> impl Iterator<Item = (usize, Option<usize>)> + '_ {
        let b = self.breaks();
        (0..=b.len()).map(|i| (if i == 0 { 0 } else { b[i - 1] + 1 }, b.get(i).copied()))
    }

    /// The most time, in µs, that a stretch `width` pixels wide has which begins in view: where the samples are far apart.
    fn most(&self, width: f64) -> f64 {
        if let Some(m) = self.most.borrow().iter().find(|m| m.0 == width) {
            return m.1;
        }
        let w = width / self.px;
        let m = self.runs().map(|(a, b)| self.most_of(a.max(self.first), b, w)).fold(0.0, f64::max);
        self.most.borrow_mut().push((width, m));
        m
    }

    /// The same of the samples `a..=b`, `w` samples wide. Between two samples the time is even, so the most is where an end of
    /// the stretch is at one.
    fn most_of(&self, a: usize, b: Option<usize>, w: f64) -> f64 {
        if b.is_some_and(|b| b < a) {
            return 0.0;
        }
        let end = self.last().ceil() as usize;
        let past = if b.is_none() && end.saturating_add(1) >= self.times.len() { w * self.tail } else { 0.0 };
        let Some(last) = self.times.len().checked_sub(1).filter(|last| a <= end.min(*last)) else { return past };
        let (whole, part) = (w.floor().min(1e12) as usize, w.fract());
        let to = b.unwrap_or(last).min(end.saturating_add(whole + 2));
        let even;
        let t = if to - a <= EVEN_OUT {
            even = self.evened(a, to);
            &even[..]
        } else {
            &self.times[a..=to]
        };
        let mut most = 0.0f64;
        // Those that begin in view.
        let n = (t.len() - 1).saturating_sub(whole).min((end - a).saturating_add(1));
        if n > 0 {
            let at = |by: usize| t[by..by + n].iter();
            for (((x, x1), y), y1) in at(0).zip(at(1)).zip(at(whole)).zip(at(whole + 1)) {
                // The one that begins at x, and the one that ends at y1.
                most = most.max(y * (1.0 - part) + y1 * part - x).max(y1 - x1 * (1.0 - part) - x * part);
            }
        }
        most *= 1e6;
        if b.is_none() && to == last {
            // Over the record's end.
            for (k, x) in t.iter().enumerate().skip((t.len() - 1).saturating_sub(whole)).take_while(|(k, _)| a + k <= end) {
                most = most.max((t[t.len() - 1] - x) * 1e6 + (k as f64 + w - (t.len() - 1) as f64) * self.tail);
            }
        }
        most.max(past)
    }

    /// The times of the samples `a..=b`, the steps between them not rounded to whole µs as the file's are: 78.125 µs is 78 and
    /// 79 there, and a close view has now the one, now the other.
    fn evened(&self, a: usize, b: usize) -> Vec<f64> {
        let (t, mut at) = (self.times, 0.0);
        let steps = (a..b).map(|k| {
            let (from, to) = (k.saturating_sub(AROUND), (k + 1 + AROUND).min(t.len() - 1));
            let (step, mean) = (t[k + 1] - t[k], (t[to] - t[from]) / (to - from) as f64);
            at += if (step - mean).abs() <= 1.01e-6 { mean } else { step };
            at
        });
        std::iter::once(0.0).chain(steps).collect()
    }

    /// Where the moment `t` µs is among the samples of a run that are in view, `a..=b` (`None`: and on past the record).
    fn place(&self, t: f64, a: usize, b: Option<usize>) -> Option<f64> {
        let Some(last) = self.times.len().checked_sub(1) else { return Some(t / self.tail) };
        let e = b.unwrap_or(last).min((self.last().ceil() as usize).saturating_add(1)).min(last);
        if a > e {
            return Some(last as f64 + (t - self.us(last)) / self.tail);
        }
        let i = a + self.times[a..=e].partition_point(|v| ((v - self.times[0]) * 1e6).round() < t);
        if i > e {
            return (b.is_none() && e == last).then(|| last as f64 + (t - self.us(last)) / self.tail);
        }
        let (k, at) = (i as f64, self.us(i));
        if i == a || at == t {
            return Some(k);
        }
        let before = self.us(i - 1);
        Some(if at > before { k - (at - t) / (at - before) } else { k })
    }
}

/// What a scale's numbers are of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Time,
    Clock,
    Samples,
    Periods,
}

/// The step from label to label: `n` / 10^`dec` of the scale's unit, `parts` small ones in it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pace {
    n: i64,
    dec: u32,
    parts: i64,
    /// The pixels the labels stand apart at least, here and on both sides of a break.
    room: f64,
}

impl Pace {
    /// `n` · 10^`exp` of the unit.
    fn of(mut n: i64, mut exp: i32, parts: i64) -> Pace {
        while exp > 0 {
            (n, exp) = (n.saturating_mul(10), exp - 1);
        }
        while exp < 0 && n % 10 == 0 {
            (n, exp) = (n / 10, exp + 1);
        }
        Pace { n, dec: exp.unsigned_abs(), parts, room: 0.0 }
    }
}

/// The step of the main scale, as an added axis takes it over.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Length {
    kind: Kind,
    /// Chosen by the program, not a number of the user's.
    auto: bool,
    /// `n` · 10^`exp` µs, samples or periods.
    n: i64,
    exp: i32,
    parts: i64,
}

/// A time scale: its unit, its step and what it counts from.
#[derive(Debug, Clone)]
pub struct Scale {
    pub unit: TimeUnit,
    pub step: Step,
    /// The main scale's step, which this one takes where its unit can have it.
    pub like: Option<Length>,
    /// A zero of its own: the samples are counted from it then, not numbered.
    pub zero: Option<Origin>,
    /// The moment the main scale counts from (the record's first sample).
    pub trigger: usize,
    /// The record's start as a time of day, µs.
    pub start: f64,
    /// The network frequency in the file; 0: none.
    pub freq: f64,
}

/// The ticks of the scale `s` over `view`, from left to right.
pub fn ticks(s: &Scale, view: &TimeView) -> Vec<Tick> {
    s.pace(view).map_or(Vec::new(), |p| s.ticks_at(view, &p))
}

/// The small ticks in a step of the user's: round ones.
fn parts_of(n: i64) -> i64 {
    match std::iter::successors(Some(n), |n| (n % 10 == 0 && *n != 0).then_some(n / 10)).last().unwrap_or(1) {
        1 => 5,
        d if d % 5 == 0 => 5,
        d if d % 3 == 0 => 3,
        d if d % 2 == 0 => 4,
        _ => 5,
    }
}

/// 1, 2, 5 and ten times these from 10^`from` on, as a digit and a power of ten, with the small ticks of each.
fn round_steps(from: i32) -> impl Iterator<Item = Pace> {
    (from..from + 24).flat_map(|e| [(1, 5), (2, 4), (5, 5)].map(|(d, parts)| Pace::of(d, e, parts)))
}

impl Scale {
    fn kind(&self) -> Kind {
        match self.unit {
            _ if self.step == Step::Periods && self.freq > 0.0 && self.freq.is_finite() => Kind::Periods,
            TimeUnit::Samples => Kind::Samples,
            TimeUnit::Absolute => Kind::Clock,
            _ => Kind::Time,
        }
    }

    /// The scale's unit in µs, or in samples.
    fn size(&self) -> f64 {
        match self.kind() {
            Kind::Periods => 1e6 / self.freq,
            _ => 10f64.powi(power(self.unit) as i32),
        }
    }

    /// Where its 0 is, µs from the record's start, or among the samples.
    fn origin(&self, view: &TimeView) -> f64 {
        match (self.kind(), self.zero) {
            (Kind::Clock, _) => -self.start,
            (Kind::Samples, Some(o)) => o.sample,
            (Kind::Samples, None) => self.trigger as f64 - 1.0,
            (_, Some(o)) => o.us,
            (_, None) => view.us_at(self.trigger as f64),
        }
    }

    /// `v` / 10^`dec` of the unit in µs or samples.
    fn length(&self, v: i64, dec: u32) -> f64 {
        v as f64 * self.size() / 10f64.powi(dec as i32)
    }

    /// The step the scale is to have whatever the room: the user's, or the main scale's.
    fn given(&self) -> Option<Pace> {
        let kind = self.kind();
        if let Some(l) = self.like {
            let p = Pace::of(l.n, l.exp - power(self.unit) as i32, l.parts);
            return match kind {
                Kind::Samples => (l.kind == Kind::Samples).then_some(p),
                // A step of the program's that is no round one of the clock.
                Kind::Clock if l.auto && p.dec == 0 && !CLOCK.iter().any(|c| c.0 == p.n) => None,
                Kind::Time | Kind::Clock => matches!(l.kind, Kind::Time | Kind::Clock).then_some(p),
                Kind::Periods => None,
            };
        }
        match (self.step.in_unit(self.unit), kind) {
            (Step::Time(n), Kind::Time | Kind::Clock) => Some(Pace::of(n as i64, -(power(self.unit) as i32), parts_of(n as i64))),
            (Step::Samples(n), Kind::Samples) => Some(Pace::of(n as i64, 0, parts_of(n as i64))),
            _ => None,
        }
    }

    /// The step from label to label in `view`; `None` where no time passes.
    fn pace(&self, view: &TimeView) -> Option<Pace> {
        let (kind, k) = (self.kind(), f64::from(kz()));
        // The pixels that the step takes at least; a hundredth of leeway for what is a whole µs in the file.
        let wide = |p: &Pace, room: f64| {
            let len = self.length(p.n, p.dec);
            if kind == Kind::Samples { len * view.px >= room * 0.999 } else { len >= view.most(room) - 1.5f64.min(view.most(room) * 0.01) }
        };
        if kind != Kind::Samples && view.most(APART * k) <= 0.0 {
            return None;
        }
        let steps: Box<dyn Iterator<Item = Pace>> = match (self.given(), kind) {
            (Some(own), _) => Box::new((0..16).flat_map(move |e| [(1, 5), (2, 4), (5, 5)].map(|(d, parts)| {
                let first = e == 0 && d == 1;
                Pace::of(own.n.saturating_mul(d), e - own.dec as i32, if first { own.parts } else { parts })
            }))),
            (None, Kind::Clock) => {
                let days = round_steps(0).skip(1).map(|p| Pace { n: p.n.saturating_mul(86_400), ..p });
                Box::new(round_steps(-9).take_while(|p| p.dec > 0).chain(CLOCK.map(|(n, parts)| Pace::of(n, 0, parts))).chain(days))
            }
            (None, Kind::Time) => Box::new(round_steps(-3 - power(self.unit) as i32)),
            (None, _) => Box::new(round_steps(0)),
        };
        for mut p in steps.filter(|p| wide(p, APART * k)) {
            p.room = (APART * k).max(self.widest(view, &p) + BETWEEN * k);
            if wide(&p, p.room) {
                p.parts = self.parts(view, &p);
                return Some(p);
            }
        }
        None
    }

    /// The small ticks in the step `p`: where they would stand as far apart as labels may, as in a period wider than the view,
    /// they are divided further. A sample is not divided.
    fn parts(&self, view: &TimeView, p: &Pace) -> i64 {
        let more: &[i64] = if p.parts == 5 { &[1, 2, 4] } else { &[1, 5] };
        let mut all = (0..9).flat_map(|e| more.iter().map(move |m| p.parts * m * 10i64.pow(e)));
        let len = self.length(p.n, p.dec);
        let room = APART * f64::from(kz());
        if self.kind() == Kind::Samples {
            let whole = |k: &i64| p.n % k == 0;
            let fine = all.take_while(|k| *k <= p.n).filter(whole);
            let mut parts = [p.parts, 5, 4, 3, 2].into_iter().find(whole).unwrap_or(1);
            for k in fine {
                if len * view.px / (parts as f64) < room {
                    break;
                }
                parts = k;
            }
            return parts;
        }
        all.find(|k| len / (*k as f64) < view.most(room) || len / (*k as f64) < 1e-3).unwrap_or(p.parts)
    }

    /// The width of the widest label of the step `p` over the whole record, so that no scroll changes it.
    fn widest(&self, view: &TimeView, p: &Pace) -> f64 {
        let (zero, len) = (self.origin(view), self.length(p.n, p.dec));
        let ends = if self.kind() == Kind::Samples { [0.0, view.end()] } else { [0.0, view.us_at(view.end())] };
        let chars = |m: f64| self.text(p, m as i64).chars().count();
        let n = chars(((ends[0] - zero) / len).ceil()).max(chars(((ends[1] - zero) / len).floor()));
        n as f64 * f64::from(crate::dpi::zfont(FONT)) * ADVANCE
    }

    /// The text at `m` steps from the zero.
    fn text(&self, p: &Pace, m: i64) -> String {
        let v = m.saturating_mul(p.n);
        let ten = 10i64.pow(p.dec);
        match self.kind() {
            Kind::Periods => format!("{v} {}", tr("unit-period")),
            Kind::Samples => v.to_string(),
            Kind::Clock => {
                let (s, part) = (v.div_euclid(ten), v.rem_euclid(ten));
                let day = format!("{:02}:{:02}:{:02}", s.div_euclid(3600).rem_euclid(24), s.div_euclid(60).rem_euclid(60), s.rem_euclid(60));
                match p.dec {
                    0 => day,
                    // Whole milliseconds at the least.
                    d if d < 3 => format!("{day}.{:03}", part * 10i64.pow(3 - d)),
                    d => format!("{day}.{part:0w$}", w = d as usize),
                }
            }
            Kind::Time => {
                let whole = (v.unsigned_abs() / ten.unsigned_abs()) as i64;
                let whole = if self.unit == TimeUnit::Sec { whole.to_string() } else { group_thousands(whole) };
                let part = if p.dec == 0 { String::new() } else { format!(".{:0w$}", v.unsigned_abs() % ten.unsigned_abs(), w = p.dec as usize) };
                let unit = tr(match self.unit {
                    TimeUnit::Micro => "unit-us",
                    TimeUnit::Milli => "unit-ms",
                    _ => "unit-s",
                });
                format!("{}{whole}{part} {unit}", if v < 0 { "-" } else { "" })
            }
        }
    }

    fn ticks_at(&self, view: &TimeView, p: &Pace) -> Vec<Tick> {
        let mut out: Vec<Tick> = Vec::new();
        let (zero, small) = (self.origin(view), self.length(p.n, p.dec) / p.parts as f64);
        // The ticks from `from` to `to`, µs or samples; `place`: where a moment is among the samples, `free`: whether a label may
        // stand there.
        let mut add = |from: f64, to: f64, place: &dyn Fn(f64) -> Option<f64>, free: &dyn Fn(f64) -> bool| {
            let (lo, hi) = (((from - zero) / small - 1e-6).ceil(), ((to - zero) / small + 1e-6).floor());
            // (More than there are pixels: times that nothing can be made of.)
            if !(hi - lo).is_finite() || hi - lo > f64::from(view.right - view.left) {
                return;
            }
            for i in lo as i64..=hi as i64 {
                let (m, big) = (i.div_euclid(p.parts), i.rem_euclid(p.parts) == 0);
                let at = zero + if big { self.length(m.saturating_mul(p.n), p.dec) } else { i as f64 * small };
                let is_zero = i == 0 && self.zero.is_some() && self.kind() != Kind::Clock;
                let Some(s) = self.zero.filter(|_| is_zero).map(|o| o.sample).or_else(|| place(at)) else { continue };
                if s < view.first as f64 - 1e-6 || s > view.last() + 1e-6 {
                    continue;
                }
                let x = (view.left + ((s - view.first as f64) * view.px).round() as f32).clamp(view.left, view.right);
                // Where a few samples have far more time than the others, the small ticks would stand on each other.
                let near = |last: Option<&Tick>| last.is_some_and(|l: &Tick| x - l.x < zs(3.0));
                if big {
                    while near(out.last().filter(|l| l.len < zs(10.0))) {
                        out.pop();
                    }
                } else if near(out.last()) {
                    continue;
                }
                out.push(Tick { x, len: zs(if big { 10.0 } else { 5.0 }), label: (big && free(s)).then(|| self.text(p, m)), zero: i == 0 && self.kind() != Kind::Clock });
            }
        };
        if self.kind() == Kind::Samples {
            add(view.first as f64, view.last(), &Some, &|_| true);
            return out;
        }
        for (a, b) in view.runs() {
            // A run that has no room for two labels has none; how close its ticks would stand is not known.
            let far = |n: f64| n * view.px >= p.room;
            if b.is_some_and(|b| (b as f64) < view.first as f64 || !far(b as f64 - a as f64 - 1.0)) || a as f64 > view.last() {
                continue;
            }
            let from = a.max(view.first);
            let to = b.map_or(view.last(), |b| view.last().min(b as f64));
            let free = |s: f64| (a == 0 || far(2.0 * (s - a as f64))) && b.is_none_or(|b| far(2.0 * (b as f64 - s)));
            add(view.us_at(from as f64), view.us_at(to), &|t| view.place(t, from, b), &free);
        }
        out
    }
}

/// The scales of one picture of a record: the main one's ticks, worked out once.
pub struct Scales<'a> {
    doc: &'a Doc,
    view: TimeView<'a>,
    main: OnceCell<(Option<Length>, Vec<Tick>)>,
}

impl<'a> Scales<'a> {
    /// `doc` from the sample `first` on at the scale `f`, in a plot from `left` to `right`.
    pub fn new(doc: &'a Doc, first: usize, f: f64, (left, right): (f32, f32)) -> Scales<'a> {
        let px = crate::oscgeom::px_per_sample() * f;
        Scales { doc, view: TimeView::new(&doc.osc.time, doc.osc.rate_r, first, px, (left, right)), main: OnceCell::new() }
    }

    fn scale(&self, unit: TimeUnit, step: Step) -> Scale {
        let osc = &self.doc.osc;
        let start = (fvb_core::comtrade::time_of_day(&osc.stamps.start_time) * 1e6).round();
        Scale { unit, step, like: None, zero: None, trigger: osc.trigger_sample, start, freq: osc.line_freq }
    }

    fn of_main(&self) -> &(Option<Length>, Vec<Tick>) {
        self.main.get_or_init(|| {
            let s = self.scale(self.doc.time_unit, self.doc.ruler_step);
            let Some(p) = s.pace(&self.view) else { return (None, Vec::new()) };
            let exp = if s.kind() == Kind::Periods { 0 } else { power(s.unit) as i32 } - p.dec as i32;
            (Some(Length { kind: s.kind(), auto: s.given().is_none(), n: p.n, exp, parts: p.parts }), s.ticks_at(&self.view, &p))
        })
    }

    /// The main scale's ticks.
    pub fn main(&self) -> &[Tick] {
        &self.of_main().1
    }

    /// The grid's x: the main scale's labelled ticks, but for the plot's own edges.
    pub fn grid(&self) -> impl Iterator<Item = f32> + '_ {
        self.main().iter().filter(|t| t.label.is_some() && t.x > self.view.left && t.x < self.view.right).map(|t| t.x)
    }

    /// The ticks of the added axis `a`.
    pub fn axis(&self, a: &TimeAxis) -> Vec<Tick> {
        let mut s = self.scale(a.unit, a.step.unwrap_or_default());
        s.zero = self.doc.axis_origin(a);
        if a.step.is_none() {
            match self.of_main().0 {
                Some(Length { kind: Kind::Periods, .. }) => s.step = Step::Periods,
                l => s.like = l,
            }
        }
        ticks(&s, &self.view)
    }
}

#[cfg(test)]
#[path = "ruler_tests.rs"]
mod tests;
