//! The marks in a record's settings file: `Comments/Marks/<n>`, numbered from 1 in their order (docs/comtrade.md). A channel is
//! named by what tells it apart in the record's file, as the settings' sections are, so what it is shown as does not matter.
//!
//! The moments, levels and areas of versions before 0.12 (`Comments/Moments`, `Levels`, `Areas`) are read beside them and are
//! marks of the new kinds from then on; those lists are written only for such an element whose channel is not there. CASTOR 0.11
//! keeps `Marks` as it is and does not show it.

use super::model::{End, Field, Kept, Mark, MarkKind, Place, Side, Text, Which, PLAIN};
use crate::app::{ChanKey, Doc, ValueMode};
use crate::widgets::richedit::model::{Fmt, Piece};
use fvb_core::harmonic::Harm;
use fvb_core::recset::{self, CommentKindRec, CommentRec, SetNode, SetTree};
use std::collections::HashMap;

/// The child of `Comments` with the marks.
pub(crate) const MARKS: &str = "Marks";

/// The attributes that are samples of the record.
pub(super) const SAMPLES: [&str; 3] = ["From", "To", "ArrowAt"];

/// The attributes that name a channel, each with the one that says which of those of the name it is.
const CHANNELS: [(&str, &str); 2] = [("Channel", "ChannelNth"), ("ChannelTo", "ChannelToNth")];

/// What a channel is called in the settings: its key, and how many channels before it have the same.
pub(crate) type FileRef = (String, i32);

fn color_text(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn color_of(t: &str) -> Option<[u8; 3]> {
    let v = u32::from_str_radix(t, 16).ok().filter(|_| t.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

fn mode_text(m: ValueMode) -> String {
    match m {
        ValueMode::Instant => "Instant".into(),
        ValueMode::Rms => "Rms".into(),
        ValueMode::H1 => "Harmonic 1".into(),
        ValueMode::Harmonic(h) => format!("Harmonic {h}"),
    }
}

fn mode_of(t: &str) -> Option<ValueMode> {
    match t {
        "Instant" => Some(ValueMode::Instant),
        "Rms" => Some(ValueMode::Rms),
        "Harmonic 1" => Some(ValueMode::H1),
        _ => Harm::parse(t.strip_prefix("Harmonic ")?).map(ValueMode::Harmonic),
    }
}

fn field_text(f: Field) -> String {
    let which = |w: Which| match w {
        Which::Diff => "Diff",
        Which::Start => "Start",
        Which::End => "End",
    };
    match f {
        Field::Shown => "Shown".into(),
        Field::Time(w) => format!("Time {}", which(w)),
        Field::Instant(w) => format!("Instant {}", which(w)),
        Field::Rms(w) => format!("Rms {}", which(w)),
        Field::Harm(w, n) => format!("Harmonic {n} {}", which(w)),
        Field::Level => "Level".into(),
    }
}

fn field_of(t: &str) -> Option<Field> {
    let (what, which) = t.rsplit_once(' ').unwrap_or((t, ""));
    let which = match which {
        "Diff" => Some(Which::Diff),
        "Start" => Some(Which::Start),
        "End" => Some(Which::End),
        _ => None,
    };
    match (what, which) {
        ("Shown", None) if t == "Shown" => Some(Field::Shown),
        ("Level", None) if t == "Level" => Some(Field::Level),
        ("Time", Some(w)) => Some(Field::Time(w)),
        ("Instant", Some(w)) => Some(Field::Instant(w)),
        ("Rms", Some(w)) => Some(Field::Rms(w)),
        (h, Some(w)) => Some(Field::Harm(w, h.strip_prefix("Harmonic ")?.parse().ok()?)),
        _ => None,
    }
}

/// A number that reads back as the same one. (`recset`'s own way has six decimals.)
fn set_num(n: &mut SetNode, key: &str, v: f64) {
    n.set_str(key, &format!("{v}"));
}

fn num(n: &SetNode, key: &str) -> Option<f64> {
    n.attrs.get(key)?.trim().parse().ok().filter(|v: &f64| v.is_finite())
}

fn write_text(n: &mut SetNode, text: &Text) {
    for (i, p) in text.pieces().iter().enumerate() {
        let run = n.child_mut(&format!("Run{}", i + 1));
        let (Piece::Text(_, f) | Piece::Live(_, f)) = p;
        match p {
            Piece::Text(t, _) => run.set_str("Text", t),
            Piece::Live(f, _) => run.set_str("Field", &field_text(*f)),
        }
        for (key, on) in [("Bold", f.bold), ("Italic", f.italic), ("Underline", f.underline)] {
            if on {
                run.set_bool(key, true);
            }
        }
        run.set_int("Size", i32::from(f.size));
        run.set_str("Color", &color_text(f.color));
    }
}

/// The text of a mark; `None` when it has a live value that this version does not know.
fn read_text(n: &SetNode) -> Option<Text> {
    let mut out = Vec::new();
    for run in (1..).map_while(|i| n.child(&format!("Run{i}"))) {
        let fmt = Fmt {
            bold: run.get_bool("Bold", false),
            italic: run.get_bool("Italic", false),
            underline: run.get_bool("Underline", false),
            size: u8::try_from(run.get_int("Size", 0)).ok().filter(|s| (4..=96).contains(s)).unwrap_or(PLAIN.size),
            color: run.attrs.get("Color").and_then(|c| color_of(c)).unwrap_or(PLAIN.color),
        };
        out.push(match run.attrs.get("Field") {
            Some(f) => Piece::Live(field_of(f)?, fmt),
            // (A line end is read with a CR.)
            None => Piece::Text(run.get_str("Text", "").replace('\r', ""), fmt),
        });
    }
    Some(out.into())
}

/// The mark `m` as it is written; `name` gives what its channels are called.
fn write_mark(m: &Mark, name: &dyn Fn(ChanKey) -> Option<FileRef>) -> Option<SetNode> {
    let mut n = SetNode::default();
    let chan = |n: &mut SetNode, at: usize, k: ChanKey| {
        let (key, nth) = name(k)?;
        n.set_str(CHANNELS[at].0, &key);
        if nth > 0 {
            n.set_int(CHANNELS[at].1, nth);
        }
        Some(())
    };
    let sample = |k: usize| i32::try_from(k).unwrap_or(i32::MAX);
    match &m.kind {
        MarkKind::Interval { a, b, vertical } => {
            n.set_str("Kind", "Interval");
            chan(&mut n, 0, a.chan)?;
            chan(&mut n, 1, b.chan)?;
            n.set_int("From", sample(a.k));
            n.set_int("To", sample(b.k));
            n.set_str("Mode", &mode_text(a.mode));
            n.set_str("ModeTo", &mode_text(b.mode));
            n.set_str("View", if *vertical { "Vertical" } else { "Horizontal" });
        }
        MarkKind::Time { at } => {
            n.set_str("Kind", "Time");
            chan(&mut n, 0, at.chan)?;
            n.set_int("From", sample(at.k));
            n.set_str("Mode", &mode_text(at.mode));
        }
        MarkKind::Level { chan: k, mode, value, span } => {
            n.set_str("Kind", "Level");
            chan(&mut n, 0, *k)?;
            set_num(&mut n, "Value", *value);
            n.set_str("Mode", &mode_text(*mode));
            n.set_bool("Full", span.is_none());
            if let Some((a, b)) = span {
                n.set_int("From", sample(*a));
                n.set_int("To", sample(*b));
            }
        }
        MarkKind::Text { at, frame, arrow } => {
            n.set_str("Kind", "Text");
            chan(&mut n, 0, at.chan)?;
            n.set_int("From", sample(at.k));
            n.set_str("Mode", &mode_text(at.mode));
            n.set_bool("Frame", *frame);
            n.set_bool("Arrow", arrow.is_some());
            if let Some(k) = arrow {
                n.set_int("ArrowAt", sample(*k));
            }
        }
        MarkKind::Kept(k) => {
            return match &**k {
                Kept::New(n) => Some(n.clone()),
                Kept::Old(_) => None,
            }
        }
    }
    let Place { line, side, text } = m.place;
    if let Some(y) = line {
        set_num(&mut n, "Line", f64::from(y));
    }
    n.set_str("Side", if side == Side::First { "First" } else { "Second" });
    set_num(&mut n, "TextX", f64::from(text[0]));
    set_num(&mut n, "TextY", f64::from(text[1]));
    n.set_bool("Dashed", m.look.dashed);
    n.set_int("Opacity", i32::from(m.look.opacity));
    n.set_str("LineColor", &color_text(m.look.line));
    n.set_bool("Locked", m.locked);
    n.set_bool("Visible", !m.hidden);
    write_text(&mut n, &m.text);
    Some(n)
}

/// Whether a child of `Marks` is a mark: its name is a number.
fn numbered(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit())
}

/// What the settings `now` of another file say of marks is not the document's: they have what its own, `was`, say.
pub(crate) fn keep_marks(now: &mut SetTree, was: &SetTree) {
    match was.section("Comments").and_then(|c| c.child(MARKS)) {
        Some(m) => _ = now.section_mut("Comments").children.insert(MARKS.to_string(), m.clone()),
        None => _ = now.sections.get_mut("Comments").and_then(|c| c.children.remove(MARKS)),
    }
}

/// The mark of the node `n`; `last`: the record's last sample, where one past the end stands; `find` gives the channel with such a name. One of an unknown kind, with a live value that is not
/// known, or on a channel that is not there, is kept. Any other attribute that is unknown or damaged is as in a new mark.
fn read_mark(n: &SetNode, last: usize, find: &dyn Fn(&FileRef) -> Option<(ChanKey, ValueMode)>) -> Mark {
    let of = || -> Option<Mark> {
        let sample = |key: &str| (n.get_int(key, 0).max(0) as usize).min(last);
        let chan = |at: usize| find(&(n.attrs.get(CHANNELS[at].0)?.clone(), n.get_int(CHANNELS[at].1, 0)));
        let end = |at: usize, k: &str, mode: &str| {
            let (chan, now) = chan(at)?;
            Some(End { chan, mode: n.attrs.get(mode).and_then(|m| mode_of(m)).unwrap_or(now), k: sample(k) })
        };
        let kind = match n.attrs.get("Kind")?.as_str() {
            "Interval" => MarkKind::Interval { a: end(0, "From", "Mode")?, b: end(1, "To", "ModeTo")?, vertical: n.get_str("View", "") == "Vertical" },
            "Time" => MarkKind::Time { at: end(0, "From", "Mode")? },
            "Level" => {
                let End { chan, mode, .. } = end(0, "From", "Mode")?;
                MarkKind::Level { chan, mode, value: num(n, "Value").unwrap_or(0.0), span: (!n.get_bool("Full", false)).then(|| (sample("From"), sample("To"))) }
            }
            "Text" => MarkKind::Text { at: end(0, "From", "Mode")?, frame: n.get_bool("Frame", false), arrow: n.get_bool("Arrow", false).then(|| sample("ArrowAt")) },
            _ => return None,
        };
        let mut m = Mark::new(kind);
        m.text = read_text(n)?;
        let px = |key: &str| num(n, key).map(|v| v as f32).filter(|v| v.is_finite()).unwrap_or(0.0);
        m.place = Place {
            line: num(n, "Line").filter(|y| (0.0..=1.0).contains(y)).map(|y| y as f32),
            side: if n.get_str("Side", "") == "Second" { Side::Second } else { Side::First },
            text: [px("TextX"), px("TextY")],
        };
        m.look.dashed = n.get_bool("Dashed", m.look.dashed);
        m.look.opacity = u8::try_from(n.get_int("Opacity", -1)).ok().filter(|o| *o <= 100).unwrap_or(m.look.opacity);
        m.look.line = n.attrs.get("LineColor").and_then(|c| color_of(c)).unwrap_or(m.look.line);
        (m.locked, m.hidden) = (n.get_bool("Locked", false), !n.get_bool("Visible", true));
        Some(m)
    };
    of().unwrap_or_else(|| {
        // (A node that was read has its own name among its attributes: its number, which may be another one when it is written.)
        let mut n = n.clone();
        n.attrs.remove("name");
        Mark::new(MarkKind::Kept(Box::new(Kept::New(n))))
    })
}

/// The channels' sections are called otherwise now: `keys`, the old key and the new one of each. So are the channels of the
/// written mark `n`.
pub(crate) fn follow_keys(n: &mut SetNode, keys: &[(String, String)]) {
    for (key, _) in CHANNELS {
        let new = n.attrs.get(key).and_then(|old| keys.iter().find(|k| k.0 == *old)).map(|k| k.1.clone());
        if let Some(new) = new {
            n.set_str(key, &new);
        }
    }
}

impl Kept {
    /// [`follow_keys`] of one kept as it was written.
    pub(crate) fn follow_keys(&mut self, keys: &[(String, String)]) {
        if let Kept::New(n) = self {
            follow_keys(n, keys);
        }
    }
}

/// The name of each channel among `keys`, which are in the order of the file.
pub(crate) fn refs(keys: impl Iterator<Item = (Option<ChanKey>, String)>) -> HashMap<ChanKey, FileRef> {
    let (mut same, mut out) = (HashMap::<String, i32>::new(), HashMap::new());
    for (k, key) in keys {
        let n = same.entry(key.clone()).or_default();
        if let Some(k) = k {
            out.insert(k, (key, *n));
        }
        *n += 1;
    }
    out
}

impl Doc {
    /// What the settings call the channels of the document.
    pub(crate) fn mark_refs(&self) -> HashMap<ChanKey, FileRef> {
        let file = self.record_idents(false).into_iter().map(|(k, _)| k).enumerate().map(|(i, k)| (Some(k), self.file_key(i)));
        let computed = (0..self.computed.len()).map(|j| (Some(ChanKey::Computed(j)), self.computed[j].def_name().to_string()));
        refs(file.chain(computed))
    }

    /// Writes `marks` into the settings' `Comments`; `names`: [`Doc::mark_refs`]. One on a channel without a name is left out.
    /// What `Marks` has beside the numbered ones, and its attributes, are a newer version's and stay.
    pub(crate) fn write_marks(sec: &mut SetNode, marks: &[Mark], names: &HashMap<ChanKey, FileRef>) {
        let old: Vec<CommentRec> = marks.iter().filter_map(|m| if let MarkKind::Kept(k) = &m.kind { Some(&**k) } else { None }).filter_map(|k| if let Kept::Old(r) = k { Some(r.clone()) } else { None }).collect();
        recset::write_comments(sec, &old);
        let mut node = sec.children.remove(MARKS).unwrap_or_default();
        node.children.retain(|name, _| !numbered(name));
        for (i, n) in marks.iter().filter_map(|m| write_mark(m, &|k| names.get(&k).cloned())).enumerate() {
            *node.child_mut(&(i + 1).to_string()) = n;
        }
        if !node.children.is_empty() || node.attrs.keys().any(|a| a != "name") {
            sec.children.insert(MARKS.to_string(), node);
        }
    }

    /// The marks of the settings' section `sec`, `Comments`: the ones of this version, then an older one's.
    pub(crate) fn read_marks(&mut self, sec: &SetNode) -> Vec<Mark> {
        let names: HashMap<FileRef, ChanKey> = self.mark_refs().into_iter().map(|(k, r)| (r, k)).collect();
        let find = |r: &FileRef| names.get(r).map(|&k| (k, self.mark_mode(k)));
        let mut nodes: Vec<(u128, &SetNode)> = sec.child(MARKS).into_iter().flat_map(|m| &m.children).filter(|(n, _)| numbered(n)).map(|(n, node)| (n.parse().unwrap_or(u128::MAX), node)).collect();
        nodes.sort_by_key(|n| n.0);
        let last = self.osc.sample_count().saturating_sub(1);
        let mut out: Vec<Mark> = nodes.into_iter().map(|(_, n)| read_mark(n, last, &find)).collect();
        out.extend(recset::read_comments(sec).iter().map(|r| self.mark_of(r)));
        out
    }

    /// The mark that the element `r` of an older version is: a moment is one of the first analog lane, an area an interval over
    /// its first and its last lane, and each has its live value under its own words, but for a moment that has words. They mean
    /// the channels as these are shown now, with their names as shown; a level on a harmonic is of the first one over a period, in
    /// the channel's unit, as the older version shows any.
    pub(crate) fn mark_of(&mut self, r: &CommentRec) -> Mark {
        let last = self.osc.sample_count().saturating_sub(1);
        let s = |v: i32| (v.max(0) as usize).min(last);
        let kind = match &r.kind {
            CommentKindRec::Moment { position } => self.first_mark_channel().map(|k| MarkKind::Time { at: self.end_at(k, s(*position)) }),
            CommentKindRec::Level { channel, y, from, to } => self.key_by_name(channel).map(|chan| {
                self.settle_formula_limits(&[chan]);
                let mode = match self.mark_mode(chan) {
                    ValueMode::Harmonic(_) => ValueMode::H1,
                    mode => mode,
                };
                MarkKind::Level { chan, mode, value: self.stored_level(chan, mode, if y.is_finite() { *y } else { 0.0 }), span: Some((s(*from), s(*to))) }
            }),
            CommentKindRec::Area { channel_from, channel_to, from, to } => self.key_by_name(channel_from).zip(self.key_by_name(channel_to)).map(|(a, b)| {
                MarkKind::Interval { a: self.end_at(a, s(*from)), b: self.end_at(b, s(*to)), vertical: false }
            }),
        };
        let Some(kind) = kind else { return Mark::new(MarkKind::Kept(Box::new(Kept::Old(r.clone())))) };
        let mut m = Mark::new(kind);
        m.text = m.with_words(&r.text);
        (m.locked, m.hidden) = (r.locked, !r.visible);
        m
    }
}
