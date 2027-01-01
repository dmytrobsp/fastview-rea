//! The archive of a record («Архів осцилограми (.zip)», #649): its files, its settings and its comment, so that what is
//! unpacked elsewhere opens as the record looks in the tab. Nothing on the disk but the archive is written, and the
//! document stays as it is.

use super::complex::ComplexAs;
use super::save_kind;
use crate::app::{App, ChanKey, Doc};
use eframe::egui::Color32;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::recset::{self, SetTree};
use fvb_core::Oscillogram;

/// What goes into the archive: each file with its extension, and what the files do not keep of the document.
pub(crate) struct Packed {
    pub files: Vec<(&'static str, Vec<u8>)>,
    pub notes: Vec<String>,
}

impl App {
    /// The files of document `di` for the archive. A record that is the one in its file goes in with the file's own bytes
    /// and the settings that Save would write now. Any other one, with channels pasted, merged or deleted, is what Save As
    /// would write in the record's own type, but for the formula channels, which stay formulas in the settings. `csv`: the
    /// table of the values.
    pub(crate) fn pack_record(&mut self, di: usize, csv: impl Fn(&Doc) -> String) -> Result<Packed, String> {
        self.keep_open_edits(di);
        let d = &mut self.docs[di];
        let before = if d.pending.is_empty() { None } else { Some(d.put_pasted_in()?) };
        let packed = if before.is_none() && !d.unlike_file().any() { d.packed_as_saved() } else { d.packed_as_new() };
        let csv = csv(d).into_bytes();
        if let Some(b) = before {
            d.put_back(b);
        }
        let mut packed = packed?;
        packed.files.push(("csv", csv));
        Ok(packed)
    }
}

impl Doc {
    /// The kind of the document's record file: one `.cff`, or `.cfg` and `.dat`.
    fn is_cff(&self) -> bool {
        self.rec_path.as_ref().or(self.path.as_ref()).and_then(|p| save_kind(p)) == Some(".cff")
    }

    /// The record of the document's file, with what has been set for it and not saved yet.
    fn packed_as_saved(&self) -> Result<Packed, String> {
        let mut t = self.set.tree.clone();
        self.store_settings(&mut t, false);
        self.keep_colours(&mut t);
        let mut files = match self.files_there() {
            Some(files) if self.is_cff() => files.into_iter().map(|(ext, b)| (ext, self.with_own_comment(b))).collect(),
            Some(files) => files,
            // (Gone from the disk, changed there since, or never there.)
            None => self.written(&self.record_as_in_file(), self.codepage)?,
        };
        let names = self.name_raw.iter().skip(2).map(|r| r.bytes.clone()).collect::<Vec<_>>();
        self.settle_for_others(&mut t, &self.file_keys(), &names, self.codepage, &files[0].1);
        files.extend(self.comment_and_settings(t));
        Ok(Packed { files, notes: Vec::new() })
    }

    /// The document as a new record.
    fn packed_as_new(&self) -> Result<Packed, String> {
        let complex = self.complex_formulas();
        let mut notes = self.ohm_notes(&self.ohm_limits_but(&complex, ComplexAs::One, None, true));
        let [_, lost] = self.complex_names(&complex);
        if !lost.is_empty() {
            notes.push(crate::i18n::tr_args("archive-note-angle", &[("names", lost.into())]));
        }
        let mut new = self.record_with(ComplexAs::One, true);
        let (record, _) = new.record(self, None);
        let mut files = self.written(&record, new.codepage)?;
        let mut t = new.tree;
        let names = new.names.iter().map(|n| comtrade::encode_text(n, new.codepage)).collect::<Vec<_>>();
        self.settle_for_others(&mut t, &new.set_keys, &names, new.codepage, &files[0].1);
        files.extend(self.comment_and_settings(t));
        Ok(Packed { files, notes })
    }

    /// The record `rec` as its files, in the kind of the document's.
    fn written(&self, rec: &Oscillogram, names: Encoding) -> Result<Vec<(&'static str, Vec<u8>)>, String> {
        if self.is_cff() {
            return Ok(vec![("cff", self.cff_file(rec, self.new_comment(), names)?)]);
        }
        let (cfg, dat) = comtrade::write(rec, names);
        Ok(vec![("cfg", cfg), ("dat", dat)])
    }

    /// The `.hdr` of a `.cfg` with the comment, and the settings `t`, which have it too when it is not plain ASCII: what
    /// opens the record elsewhere has to guess the code page of the `.hdr`.
    fn comment_and_settings(&self, mut t: SetTree) -> Vec<(&'static str, Vec<u8>)> {
        let comment = self.new_comment();
        let mut files = Vec::new();
        if let Some(text) = comment {
            let c = t.section_mut("Comments");
            if !text.is_ascii() && !c.attrs.contains_key("UserData") {
                c.set_str("UserData", &text);
            }
            if !self.is_cff() {
                files.extend(self.comment_bytes(text).map(|b| ("hdr", b)));
            }
        }
        recset::note_record(&mut t, std::path::Path::new(&format!("{}.{}", self.name, if self.is_cff() { "cff" } else { "cfg" })));
        files.push(("set", t.to_file_bytes()));
        files
    }

    /// The document's `.cff` file `bytes` with the comment as it is now.
    fn with_own_comment(&self, bytes: Vec<u8>) -> Vec<u8> {
        let plain = |t: &str| t.replace('\r', "");
        let now = self.new_comment().unwrap_or_default();
        let now = now.trim_start_matches('\u{FEFF}');
        if plain(now) == plain(crate::recdlg::comment_of_section(self.cff.hdr.as_deref().unwrap_or_default())) {
            return bytes;
        }
        comtrade::cff_with_comment(&bytes, &crate::recdlg::section_of_comment(now)).unwrap_or(bytes)
    }

    /// The bytes of the document's record file, or of its two ones, when they are there and hold its record still.
    fn files_there(&self) -> Option<Vec<(&'static str, Vec<u8>)>> {
        let file = self.rec_path.as_ref().filter(|p| save_kind(p).is_some())?;
        let (files, rec) = if self.is_cff() {
            let b = std::fs::read(file).ok()?;
            let (rec, _) = comtrade::parse_cff(&b, self.read_enc).ok()?;
            (vec![("cff", b)], rec)
        } else {
            let (cfg, dat) = comtrade::sibling_paths(file).ok()?;
            let (cfg, dat) = (std::fs::read(cfg).ok()?, std::fs::read(dat).ok()?);
            let rec = comtrade::parse_files(&cfg, &dat, self.read_enc).ok()?;
            (vec![("cfg", cfg), ("dat", dat)], rec)
        };
        self.is_record(&rec).then_some(files)
    }

    /// Whether `rec`, read from a file, is the document's record: its samples, its times, and its names by their bytes.
    fn is_record(&self, rec: &Oscillogram) -> bool {
        let of_file = |k: &ChanKey| !self.copied(*k);
        let analog: Vec<usize> = (0..self.osc.analog.len()).filter(|i| of_file(&ChanKey::Analog(*i))).collect();
        let digital: Vec<usize> = (0..self.osc.digital.len()).filter(|i| of_file(&ChanKey::Digital(*i))).collect();
        let o = &self.osc;
        if (rec.analog.len(), rec.digital.len()) != (analog.len(), digital.len()) || self.name_raw.len() != 2 + o.analog.len() + o.digital.len() {
            return false;
        }
        let places = [0, 1].into_iter().chain(analog.iter().map(|i| 2 + i)).chain(digital.iter().map(|k| 2 + o.analog.len() + k));
        let names = [&rec.station, &rec.device].into_iter().chain(rec.analog.iter().map(|c| &c.id)).chain(rec.digital.iter().map(|c| &c.id));
        (&rec.time, rec.rev_year, &rec.format, &rec.stamps) == (&o.time, o.rev_year, &o.format, &o.stamps)
            && places.zip(names).all(|(p, n)| self.name_raw[p].bytes == comtrade::encode_text(n, self.read_enc))
            && analog.iter().zip(&rec.analog).all(|(&i, c)| (&c.samples, &c.raw_unit, c.a, c.b) == (&o.analog[i].samples, &o.analog[i].raw_unit, o.analog[i].a, o.analog[i].b))
            && digital.iter().zip(&rec.digital).all(|(&k, c)| c.samples == o.digital[k].samples)
    }

    /// The colours that a channel has by its place in the list or by its name are kept in the settings `t` where an open
    /// would give another one: it goes by the name in the file, and the places may have changed since.
    fn keep_colours(&self, t: &mut SetTree) {
        let places = self.places_at_open();
        let place = |k: ChanKey| places.iter().find(|p| p.0 == k).map(|p| p.1);
        let by = |color: Color32, names: &[&str], phase: &str, place: Option<usize>| place.is_some_and(|p| names.iter().all(|n| color == crate::app::channel_color(n, phase, p)));
        let mut keep = |key: &str, color: Color32| {
            let s = t.section_mut(key);
            s.set_bool("CustomColorSet", true);
            s.set_int("colorCustom", super::colorref(color) as i32);
        };
        for (i, v) in self.chans.iter().enumerate().filter(|(_, v)| !v.custom_color) {
            // (A copy has its original's.)
            let of = v.copying.of.and_then(|m| self.chans.iter().position(|c| c.copying.mark == Some(m))).unwrap_or(i);
            let (a, file) = (&self.osc.analog[of], self.name_raw.get(2 + of).map(|r| comtrade::decode_bytes(&r.bytes, self.read_enc)).unwrap_or_default());
            if !by(v.color, &[&a.id, &file], &a.phase, place(ChanKey::Analog(of))) {
                keep(&self.file_key(i), v.color);
            }
        }
        for (j, c) in self.computed.iter().enumerate().filter(|(_, c)| !c.custom_color) {
            if !by(c.color, &[&c.name, c.def_name()], "", place(ChanKey::Computed(j))) {
                keep(c.def_name(), c.color);
            }
        }
    }

    /// The settings `t` say the code page of the names, and have the channels' sections under the keys, for a program that
    /// reads records in 1251, as it does where nobody has set it otherwise, when this one reads them in another encoding
    /// and the file, `head` the one with the names, does not say its own. `keys`, `names`: the sections of the file's
    /// channels, and the names' bytes.
    fn settle_for_others(&self, t: &mut SetTree, keys: &[String], names: &[Vec<u8>], page: Encoding, head: &[u8]) {
        let text = &head[..head.iter().position(|b| *b == 0).unwrap_or(head.len())];
        if matches!(self.read_enc, Encoding::Cp1251 | Encoding::Cp866) || comtrade::cfg_utf8(text, self.is_cff()).is_some() {
            return;
        }
        super::write_codepage(t.section_mut("Oscillogram"), super::cp_code(page), page, Encoding::Cp1251);
        let all: Vec<String> = [&self.osc.station, &self.osc.device].into_iter().map(|n| comtrade::encode_text(n, self.read_enc)).chain(names.iter().cloned()).map(|b| comtrade::decode_bytes(&b, Encoding::Cp1251)).collect();
        let there = super::new_record::section_keys(&all.iter().map(String::as_str).collect::<Vec<_>>(), Encoding::Cp1251, Encoding::Cp1251);
        for (here, there) in keys.iter().zip(there).filter(|(a, b)| *a != b) {
            if let (Some(s), None) = (t.section(here).cloned(), t.section(&there)) {
                t.sections.insert(there, s);
            }
        }
    }
}
