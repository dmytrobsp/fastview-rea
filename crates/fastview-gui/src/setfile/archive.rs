//! The archive of a record («Архів осцилограми (.zip)», #649): its files, its settings and its comment, so that what is
//! unpacked elsewhere opens as the record looks in the tab. Nothing on the disk but the archive is written, and the
//! document stays as it is.

use super::complex::ComplexAs;
use super::save_kind;
use crate::app::{App, ChanKey, Doc};
use crate::dialogs::MsgIcon;
use crate::i18n::tr_args;
use eframe::egui::Color32;
use fvb_core::comtrade::{self, Encoding};
use fvb_core::recset::{self, SetTree};
use fvb_core::Oscillogram;
use std::path::{Path, PathBuf};

/// What goes into the archive: each file with its extension, and what the files do not keep of the document.
pub(crate) struct Packed {
    pub files: Vec<(&'static str, Vec<u8>)>,
    pub notes: Vec<String>,
}

impl App {
    /// The file dialog for the archive of the document with `serial`, and the archive in the file it gives; `typed`: what has been
    /// given in it and was not taken, which it opens with again.
    ///
    /// The file is a `.zip`, whatever the name given: one without the ending gets it (#689). So an archive never takes the
    /// place of a record's file.
    pub(crate) fn ask_archive(&mut self, serial: u64, typed: Option<PathBuf>) {
        let Some(d) = self.doc_by_serial(serial).map(|i| &self.docs[i]) else { return };
        let mut dlg = crate::dialogs::file_dialog().add_filter("ZIP", &["zip"]).set_file_name(format!("{}.zip", d.name));
        if let Some((folder, file)) = typed.as_deref().and_then(|p| Some((p.parent()?, p.file_name()?))) {
            dlg = dlg.set_directory(folder).set_file_name(file.to_string_lossy());
        }
        self.pick(crate::sysdlg::Job::Save(dlg), move |app, _, picked| {
            let Some((asked, _)) = picked else { return };
            let path = match asked.extension() {
                Some(e) if e.eq_ignore_ascii_case("zip") => asked.clone(),
                _ => {
                    let mut name = asked.clone().into_os_string();
                    name.push(".zip");
                    PathBuf::from(name)
                }
            };
            // (The dialog has asked about the name as it was given.)
            if path == asked || !path.exists() {
                return app.write_archive(serial, &path);
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let text = tr_args("prompt-replace-file", &[("count", 1.into()), ("name", name.into())]);
            let owner = crate::sysdlg::owner();
            app.pick(crate::sysdlg::Job::Task(Box::new(move || crate::sysdlg::confirm(&text, owner))), move |app, _, yes| match yes {
                Some(_) => app.write_archive(serial, &path),
                None => app.ask_archive(serial, Some(asked)),
            });
        });
    }

    /// Writes the archive of the document with `serial` to `path`; an archive that is there stays when that fails.
    fn write_archive(&mut self, serial: u64, path: &Path) {
        let Some(ai) = self.doc_by_serial(serial) else { return };
        self.docs[ai].drop_bar_position();
        // (Whatever it says is of something before.)
        self.status.clear();
        let packed = match self.pack_record(ai, App::csv_string) {
            Ok(p) => p,
            Err(e) => return self.dlg.push_alert_icon(e, MsgIcon::Error),
        };
        let name = &self.docs[ai].name;
        let zip = match crate::util::zip_store(&packed.files.into_iter().map(|(ext, b)| (format!("{name}.{ext}"), b)).collect::<Vec<_>>()) {
            Ok(z) => z,
            Err(size) => {
                let size = format!("{:.1}", size as f64 / f64::from(1u32 << 30));
                return self.dlg.push_alert_icon(tr_args("archive-too-large", &[("size", size.into())]), MsgIcon::Error);
            }
        };
        match crate::recfiles::write_all(&[(path.to_path_buf(), zip)]) {
            Ok(()) => {
                self.status = tr_args("status-archived", &[("path", path.display().to_string().into())]);
                if !packed.notes.is_empty() {
                    self.dlg.push_alert(tr_args("archive-notes", &[("notes", packed.notes.join("\n").into())]));
                }
            }
            Err(e) => self.dlg.push_alert(super::failed_save_text(&e.to_string(), path)),
        }
    }

    /// The files of document `di` for the archive. A record that is the one in its file goes in with the file's own bytes
    /// and the settings that Save would write now. Any other one, with channels pasted, merged or deleted, is what Save As
    /// would write in the record's own type, but for the formula channels, which stay formulas in the settings. `csv`: the
    /// table of the values.
    pub(crate) fn pack_record(&mut self, di: usize, csv: impl Fn(&Doc) -> String) -> Result<Packed, String> {
        self.keep_open_edits(di);
        let d = &self.docs[di];
        // (The pasted channels go into a copy: the document stays as it is.)
        let merged = if d.pending.is_empty() {
            None
        } else {
            let mut copy = d.copy_for_save(&Default::default());
            // (All of it is worked out: the table of the values needs it.)
            copy.saving = None;
            copy.merge_pending()?;
            Some(copy)
        };
        let d = merged.as_deref().unwrap_or(d);
        let mut packed = if merged.is_none() && !d.unlike_file().any() { d.packed_as_saved() } else { d.packed_as_new() }?;
        let csv = csv(d).into_bytes();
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
            None => self.written(&self.record_as_in_file(), self.read_enc)?,
        };
        if self.read_by_program(&files[0].1) && self.codepage != self.read_enc {
            // Nobody else's reading of the bytes in the page shown gives the names that are shown.
            return self.packed_as_new();
        }
        self.settle_for_others(&mut t, self.codepage, &files[0].1);
        files.extend(self.comment_and_settings(t));
        Ok(Packed { files, notes: Vec::new() })
    }

    /// The document as a new record.
    fn packed_as_new(&self) -> Result<Packed, String> {
        let complex = self.complex_formulas();
        let mut notes = self.ohm_notes(&self.ohm_limits_but(&complex, ComplexAs::One, None, true));
        let [_, lost] = self.complex_names(&[], &complex);
        if !lost.is_empty() {
            notes.push(tr_args("archive-note-angle", &[("names", lost.into())]));
        }
        let mut new = self.record_with(ComplexAs::One, true);
        let (record, _) = new.record(self, None);
        if !new.lost.is_empty() {
            notes.push(tr_args("save-note-angle-merged", &[("names", new.names_lost().into())]));
        }
        let mut files = self.written(&record, new.codepage)?;
        let mut t = new.tree;
        self.settle_for_others(&mut t, new.codepage, &files[0].1);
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
        recset::note_record(&mut t, Path::new(&format!("{}.{}", self.name, if self.is_cff() { "cff" } else { "cfg" })));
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
        comtrade::cff_with_comment(&bytes, &crate::recdlg::section_of_comment(now), self.osc.rest_enc).unwrap_or(bytes)
    }

    /// The bytes of the document's record file, or of its two ones, when they are there and hold its record still.
    fn files_there(&self) -> Option<Vec<(&'static str, Vec<u8>)>> {
        let file = self.rec_path.as_ref().filter(|p| save_kind(p).is_some())?;
        // (One on a share that is gone is not there.)
        crate::samefile::soon(file, |f| f.exists()).filter(|there| *there)?;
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
            && analog.iter().zip(&rec.analog).all(|(&i, c)| (&c.samples, &c.raw_unit, c.a, c.b, c.skew) == (&o.analog[i].samples, &o.analog[i].raw_unit, o.analog[i].a, o.analog[i].b, o.analog[i].skew))
            && digital.iter().zip(&rec.digital).all(|(&k, c)| c.samples == o.digital[k].samples)
    }

    /// The colours that a channel has by its place in the list are kept in the settings `t` where an open would give another
    /// one: the places may have changed since.
    fn keep_colours(&self, t: &mut SetTree) {
        let mut keep = |key: &str, color: Color32| {
            let s = t.section_mut(key);
            s.set_bool("CustomColorSet", true);
            s.set_int("colorCustom", super::colorref(color) as i32);
        };
        // (A copy has its colour as its own one.)
        for (k, place) in self.places_at_open() {
            match k {
                ChanKey::Analog(i) => {
                    let (a, v) = (&self.osc.analog[i], &self.chans[i]);
                    if !v.custom_color && v.color != crate::app::channel_color(&a.id, &a.phase, place) {
                        keep(&self.file_key(i), v.color);
                    }
                }
                ChanKey::Computed(j) => {
                    let c = &self.computed[j];
                    if !c.custom_color && c.color != crate::app::channel_color(&c.name, "", place) {
                        keep(c.def_name(), c.color);
                    }
                }
                ChanKey::Digital(_) | ChanKey::Axis(_) => {}
            }
        }
    }

    /// Whether the record has been read in UTF-8 or KOI8-R because the program is set so: the file, `head` the one with the
    /// names, does not say it, and a program that is not reads it in 1251.
    fn read_by_program(&self, head: &[u8]) -> bool {
        let text = &head[..head.iter().position(|b| *b == 0).unwrap_or(head.len())];
        !matches!(self.read_enc, Encoding::Cp1251 | Encoding::Cp866) && comtrade::cfg_utf8(text, self.is_cff()).is_none()
    }

    /// The settings `t` say the code page of the names, `page`, for a program that reads records in 1251, as it does where
    /// nobody has set it otherwise, when this one reads them otherwise. (The channels' sections are found there: their keys are
    /// the names' bytes.)
    fn settle_for_others(&self, t: &mut SetTree, page: Encoding, head: &[u8]) {
        if self.read_by_program(head) {
            super::write_codepage(t.section_mut("Oscillogram"), super::cp_code(page), page, Encoding::Cp1251);
        }
    }
}
