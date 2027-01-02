//! The per-record settings file (`<base>.set`, legacy `<base>.ini`): the
//! document's settings tree — a map of named sections, each a
//! node with attributes and named children, both kept ordered by name
//! (an exact, case-sensitive compare).
//!
//! On disk the tree is the in-house XML ([`crate::settree`]): a root
//! `<settings>` whose every section and child is a `<category name="KEY" …>`
//! carrying the node's attributes (`name` sorted in among them). Reading
//! ignores the tag names and keys every element by its `name` attribute,
//! which stays among the node's attributes.

use crate::settree::{self, Node};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One node of the tree.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SetNode {
    pub attrs: BTreeMap<String, String>,
    pub children: BTreeMap<String, SetNode>,
}

/// `_wtoi`: leading white space, a sign, decimal digits; 0 without digits.
pub fn wtoi(s: &str) -> i32 {
    let t = s.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let (neg, digits) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let mut v: i64 = 0;
    for b in digits.bytes().take_while(u8::is_ascii_digit) {
        v = (v * 10 + i64::from(b - b'0')).min(i64::from(u32::MAX) + 1);
    }
    let v = if neg { -v } else { v };
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// `_wtof`: leading white space, an optional sign, digits with at most one
/// `.`, an optional exponent; the longest such prefix, else 0.
pub(crate) fn wtof(s: &str) -> f64 {
    let b = s.trim_start().as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let digits = |i: &mut usize| {
        let s = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i - s
    };
    let mut n = digits(&mut i);
    if i < b.len() && b[i] == b'.' {
        i += 1;
        n += digits(&mut i);
    }
    if n == 0 {
        return 0.0;
    }
    let mantissa_end = i;
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if digits(&mut j) > 0 {
            i = j;
        }
    }
    let text = std::str::from_utf8(&b[..i]).unwrap_or("0");
    text.parse::<f64>()
        .or_else(|_| std::str::from_utf8(&b[..mantissa_end]).unwrap_or("0").trim_end_matches('.').parse())
        .unwrap_or(0.0)
}

impl SetNode {
    /// The value, or `default` when the key is absent.
    pub fn get_str(&self, k: &str, default: &str) -> String {
        self.attrs.get(k).cloned().unwrap_or_else(|| default.into())
    }

    /// `_wtoi` of the value, `default` only when absent.
    pub fn get_int(&self, k: &str, default: i32) -> i32 {
        self.attrs.get(k).map_or(default, |v| wtoi(v))
    }

    /// `_wtof` of the value, `default` only when absent.
    pub fn get_dbl(&self, k: &str, default: f64) -> f64 {
        self.attrs.get(k).map_or(default, |v| wtof(v))
    }

    /// A boolean stored as an int (non-zero = set).
    pub fn get_bool(&self, k: &str, default: bool) -> bool {
        self.get_int(k, i32::from(default)) != 0
    }

    /// Set a string attribute.
    pub fn set_str(&mut self, k: &str, v: &str) {
        self.attrs.insert(k.into(), v.into());
    }

    /// `"%i"`.
    pub fn set_int(&mut self, k: &str, v: i32) {
        self.attrs.insert(k.into(), v.to_string());
    }

    pub fn set_bool(&mut self, k: &str, v: bool) {
        self.set_int(k, i32::from(v));
    }

    /// `"%f"` (six decimals).
    pub fn set_dbl(&mut self, k: &str, v: f64) {
        self.attrs.insert(k.into(), format!("{v:.6}"));
    }

    /// [`Self::set_dbl`] where its six decimals say all of `v`, else with as many as bring `v` back to the last bit.
    pub fn set_dbl_whole(&mut self, k: &str, v: f64) {
        self.set_dbl(k, v);
        if self.get_dbl(k, v) != v {
            self.attrs.insert(k.into(), v.to_string());
        }
    }

    pub fn child(&self, k: &str) -> Option<&SetNode> {
        self.children.get(k)
    }

    /// The child, created empty when missing.
    pub fn child_mut(&mut self, k: &str) -> &mut SetNode {
        self.children.entry(k.into()).or_default()
    }

    fn to_xml(&self, key: &str) -> Node {
        let mut n = Node::new("category");
        n.set("name", key);
        for (k, v) in &self.attrs {
            n.set(k, v);
        }
        n.children = self.children.iter().map(|(k, c)| c.to_xml(k)).collect();
        n
    }

    /// Every attribute (`name` included) set into the node, each
    /// child element into the child its `name` selects — got or created, so
    /// elements sharing a name merge (later attributes win).
    fn merge_xml(&mut self, n: &Node) {
        for (k, v) in &n.attrs {
            self.attrs.insert(k.clone(), v.clone());
        }
        for c in &n.children {
            self.children.entry(c.get("name", "")).or_default().merge_xml(c);
        }
    }
}

/// The whole tree.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct SetTree {
    pub sections: BTreeMap<String, SetNode>,
}

impl SetTree {
    pub fn section(&self, k: &str) -> Option<&SetNode> {
        self.sections.get(k)
    }

    /// The section, created when missing: empty, but the circle's and the vector diagram's with their values shown as they
    /// are without a section, since one that lacks the key says that the values were off ([`read_plane_chart`],
    /// [`read_vector_chart`]). (The readers of a file fill `sections` themselves: what the file lacks stays lacking.)
    pub fn section_mut(&mut self, k: &str) -> &mut SetNode {
        self.sections.entry(k.into()).or_insert_with(|| {
            let mut s = SetNode::default();
            match k {
                "Circle Chart" => s.set_int("ViewChannelType", CIRCLE_READOUT),
                "Vector Chart" => s.set_bool("ShowAnglesValue", true),
                _ => {}
            }
            s
        })
    }

    /// The document text that is written.
    pub fn to_xml(&self) -> String {
        let mut root = Node::new("settings");
        root.children = self.sections.iter().map(|(k, s)| s.to_xml(k)).collect();
        root.to_document()
    }

    /// The file bytes: BOM + UTF-16LE, CR LF line ends (`"w, ccs=UTF-16LE"`).
    pub fn to_file_bytes(&self) -> Vec<u8> {
        settree::utf16le_crlf(&self.to_xml())
    }

    /// Load a settings file's bytes into the tree. The XML
    /// reading skips the first two bytes (the BOM) and reads UTF-16LE; any
    /// error is swallowed and loads nothing. A non-empty root replaces the
    /// whole tree; an empty one falls back to the INI reading
    /// (`[section]` lines and `key=value` lines), which merges into the
    /// tree as it is. Returns whether anything was read: a non-empty root, or a
    /// `[section]` line (a key is read only within a section).
    // `chunks_exact(2)` is portable; the suggested `as_chunks` would raise the MSRV.
    #[allow(clippy::chunks_exact_to_as_chunks)]
    pub fn load_bytes(&mut self, bytes: &[u8]) -> bool {
        let wide = bytes.get(2..).unwrap_or_default();
        let units: Vec<u16> = wide.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let text = String::from_utf16_lossy(&units);
        if let Ok(root) = Node::parse(&text) {
            if !root.children.is_empty() || !root.attrs.is_empty() {
                self.sections.clear();
                for c in &root.children {
                    self.sections.entry(c.get("name", "")).or_default().merge_xml(c);
                }
                return true;
            }
        }
        self.load_ini(&crate::comtrade::decode_bytes(bytes, crate::comtrade::Encoding::Cp1251))
    }

    /// The INI fallback (`fgetws` lines; `"[%[^]]"` selects or
    /// creates a section, `"%[^=\n\r]=%[^\n\r"` with a non-empty key sets a
    /// value; lines before any section are dropped). Returns whether a section line was read.
    fn load_ini(&mut self, text: &str) -> bool {
        let mut cur: Option<String> = None;
        let mut read = false;
        for line in text.split('\n') {
            let line = line.trim_end_matches('\r');
            if let Some(rest) = line.strip_prefix('[') {
                let name: String = rest.chars().take_while(|&c| c != ']').collect();
                if !name.is_empty() {
                    self.sections.entry(name.clone()).or_default();
                    cur = Some(name);
                    read = true;
                }
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            if k.is_empty() || v.is_empty() {
                continue;
            }
            if let Some(s) = &cur {
                self.sections.entry(s.clone()).or_default().set_str(k, v);
            }
        }
        read
    }

    /// Read a file as the record loader does: `path` when it exists, else
    /// the path minus its last three characters + `ini`. A
    /// missing file loads nothing (the parser swallows the open error). Returns whether settings were read: false for
    /// a file that cannot be read and for one that holds none ([`SetTree::load_bytes`]).
    pub fn load_path(&mut self, path: &std::path::Path) -> bool {
        let p = if path.exists() {
            path.to_path_buf()
        } else {
            let s = path.to_string_lossy();
            let n = s.chars().count();
            if n <= 3 {
                return false;
            }
            std::path::PathBuf::from(format!("{}ini", s.chars().take(n - 3).collect::<String>()))
        };
        match std::fs::read(p) {
            Ok(b) => self.load_bytes(&b),
            Err(_) => false,
        }
    }
}

/// The settings file of a record: when the last four
/// characters, lowercased, are `.cfg`, `.osc`, `.sto`, `.zip` or `.cff` they
/// are dropped, otherwise the whole path is kept; then `.set`
/// is appended (`x.OSC` → `x.set`, `x.dat` → `x.dat.set`).
pub fn set_path(record: &std::path::Path) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("{}.set", record_base(record)))
}

/// A record's path less its `.cfg` / `.osc` / `.sto` / `.zip` / `.cff`
/// (the last four characters, lowercased), else whole.
pub fn record_base(record: &std::path::Path) -> String {
    let s = record.to_string_lossy();
    let chars: Vec<char> = s.chars().collect();
    let n = chars.len();
    let tail: String = chars[n.saturating_sub(4)..].iter().collect::<String>().to_lowercase();
    if [".cfg", ".osc", ".sto", ".zip", ".cff"].contains(&tail.as_str()) {
        chars[..n - 4].iter().collect()
    } else {
        s.into_owned()
    }
}

/// In `Oscillogram`: the name of the record file the settings were saved for, `rec.cfg` or `rec.cff` (#650).
const SAVED_FOR: &str = "SavedFor";

/// `cfg` or `cff`, by a record file's extension.
fn kind_of(record: &Path) -> Option<&'static str> {
    let ext = record.extension()?;
    ["cfg", "cff"].into_iter().find(|k| ext.eq_ignore_ascii_case(k))
}

/// Notes in the settings `t` that they are of the record file `record`. An older version does nothing with the note but
/// carry it on, into the settings of a new record too.
pub fn note_record(t: &mut SetTree, record: &Path) {
    if let (Some(_), Some(name)) = (kind_of(record), record.file_name()) {
        t.section_mut("Oscillogram").set_str(SAVED_FOR, &name.to_string_lossy());
    }
}

/// `cfg` or `cff`, as the note in the settings `t`, read from the file `set`, says; `None` without one, and for a note of a
/// record of another name: that came from elsewhere, or the record has been renamed since. Where `both` records of the name are
/// there, they have been renamed together (#689), and the note says whose the settings are all the same.
fn noted_kind(t: &SetTree, set: &Path, both: bool) -> Option<&'static str> {
    let note = Path::new(t.section("Oscillogram")?.attrs.get(SAVED_FOR)?);
    let low = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_lowercase());
    kind_of(note).filter(|_| both || low(note) == low(set))
}

/// Where the settings of `rec.cfg` and `rec.cff`, two records of one name in one folder, are (#650). `rec.set` is that of
/// the record it says it was saved for; one that does not say ([`noted_kind`]), an older version's, is read by both, and kept
/// for the other one when it has nothing else. The record that cannot have it has a file of its own: `rec.cfg.set` or `rec.cff.set`.
pub struct SetFiles {
    record: PathBuf,
    /// The file by the name of both records.
    shared: PathBuf,
    /// The file by the name of this record, and the other record's.
    own: Option<(PathBuf, PathBuf)>,
    /// `shared` is there and says it is this record's (`Some(true)`) or the other's.
    said: Option<bool>,
}

impl SetFiles {
    pub fn of(record: &Path) -> SetFiles {
        let named = |ext: &str| {
            let mut name = record.as_os_str().to_os_string();
            name.push(ext);
            PathBuf::from(name)
        };
        let shared = set_path(record);
        let Some(kind) = kind_of(record) else { return SetFiles { record: record.to_path_buf(), shared, own: None, said: None } };
        let other: &[&str] = if kind == "cfg" { &["cff", "CFF", "Cff"] } else { &["cfg", "CFG", "Cfg"] };
        let there = other.iter().map(|e| record.with_extension(e)).find(|p| p.is_file());
        let mut t = SetTree::default();
        let said = if shared.exists() && t.load_path(&shared) { noted_kind(&t, &shared, there.is_some()).map(|k| k == kind) } else { None };
        let others = there.unwrap_or_else(|| record.with_extension(other[0]));
        SetFiles { record: record.to_path_buf(), shared, own: Some((named(".set"), others)), said }
    }

    /// The file an open reads; it may not be there.
    pub fn to_read(&self) -> PathBuf {
        match &self.own {
            Some((own, _)) if own.exists() => own.clone(),
            // (As without a `.set`: [`SetTree::load_path`].)
            Some(_) if self.said == Some(false) => PathBuf::from(format!("{}.ini", record_base(&self.record))),
            _ => self.shared.clone(),
        }
    }

    /// The file a save writes.
    pub fn to_write(&self) -> PathBuf {
        match &self.own {
            Some((own, _)) if own.exists() || self.is_others() => own.clone(),
            _ => self.shared.clone(),
        }
    }

    /// `rec.cfg.set` or `rec.cff.set`, when it is there.
    pub fn named(&self) -> Option<&Path> {
        self.own.as_ref().map(|o| o.0.as_path()).filter(|p| p.is_file())
    }

    /// The other record of the name, there or not.
    pub fn other(&self) -> Option<&Path> {
        self.own.as_ref().map(|o| o.1.as_path())
    }

    /// `rec.set`, when it is there and the other record's.
    pub fn of_other(&self) -> Option<&Path> {
        self.is_others().then_some(&self.shared)
    }

    /// `rec.set` is there and is the other record's, or does not say whose it is while the other record has no other one.
    fn is_others(&self) -> bool {
        let Some((_, other)) = &self.own else { return false };
        let alone = || {
            let mut own = other.as_os_str().to_os_string();
            own.push(".set");
            other.is_file() && !Path::new(&own).exists()
        };
        self.shared.exists() && !self.said.unwrap_or_else(|| !alone())
    }
}

// ---------------------------------------------------------------- Comments

/// The kind fields of a review element.
#[derive(Debug, Clone, PartialEq)]
pub enum CommentKindRec {
    /// `MomentItem`: `position` (sample).
    Moment { position: i32 },
    /// `LevelItem`: `channel` (name), `positionY`
    /// (value, `%f`), `positionFrom` / `positionTo` (samples).
    Level { channel: String, y: f64, from: i32, to: i32 },
    /// `AreaItem`: `channelFrom` / `channelTo`
    /// (names), `positionFrom` / `positionTo`.
    Area { channel_from: String, channel_to: String, from: i32, to: i32 },
}

/// One review element as stored (`text`, `locked`
/// default 0, `visible` default 1).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentRec {
    pub kind: CommentKindRec,
    pub text: String,
    pub locked: bool,
    pub visible: bool,
}

/// Children `Areas`, `Levels`, `Moments` in that order; in each
/// the items `Area<n>` / `Level<n>` / `Moment<n>` from n = child count down
/// to 1, appended in that (descending) order. The text is taken as stored.
pub fn read_comments(sec: &SetNode) -> Vec<CommentRec> {
    let mut out = Vec::new();
    for (list, item) in [("Areas", "Area"), ("Levels", "Level"), ("Moments", "Moment")] {
        let Some(l) = sec.child(list) else { continue };
        for n in (1..=l.children.len()).rev() {
            let Some(e) = l.child(&format!("{item}{n}")) else { continue };
            let kind = match item {
                "Area" => CommentKindRec::Area {
                    channel_from: e.get_str("channelFrom", ""),
                    channel_to: e.get_str("channelTo", ""),
                    from: e.get_int("positionFrom", 0),
                    to: e.get_int("positionTo", 0),
                },
                "Level" => CommentKindRec::Level {
                    channel: e.get_str("channel", ""),
                    y: e.get_dbl("positionY", 0.0),
                    from: e.get_int("positionFrom", 0),
                    to: e.get_int("positionTo", 0),
                },
                _ => CommentKindRec::Moment { position: e.get_int("position", 0) },
            };
            out.push(CommentRec {
                kind,
                text: e.get_str("text", ""),
                locked: e.get_bool("locked", false),
                visible: e.get_bool("visible", true),
            });
        }
    }
    out
}

/// `Moments`, `Areas` and `Levels` are cleared, then every item
/// in document order becomes `Moment<n>` / `Level<n>` / `Area<n>` with a
/// counter per kind from 1; the text with `\r\n` replaced by `\n`.
pub fn write_comments(sec: &mut SetNode, items: &[CommentRec]) {
    for l in ["Moments", "Areas", "Levels"] {
        *sec.child_mut(l) = SetNode::default();
    }
    let mut count = [0usize; 3];
    for c in items {
        let (list, item, k) = match c.kind {
            CommentKindRec::Moment { .. } => ("Moments", "Moment", 0),
            CommentKindRec::Level { .. } => ("Levels", "Level", 1),
            CommentKindRec::Area { .. } => ("Areas", "Area", 2),
        };
        count[k] += 1;
        let e = sec.child_mut(list).child_mut(&format!("{item}{}", count[k]));
        e.set_str("text", &c.text.replace("\r\n", "\n"));
        e.set_bool("locked", c.locked);
        e.set_bool("visible", c.visible);
        match &c.kind {
            CommentKindRec::Moment { position } => e.set_int("position", *position),
            CommentKindRec::Level { channel, y, from, to } => {
                e.set_str("channel", channel);
                e.set_dbl("positionY", *y);
                e.set_int("positionFrom", *from);
                e.set_int("positionTo", *to);
            }
            CommentKindRec::Area { channel_from, channel_to, from, to } => {
                e.set_int("positionFrom", *from);
                e.set_int("positionTo", *to);
                e.set_str("channelFrom", channel_from);
                e.set_str("channelTo", channel_to);
            }
        }
    }
}

// ---------------------------------------------------------------- channels

/// Channel flag bits (`ShowFlags`).
pub mod flag {
    pub const VISIBLE: u32 = 1 << 0;
    pub const FREQUENCY: u32 = 1 << 1;
    pub const VECTOR: u32 = 1 << 2;
    pub const CIRCLE: u32 = 1 << 3;
    pub const MINMAX: u32 = 1 << 4;
    pub const A1: u32 = 1 << 5;
    pub const RMS_ROW: u32 = 1 << 6;
    pub const MODE_INSTANT: u32 = 1 << 7;
    pub const MODE_RMS: u32 = 1 << 8;
    pub const MODE_HARMONIC: u32 = 1 << 9;
    pub const REMOVE_DC: u32 = 1 << 10;
    pub const INVERT: u32 = 1 << 11;
    pub const ADC: u32 = 1 << 12;
    pub const COMPUTED: u32 = 1 << 13;
}

/// A channel's section (written and read), keyed by the
/// channel's file name; never cleared, so keys it does not write (a loaded
/// `NetFreq`) survive.
#[derive(Debug, Clone, PartialEq)]
pub struct ChannelRec {
    pub show_flags: u32,
    pub primary_mul: f64,
    pub secondary_mul: f64,
    /// `AliasName`: a non-empty alias becomes the displayed name.
    pub alias: String,
    /// `CustomColorSet` / `colorCustom` (a COLORREF 0x00BBGGRR, signed `%i`).
    pub custom_color: Option<u32>,
}

/// Every attribute defaults to the channel's current value
/// (`cur`); `CustomColorSet` defaults to 0.
pub fn read_channel(sec: &SetNode, cur: &ChannelRec) -> ChannelRec {
    let custom = sec.get_bool("CustomColorSet", false);
    ChannelRec {
        show_flags: sec.get_int("ShowFlags", cur.show_flags as i32) as u32,
        primary_mul: sec.get_dbl("PrimaryMul", cur.primary_mul),
        secondary_mul: sec.get_dbl("SecondaryMul", cur.secondary_mul),
        alias: sec.get_str("AliasName", &cur.alias),
        custom_color: custom.then(|| sec.get_int("colorCustom", 0) as u32),
    }
}

/// Write a channel's section.
pub fn write_channel(sec: &mut SetNode, c: &ChannelRec) {
    sec.set_int("ShowFlags", c.show_flags as i32);
    sec.set_dbl("PrimaryMul", c.primary_mul);
    sec.set_dbl("SecondaryMul", c.secondary_mul);
    sec.set_str("AliasName", &c.alias);
    sec.set_bool("CustomColorSet", c.custom_color.is_some());
    sec.set_int("colorCustom", c.custom_color.unwrap_or(0) as i32);
}

/// `NetFreq`: an analog channel's own
/// frequency vector, every element `%g`, joined by "," — written only when
/// it is not empty.
pub fn write_net_freq(sec: &mut SetNode, v: &[f64]) {
    if !v.is_empty() {
        let s: Vec<String> = v.iter().map(|&x| crate::views::fmt_g(x)).collect();
        sec.set_str("NetFreq", &s.join(","));
    }
}

/// The change watch's stand-in for `NetFreq` (the settings text taken every frame to see whether anything changed,
/// never saved): the vector's length and its generation (#322), where the text would run to a value per sample.
pub fn write_net_freq_stand_in(sec: &mut SetNode, v: &[f64], generation: u64) {
    if !v.is_empty() {
        sec.set_str("NetFreq", &format!("#{}:{generation}", v.len()));
    }
}

/// A non-empty `NetFreq` resizes the vector to the channel's
/// `count` values (old ones kept, new ones 0) and fills it from the
/// comma-separated `_wtof` pieces, stopping at `count` or the string's end;
/// none or an empty one leaves `cur`.
pub fn read_net_freq(sec: &SetNode, count: usize, cur: &[f64]) -> Vec<f64> {
    let s = sec.get_str("NetFreq", "");
    if s.is_empty() {
        return cur.to_vec();
    }
    let mut v = cur.to_vec();
    v.resize(count, 0.0);
    for (slot, piece) in v.iter_mut().zip(s.split(',')) {
        *slot = crate::clipdata::wtof(piece);
    }
    v
}

// ---------------------------------------------------------------- formulas

/// Written over `CalculatedChannels`: `Channel<i>` for i below the
/// attribute map's size (a `name` attribute counts too; its extra index
/// finds no key), each `name,formula` (`"%[^,\n\r],%[^\r\n"`: both parts
/// non-empty, the formula is the rest of the line).
pub fn read_calculated(sec: &SetNode) -> Vec<(String, String)> {
    let n = sec.attrs.len();
    let mut out = Vec::new();
    for i in 0..n {
        let v = sec.get_str(&format!("Channel{i}"), "");
        let name: String = v.chars().take_while(|&c| !matches!(c, ',' | '\n' | '\r')).collect();
        let Some(rest) = v[name.len()..].strip_prefix(',') else { continue };
        let formula: String = rest.chars().take_while(|&c| !matches!(c, '\r' | '\n')).collect();
        if !name.is_empty() && !formula.is_empty() {
            out.push((name, formula));
        }
    }
    out
}

/// The section cleared, then `Channel<i>` = `name,formula`.
pub fn write_calculated(sec: &mut SetNode, chans: &[(String, String)]) {
    *sec = SetNode::default();
    for (i, (n, f)) in chans.iter().enumerate() {
        sec.set_str(&format!("Channel{i}"), &format!("{n},{f}"));
    }
}

// ---------------------------------------------------------------- pairs

/// A channel pair of the differential (`BrakeCurr`, `DiffCurr`) or circle
/// (`ActiveResist`, `ReactiveResist`) diagram, by channel names.
#[derive(Debug, Clone, PartialEq)]
pub struct PairRec {
    pub a: String,
    pub b: String,
    pub visible: bool,
}

pub const DIFF_KEYS: (&str, &str) = ("BrakeCurr", "DiffCurr");
pub const CIRCLE_KEYS: (&str, &str) = ("ActiveResist", "ReactiveResist");

/// Child `Channels`, items `"%u"` from 0 to the
/// child count − 1 (names default `?`, `visible` 1).
pub fn read_pairs(chart: &SetNode, (ka, kb): (&str, &str)) -> Vec<PairRec> {
    let Some(c) = chart.child("Channels") else { return Vec::new() };
    let empty = SetNode::default();
    (0..c.children.len())
        .map(|u| {
            let e = c.child(&u.to_string()).unwrap_or(&empty);
            PairRec { a: e.get_str(ka, "?"), b: e.get_str(kb, "?"), visible: e.get_bool("visible", true) }
        })
        .collect()
}

/// Only the child `Channels` is cleared and
/// rebuilt.
pub fn write_pairs(chart: &mut SetNode, (ka, kb): (&str, &str), pairs: &[PairRec]) {
    let c = chart.child_mut("Channels");
    *c = SetNode::default();
    for (u, p) in pairs.iter().enumerate() {
        let e = c.child_mut(&u.to_string());
        e.set_bool("visible", p.visible);
        e.set_str(ka, &p.a);
        e.set_str(kb, &p.b);
    }
}

// ---------------------------------------------------------------- views

/// The circle's readout in a record that has saved none: magnitude and angle.
const CIRCLE_READOUT: i32 = 2;

/// `Circle Chart` / `Diff Chart`: SightsOnly
/// (default 1), ShowOffCharacteristics (1), ViewChannelType (circle 0 = none
/// / 1 Re+jIm / 2 |·|∠: without a section 2, in a section that lacks the key 0, since versions before 0.11.0 wrote it
/// only when it was on; differential a boolean, default 1), SelectedBlock,
/// ShowNames (the channels' names on the diagram, default 1; 0.11.0).
#[derive(Debug, Clone, PartialEq)]
pub struct PlaneChart {
    pub sights_only: bool,
    pub show_off: bool,
    pub view_type: i32,
    pub selected_block: String,
    pub show_names: bool,
}

pub fn read_plane_chart(sec: Option<&SetNode>, diff: bool) -> PlaneChart {
    let empty = SetNode::default();
    let s = sec.unwrap_or(&empty);
    let vt = s.get_int("ViewChannelType", if diff { 1 } else if sec.is_none() { CIRCLE_READOUT } else { 0 });
    PlaneChart {
        sights_only: s.get_bool("SightsOnly", true),
        show_off: s.get_bool("ShowOffCharacteristics", true),
        view_type: if diff { i32::from(vt != 0) } else { vt },
        selected_block: s.get_str("SelectedBlock", ""),
        show_names: s.get_bool("ShowNames", true),
    }
}

/// The toggles' setters (the plane's and the
/// differential's): each writes only
/// its own key; the untouched ones stay absent, or as they were read.
pub fn write_plane_chart(sec: &mut SetNode, old: &PlaneChart, c: &PlaneChart) {
    if c.sights_only != old.sights_only {
        sec.set_bool("SightsOnly", c.sights_only);
    }
    if c.show_off != old.show_off {
        sec.set_bool("ShowOffCharacteristics", c.show_off);
    }
    if c.view_type != old.view_type {
        sec.set_int("ViewChannelType", c.view_type);
    }
    if c.show_names != old.show_names {
        sec.set_bool("ShowNames", c.show_names);
    }
}

/// One characteristic's saved state: name, visible, (parameter, value text).
pub type SavedChar = (String, bool, Vec<(String, String)>);

/// The block state of a plane, as it is saved into `Circle Chart` /
/// `Diff Chart`: the subtrees of the block before it go, the section's own
/// keys — the plane's options ([`write_plane_chart`]) — stay; then
/// `SelectedBlock` = the block's name and, under `Selected Block`, one child per characteristic with
/// `visible` (`%i`) and one child per parameter with `value` (the grid's
/// text). Only the current block is written.
pub fn write_block(sec: &mut SetNode, name: &str, chars: &[SavedChar]) {
    sec.children.clear();
    sec.set_str("SelectedBlock", name);
    let sel = sec.child_mut("Selected Block");
    for (ch, visible, params) in chars {
        let c = sel.child_mut(ch);
        c.set_int("visible", i32::from(*visible));
        for (p, v) in params {
            c.child_mut(p).set_str("value", v);
        }
    }
}

/// A characteristic's saved state under `Selected Block` —
/// `visible` (default 1) and a parameter's `value` (default: the
/// library's text).
pub fn saved_char<'a>(sec: Option<&'a SetNode>, ch: &str) -> Option<&'a SetNode> {
    sec?.child("Selected Block")?.child(ch)
}

/// `Vector Chart`: flags true only when stored as exactly 1; ShowAnglesValue
/// on without a section, off in a section that lacks the key (versions before
/// 0.11.0 wrote it only when it was on); ShowNames (0.11.0) on when it is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorChart {
    pub angle_in_radians: bool,
    pub only_direction: bool,
    pub show_angles_value: bool,
    pub angle_channel: String,
    pub show_names: bool,
}

pub fn read_vector_chart(sec: Option<&SetNode>) -> VectorChart {
    let empty = SetNode::default();
    let s = sec.unwrap_or(&empty);
    VectorChart {
        angle_in_radians: s.get_int("AngleInRadians", 0) == 1,
        only_direction: s.get_int("OnlyDirection", 0) == 1,
        show_angles_value: s.get_int("ShowAnglesValue", i32::from(sec.is_none())) == 1,
        angle_channel: s.get_str("AngleChannelName", ""),
        show_names: s.get_int("ShowNames", 1) == 1,
    }
}

/// Each its own key.
pub fn write_vector_chart(sec: &mut SetNode, old: &VectorChart, c: &VectorChart) {
    if c.angle_in_radians != old.angle_in_radians {
        sec.set_bool("AngleInRadians", c.angle_in_radians);
    }
    if c.only_direction != old.only_direction {
        sec.set_bool("OnlyDirection", c.only_direction);
    }
    if c.show_angles_value != old.show_angles_value {
        sec.set_bool("ShowAnglesValue", c.show_angles_value);
    }
    if c.angle_channel != old.angle_channel {
        sec.set_str("AngleChannelName", &c.angle_channel);
    }
    if c.show_names != old.show_names {
        sec.set_bool("ShowNames", c.show_names);
    }
}

/// `Frequency Chart`.
#[derive(Debug, Clone, PartialEq)]
pub struct FrequencyChart {
    pub num_periods: i32,
    pub num_harmonics: i32,
    /// `ShowPersents`: 0 = values in percent (the default).
    pub show_persents: i32,
    pub use_rms: bool,
}

/// `NumHarmonics` is clamped to ⌊rate / f · ½ · NumPeriods⌋.
pub fn read_frequency_chart(sec: Option<&SetNode>, rate: f64, f_net: f64) -> FrequencyChart {
    let empty = SetNode::default();
    let s = sec.unwrap_or(&empty);
    let num_periods = s.get_int("NumPeriods", 1);
    let cap = if f_net > 0.0 { (rate / f_net * 0.5 * f64::from(num_periods)) as i32 } else { i32::MAX };
    FrequencyChart {
        num_periods,
        num_harmonics: s.get_int("NumHarmonics", 10).min(cap),
        show_persents: s.get_int("ShowPersents", 0),
        use_rms: s.get_int("UseRMS", 0) != 0,
    }
}

pub fn write_frequency_chart(sec: &mut SetNode, c: &FrequencyChart) {
    sec.set_int("NumPeriods", c.num_periods);
    sec.set_int("NumHarmonics", c.num_harmonics);
    sec.set_int("ShowPersents", c.show_persents);
    sec.set_bool("UseRMS", c.use_rms);
}

/// `View` (read at the view's initial update; written by the zoom
/// (`ZoomX` / `ZoomY`), ruler / grid and time-of-day ruler handlers):
/// XScale (default 2 × fit), RulerState (1 = ms), YAnalogSize (93), Sells
/// (grid, 1).
#[derive(Debug, Clone, PartialEq)]
pub struct ViewRec {
    pub xscale: Option<f64>,
    pub ruler_state: i32,
    pub y_analog: i32,
    pub sells: bool,
}

pub fn read_view(sec: Option<&SetNode>) -> ViewRec {
    let empty = SetNode::default();
    let s = sec.unwrap_or(&empty);
    ViewRec {
        xscale: s.attrs.get("XScale").map(|v| wtof(v)),
        ruler_state: s.get_int("RulerState", 1),
        y_analog: s.get_int("YAnalogSize", 93),
        sells: s.get_int("Sells", 1) != 0,
    }
}

pub fn write_view(sec: &mut SetNode, v: &ViewRec) {
    if let Some(x) = v.xscale {
        sec.set_dbl_whole("XScale", x);
    }
    sec.set_int("RulerState", v.ruler_state);
    sec.set_int("YAnalogSize", v.y_analog);
    sec.set_bool("Sells", v.sells);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_tree() -> SetTree {
        let mut t = SetTree::default();
        write_comments(
            t.section_mut("Comments"),
            &[
                CommentRec { kind: CommentKindRec::Moment { position: 12 }, text: "a\r\nb".into(), locked: true, visible: true },
                CommentRec {
                    kind: CommentKindRec::Level { channel: "Ua".into(), y: 1.5, from: 3, to: 9 },
                    text: String::new(),
                    locked: false,
                    visible: false,
                },
                CommentRec { kind: CommentKindRec::Moment { position: 40 }, text: "m2".into(), locked: false, visible: true },
            ],
        );
        let o = t.section_mut("Oscillogram");
        o.set_int("Codepage", 0);
        o.set_int("DiscretisationFrequensy", 2400);
        write_calculated(t.section_mut("CalculatedChannels"), &[("X".into(), "Ua+Ub".into()), ("Y".into(), "fourie(Ia, 1)".into())]);
        write_channel(
            t.section_mut("Ua"),
            &ChannelRec { show_flags: 0x45, primary_mul: 1100.0, secondary_mul: 1.0, alias: String::new(), custom_color: Some(0x0000_00FF) },
        );
        write_pairs(t.section_mut("Diff Chart"), DIFF_KEYS, &[PairRec { a: "It".into(), b: "Id".into(), visible: true }]);
        t
    }

    #[test]
    fn written_layout_matches_the_older_layout() {
        let x = sample_tree().to_xml();
        let lines: Vec<&str> = x.lines().collect();
        assert_eq!(lines[0], "<?xml version=\"1.0\" encoding=\"utf-16\"?>");
        assert_eq!(lines[1], "<settings>");
        // Sections in name order (ordinal: upper case first).
        assert_eq!(lines[2], "\t<category Channel0=\"X,Ua+Ub\" Channel1=\"Y,fourie(Ia, 1)\" name=\"CalculatedChannels\"/>");
        assert_eq!(lines[3], "\t<category name=\"Comments\">");
        assert_eq!(lines[4], "\t\t<category name=\"Areas\"/>");
        assert_eq!(lines[5], "\t\t<category name=\"Levels\">");
        assert_eq!(
            lines[6],
            "\t\t\t<category channel=\"Ua\" locked=\"0\" name=\"Level1\" positionFrom=\"3\" positionTo=\"9\" positionY=\"1.500000\" text=\"\" visible=\"0\"/>"
        );
        assert_eq!(lines[7], "\t\t</category>");
        assert_eq!(lines[8], "\t\t<category name=\"Moments\">");
        assert_eq!(lines[9], "\t\t\t<category locked=\"1\" name=\"Moment1\" position=\"12\" text=\"a");
        assert_eq!(lines[10], "b\" visible=\"1\"/>");
        assert_eq!(lines[11], "\t\t\t<category locked=\"0\" name=\"Moment2\" position=\"40\" text=\"m2\" visible=\"1\"/>");
        assert_eq!(lines[14], "\t<category name=\"Diff Chart\">");
        assert_eq!(lines[15], "\t\t<category name=\"Channels\">");
        assert_eq!(lines[16], "\t\t\t<category BrakeCurr=\"It\" DiffCurr=\"Id\" name=\"0\" visible=\"1\"/>");
        assert_eq!(lines[19], "\t<category Codepage=\"0\" DiscretisationFrequensy=\"2400\" name=\"Oscillogram\"/>");
        assert_eq!(
            lines[20],
            "\t<category AliasName=\"\" CustomColorSet=\"1\" PrimaryMul=\"1100.000000\" SecondaryMul=\"1.000000\" ShowFlags=\"69\" colorCustom=\"255\" name=\"Ua\"/>"
        );
        assert_eq!(lines[21], "</settings>");
        // On disk: BOM, UTF-16LE, CR LF (also inside the multi-line text).
        let b = sample_tree().to_file_bytes();
        assert_eq!(&b[..4], &[0xFF, 0xFE, b'<', 0]);
        let back = crate::decode_fvb(&b);
        assert!(back.contains("text=\"a\r\nb\""));
    }

    /// An edit of a characteristic writes the block; the plane's own options, in the same section, stay (they were lost
    /// with every such edit). The block before it goes whole.
    #[test]
    fn a_block_save_keeps_the_planes_options() {
        let mut sec = SetNode::default();
        let old = read_plane_chart(None, false);
        let set = PlaneChart { sights_only: false, show_off: false, view_type: 1, show_names: false, ..old.clone() };
        write_plane_chart(&mut sec, &old, &set);
        write_block(&mut sec, "one", &[("a".into(), true, vec![("p".into(), "1".into())])]);
        assert_eq!(read_plane_chart(Some(&sec), false), PlaneChart { selected_block: "one".into(), ..set.clone() });
        write_block(&mut sec, "two", &[("b".into(), false, vec![])]);
        assert_eq!(read_plane_chart(Some(&sec), false), PlaneChart { selected_block: "two".into(), ..set });
        assert!(saved_char(Some(&sec), "a").is_none() && saved_char(Some(&sec), "b").is_some(), "only the current block");
    }

    /// The circle's readout: a record without a section of the circle shows magnitude and angle; a saved section without
    /// the key had it off (the key was written only when it was on), in the ini form too. A section made now has the key,
    /// so what a new record shows is what it shows after a save.
    #[test]
    fn a_saved_circle_section_without_its_readout_had_it_off() {
        let of = |t: &SetTree| read_plane_chart(t.section("Circle Chart"), false).view_type;
        let mut t = SetTree::default();
        assert_eq!(of(&t), 2, "nothing saved");
        assert!(t.load_bytes(&settree::utf16le_crlf("<settings><category name=\"Circle Chart\" SightsOnly=\"0\"/></settings>")));
        assert_eq!(of(&t), 0, "saved without the key");
        t.section_mut("Circle Chart").set_bool("SightsOnly", true);
        assert_eq!(of(&t), 0, "and kept so by another edit");
        let mut t = SetTree::default();
        assert!(t.load_bytes(b"[Circle Chart]\r\nSightsOnly=0\r\n"));
        assert_eq!(of(&t), 0, "an ini file");
        let mut t = SetTree::default();
        write_block(t.section_mut("Circle Chart"), "one", &[]);
        let mut back = SetTree::default();
        assert!(back.load_bytes(&t.to_file_bytes()));
        assert_eq!((of(&t), of(&back)), (2, 2), "a section made now");
        // The differential diagram's values are on without the key, as they were.
        assert_eq!(read_plane_chart(Some(&SetNode::default()), true).view_type, 1);
        assert!(t.section_mut("Diff Chart").attrs.is_empty());
    }

    /// The vector diagram's values, as the circle's: on without a section, off in a saved section without the key, in the
    /// ini form too; a section made now has the key. The differential diagram's values and the frequency diagram's percents
    /// are on without their keys, as they always were.
    #[test]
    fn a_saved_vector_section_without_its_values_had_them_off() {
        let of = |t: &SetTree| read_vector_chart(t.section("Vector Chart")).show_angles_value;
        let mut t = SetTree::default();
        assert!(of(&t), "nothing saved");
        assert!(t.load_bytes(&settree::utf16le_crlf("<settings><category name=\"Vector Chart\" OnlyDirection=\"1\"/></settings>")));
        assert!(!of(&t), "saved without the key");
        t.section_mut("Vector Chart").set_bool("OnlyDirection", false);
        assert!(!of(&t), "and kept so by another edit");
        let mut t = SetTree::default();
        assert!(t.load_bytes(b"[Vector Chart]\r\nOnlyDirection=0\r\n"));
        assert!(!of(&t), "an ini file");
        let mut t = SetTree::default();
        t.section_mut("Vector Chart");
        let mut back = SetTree::default();
        assert!(back.load_bytes(&t.to_file_bytes()));
        assert!(of(&t) && of(&back), "a section made now");
        let empty = SetNode::default();
        for sec in [None, Some(&empty)] {
            assert_eq!((read_plane_chart(sec, true).view_type, read_frequency_chart(sec, 1000.0, 50.0).show_persents), (1, 0));
        }
    }

    /// The vector diagram's keys: the values and the names are on at first, each is written alone and read back.
    #[test]
    fn the_vector_options_are_on_until_switched_off() {
        let none = read_vector_chart(None);
        assert_eq!((none.show_angles_value, none.show_names, none.only_direction, none.angle_in_radians), (true, true, false, false));
        let mut t = SetTree::default();
        let sec = t.section_mut("Vector Chart");
        let off = VectorChart { show_names: false, ..none.clone() };
        write_vector_chart(sec, &none, &off);
        assert_eq!(sec.attrs.keys().collect::<Vec<_>>(), ["ShowAnglesValue", "ShowNames"], "the changed key and the values' own");
        assert_eq!(read_vector_chart(Some(&*sec)), off);
        let both = VectorChart { show_angles_value: false, ..off.clone() };
        write_vector_chart(sec, &off, &both);
        assert_eq!(read_vector_chart(Some(&*sec)), both);
        write_vector_chart(sec, &both, &none);
        assert_eq!(read_vector_chart(Some(&*sec)), none, "and on again");
    }

    /// `NetFreq`: `%g` joined by ","; read back
    /// into the channel's count, old values past the string kept.
    #[test]
    fn net_freq_round_trip() {
        let mut sec = SetNode::default();
        write_net_freq(&mut sec, &[]);
        assert!(!sec.attrs.contains_key("NetFreq"), "nothing for an empty vector");
        write_net_freq(&mut sec, &[50.0, 49.5]);
        assert_eq!(sec.get_str("NetFreq", ""), "50,49.5");
        assert_eq!(read_net_freq(&sec, 3, &[1.0, 2.0, 3.0]), vec![50.0, 49.5, 3.0]);
        assert_eq!(read_net_freq(&sec, 1, &[]), vec![50.0]);
        assert_eq!(read_net_freq(&SetNode::default(), 3, &[7.0]), vec![7.0], "none: unchanged");
    }

    #[test]
    fn round_trip_through_the_file() {
        let t = sample_tree();
        let mut back = SetTree::default();
        back.load_bytes(&t.to_file_bytes());
        // Loaded nodes carry their `name` attribute.
        assert_eq!(back.section("Oscillogram").unwrap().get_str("name", ""), "Oscillogram");
        assert_eq!(back.section("Oscillogram").unwrap().get_int("DiscretisationFrequensy", 0), 2400);
        let cur = ChannelRec { show_flags: 1, primary_mul: 1.0, secondary_mul: 1.0, alias: String::new(), custom_color: None };
        let ch = read_channel(back.section("Ua").unwrap(), &cur);
        assert_eq!((ch.show_flags, ch.primary_mul, ch.custom_color), (0x45, 1100.0, Some(255)));
        assert_eq!(
            read_calculated(back.section("CalculatedChannels").unwrap()),
            vec![("X".to_string(), "Ua+Ub".to_string()), ("Y".to_string(), "fourie(Ia, 1)".to_string())]
        );
        assert_eq!(read_pairs(back.section("Diff Chart").unwrap(), DIFF_KEYS), vec![PairRec { a: "It".into(), b: "Id".into(), visible: true }]);
        // Items come back per kind in descending order, the CR LF the text
        // was written with kept.
        let c = read_comments(back.section("Comments").unwrap());
        assert_eq!(c.len(), 3);
        assert!(matches!(c[0].kind, CommentKindRec::Level { ref channel, y, from: 3, to: 9 } if channel == "Ua" && y == 1.5));
        assert_eq!(c[1].kind, CommentKindRec::Moment { position: 40 });
        assert_eq!(c[2].kind, CommentKindRec::Moment { position: 12 });
        assert_eq!(c[2].text, "a\r\nb");
        assert!(c[2].locked && c[2].visible && !c[0].visible);
        // The comment writer normalises the CR LF again; the loaded `name`
        // attributes coincide with the keys, so the document is unchanged
        // (the items of each kind in reverse order).
        let mut again = c.clone();
        again.reverse();
        write_comments(back.section_mut("Comments"), &again);
        assert_eq!(back.to_xml(), t.to_xml());
    }

    #[test]
    fn reads_a_hand_made_file_in_the_older_layout() {
        let xml = "<?xml version=\"1.0\" encoding=\"utf-16\"?>\r\n<settings>\r\n\
            \t<category name=\"Comments\">\r\n\
            \t\t<category name=\"Areas\">\r\n\
            \t\t\t<category name=\"Area1\" channelFrom=\"Ia\" channelTo=\"Ic\" positionFrom=\"5\" positionTo=\"50\"/>\r\n\
            \t\t</category>\r\n\
            \t\t<category name=\"Moments\">\r\n\
            \t\t\t<category name=\"Moment1\" position=\"7\" text=\"x &amp;lt; y\"/>\r\n\
            \t\t</category>\r\n\
            \t</category>\r\n\
            \t<category name=\"Vector Chart\" AngleInRadians=\"2\" OnlyDirection=\"1\" AngleChannelName=\"Ua\"/>\r\n\
            \t<category name=\"Frequency Chart\" NumPeriods=\"2\" NumHarmonics=\"40\"/>\r\n\
            \t<category name=\"Circle Chart\"/>\r\n\
            \t<category name=\"View\" XScale=\"0.250000\"/>\r\n\
            \t<category name=\"CalculatedChannels\" Channel0=\"A,Ua\" Channel1=\"bad\" Channel2=\"C,Ub\"/>\r\n\
            </settings>\r\n";
        let mut t = SetTree::default();
        t.load_bytes(&settree::utf16le_crlf(xml));
        let c = read_comments(t.section("Comments").unwrap());
        assert_eq!(
            c[0],
            CommentRec {
                kind: CommentKindRec::Area { channel_from: "Ia".into(), channel_to: "Ic".into(), from: 5, to: 50 },
                text: String::new(),
                locked: false,
                visible: true
            }
        );
        // Unescaped `&amp;` first, then `&lt;`.
        assert_eq!(c[1].text, "x < y");
        let v = read_vector_chart(t.section("Vector Chart"));
        assert_eq!(v, VectorChart { angle_in_radians: false, only_direction: true, show_angles_value: false, angle_channel: "Ua".into(), show_names: true }, "of the keys it lacks the names are on");
        // 1200 Hz / 50 Hz × ½ × 2 periods = 24 harmonics at most.
        let f = read_frequency_chart(t.section("Frequency Chart"), 1200.0, 50.0);
        assert_eq!((f.num_periods, f.num_harmonics, f.show_persents, f.use_rms), (2, 24, 0, false));
        let p = read_plane_chart(t.section("Circle Chart"), false);
        assert_eq!(p, PlaneChart { sights_only: true, show_off: true, view_type: 0, selected_block: String::new(), show_names: true });
        assert!(read_plane_chart(None, true).view_type == 1);
        assert_eq!(read_view(t.section("View")), ViewRec { xscale: Some(0.25), ruler_state: 1, y_analog: 93, sells: true });
        // Three Channel attributes + name: i = 0, 1, 2; "bad" has no comma.
        assert_eq!(read_calculated(t.section("CalculatedChannels").unwrap()), vec![("A".into(), "Ua".into()), ("C".into(), "Ub".into())]);
    }

    #[test]
    fn broken_or_missing_files_load_nothing_and_ini_falls_back() {
        let mut t = SetTree::default();
        t.section_mut("Keep").set_int("a", 1);
        // A syntax error is swallowed: nothing loaded, the tree as it was.
        assert!(!t.load_bytes(&settree::utf16le_crlf("<settings><category name=\"X\" a=1/></settings>")));
        assert!(t.section("Keep").is_some() && t.section("X").is_none());
        // A legacy ini (single-byte) fails the XML reading and is merged.
        assert!(t.load_bytes(b"[Oscillogram]\r\nDiscretisationFrequensy=1000\r\nnokey\r\n=v\r\n"));
        assert_eq!(t.section("Oscillogram").unwrap().get_int("DiscretisationFrequensy", 0), 1000);
        assert!(t.section("Keep").is_some());
        // A non-empty XML root replaces the whole tree.
        assert!(t.load_bytes(&settree::utf16le_crlf("<settings><category name=\"Y\"/></settings>")));
        assert!(t.section("Keep").is_none() && t.section("Y").is_some());
        // Nothing read: no bytes, an empty root, text with no section line (a record's `.cfg`).
        let before = t.clone();
        for b in [Vec::new(), settree::utf16le_crlf("<settings/>"), b"Station,Dev,1999\r\n3,2A,1D\r\nkey=value\r\n".to_vec()] {
            assert!(!t.load_bytes(&b));
            assert_eq!(t, before);
        }
    }

    #[test]
    fn set_path_follows_the_record_base() {
        use std::path::Path;
        assert_eq!(set_path(Path::new("/d/rec.cfg")), Path::new("/d/rec.set"));
        assert_eq!(set_path(Path::new("/d/rec.OSC")), Path::new("/d/rec.set"));
        assert_eq!(set_path(Path::new("/d/rec.cff")), Path::new("/d/rec.set"));
        assert_eq!(set_path(Path::new("/d/rec.dat")), Path::new("/d/rec.dat.set"));
    }

    /// The fault-location settings of an older file (a `WrongPlaceFinding` section) are no part of the program
    /// any more: they load without a word and are kept as read, nested elements included, when the tree is written.
    #[test]
    fn an_unused_wrong_place_finding_section_is_kept_as_read() {
        let xml = "<settings><category name=\"WrongPlaceFinding\" type=\"2\" ver=\"2\" method=\"2\">                   <category name=\"Station1\" In=\"123\"><category comment=\"\" lenght=\"7\" name=\"Section1\" r1=\"0.25\"/></category>                   </category></settings>";
        let mut t = SetTree::default();
        t.load_bytes(&settree::utf16le_crlf(xml));
        let sec = t.section("WrongPlaceFinding").expect("the section is read");
        assert_eq!(sec.attrs.get("method").map(String::as_str), Some("2"));
        let mut back = SetTree::default();
        back.load_bytes(&t.to_file_bytes());
        let sec = back.section("WrongPlaceFinding").expect("and written back");
        assert_eq!(sec.children["Station1"].attrs["In"], "123");
        assert_eq!(sec.children["Station1"].children["Section1"].attrs["r1"], "0.25");
    }

    #[test]
    fn wtof_takes_the_longest_number_prefix() {
        assert_eq!(wtof("  12.5abc"), 12.5);
        assert_eq!(wtof("-3"), -3.0);
        assert_eq!(wtof("1e3"), 1000.0);
        assert_eq!(wtof("1e"), 1.0);
        assert_eq!(wtof("1."), 1.0);
        assert_eq!(wtof(".5"), 0.5);
        assert_eq!(wtof("abc"), 0.0);
        assert_eq!(wtof(""), 0.0);
        assert_eq!(wtof("0,5"), 0.0);
        // Out of range, `_wtof` gives HUGE_VAL, not a shorter prefix.
        assert_eq!(wtof("1e400"), f64::INFINITY);
        assert_eq!(wtof("-1e400"), f64::NEG_INFINITY);
        assert_eq!(wtof("1.8e308"), f64::INFINITY);
    }

    #[test]
    fn wtoi_is_lenient() {
        assert_eq!(wtoi(" 42x"), 42);
        assert_eq!(wtoi("-7"), -7);
        assert_eq!(wtoi("x"), 0);
        assert_eq!(wtoi("99999999999"), i32::MAX);
    }

    /// Categories sharing a name merge (later attributes win,
    /// the rest and the children kept) — at the top level and nested.
    #[test]
    fn same_named_categories_merge() {
        let xml = "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\r\n<settings>\r\n\
            \t<category name=\"View\" A=\"1\" B=\"2\"><category name=\"K\" x=\"1\"/></category>\r\n\
            \t<category name=\"View\" A=\"3\"><category name=\"K\" y=\"2\"/></category>\r\n\
            </settings>\r\n";
        let mut t = SetTree::default();
        t.load_bytes(&settree::utf16le_crlf(xml));
        let v = t.section("View").unwrap();
        assert_eq!((v.get_str("A", ""), v.get_str("B", "")), ("3".to_string(), "2".to_string()));
        let k = v.child("K").unwrap();
        assert_eq!((k.get_str("x", ""), k.get_str("y", "")), ("1".to_string(), "2".to_string()));
    }

    /// UTF-16LE with a BOM, the text as it is: a file as earlier writes left it.
    fn raw_utf16(text: &str) -> Vec<u8> {
        [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect()
    }

    /// The record comment and a review element's text, as a settings tree gives them.
    fn texts(t: &SetTree) -> (String, String) {
        let c = t.section("Comments").unwrap();
        (c.get_str("UserData", ""), read_comments(c)[0].text.clone())
    }

    fn with_texts(user: &str, review: &str) -> SetTree {
        let mut t = SetTree::default();
        write_comments(
            t.section_mut("Comments"),
            &[CommentRec { kind: CommentKindRec::Moment { position: 1 }, text: review.into(), locked: false, visible: true }],
        );
        t.section_mut("Comments").set_str("UserData", user);
        t
    }

    fn read_back(bytes: &[u8]) -> SetTree {
        let mut t = SetTree::default();
        assert!(t.load_bytes(bytes));
        t
    }

    /// #540: a text of several lines is the same, byte for byte, after any number of reads and saves, its line ends
    /// written as CR LF; a lone CR, which is not part of a line end, stays.
    #[test]
    fn a_text_of_several_lines_does_not_grow_with_reads_and_saves() {
        let mut t = with_texts("a\nb\rc\n\nd\r", "e\r\nf\ng");
        let first = t.to_file_bytes();
        // Exactly the document with CR LF for every LF, as a text without CRs has always been written.
        assert_eq!(first, raw_utf16(&t.to_xml().replace('\n', "\r\n")));
        // A line end that has its CR gets no second one.
        assert_eq!(settree::utf16le_crlf("a\r\nb\r\r\nc\rd\n"), raw_utf16("a\r\nb\r\nc\rd\r\n"));
        for round in 1..=4 {
            let back = read_back(&t.to_file_bytes());
            assert_eq!(texts(&back), ("a\r\nb\rc\r\n\r\nd\r".into(), "e\r\nf\r\ng".into()), "round {round}");
            // As the program saves it: the review elements written from what was read.
            let comments = read_comments(back.section("Comments").unwrap());
            t = back;
            write_comments(t.section_mut("Comments"), &comments);
            assert_eq!(t.to_file_bytes(), first, "round {round}");
        }
    }

    /// #540: a file whose line ends have gained CRs reads as one line end each, and is written as if never damaged.
    #[test]
    fn a_damaged_text_heals() {
        let clean = with_texts("a\nb\n\nc\rd", "e\nf");
        let good = clean.to_file_bytes();
        let damaged = raw_utf16(
            &clean
                .to_xml()
                .replace('\n', "\r\n")
                .replace("a\r\nb\r\n\r\nc", "a\r\r\r\r\nb\r\r\n\r\r\r\nc")
                .replace("e\r\nf", "e\r\r\r\nf"),
        );
        assert_ne!(damaged, good);
        let t = read_back(&damaged);
        assert_eq!(texts(&t), ("a\r\nb\r\n\r\nc\rd".into(), "e\r\nf".into()));
        assert_eq!(t.to_file_bytes(), good);
    }
}
