//! Record-level dialogs: «Параметри осцилограми»
//! (`Command::FileParams`), «Налаштування програми» (`Command::Settings`),
//! the record comment editor (`Command::HdrComment`, the comment dialog
//! in record mode). Also the per-channel primary/secondary switch
//! (`Command::SetPrimaryValues`) and the full recompute those commands trigger.

use crate::app::{App, Doc};
use crate::i18n::{tr, tr_args};
use eframe::egui;
use fvb_core::comtrade::{self, Encoding};

/// State of the dialogs and bars of this module and `chandlg`.
#[derive(Debug, Clone)]
pub struct DialogState {
    /// `Settings Parameters/Dst folder` (default "").
    pub dst_folder: String,
    /// `Settings Parameters/UTC for Comtrade2013` (default on).
    pub utc_2013: bool,
    pub file_params: Option<FileParamsDlg>,
    pub settings: Option<SettingsDlg>,
    pub hdr_edit: Option<HdrEdit>,
    pub channels: Option<crate::chandlg::ChannelsDlg>,
    pub coef: Option<crate::chandlg::CoefDlg>,
    /// «Границі відображення» (#533).
    pub limits: Option<crate::limits_dlg::LimitsDlg>,
    /// An added time axis being renamed (#357).
    pub axis_name: Option<crate::axis_page::AxisNameDlg>,
    /// The question about the channels computed from those to be deleted (#584).
    pub delete: Option<crate::setfile::DeleteBox>,
    /// Message boxes (MB_OK) waiting for OK, shown one
    /// after another in the order the modal boxes and the posted errors
    /// come.
    pub alerts: std::collections::VecDeque<(String, crate::dialogs::MsgIcon)>,
    /// Frames the front box has been up (a box takes keys from its second
    /// frame: the key that raised it is not also its answer).
    pub alert_frames: u32,
    /// The offer to change the names' encoding that follows the bad-name box (#321).
    pub names_offers: std::collections::VecDeque<NamesOffer>,
}

/// The code pages a record's names can be read in, as the offer lists them (#321): the two the
/// «Кодування» combo has and the program's other two encodings.
pub const OFFER_CODEPAGES: [(Encoding, &str); 4] =
    [(Encoding::Cp866, "866 MS-DOS"), (Encoding::Cp1251, "Windows-1251"), (Encoding::Utf8, "UTF-8"), (Encoding::Koi8r, "KOI8-R")];

/// The box of a bad channel name (`ExprError::BadChannelName`): its text in the interface language.
pub fn msg_bad_channel_name() -> String {
    crate::i18n::tr(fvb_core::ExprError::BadChannelName(String::new()).key())
}

/// #321: after the bad-name box, which code page reads the record's channel names right. Each entry is a
/// code page with how the record's first non-ASCII channel names read in it.
#[derive(Debug, Clone)]
pub struct NamesOffer {
    /// The document it is about ([`Doc::serial`]: its index moves when another closes).
    pub doc: u64,
    /// The chosen code page.
    pub choice: Encoding,
    pub rows: Vec<(Encoding, &'static str, String)>,
}

impl DialogState {
    /// Queue an MB_OK box with the exclamation icon (the icon a box gets when
    /// its caller names none).
    pub fn push_alert(&mut self, msg: impl Into<String>) {
        self.push_alert_icon(msg, crate::dialogs::MsgIcon::Exclamation);
    }

    pub fn push_alert_icon(&mut self, msg: impl Into<String>, icon: crate::dialogs::MsgIcon) {
        self.alerts.push_back((msg.into(), icon));
    }

    /// The box shown now.
    #[cfg(test)]
    pub fn alert(&self) -> Option<&str> {
        self.alerts.front().map(|(m, _)| m.as_str())
    }
}

impl Default for DialogState {
    fn default() -> Self {
        DialogState {
            dst_folder: String::new(),
            utc_2013: true,
            file_params: None,
            settings: None,
            hdr_edit: None,
            channels: None,
            coef: None,
            limits: None,
            axis_name: None,
            delete: None,
            alerts: Default::default(),
            alert_frames: 0,
            names_offers: Default::default(),
        }
    }
}

/// The record parameters dialog's edits: the sample-rate combo text and the correction choice.
#[derive(Debug, Clone)]
pub struct FileParamsDlg {
    pub rate_text: String,
    pub correction: usize,
    /// A refused rate: the field takes the focus again.
    pub fail: bool,
}

/// The program settings dialog's edits (applied on OK).
#[derive(Debug, Clone)]
pub struct SettingsDlg {
    pub dst_folder: String,
    pub utc: bool,
    pub encoding: Encoding,
    /// The interface language chosen in the list (a code; applied on OK, #348).
    pub language: String,
}

/// The bytes of a name that the guess of the code page counts: not a 0xA0 at an end, which may be a blank.
pub(crate) fn guessed(name: &[u8]) -> &[u8] {
    let from = name.iter().position(|&b| b != 0xA0).unwrap_or(name.len());
    let to = name.iter().rposition(|&b| b != 0xA0).map_or(from, |p| p + 1);
    &name[from..to]
}

/// The bytes of the `.hdr` file beside the record `record`.
pub(crate) fn comment_file(record: &std::path::Path) -> Option<Vec<u8>> {
    ["hdr", "HDR", "Hdr"].iter().find_map(|e| std::fs::read(record.with_extension(e)).ok())
}

/// The text of the HDR section of a `.cff` with the comment `t`: CR LF lines, and a line end after them, which is the
/// section's own and no part of the comment (#685).
pub(crate) fn section_of_comment(t: &str) -> String {
    if t.is_empty() { String::new() } else { t.replace("\r\n", "\n").replace('\n', "\r\n") + "\r\n" }
}

/// The comment in the HDR section `t` of a `.cff` ([`section_of_comment`]).
pub(crate) fn comment_of_section(t: &str) -> &str {
    t.strip_suffix('\n').map_or(t, |t| t.trim_end_matches('\r'))
}

/// `record` is a `.cff` with a `.cfg` of the same name beside it.
fn cff_beside_cfg(record: &std::path::Path) -> bool {
    record.extension().is_some_and(|e| e.eq_ignore_ascii_case("cff")) && ["cfg", "CFG", "Cfg"].iter().any(|e| record.with_extension(e).is_file())
}

/// The comment dialog in record mode: the `.hdr` text and its code page.
#[derive(Debug, Clone)]
pub struct HdrEdit {
    pub text: String,
}

/// `Display Encoding` codes of the program settings' encoding radios:
/// 0 UTF-8 (65001), 1 Windows-1251, 2 IBM866, 3 KOI8-R (20866). No auto.
pub const ENCODINGS: [(Encoding, &str); 4] =
    [(Encoding::Utf8, "UTF-8"), (Encoding::Cp1251, "Windows-1251"), (Encoding::Cp866, "IBM866"), (Encoding::Koi8r, "KOI8-R")];

pub fn encoding_code(e: Encoding) -> u8 {
    ENCODINGS.iter().position(|(x, _)| *x == e).unwrap_or(1) as u8
}

pub fn encoding_of(code: u8) -> Encoding {
    ENCODINGS.get(code as usize).map_or(Encoding::Cp1251, |(e, _)| *e)
}

/// The fixed sample-rate lists of the file parameters combo.
pub fn rate_list(line_freq: f64) -> &'static [u32] {
    const F50: [u32; 27] = [
        160000, 80000, 40000, 32000, 20000, 19200, 16000, 10000, 9600, 8000, 6400, 5000, 4800, 4000, 3200, 2500, 2400,
        2000, 1600, 1200, 1000, 800, 600, 500, 400, 300, 200,
    ];
    const F60: [u32; 27] = [
        192000, 96000, 48000, 38400, 24000, 23040, 19200, 11520, 9600, 7680, 6000, 5760, 4800, 3840, 3340, 3000, 2880,
        2400, 1920, 1440, 1200, 960, 720, 600, 480, 360, 240,
    ];
    if line_freq == 50.0 {
        &F50
    } else if line_freq == 60.0 {
        &F60
    } else {
        &[]
    }
}

/// «Тривалість»: the record duration, `%g` (`fileparams-duration-value`).
pub fn duration_text(osc: &comtrade::Oscillogram) -> String {
    tr_args("fileparams-duration-value", &[("duration", fvb_core::views::fmt_g(osc.duration()).into())])
}

/// «Зсув часу каналів»: the skews of the analog channels, from the least to the largest, and how many of them are damaged numbers,
/// which do not count ([`comtrade::Oscillogram::counted_skew_us`]); `None` where no channel has one.
pub fn skew_text(osc: &comtrade::Oscillogram) -> Option<String> {
    let skews = || osc.analog.iter().map(|c| c.skew);
    if skews().all(|s| s == 0.0) {
        return None;
    }
    let text = |v: f64| crate::i18n::Arg::from(fvb_core::views::fmt_gp(v, 6).replace('-', "−"));
    if skews().all(|s| s == osc.common_skew) {
        return Some(tr_args("fileparams-skew-alike", &[("value", text(osc.common_skew))]));
    }
    let left = |i: usize| osc.analog[i].skew != osc.common_skew && osc.counted_skew_us(i) == 0.0;
    let (least, most) = skews().enumerate().filter(|(i, _)| !left(*i)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), (_, s)| (a.min(s), b.max(s)));
    let key = if least < 0.0 && most != least { "fileparams-skew-signed" } else if most != least { "fileparams-skew-range" } else { "fileparams-skew-one" };
    let range = (least.is_finite() && (least, most) != (0.0, 0.0)).then(|| tr_args(key, &[("least", text(least)), ("most", text(most))]));
    let count = (0..osc.analog.len()).filter(|i| left(*i)).count();
    let not = (count > 0).then(|| tr_args("fileparams-skew-left", &[("count", count.into())]));
    Some(range.into_iter().chain(not).collect::<Vec<_>>().join("; "))
}

/// The bar's / dialog's start and trigger texts.
pub fn stamp_texts(osc: &comtrade::Oscillogram, utc: bool) -> (String, String) {
    let s = &osc.stamps;
    (
        comtrade::format_stamp(&s.start_date, &s.start_time, osc.rev_year, &s.time_code, &s.local_code, utc, &crate::i18n::tr),
        comtrade::format_stamp(&s.trigger_date, &s.trigger_time, osc.rev_year, &s.time_code, &s.local_code, utc, &crate::i18n::tr),
    )
}

/// Code-page combo of the record parameters and comment dialogs (0 «866 MS-DOS», 1 «Windows-1251»).
const CODEPAGES: [(Encoding, &str); 2] = [(Encoding::Cp866, "866 MS-DOS"), (Encoding::Cp1251, "Windows-1251")];

/// The «Кодування» entries for a record read in `read`: the two
/// code pages (866, 1251) and the encoding of a record read in UTF-8 or
/// KOI8-R as a third, so it shows as current and a switch away can come
/// back (the names re-decoded from their bytes as read).
pub fn codepage_items(read: Encoding) -> Vec<(Encoding, &'static str)> {
    let mut v = CODEPAGES.to_vec();
    if let Some(e) = ENCODINGS.iter().find(|(e, _)| *e == read && !matches!(read, Encoding::Cp1251 | Encoding::Cp866)) {
        v.push(*e);
    }
    v
}

/// The width in dialog units of «Параметри осцилограми»' code page and correction combos. The template's 80 is
/// kept for the first; in Inter (a wide face) the no-correction entry and the long code page names need more, so both
/// are 120 (the dialog is 347 wide, the combos start at 119 and 121).
const FILE_PARAMS_COMBO_W: i32 = 120;

/// [`codepage_items`] and (#321) the code page the offer after a bad-name box put the record in when
/// the list has none for it (UTF-8 or KOI8-R on a record read in 1251 / 866), so it shows as current.
pub fn codepage_items_for(read: Encoding, current: Encoding) -> Vec<(Encoding, &'static str)> {
    let mut v = codepage_items(read);
    if !v.iter().any(|(e, _)| *e == current) {
        if let Some(e) = ENCODINGS.iter().find(|(e, _)| *e == current) {
            v.push(*e);
        }
    }
    v
}

/// A name's bytes as read (in `read`) shown in the record code page `cp`
/// ([`Doc::set_codepage`]). Read in 1251 / 866: the bytes decoded in `cp`,
/// the pseudo-graphics best-fitted. Read in UTF-8 / KOI8-R
/// (the encoding is kept, `Doc::init_record_text`): the code pages'
/// strings over the names as read — 1251 is ANSI, the text narrowed
/// to 1251 (Windows' best fit, «√» → «v», then «?» for a
/// character with none), 866 is OEM, those
/// bytes read as 866 —, and the record's own encoding the names as read,
/// nothing best-fitted.
///
/// Read in 1251 / 866, a blank of the page shown at an end is none of the name: the byte 0xA0 in 1251, which is «а» in 866 (#652),
/// and 0xFF in 866, which is «я» in 1251.
pub fn decode_name(bytes: &[u8], read: Encoding, cp: Encoding) -> String {
    let name = decode_name_whole(bytes, read, cp);
    let pages = [Encoding::Cp1251, Encoding::Cp866];
    if pages.contains(&read) && pages.contains(&cp) && (name.starts_with('\u{a0}') || name.ends_with('\u{a0}')) {
        return name.trim_matches(|c: char| c == '\u{a0}' || c.is_ascii_whitespace()).to_string();
    }
    name
}

/// [`decode_name`] with the blanks at the ends.
pub fn decode_name_whole(bytes: &[u8], read: Encoding, cp: Encoding) -> String {
    let fit = |s: String| s.chars().map(comtrade::best_fit_1251).collect::<String>();
    if matches!(read, Encoding::Cp1251 | Encoding::Cp866) {
        return fit(comtrade::decode_bytes(bytes, cp));
    }
    let as_read = comtrade::decode_bytes(bytes, read);
    let ansi = || comtrade::recode(&fit(as_read.clone()), Encoding::Cp1251, Encoding::Cp1251);
    match cp {
        _ if cp == read => as_read.clone(),
        Encoding::Cp1251 => ansi(),
        Encoding::Cp866 => fit(comtrade::recode(&ansi(), Encoding::Cp1251, Encoding::Cp866)),
        _ => fit(comtrade::decode_bytes(bytes, cp)),
    }
}

/// The bytes as read of a name shown in `from` when none are kept (a new
/// channel, a file name): its text in `from`'s code page for a record read
/// in 1251 / 866; for one read in UTF-8 / KOI8-R its text taken back to the
/// names as read ([`decode_name`]'s 866 undone to 1251) in `read`.
pub fn name_bytes_of(name: &str, read: Encoding, from: Encoding) -> Vec<u8> {
    if matches!(read, Encoding::Cp1251 | Encoding::Cp866) {
        return comtrade::encode_text(name, from);
    }
    let as_read = if from == Encoding::Cp866 { comtrade::decode_bytes(&comtrade::encode_shown(name, Encoding::Cp866), Encoding::Cp1251) } else { name.to_string() };
    comtrade::encode_text(&as_read, read)
}

/// The raw bytes of a name taken as shown now in `shown` (a pasted lane,
/// #7): for a record read in 1251 / 866 the shown text's bytes in that
/// code page, a best-fitted pseudo-graphic as the 866 byte read so
/// ([`comtrade::encode_shown`]); for one read in UTF-8 / KOI8-R the bytes
/// as read ([`name_bytes_of`]).
pub fn shown_bytes_of(name: &str, read: Encoding, shown: Encoding) -> Vec<u8> {
    if matches!(read, Encoding::Cp1251 | Encoding::Cp866) {
        return comtrade::encode_shown(name, shown);
    }
    name_bytes_of(name, read, shown)
}

/// The kept name of one added to a record (a pasted lane, a merged channel):
/// `bytes` is the name taken to the record's bytes. A name that does not
/// come back from them is kept as an alias, so it survives «Кодування» as
/// typed (#81; kept as bytes only, such letters would turn into «?»).
/// What "come back" means depends on the record: read in UTF-8 /
/// KOI8-R, the bytes are the record's own encoding, so the name must decode
/// from them in that encoding (KOI8-R has no і ї є ґ; UTF-8 holds all);
/// read in 1251 / 866, the bytes are in the code page shown now, so the
/// name must decode from them there (shown in 866: no і; a name it holds
/// stays a plain name and reads back as its bytes do).
pub fn added_name(name: &str, bytes: Vec<u8>, read: Encoding, shown: Encoding) -> crate::app::RawName {
    let alias = if matches!(read, Encoding::Cp1251 | Encoding::Cp866) {
        decode_name(&bytes, read, shown) != name
    } else {
        // Shown in 866 the names are the OEM view of the bytes as read
        // (`decode_name`); elsewhere the name is the bytes as read.
        if shown == Encoding::Cp866 { decode_name(&bytes, read, shown) != name } else { comtrade::decode_bytes(&bytes, read) != name }
    };
    crate::app::RawName { bytes, seen: name.to_string(), alias }
}

/// How many names the offer shows per code page.
const OFFER_NAMES: usize = 4;

impl Doc {
    /// The bytes as read of the channel names a code page can change (#321): the analog then the digital
    /// ones that are not aliases and have a non-ASCII byte, the first [`OFFER_NAMES`]: the kept bytes while they
    /// are in step with the names, else the shown names taken back to bytes ([`shown_bytes_of`]).
    fn offer_name_bytes(&self) -> Vec<Vec<u8>> {
        let names: Vec<&str> = self.osc.analog.iter().map(|c| c.id.as_str()).chain(self.osc.digital.iter().map(|c| c.id.as_str())).collect();
        let aligned = self.name_raw.len() == 2 + names.len();
        (0..names.len())
            .filter_map(|k| {
                if aligned {
                    let r = &self.name_raw[2 + k];
                    (!r.alias).then(|| r.bytes.clone())
                } else {
                    Some(shown_bytes_of(names[k], self.read_enc, self.codepage))
                }
            })
            .filter(|b| b.iter().any(|&x| x >= 0x80))
            .take(OFFER_NAMES)
            .collect()
    }

    /// The offer after the bad-name box (#321): `None` when no name can be an encoding's doing (all ASCII,
    /// or every code page reads them alike).
    pub fn names_offer(&self) -> Option<NamesOffer> {
        let bytes = self.offer_name_bytes();
        if bytes.is_empty() {
            return None;
        }
        let rows: Vec<(Encoding, &'static str, String)> = OFFER_CODEPAGES
            .into_iter()
            .map(|(cp, label)| {
                let names: Vec<String> = bytes.iter().map(|b| decode_name(b, self.read_enc, cp).trim_end().to_string()).collect();
                let mut text = names.join(" | ");
                if text.chars().count() > 56 {
                    text = text.chars().take(55).collect::<String>() + "\u{2026}";
                }
                (cp, label, text)
            })
            .collect();
        if rows.iter().all(|r| r.2 == rows[0].2) {
            return None;
        }
        Some(NamesOffer { doc: self.serial, choice: self.codepage, rows })
    }

    /// `Command::SetPrimaryValues`' check rule: the radio follows channel 0.
    pub fn primary_values(&self) -> bool {
        self.chans.first().is_some_and(|c| c.primary)
    }

    /// `Command::SetPrimaryValues`' check: from the first analog channel;
    /// `None` (neither checked) with no analog channel.
    pub fn primary_shown(&self) -> Option<bool> {
        self.chans.first().map(|c| c.primary)
    }

    /// The raw bytes the code-page guess reads (station and recorder, then
    /// every channel name appended), each without a byte 0xA0 at its ends: it
    /// may be a blank ([`guessed`]).
    fn name_bytes(&self) -> Vec<u8> {
        let names = [self.osc.station.as_str(), self.osc.device.as_str()]
            .into_iter()
            .chain(self.osc.analog.iter().map(|c| c.id.as_str()))
            .chain(self.osc.digital.iter().map(|c| c.id.as_str()));
        names.flat_map(|n| guessed(&comtrade::encode_text(n, self.codepage)).to_vec()).collect()
    }

    /// After a file is read: the names are decoded with the program encoding
    /// (or the UTF-8 a `.cfg` fixes itself, `comtrade::cfg_utf8`). The
    /// record code page is OEM / ANSI (0 / 1: «866 MS-DOS» /
    /// «Windows-1251»; ANSI the names as read, OEM their ANSI bytes read
    /// as 866), guessed from the names at every open, the `.set`'s
    /// `Oscillogram/Codepage` winning. The guess is made for a
    /// record read in 1251 or 866; one read in UTF-8 or KOI8-R keeps that
    /// encoding — its real one, which «Кодування» shows and can pick back
    /// (`codepage_items`; a guess would say ANSI, the names as read, for
    /// Cyrillic names). The `.hdr` text comes from the `.cff`
    /// section or the sibling `.hdr` file.
    pub fn init_record_text(&mut self, program: Encoding) {
        let enc = self.osc.text_enc.unwrap_or(program);
        self.codepage = enc;
        self.read_enc = enc;
        if matches!(enc, Encoding::Cp1251 | Encoding::Cp866) {
            let cp = comtrade::detect_codepage(&self.name_bytes());
            // The bytes as read, kept from before anything is worked out of them.
            let names = [&self.osc.station, &self.osc.device].into_iter().chain(self.osc.analog.iter().map(|c| &c.id)).chain(self.osc.digital.iter().map(|c| &c.id));
            self.name_raw = names.map(|n| crate::app::RawName { bytes: comtrade::encode_text(n, enc), seen: n.clone(), alias: false }).collect();
            self.show_names_in(cp);
        }
        let raw: Option<Vec<u8>> = match &self.cff.hdr {
            Some(t) => Some(comtrade::encode_text(comment_of_section(t), enc)),
            // A `.hdr` beside a `.cfg` of the same name is that record's, not a `.cff`'s (#541).
            None => self.path.as_deref().filter(|p| !cff_beside_cfg(p)).and_then(comment_file),
        };
        if let Some(b) = raw {
            let guess = if matches!(program, Encoding::Cp1251 | Encoding::Cp866) { comtrade::detect_codepage(&b) } else { program };
            // A UTF-8 record's `.hdr` (a 2013 export's header text) is read
            // as UTF-8 when it is valid UTF-8 — kept byte for byte on save, but for its line ends.
            let utf8 = self.osc.text_enc == Some(Encoding::Utf8) && std::str::from_utf8(&b).is_ok();
            self.hdr_cp = if utf8 { Encoding::Utf8 } else { guess };
            // One CR at a line end (#540): a comment saved from a settings text that had gained CRs heals.
            self.hdr = Some(fvb_core::settree::one_cr(&comtrade::decode_bytes(&b, self.hdr_cp)));
            // The reader keeps the `.hdr` text (written back on every
            // save, its bytes but for the line ends) and stores their guessed code page as
            // `Comments/Codepage` — the guess
            // under the program encoding, as older `.set` files carry it.
            self.set.tree.section_mut("Comments").set_int("Codepage", crate::setfile::cp_code(guess));
        }
    }

    /// The record parameters' «Кодування»: re-decode the station, the
    /// recorder and every channel name in the new code page — from the
    /// bytes as read, so 1251 → 866 → 1251 gives the names back —
    /// into ANSI strings (`comtrade::best_fit_1251`: a
    /// Cyrillic word read as 866 shows box-drawing characters, narrowed to ASCII). A renamed channel keeps its name: the
    /// shown name is the alias while there is one, else the file's name
    /// decoded. Whatever named a channel before
    /// names it after (formulas, quick-analysis picks, levels and areas,
    /// pairs); the names changed are returned (old, new).
    pub fn set_codepage(&mut self, cp: Encoding) -> Vec<(String, String)> {
        if self.codepage == cp {
            return Vec::new();
        }
        self.show_names_in(cp)
    }

    /// The record put back by an undo or a redo has its names as they read in the code page of then, which no step takes
    /// back: they are read in the one of now, and what the step has over them follows.
    pub(crate) fn read_names_again(&mut self) {
        let (read, cp) = (self.read_enc, self.codepage);
        let names = [&self.osc.station, &self.osc.device].into_iter().chain(self.osc.analog.iter().map(|c| &c.id)).chain(self.osc.digital.iter().map(|c| &c.id));
        let pasted = self.computed.iter().filter_map(|c| Some((c.name_raw.as_ref()?, &c.name)));
        // (The bytes of a name that no page of theirs can say are no reading of it, [`added_name`].)
        let other = |(r, name): (&crate::app::RawName, &String)| !(r.alias && r.seen == *name) && r.seen != decode_name(&r.bytes, read, cp);
        if !self.name_raw.iter().zip(names).chain(pasted).any(other) {
            return;
        }
        // (The comments are not the step's: they find their channels afterwards.)
        let comments = std::mem::take(&mut self.comments);
        self.show_names_in(cp);
        self.comments = comments;
    }

    /// Works the names out of their bytes in the page `cp`; also at the open, when that is the page they were read in.
    fn show_names_in(&mut self, cp: Encoding) -> Vec<(String, String)> {
        use crate::app::ChanKey;
        let from = self.codepage;
        let read = self.read_enc;
        let recs: Vec<_> = self.comments.iter().map(|c| self.comment_rec(c)).collect();
        let picks = self.page_picks(None);
        // Every channel's name before (the formulas' resolver order: analog,
        // computed, then digital, `OscChannels`; then every row for the rest).
        let formula_names = |d: &Doc| -> Vec<String> {
            let trim = |s: &String| s.trim_end_matches(' ').to_string();
            d.osc.analog.iter().map(|c| trim(&c.id)).chain(d.computed.iter().map(|c| c.name.clone())).chain(d.osc.digital.iter().map(|c| trim(&c.id))).collect()
        };
        let row_names = |d: &Doc| -> Vec<String> { crate::chandlg::rows(d).into_iter().map(|k| crate::chandlg::row_name(d, k)).collect() };
        let (old_f, old_rows) = (formula_names(self), row_names(self));
        // The file's names in `set.keys` are 1251 text: they stand for the
        // bytes only while the names were read in a single-byte code page —
        // or always for a record read in UTF-8 / KOI8-R, whose keys are its
        // bytes as read (1251 maps every byte) and whose file names
        // `decode_name` gives in any code page.
        let single = matches!(from, Encoding::Cp1251 | Encoding::Cp866) || !matches!(self.read_enc, Encoding::Cp1251 | Encoding::Cp866);
        let na = self.osc.analog.len();
        let file: Vec<Option<String>> = [None, None]
            .into_iter()
            .chain((0..na).map(|i| self.original_name(ChanKey::Analog(i)).filter(|_| single)))
            .chain((0..self.osc.digital.len()).map(|k| self.original_name(ChanKey::Digital(k)).filter(|_| single)))
            .collect();
        let mut names: Vec<String> = [self.osc.station.clone(), self.osc.device.clone()]
            .into_iter()
            .chain(self.osc.analog.iter().map(|c| c.id.clone()))
            .chain(self.osc.digital.iter().map(|c| c.id.clone()))
            .collect();
        // Each name as read, in step with the channels (`move_appended_keys`,
        // `retain_digital_keys`, undo): an alias is kept as typed, with its
        // bytes; a name still the text last decoded from its
        // bytes is decoded again from them (a name changed otherwise is
        // kept as well). Out of step, a name takes the first entry with its
        // text not yet taken, in order (two names can decode alike: «В» and
        // «С» read as 866 both show «T»).
        let raw = std::mem::take(&mut self.name_raw);
        let aligned = raw.len() == names.len();
        let mut used = vec![false; raw.len()];
        // (bytes, decode again, alias)
        let mut out: Vec<Option<(Vec<u8>, bool, bool)>> = vec![None; names.len()];
        for (p, n) in names.iter().enumerate() {
            if aligned {
                let r = &raw[p];
                let redo = !r.alias && r.seen == *n;
                out[p] = Some((r.bytes.clone(), redo, !redo));
            }
        }
        for (p, n) in names.iter().enumerate() {
            if out[p].is_some() {
                continue;
            }
            out[p] = Some(if let Some(j) = (0..raw.len()).find(|&j| !used[j] && !raw[j].alias && raw[j].seen == *n) {
                used[j] = true;
                (raw[j].bytes.clone(), true, false)
            } else if let Some(f) = &file[p] {
                // No bytes kept: the keys were taken from names read
                // losslessly, and a name not the file's is an alias. A
                // record read in UTF-8 / KOI8-R has its key's bytes exact
                // (the file name as shown may be best-fitted).
                let bytes = if matches!(read, Encoding::Cp1251 | Encoding::Cp866) { name_bytes_of(f, read, from) } else { comtrade::encode_text(&self.file_key(p - 2), Encoding::Cp1251) };
                (bytes, false, true)
            } else {
                // As every site that makes a raw name from a shown one: a
                // best-fitted pseudo-graphic is the 866 byte it was read as.
                let r = added_name(n, shown_bytes_of(n, read, from), read, from);
                (r.bytes, !r.alias, r.alias)
            });
        }
        let decode = |b: &[u8]| -> String { decode_name(b, read, cp) };
        let mut kept = Vec::with_capacity(names.len());
        for (n, o) in names.iter_mut().zip(out) {
            let (bytes, redecode, alias) = o.unwrap_or_default();
            let seen = decode(&bytes);
            if redecode {
                n.clone_from(&seen);
            }
            kept.push(crate::app::RawName { bytes, seen, alias });
        }
        let mut it = names.into_iter();
        self.osc.station = it.next().unwrap_or_default();
        self.osc.device = it.next().unwrap_or_default();
        for c in &mut self.osc.analog {
            c.id = it.next().unwrap_or_default();
        }
        for c in &mut self.osc.digital {
            c.id = it.next().unwrap_or_default();
        }
        self.name_raw = kept;
        // A pasted lane (bit 14) is re-decoded too — only the computed ones
        // (bit 13) are spared: a pasted lane's name read as
        // 866 lists its best-fit form with the suffix re-decoded. Its bytes go with the channel; a
        // renamed one keeps its name.
        let pasted: Vec<usize> = (0..self.computed.len()).filter(|&j| self.pending_of(j).is_some()).collect();
        for j in pasted {
            let c = &mut self.computed[j];
            let (bytes, redecode) = match c.name_raw.take() {
                Some(r) => {
                    let redo = !r.alias && r.seen == c.name;
                    (r.bytes, redo)
                }
                None => {
                    let r = added_name(&c.name, shown_bytes_of(&c.name, read, from), read, from);
                    (r.bytes, !r.alias)
                }
            };
            let seen = decode(&bytes);
            if redecode {
                c.name.clone_from(&seen);
            }
            c.name_raw = Some(crate::app::RawName { bytes, seen, alias: !redecode });
            let new = c.name.clone();
            if let Some(p) = self.pending_of_mut(j) {
                match &mut p.pasted.channel {
                    Ok(a) => a.id = new,
                    Err(d) => d.id = new,
                }
            }
        }
        self.codepage = cp;
        // #7 (the maintainer's call): what named a channel
        // before the switch names it after — the formulas (the quick
        // analysis's among them), the quick-analysis pages' picks, the
        // levels and areas, the diagram pairs. Kept under the old names, a
        // formula on them would fail (the bad-channel-name box, the whole
        // batch with it) and the levels would no longer draw.
        let (new_f, new_rows) = (formula_names(self), row_names(self));
        // A name maps only while it stands for one channel before and one
        // after: names that decode alike («В» and «С» read as 866 both show
        // «T») are left as they were, so a reference fails rather than
        // landing on the wrong channel.
        let once = |v: &[String], n: &str| v.iter().filter(|x| *x == n).count() == 1;
        let renamed: Vec<(String, String)> =
            old_rows.iter().zip(&new_rows).filter(|(o, n)| o != n && once(&old_rows, o) && once(&new_rows, n)).map(|(o, n)| (o.clone(), n.clone())).collect();
        let by_row = |name: &str| renamed.iter().find(|(o, _)| o == name).map(|(_, n)| n.clone());
        if old_f.len() == new_f.len() {
            // The channel the formula resolved (`OscChannels::resolve`:
            // exact, else the first case-insensitive match), written as a
            // name that resolves to it alone.
            let by_ref = |name: &str| {
                let i = old_f.iter().position(|o| o == name).or_else(|| old_f.iter().position(|o| o.to_lowercase() == name.to_lowercase()))?;
                let unique = new_f.iter().filter(|n| n.to_lowercase() == new_f[i].to_lowercase()).count() == 1;
                (old_f[i] != new_f[i] && unique).then(|| new_f[i].clone())
            };
            // Those of the formula editor's rows that have no channel yet too (#603).
            let formulas = self.computed.iter_mut().map(|c| &mut c.formula).filter(|f| *f != crate::merge_ui::PENDING);
            for f in formulas.chain(self.loose_defs.iter_mut().map(|d| &mut d.1)) {
                *f = fvb_core::expr::rename_channel_refs(f, &by_ref);
            }
        }
        self.gone_follow_codepage();
        for p in self.dif_pairs.iter_mut().chain(self.rx_pairs.iter_mut()) {
            for n in [&mut p.a, &mut p.b] {
                if let Some(new) = by_row(n) {
                    *n = new;
                }
            }
        }
        self.follow_page_picks(picks);
        self.recolor();
        // A level or area stays bound to its channel; one kept unbound
        // (from a `.set`, or a rename) is tried again with the new names.
        let comments = std::mem::take(&mut self.comments);
        self.comments = comments
            .into_iter()
            .zip(recs)
            .map(|(c, mut r)| {
                if !matches!(c.kind, crate::comments::CommentKind::Kept(_)) {
                    return c;
                }
                use fvb_core::recset::CommentKindRec as K;
                match &mut r.kind {
                    K::Level { channel, .. } => *channel = by_row(channel).unwrap_or(channel.clone()),
                    K::Area { channel_from, channel_to, .. } => {
                        *channel_from = by_row(channel_from).unwrap_or(channel_from.clone());
                        *channel_to = by_row(channel_to).unwrap_or(channel_to.clone());
                    }
                    K::Moment { .. } => {}
                }
                self.comment_of(&r)
            })
            .collect();
        renamed
    }

    /// The `.cff` text sections to write, with the edited record comment.
    pub fn cff_sections(&self) -> comtrade::CffSections {
        let mut s = self.cff.clone();
        if self.hdr.is_some() {
            // Without a `.hdr`'s BOM: it is not part of the section's text.
            s.hdr = Some(section_of_comment(&self.hdr_text()));
        }
        s
    }

    /// The record comment as text for others (the clipboard's `hdrFile`, a
    /// merged header): a UTF-8 `.hdr`'s BOM, kept for the save, left out.
    pub fn hdr_text(&self) -> String {
        self.hdr.as_deref().unwrap_or_default().trim_start_matches('\u{FEFF}').to_string()
    }

    /// The `.hdr` file to write beside a saved `.cfg` (CRLF lines, in the
    /// comment's code page), if the record has a comment.
    pub fn hdr_file_bytes(&self) -> Option<Vec<u8>> {
        self.comment_bytes(self.hdr.clone()?)
    }

    /// A `.hdr` file's bytes with the comment `t`; `None` when it is empty.
    pub fn comment_bytes(&self, t: String) -> Option<Vec<u8>> {
        // An empty text, or one of few letters, may have been guessed as 866, which has no «і»: a text typed since goes
        // in 1251 when that loses less.
        let lost = |cp| crate::setfile::lost_in(&t, cp);
        let cp = if self.hdr_cp == Encoding::Cp866 && lost(Encoding::Cp1251) < lost(Encoding::Cp866) { Encoding::Cp1251 } else { self.hdr_cp };
        (!t.is_empty()).then(|| comtrade::encode_text(&t.replace("\r\n", "\n").replace('\n', "\r\n"), cp))
    }

    /// Recompute every derived series after a coefficient, primary/secondary
    /// or sample-rate change: phasors (keeping the channel
    /// roles), one-period RMS and DC, and the formula channels.
    /// A channel was added or removed: the frequency candidates are rebuilt,
    /// which turns «Не коригувати» back into the
    /// first candidate whenever there is one.
    pub fn channels_changed(&mut self) {
        self.recolor();
        // Formula channels (after the analog ones) and pasted analog ones
        // (at their insertion point) are candidates too, by the same test
        // (ph / ccbm «system» or a frequency unit — no bit-14 test); they
        // keep their vector places.
        let n_analog = self.osc.analog.len();
        let mut extra = Vec::new();
        for (j, c) in self.computed.iter().enumerate() {
            let pos = match c.before {
                Some(crate::app::ChanKey::Analog(a)) => a,
                _ => n_analog,
            };
            if c.formula == crate::merge_ui::PENDING {
                if let Some(Ok(a)) = self.pending_of(j).map(|p| &p.pasted.channel) {
                    if a.phase == "system" || a.ccbm == "system" || fvb_core::freqcorr::is_freq_unit(&a.unit) {
                        extra.push(fvb_core::comtrade::ExtraFreq { name: c.name.clone(), samples: a.samples.clone(), missing: a.missing.clone(), pos, id: j });
                    }
                }
            } else if fvb_core::freqcorr::is_freq_unit(&c.unit) {
                extra.push(fvb_core::comtrade::ExtraFreq { name: c.name.clone(), samples: c.samples.clone(), missing: c.gaps.values.marks(c.samples.len()).into(), pos: n_analog, id: j });
            }
        }
        self.osc.extra_freq = extra;
        // The rebuild refreshes no cache: a changed
        // selection reaches the statistics panel and the frequency diagram
        // at once (they read it live) but the cached series — phasors, RMS
        // lanes, formula channels — only at the next full recompute.
        fvb_core::freqcorr::refresh_selection(&mut self.osc);
    }

    /// The correction for computed channel `j`: none for the frequency
    /// channel itself (the gate compares the channel).
    pub fn computed_corr(&self, j: usize) -> Option<fvb_core::freqcorr::FreqCorr<'_>> {
        fvb_core::freqcorr::of(&self.osc).filter(|_| fvb_core::freqcorr::selected_extra(&self.osc) != Some(j)).map(|c| c.at_rate(self.computed.get(j).map_or(0.0, |c| c.own_rate)))
    }

    /// Formula channel `j`'s window: a period at its own rate when it has one.
    pub fn computed_period(&self, j: usize) -> usize {
        self.osc.period_of(self.computed.get(j).map_or(0.0, |c| c.own_rate)).max(2)
    }

    /// The full recompute that ends in the definition batch (the record parameters; «Об’єднати»): rows without a
    /// channel become channels; returns the batch's failure, the box to show (#174).
    pub fn recompute_with_batch(&mut self) -> Option<String> {
        self.batch_makes_rows = true;
        self.recompute_signals();
        self.batch_error.take()
    }

    pub fn recompute_signals(&mut self) {
        self.recompute_signals_counted(None);
    }

    /// [`Doc::recompute_signals`] counting an open's progress ([`Doc::recompute_counted`]).
    pub fn recompute_signals_counted(&mut self, prog: Option<&fvb_core::comtrade::Progress>) {
        let roles = (self.analysis.u_abc, self.analysis.i_abc, self.analysis.calc_ib);
        let primary = self.primary_values();
        self.recompute_counted(primary, prog);
        (self.analysis.u_abc, self.analysis.i_abc, self.analysis.calc_ib) = roles;
    }
}

impl App {
    /// «Кодування»'s switch: the names re-decoded in `cp`, every reference to them renamed (#7).
    /// The offer after a bad-name box applies it the same way (#321).
    pub fn apply_codepage(&mut self, ai: usize, cp: Encoding) {
        let Some(d) = self.docs.get_mut(ai) else { return };
        d.cp_raw = None;
        // #325: the choice is part of what a save keeps, so a switch marks the record modified.
        if d.codepage != cp {
            d.set.modified = true;
        }
        // The vector diagrams' angle reference follows its channel too, and so does every copy's choice of this
        // record's channels and pairs (#156).
        let serial = d.serial;
        let renamed = d.set_codepage(cp);
        self.rename_on_diagrams(serial, &renamed);
    }

    /// A batch's failure as a box: the bad-channel-name one shows once per record (#321: every operation reruns the
    /// definition list over names that do not resolve, so the box would come back after each), and the offer to
    /// change the names' encoding is queued behind it.
    pub fn push_batch_alert(&mut self, di: usize, msg: String) {
        if msg == msg_bad_channel_name() {
            let Some(d) = self.docs.get_mut(di) else { return };
            if std::mem::replace(&mut d.bad_name_noted, true) {
                return;
            }
            let offer = d.names_offer();
            self.dlg.push_alert(msg);
            // One offer per record, shown one after another.
            self.dlg.names_offers.extend(offer);
            return;
        }
        self.dlg.push_alert(msg);
    }

    /// The offer's end (#321): OK applies the chosen code page as «Кодування» does and runs the definition list
    /// again over the new names; Cancel leaves the record as it is. Either way the box does not come back.
    pub fn finish_names_offer(&mut self, ok: bool) {
        let Some(offer) = self.dlg.names_offers.pop_front() else { return };
        let Some(ai) = self.docs.iter().position(|d| d.serial == offer.doc) else { return };
        if !ok || self.docs[ai].codepage == offer.choice {
            return;
        }
        self.apply_codepage(ai, offer.choice);
        let show_primary = self.docs[ai].primary_values();
        if let Err(e) = self.docs[ai].run_batch(show_primary) {
            self.push_batch_alert(ai, e.text(&crate::i18n::tr_with));
        }
    }

    /// The offer's dialog (#321), up when no box is: the code pages, each with how the record's channel names
    /// read in it.
    fn names_offer_window(&mut self, ctx: &egui::Context) {
        if !self.dlg.alerts.is_empty() {
            return;
        }
        // An offer whose record is closed is dropped.
        while self.dlg.names_offers.front().is_some_and(|o| !self.docs.iter().any(|d| d.serial == o.doc)) {
            self.dlg.names_offers.pop_front();
        }
        let Some(mut st) = self.dlg.names_offers.pop_front() else { return };
        let mut open = true;
        let mut result: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("names-title"))
            .id(egui::Id::new("fv_names_offer"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                use crate::dialogs::{dlu, win_button, win_label, win_radio};
                let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(380, 126), egui::Sense::hover());
                if win_button(ui, dlu(client, 262, 106, 50, 14), &tr("btn-ok"), true).clicked() {
                    result = Some(true);
                }
                if win_button(ui, dlu(client, 322, 106, 50, 14), &tr("btn-cancel"), false).clicked() {
                    result = Some(false);
                }
                win_label(ui, dlu(client, 8, 8, 364, 22), &tr("names-prompt"), false, true);
                for (k, (cp, label, text)) in st.rows.clone().into_iter().enumerate() {
                    let y = 38 + 17 * k as i32;
                    if win_radio(ui, dlu(client, 8, y, 66, 10), label, st.choice == cp) {
                        st.choice = cp;
                    }
                    win_label(ui, dlu(client, 80, y, 292, 10), &text, false, true);
                }
            });
        let result = result.or_else(|| self.dialog_keys(ctx));
        match result {
            Some(ok) => {
                self.dlg.names_offers.push_front(st);
                self.finish_names_offer(ok);
            }
            None if open => self.dlg.names_offers.push_front(st),
            None => {}
        }
    }

    /// A full recompute of document `di`.
    pub fn recompute_doc(&mut self, di: usize) {
        let Some(d) = self.docs.get_mut(di) else { return };
        d.recompute_signals();
        if let Some(m) = d.batch_error.take() {
            self.push_batch_alert(di, m);
        }
    }

    /// `Command::SetPrimaryValues`: the primary flag := 1 / 0 on every file channel,
    /// then the full recompute.
    pub fn set_primary_values(&mut self, primary: bool) {
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else { return };
        for c in self.docs[ai].chans.iter_mut() {
            c.primary = primary;
        }
        // The ratios and primary / secondary commands run the batch over the definition list too.
        self.docs[ai].batch_makes_rows = true;
        self.recompute_doc(ai);
    }

    /// `Settings Parameters`, read at start-up.
    pub fn load_program_settings(&mut self) {
        let s = &self.store.settings;
        if let Some(v) = s.get("Dst folder") {
            self.dlg.dst_folder = v.clone();
        }
        if let Some(v) = s.get("UTC for Comtrade2013") {
            self.dlg.utc_2013 = v != "0";
        }
        if let Some(c) = s.get("Display Encoding").and_then(|v| v.parse::<u8>().ok()) {
            self.encoding = encoding_of(c);
        }
    }

    /// Write `Settings Parameters` (on OK).
    fn save_program_settings(&mut self) {
        if !self.persist {
            return;
        }
        let s = &mut self.store.settings;
        s.insert("Dst folder".into(), self.dlg.dst_folder.clone());
        s.insert("UTC for Comtrade2013".into(), u8::from(self.dlg.utc_2013).to_string());
        s.insert("Display Encoding".into(), encoding_code(self.encoding).to_string());
        self.store.save();
    }

    /// The record comment editor is enabled for `.cfg` / `.cff` records only.
    pub fn hdr_comment_enabled(&self) -> bool {
        self.active_doc().and_then(|d| d.path.as_ref()).and_then(|p| p.extension()).and_then(|e| e.to_str()).is_some_and(|e| {
            e.eq_ignore_ascii_case("cfg") || e.eq_ignore_ascii_case("cff")
        })
    }

    /// `Command::Save`: greyed for a `.sto` record (its path
    /// lowercased ends in ".sto") and with no document.
    pub fn can_save(&self) -> bool {
        self.active_doc().is_some_and(|d| !d.path.as_ref().is_some_and(|p| p.to_string_lossy().to_lowercase().ends_with(".sto")))
    }

    /// `Command::ZoomY` / `Command::ZoomX` states: YAnalogSize
    /// below 500 / above 70, `f` below 1.0 / above the fit scale; all
    /// greyed with no document.
    pub fn zoom_enabled(&self) -> [bool; 4] {
        let Some(d) = self.active_doc() else { return [false; 4] };
        let y = d.y_analog.round() as i32;
        let [grow_x, shrink_x] = d.zoom_x_enabled(self.client_width());
        // With lanes selected the vertical steps act on them (design §2.1).
        let [grow_y, shrink_y] = d.zoom_selected_enabled().unwrap_or([y < 500, y > 70]);
        [grow_y, shrink_y, grow_x, shrink_x]
    }

    /// A dialog's default button and Cancel (IsDialogMessage): Enter = OK,
    /// Esc = Cancel — not while a message box is up (it takes them).
    pub fn dialog_keys(&self, ctx: &egui::Context) -> Option<bool> {
        if !self.dlg.alerts.is_empty() || self.dlg.delete.is_some() || self.large_record_up(ctx) {
            return None;
        }
        ctx.input(|i| if i.key_pressed(egui::Key::Enter) { Some(true) } else if i.key_pressed(egui::Key::Escape) { Some(false) } else { None })
    }

    pub fn open_hdr_comment(&mut self) {
        if !self.hdr_comment_enabled() {
            return;
        }
        // `Command::HdrComment`: the `.set`'s `Comments/UserData` — not the
        // `.hdr` text —, the node made if missing (kept on Cancel too).
        if let Some(d) = self.active_doc_mut() {
            let text = d.set.tree.section_mut("Comments").get_str("UserData", "");
            self.dlg.hdr_edit = Some(HdrEdit { text });
        }
    }

    /// Everything of this module and `chandlg`, called from `dialogs_ui`.
    pub fn record_dialogs_ui(&mut self, ctx: &egui::Context) {
        self.file_params_window(ctx);
        self.settings_window(ctx);
        self.hdr_comment_window(ctx);
        self.channels_window(ctx);
        self.coef_window(ctx);
        self.limits_window(ctx);
        self.axis_name_window(ctx);
        self.alert_window(ctx);
        self.names_offer_window(ctx);
    }

    fn alert_window(&mut self, ctx: &egui::Context) {
        let Some((msg, icon)) = self.dlg.alerts.front().cloned() else { return };
        let mut ok = false;
        crate::dialogs::modal_backdrop(ctx, "fv_alert_block", egui::Order::Middle);
        crate::dialogs::dlg(ctx, crate::app::APP_TITLE)
            .id(egui::Id::new("fv_alert"))
            .margin(0.0)
                .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ok = crate::dialogs::message_box(ui, icon, &msg, &[&tr("btn-ok")]).is_some();
            });
        // The box takes Enter / Esc: consumed, so the dialog under it does
        // not see them too.
        let key = self.dlg.alert_frames > 0 && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter) | i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if ok || key {
            self.dlg.alerts.pop_front();
            self.dlg.alert_frames = 0;
        } else {
            self.dlg.alert_frames += 1;
        }
    }

    /// «Параметри осцилограми»: «Закрити» is the default button and applies
    /// the sample rate and the correction choice; Esc or the
    /// close box cancel them. The code page applies at once.
    fn file_params_window(&mut self, ctx: &egui::Context) {
        if !self.slots.show_file_params {
            return;
        }
        let Some(ai) = self.active.filter(|&a| a < self.docs.len()) else {
            self.slots.show_file_params = false;
            return;
        };
        let utc = self.dlg.utc_2013;
        let mut st = self.dlg.file_params.take().unwrap_or_else(|| FileParamsDlg {
            rate_text: format!("{}", self.docs[ai].osc.rate_r),
            // CB_SETCURSEL on the selected candidate (0 with no candidate).
            correction: if fvb_core::freqcorr::candidate_names(&self.docs[ai].osc).is_empty() { 0 } else { self.docs[ai].osc.freq_sel.max(0) as usize },
            fail: false,
        });
        let mut open = true;
        let mut apply = false;
        let mut cp_pick: Option<Encoding> = None;
        crate::dialogs::dlg(ctx, tr("fileparams-title"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                use crate::dialogs::{dlu, win_label, win_label_fit};
                let d = &self.docs[ai];
                let o = &d.osc;
                let (start, trig) = stamp_texts(o, utc);
                // What the file says of its clock and of the channels' skew: a row each, where it says something, between the trigger
                // and the duration.
                let clock = [
                    ("fileparams-time-quality", comtrade::time_quality_text(&o.stamps.tmq_code, &crate::i18n::tr_with)),
                    ("fileparams-leap-second", comtrade::leap_second_text(&o.stamps.leapsec, &crate::i18n::tr_with)),
                    ("fileparams-skew", skew_text(o)),
                ];
                let clock: Vec<_> = clock.into_iter().filter_map(|(key, text)| Some((key, text?))).collect();
                let more = 18 * clock.len() as i32;
                // The 347 × 277 DLU template (521 × 450 px): right-aligned
                // labels at x 12–13, the values as static text at 120–121.
                let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(347, 277 + more), egui::Sense::hover());
                let mut rows: Vec<(i32, i32, String, Option<String>)> = vec![
                    (12, 12, tr("fileparams-channels"), Some((o.analog.len() + o.digital.len()).to_string())),
                    (12, 30, tr("fileparams-analog"), Some(o.analog.len().to_string())),
                    (12, 48, tr("fileparams-digital"), Some(o.digital.len().to_string())),
                    (12, 66, tr("fileparams-samples"), Some(o.sample_count().to_string())),
                    // A double field shows `%.*g` at 15 digits.
                    (12, 84, tr("fileparams-line-freq"), Some(fvb_core::views::fmt_gp(o.line_freq, 15))),
                    (13, 145, tr("fileparams-station"), Some(o.station.clone())),
                    (13, 162, tr("fileparams-device"), Some(o.device.clone())),
                    (13, 181, tr("fileparams-start"), Some(start)),
                    (13, 199, tr("fileparams-trigger"), Some(trig)),
                    (13, 217 + more, tr("fileparams-duration"), Some(duration_text(o))),
                ];
                rows.extend(clock.into_iter().zip(0..).map(|((key, text), i)| (13, 217 + 18 * i, tr(key), Some(text))));
                // The controls in the template's order, the tab order:
                // «Закрити» first (the initial focus), the rate combo no tab
                // stop, then «Кодування» and the correction combo.
                apply = crate::dialogs::win_button(ui, dlu(client, 258, 256 + more, 80, 14), &tr("btn-close"), true).clicked();
                for (x, y, label, value) in rows {
                    win_label_fit(ui, dlu(client, x, y, 96, 9), &label, true, true);
                    if let Some(v) = value {
                        win_label(ui, dlu(client, if x == 12 { 120 } else { 121 }, y, 216, 9), &v, false, true);
                    }
                }
                win_label_fit(ui, dlu(client, 13, 102, 96, 9), &tr("fileparams-sample-rate"), true, true);
                let focus = st.fail && self.dlg.alerts.is_empty();
                if focus {
                    st.fail = false;
                }
                let rates: Vec<String> = rate_list(o.line_freq).iter().map(|r| r.to_string()).collect();
                crate::dialogs::no_tab_stop(ui, |ui| crate::dialogs::win_combo_edit(ui, dlu(client, 120, 102, 80, 12), egui::Id::new("fv_rate"), &mut st.rate_text, &rates, focus));
                win_label_fit(ui, dlu(client, 12, 234 + more, 96, 9), &tr("fileparams-encoding"), true, true);
                let items = codepage_items_for(d.read_enc, d.codepage);
                let cps: Vec<String> = items.iter().map(|(_, l)| l.to_string()).collect();
                // A stored value the combo has no entry for shows empty
                // (`SetCurSel` out of range).
                let cur = if d.cp_raw.is_some() { items.len() } else { items.iter().position(|(e, _)| *e == d.codepage).unwrap_or(0) };
                if let Some(k) = crate::dialogs::win_combo_list(ui, dlu(client, 121, 233 + more, FILE_PARAMS_COMBO_W, 70), egui::Id::new("fv_codepage"), &cps, cur, true) {
                    cp_pick = Some(items[k].0);
                }
                win_label(ui, dlu(client, 12, 123, 96, 17), &tr("fileparams-correction"), true, true);
                // «Не коригувати», then each frequency candidate by
                // name; disabled when there is none, and, with a tip why, in a record of several rates, which has no correction
                // whatever is stored ([`fvb_core::freqcorr::of`], #681): what is stored stays.
                let items: Vec<String> = std::iter::once(tr("fileparams-no-correction"))
                    .chain(fvb_core::freqcorr::candidate_names(o))
                    .collect();
                let (r, several) = (dlu(client, 119, 125, FILE_PARAMS_COMBO_W, 70), o.segments() > 1);
                let shown = if several { 0 } else { st.correction };
                if let Some(k) = crate::dialogs::win_combo_list(ui, r, egui::Id::new("fv_corr"), &items, shown, items.len() > 1 && !several) {
                    st.correction = k;
                }
                if several {
                    let face = egui::Rect::from_min_size(r.min, egui::vec2(r.width(), crate::dialogs::combo_h()));
                    ui.interact(face, egui::Id::new("fv_corr_why"), egui::Sense::hover()).on_hover_text(tr("fileparams-correction-rates"));
                }
            });
        if let Some(cp) = cp_pick {
            self.apply_codepage(ai, cp);
        }
        // «Закрити» is the default button: Enter applies, Esc cancels.
        let keys = self.dialog_keys(ctx);
        let esc = keys == Some(false);
        let apply = apply || keys == Some(true);
        if apply {
            let rate_before = self.docs[ai].osc.rate_r;
            if let Err(fail) = self.apply_file_rate(ai, &st.rate_text) {
                st.fail = fail;
                self.dlg.file_params = Some(st);
                return;
            }
            // The views are refreshed only for a new rate or a new
            // correction: «Закрити» with neither keeps the Shift+wheel position (#258).
            let mut refreshed = self.docs[ai].osc.rate_r != rate_before;
            // A new correction choice is stored, the document
            // marked modified and every channel recomputed.
            let d = &mut self.docs[ai];
            if st.correction as i32 != d.osc.freq_sel {
                refreshed = true;
                d.osc.freq_sel = st.correction as i32;
                d.set.modified = true;
                if let Some(m) = d.recompute_with_batch() {
                    self.push_batch_alert(ai, m);
                }
            }
            if refreshed {
                self.docs[ai].drop_bar_position();
            }
            // «Закрити» ends in the refresh-all.
            self.refresh_blocks();
            self.slots.show_file_params = false;
        } else if !open || esc {
            self.slots.show_file_params = false;
        } else {
            self.dlg.file_params = Some(st);
        }
    }

    /// The sample rate on «Закрити». The field is read as an
    /// int (scanf "%d") with no range check, so 0 and negatives are taken. A new
    /// R: the undo snapshot, R stored and the nominal track; then each
    /// channel's recompute, which throws the format error when R div f is 0
    /// — after the snapshot and the store, before anything
    /// else: no recompute or modified mark. Otherwise the full
    /// recompute and the modified mark.
    /// `Err(refocus)`: the dialog stays (the field was refused); `true` puts
    /// the caret back in the field (the int parse).
    pub fn apply_file_rate(&mut self, ai: usize, text: &str) -> Result<(), bool> {
        let Some(rate) = crate::dialogs::parse_int_field(text) else {
            // Not an integer: the int-parse message.
            self.dlg.push_alert(tr("diag-error-int"));
            return Err(true);
        };
        let rate = f64::from(rate);
        if rate == self.docs[ai].osc.rate_r {
            return Ok(());
        }
        let d = &mut self.docs[ai];
        let snap = App::snapshot_of_doc(d);
        App::push_undo(d, snap);
        d.osc.set_rate_r(rate);
        if fvb_core::signal::samples_per_period(rate, d.osc.line_freq) == Some(0) {
            // The exception's text with an empty detail: no file name.
            self.dlg.push_alert(fvb_core::comtrade::ComtradeError::Format.text(&crate::i18n::tr_with));
            return Err(false);
        }
        let failed = d.recompute_with_batch();
        d.set.modified = true;
        if let Some(m) = failed {
            self.push_batch_alert(ai, m);
        }
        Ok(())
    }

    /// «Налаштування програми»: OK stores and persists; the
    /// encoding applies to the next file opened (nothing is re-read).
    fn settings_window(&mut self, ctx: &egui::Context) {
        if !self.slots.show_settings {
            return;
        }
        let mut st = self.dlg.settings.take().unwrap_or_else(|| SettingsDlg {
            dst_folder: self.dlg.dst_folder.clone(),
            utc: self.dlg.utc_2013,
            encoding: self.encoding,
            language: crate::i18n::language(),
        });
        let mut open = true;
        let mut result: Option<bool> = None;
        let mut browse: Option<rfd::FileDialog> = None;
        crate::dialogs::dlg(ctx, tr("settings-title"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                use crate::dialogs::{dlu, win_button, win_group, win_label, win_label_fit, win_radio};
                // The 419 × 259 DLU template (629 × 421 px).
                let (client, _) = ui.allocate_exact_size(crate::dialogs::dlu_size(419, 259), egui::Sense::hover());
                // The template's order is the tab order: OK, Cancel, the
                // link, «...», then each group's checked radio (an auto radio
                // button takes WS_TABSTOP while checked: Tab after «...»
                // lands on «Відображати в UTC»).
                if win_button(ui, dlu(client, 301, 238, 50, 14), &tr("btn-ok"), true).clicked() {
                    result = Some(true);
                }
                if win_button(ui, dlu(client, 362, 238, 50, 14), &tr("btn-cancel"), false).clicked() {
                    result = Some(false);
                }
                win_label_fit(ui, dlu(client, 7, 16, 405, 8), &tr("settings-dst-folder"), false, true);
                win_group(ui, dlu(client, 7, 28, 405, 30), "");
                // The folder as a link: its text and URL,
                // disabled — and empty — while no folder is set; a click
                // opens the folder.
                let link = dlu(client, 16, 38, 386, 15);
                if !st.dst_folder.is_empty() {
                    let resp = ui.interact(link, ui.id().with("fv_dst_link"), egui::Sense::click());
                    let focused = crate::dialogs::tab_stop(ui, resp.id, crate::dialogs::StopKind::Button);
                    let t = ui.painter().with_clip_rect(link).text(link.left_center(), egui::Align2::LEFT_CENTER, &st.dst_folder, crate::dialogs::dlg_font(), egui::Color32::from_rgb(0, 0, 255));
                    if focused && crate::dialogs::cues(ui) {
                        crate::dialogs::focus_rect(ui.painter(), t.expand(1.0));
                    }
                    if resp.hovered() {
                        ui.painter().hline(t.x_range(), t.bottom() - 0.5, egui::Stroke::new(1.0f32, egui::Color32::from_rgb(0, 0, 255)));
                    }
                    if resp.clicked() {
                        // The folder itself in the file manager: no `file://` address to encode (`#`, `%`), and a
                        // spawned process, so an offline share cannot freeze the window.
                        crate::shell::open_folder(std::path::Path::new(&st.dst_folder));
                    }
                }
                // «...»: the folder browser starts at the current one.
                // With the folder link before it one span (the template, no
                // WS_GROUP); with no link it is a span of its own.
                if st.dst_folder.is_empty() {
                    crate::dialogs::group_start(ui);
                } else {
                    crate::dialogs::group_continue(ui);
                }
                if win_button(ui, dlu(client, 6, 60, 50, 14), "...", false).clicked() {
                    let mut fd = crate::dialogs::file_dialog().set_title(tr("settings-dst-pick"));
                    if !st.dst_folder.is_empty() {
                        fd = fd.set_directory(&st.dst_folder);
                    }
                    browse = Some(fd);
                }
                // The group boxes after «...» are in its span, and a static is no place for the focus
                // (↓ from «...» stays).
                crate::dialogs::group_static_end(ui);
                win_group(ui, dlu(client, 7, 86, 405, 51), &tr("settings-group-time"));
                if win_radio(ui, dlu(client, 23, 104, 80, 10), &tr("settings-utc"), st.utc) {
                    st.utc = true;
                }
                if win_radio(ui, dlu(client, 23, 120, 110, 10), &tr("settings-local"), !st.utc) {
                    st.utc = false;
                }
                // The group box of the encodings ends the span of the two time radios: ↑ from «Відображати в UTC»
                // and ↓ from «Відображати місцевий час» stay.
                crate::dialogs::group_static_end(ui);
                win_group(ui, dlu(client, 7, 148, 405, 83), &tr("settings-group-encoding"));
                for ((e, l), (y, w)) in ENCODINGS.into_iter().zip([(164, 35), (180, 63), (197, 40), (213, 39)]) {
                    if win_radio(ui, dlu(client, 23, y, w, 10), l, st.encoding == e) {
                        st.encoding = e;
                    }
                }
                win_label(ui, dlu(client, 135, 176, 211, 22), &tr("settings-encoding-note"), false, true);
                // The language (#348): its own name in the list, applied on OK without a restart.
                let langs = crate::i18n::available_languages();
                let slot = "settings-language";
                match crate::i18n::slot_fit(ui.ctx(), slot, "label") {
                    Some(f) => win_label(ui, dlu(client, 7, 241, 64, 8), &f.text, false, true),
                    None => win_label(ui, dlu(client, 7, 241, 64, 8), &crate::i18n::tr(slot), false, true),
                }
                let names: Vec<String> = langs.iter().map(|(_, n)| n.clone()).collect();
                let cur = langs.iter().position(|(c, _)| *c == st.language).unwrap_or(0);
                if let Some(k) = crate::dialogs::win_combo_list(ui, dlu(client, 72, 238, 120, 14), egui::Id::new("fv_settings_language"), &names, cur, true) {
                    st.language.clone_from(&langs[k].0);
                }
            });
        // The folder browser runs outside the frame (#190); its choice lands in the dialog's copy.
        if let Some(fd) = browse {
            self.pick(crate::sysdlg::Job::Folder(fd), |app, _, picked| {
                if let (Some((p, _)), Some(st)) = (picked, app.dlg.settings.as_mut()) {
                    st.dst_folder = p.display().to_string();
                }
            });
        }
        let result = result.or_else(|| self.dialog_keys(ctx));
        match result {
            Some(true) => {
                self.dlg.dst_folder = st.dst_folder;
                self.dlg.utc_2013 = st.utc;
                self.encoding = st.encoding;
                if st.language != crate::i18n::language() {
                    self.set_interface_language(&st.language);
                }
                self.save_program_settings();
                self.slots.show_settings = false;
            }
            Some(false) => self.slots.show_settings = false,
            None if open => self.dlg.settings = Some(st),
            None => self.slots.show_settings = false,
        }
    }

    /// The comment dialog in record mode (`Command::HdrComment`): the code-page combo
    /// re-encodes the text being edited; OK stores text and code
    /// page (modified only when the code page changed).
    fn hdr_comment_window(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.dlg.hdr_edit.take() else { return };
        let mut open = true;
        let mut result: Option<bool> = None;
        crate::dialogs::dlg(ctx, tr("comment-title"))
            .id(egui::Id::new("fv_hdr_comment"))
            .margin(0.0)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                // The code-page combo stays hidden: the dialog's mode
                // is always 0.
                result = crate::dialogs::comment_dialog_body(ui, egui::Id::new("fv_hdr_comment_text"), &mut st.text);
            });
        match result {
            // OK: CRs removed, `UserData` written, modified every time.
            Some(true) => {
                if let Some(d) = self.active_doc_mut() {
                    d.type_record_comment(&st.text);
                }
            }
            Some(false) => {}
            None if open => self.dlg.hdr_edit = Some(st),
            None => {}
        }
    }

}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Command, DEMO_CFG, DEMO_DAT};
    use crate::testkit::{demo_record_app, key_input};

    /// The text of the code page and correction combos of «Параметри осцилограми» fits in the combo, left of its
    /// drop-down arrow, at 100, 125 and 150 % (in Inter the no-correction entry was cut at the last letter).
    #[test]
    fn the_file_params_combos_show_their_texts_whole() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app_fonts());
        let _ = ctx.run(Default::default(), |_| {});
        let mut items: Vec<String> = vec![tr("fileparams-no-correction")];
        items.extend(ENCODINGS.iter().map(|(_, l)| l.to_string()));
        for d in [96, 120, 144] {
            crate::dpi::set(d);
            let room = crate::dpi::dlu_x(FILE_PARAMS_COMBO_W) - 4.0 - crate::dpi::s(17.0);
            let font = crate::dialogs::dlg_font();
            for t in &items {
                let w = ctx.fonts(|f| f.layout_no_wrap(t.clone(), font.clone(), egui::Color32::BLACK).size().x);
                assert!(w <= room, "{d} dpi: «{t}» is {w} px, the combo has {room}");
            }
        }
        crate::dpi::set(96);
    }

    #[test]
    fn a_new_rate_changes_the_windows_not_the_time_axis() {
        let mut app = demo_record_app();
        let d = &app.docs[0];
        let (time, n, r) = (d.osc.time.clone(), d.osc.samples_per_cycle(), d.osc.rate_r);
        let half = (r / 2.0) as i32;
        assert_eq!(app.apply_file_rate(0, &half.to_string()), Ok(()));
        let d = &app.docs[0];
        assert_eq!(d.osc.time, time, "the ruler stays");
        assert_eq!(d.osc.samples_per_cycle(), n / 2);
        assert!(d.set.modified);
        assert_eq!(d.undo.len(), 1);
        // The same value again: nothing.
        app.docs[0].set.modified = false;
        assert_eq!(app.apply_file_rate(0, &format!("{half} Гц")), Ok(()));
        assert!(!app.docs[0].set.modified);
        assert_eq!(app.docs[0].undo.len(), 1);
    }

    #[test]
    fn a_rate_under_the_line_frequency_is_a_format_error_after_the_store() {
        let mut app = demo_record_app();
        assert_eq!(app.apply_file_rate(0, "0"), Err(false));
        assert_eq!(app.dlg.alert(), Some(crate::i18n::tr("error-bad-file-format").as_str()));
        let d = &app.docs[0];
        assert_eq!((d.osc.rate_r, d.undo.len(), d.set.modified), (0.0, 1, false), "stored and undoable, not modified");
        // No integer rate: the nominal track is the line frequency, not ±inf (#465).
        assert!(d.osc.freq_track.iter().all(|&f| f == d.osc.line_freq));
        // «Закрити» again: equal to the stored R, it closes.
        app.dlg.alerts.clear();
        assert_eq!(app.apply_file_rate(0, "0"), Ok(()));
        assert!(app.dlg.alerts.is_empty());
        assert_eq!(app.apply_file_rate(0, "x"), Err(true));
    }

    #[test]
    fn a_negative_rate_divides_unsigned_and_leaves_no_window() {
        let mut app = demo_record_app();
        assert_eq!(app.apply_file_rate(0, "-5"), Ok(()));
        let d = &app.docs[0];
        assert_eq!(d.osc.rate_r, -5.0);
        assert_eq!(fvb_core::signal::samples_per_period(-5.0, 50.0), Some(85_899_345));
        assert_eq!(d.osc.samples_per_cycle(), d.osc.sample_count() + 1);
        assert!(d.analysis.phasors.iter().all(|p| p.iter().all(|z| z.norm() == 0.0)));
        assert!(d.set.modified);
    }

    #[test]
    fn rate_lists_by_line_frequency() {
        assert_eq!(rate_list(50.0).len(), 27);
        assert_eq!(rate_list(50.0)[0], 160000);
        assert_eq!(rate_list(60.0)[14], 3340);
        assert!(rate_list(55.0).is_empty());
    }

    #[test]
    fn display_encoding_codes_have_no_auto() {
        assert_eq!(encoding_code(Encoding::Utf8), 0);
        assert_eq!(encoding_of(1), Encoding::Cp1251);
        assert_eq!(encoding_of(3), Encoding::Koi8r);
        assert!(ENCODINGS.iter().all(|(e, _)| *e != Encoding::Auto));
        // The program default is Windows-1251, UTC on.
        let app = App::new();
        assert_eq!(app.encoding, Encoding::Cp1251);
        assert!(app.dlg.utc_2013);
    }

    #[test]
    fn primary_secondary_is_a_per_channel_radio() {
        let mut app = demo_record_app();
        assert!(!app.active_doc().unwrap().primary_values());
        app.dispatch(Command::SetPrimaryValues(true));
        let d = app.active_doc().unwrap();
        assert!(d.chans.iter().all(|c| c.primary));
        assert!(d.primary_values());
        app.dispatch(Command::SetPrimaryValues(false));
        assert!(!app.active_doc().unwrap().primary_values());
    }

    #[test]
    fn recompute_reevaluates_formula_channels_and_keeps_roles() {
        let mut app = demo_record_app();
        app.append_computed(&[("X".into(), "Ua*2".into())]);
        let before = app.active_doc().unwrap().computed[0].samples[10];
        let d = app.active_doc_mut().unwrap();
        d.analysis.u_abc = [Some(2), Some(1), Some(0)];
        d.osc.analog[0].primary = 100.0;
        app.dispatch(Command::SetPrimaryValues(true));
        let d = app.active_doc().unwrap();
        assert_eq!(d.analysis.u_abc, [Some(2), Some(1), Some(0)]);
        // Primary values scale Ua by primary/secondary = 100.
        assert!((d.computed[0].samples[10] - before * 100.0).abs() < 1e-9 * before.abs().max(1.0));
    }

    #[test]
    fn codepage_switch_redecodes_names() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        let raw = comtrade::encode_text("Ток", Encoding::Cp866);
        d.osc.analog[0].id = comtrade::decode_bytes(&raw, Encoding::Cp1251);
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.osc.analog[0].id, "Ток");
    }

    #[test]
    fn a_1251_name_read_as_866_takes_the_best_fit_and_comes_back() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[0].id = "IA ДОМНА 6".into();
        d.osc.analog[1].id = "UA I CН".into();
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        assert_eq!((d.osc.analog[0].id.as_str(), d.osc.analog[1].id.as_str()), ("IA -+¦=L 6", "UA I C="));
        assert_eq!(d.original_name(crate::app::ChanKey::Analog(0)), None, "still the file's name");
        d.set_codepage(Encoding::Cp1251);
        assert_eq!((d.osc.analog[0].id.as_str(), d.osc.analog[1].id.as_str()), ("IA ДОМНА 6", "UA I CН"));
        // A name renamed meanwhile is its alias, kept as typed (the renamed
        // text stays, its file name re-decoded beside it).
        d.set_codepage(Encoding::Cp866);
        d.osc.analog[0].id = "Ток".into();
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.osc.analog[0].id, "Ток");
        assert_eq!(d.original_name(crate::app::ChanKey::Analog(0)).as_deref(), Some("IA ДОМНА 6"));
        d.set_codepage(Encoding::Cp866);
        assert_eq!((d.osc.analog[0].id.as_str(), d.osc.analog[1].id.as_str()), ("Ток", "UA I C="));
        assert_eq!(d.original_name(crate::app::ChanKey::Analog(0)).as_deref(), Some("IA -+¦=L 6"));
    }

    /// The load's order: the guess switches the names before the keys are
    /// taken (lossy for 866's pseudo-graphics); the user's 1251 still gives
    /// the names back, and a rename made then is kept.
    #[test]
    fn a_record_read_as_866_at_load_comes_back_in_1251() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[0].id = "IA ДОМНА 6".into();
        d.osc.analog[1].id = "UA I CН".into();
        d.set_codepage(Encoding::Cp866);
        d.init_set_keys();
        assert_eq!(d.osc.analog[0].id, "IA -+¦=L 6");
        d.osc.analog[1].id = "Ток".into();
        // An empty rename shows the file's name as read now, not the lossy
        // key's («¦» kept), and stays the file's name.
        assert_eq!(crate::chandlg::rename(d, crate::app::ChanKey::Analog(0), ""), Ok(()));
        assert_eq!(d.osc.analog[0].id, "IA -+¦=L 6");
        assert_eq!(d.original_name(crate::app::ChanKey::Analog(0)), None);
        d.set_codepage(Encoding::Cp1251);
        assert_eq!((d.osc.analog[0].id.as_str(), d.osc.analog[1].id.as_str()), ("IA ДОМНА 6", "Ток"));
    }

    /// A channel merged in before the record's own moves them: each still
    /// takes its bytes back by the text last decoded from them.
    #[test]
    fn a_switch_after_a_merge_before_the_channels_gives_their_names_back() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[0].id = "IA ДОМНА 6".into();
        d.osc.analog[1].id = "IB ДОМНА 6".into();
        d.set_codepage(Encoding::Cp866);
        d.init_set_keys();
        d.selection = [ChanKey::Analog(2)].into();
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = app.active_doc_mut().unwrap();
        assert_eq!(d.osc.analog[1].id, "IA -+¦=L 6", "moved by the merge");
        d.set_codepage(Encoding::Cp1251);
        assert_eq!((d.osc.analog[1].id.as_str(), d.osc.analog[2].id.as_str()), ("IA ДОМНА 6", "IB ДОМНА 6"));
    }

    /// Out of step (no bytes kept: an undo past a merge), a renamed
    /// channel of a UTF-8 record takes its file name's bytes from its key,
    /// exactly — not from the best-fitted name shown under 1251.
    #[test]
    fn an_out_of_step_alias_keeps_its_file_name_exact() {
        use crate::app::ChanKey;
        let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        osc.text_enc = Some(Encoding::Utf8);
        osc.analog[0].id = "U√3 ─".into();
        let mut d = Doc::new(osc, "x".into());
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.osc.analog[0].id, "Uv3 -");
        assert_eq!(crate::chandlg::rename(&mut d, ChanKey::Analog(0), "Своє"), Ok(()));
        d.name_raw.clear();
        d.set_codepage(Encoding::Utf8);
        assert_eq!(d.osc.analog[0].id, "Своє", "the alias stays");
        assert_eq!(d.original_name(ChanKey::Analog(0)).as_deref(), Some("U√3 ─"), "its file name exact");
    }

    /// On a UTF-8 / KOI8-R record a pasted lane's name follows «Кодування»
    /// as the record's own names do: 1251 its ANSI, 866 its OEM, and the
    /// record's own encoding the name as pasted.
    #[test]
    fn a_lane_pasted_into_a_utf8_record_keeps_its_name() {
        use crate::app::ChanKey;
        for read in [Encoding::Utf8, Encoding::Koi8r] {
            let mut app = demo_record_app();
            let d = app.active_doc_mut().unwrap();
            d.osc.text_enc = Some(read);
            d.osc.analog[3].id = "Ток фази В".into();
            d.init_record_text(Encoding::Cp1251);
            d.init_set_keys();
            d.selection = [ChanKey::Analog(3)].into();
            app.copy_channels_for_merge();
            app.paste_channels_for_merge();
            let d = app.active_doc_mut().unwrap();
            let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
            let pasted = d.computed[j].name.clone();
            assert!(pasted.starts_with("Ток фази В"), "{pasted}");
            for cp in [Encoding::Cp1251, Encoding::Cp866, read] {
                d.set_codepage(cp);
                let want = decode_name(&comtrade::encode_text(&pasted, read), read, cp);
                assert_eq!(d.computed[j].name, want, "{read:?} → {cp:?}");
                assert!(d.computed[j].name.starts_with(&d.osc.analog[3].id), "{read:?} → {cp:?}: as the record's own channel");
            }
            assert_eq!(d.computed[j].name, pasted, "{read:?}: back as pasted");
        }
    }

    /// #81: a name pasted into a KOI8-R record (no і ї є ґ) is kept as an
    /// alias when its text does not round-trip through the encoding, so a
    /// switch away and back gives it back; a name that does round-trip stays
    /// a plain stored name (re-decoded with the code page like the record's
    /// own).
    #[test]
    fn a_pasted_name_the_encoding_cannot_hold_survives_switches() {
        use crate::app::ChanKey;
        for (src, lossy) in [("Струм фази ї", true), ("Струм фази", false)] {
            let mut app = demo_record_app();
            let d = app.active_doc_mut().unwrap();
            d.codepage = Encoding::Cp1251;
            d.osc.analog[3].id = src.into();
            d.init_set_keys();
            d.selection = [ChanKey::Analog(3)].into();
            app.copy_channels_for_merge();
            let d = app.active_doc_mut().unwrap();
            // The record now reads in KOI8-R (the paste target).
            d.osc.analog[3].id = "Ток".into();
            d.osc.text_enc = Some(Encoding::Koi8r);
            d.name_raw.clear();
            d.init_record_text(Encoding::Cp1251);
            d.init_set_keys();
            d.selection.clear();
            app.paste_channels_for_merge();
            let d = app.active_doc_mut().unwrap();
            let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
            let pasted = d.computed[j].name.clone();
            assert!(pasted.starts_with(src), "{pasted}");
            assert_eq!(d.computed[j].name_raw.as_ref().unwrap().alias, lossy, "{src}: kept as an alias only when KOI8-R cannot hold it");
            for cp in [Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r, Encoding::Utf8, Encoding::Koi8r] {
                d.set_codepage(cp);
                if lossy {
                    assert_eq!(d.computed[j].name, pasted, "{src} → {cp:?}");
                }
            }
            assert_eq!(d.computed[j].name, pasted, "{src}: back as pasted");
        }
    }

    /// #81 on a record read in 1251 shown in 866: a pasted name 866 cannot
    /// hold (і) is kept as typed; a sibling it can hold reads back in 1251 as
    /// its 866 bytes, garbled.
    #[test]
    fn on_a_1251_record_shown_in_866_only_the_name_866_cannot_hold_is_kept() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "Струм фази і".into();
        d.osc.analog[4].id = "Струм фази".into();
        d.init_set_keys();
        d.selection = [ChanKey::Analog(3), ChanKey::Analog(4)].into();
        app.copy_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        d.set_codepage(Encoding::Cp866);
        d.selection.clear();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let lanes: Vec<usize> = (0..d.computed.len()).filter(|&j| d.computed[j].formula == crate::merge_ui::PENDING).collect();
        assert_eq!(lanes.len(), 2);
        let typed: Vec<String> = lanes.iter().map(|&j| d.computed[j].name.clone()).collect();
        let (with_i, plain) = (lanes.iter().position(|&j| d.computed[j].name.contains('і')).unwrap(), lanes.iter().position(|&j| !d.computed[j].name.contains('і')).unwrap());
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.computed[lanes[with_i]].name, typed[with_i], "kept as typed");
        let garbled: String = comtrade::decode_bytes(&comtrade::encode_shown(&typed[plain], Encoding::Cp866), Encoding::Cp1251).chars().map(comtrade::best_fit_1251).collect();
        assert_ne!(garbled, typed[plain]);
        assert_eq!(d.computed[lanes[plain]].name, garbled, "as its 866 bytes read in 1251");
    }

    /// #81 on a UTF-8 record: the bytes are lossless, so a name with letters
    /// 1251 lacks («√», «ä») is not an alias.
    #[test]
    fn a_name_a_utf8_record_holds_is_not_an_alias() {
        // Shown in 1251 / UTF-8 the name is the bytes as read (shown in 866 it is the OEM view, the next test).
        for shown in [Encoding::Utf8, Encoding::Cp1251] {
            let name = "Струм √ ä";
            let bytes = name_bytes_of(name, Encoding::Utf8, shown);
            assert!(!added_name(name, bytes, Encoding::Utf8, shown).alias, "{shown:?}");
        }
    }

    /// #81 on a UTF-8 / KOI8-R record while 866 is shown: a name 866 cannot
    /// hold (і) is kept as typed; one it holds stays plain on a UTF-8 record
    /// (it follows «Кодування» as the record's own names do) and, KOI8-R
    /// lacking the OEM view's letters, is kept as typed on a KOI8-R record.
    #[test]
    fn a_name_pasted_under_866_into_a_utf8_or_koi8r_record() {
        for (read, plain_alias) in [(Encoding::Utf8, false), (Encoding::Koi8r, true)] {
            let with_i = "Струм і (вст.)";
            let bytes = name_bytes_of(with_i, read, Encoding::Cp866);
            assert!(added_name(with_i, bytes, read, Encoding::Cp866).alias, "{read:?}: і kept as typed");
            let plain = "Струм (вст.)";
            let bytes = name_bytes_of(plain, read, Encoding::Cp866);
            assert_eq!(added_name(plain, bytes, read, Encoding::Cp866).alias, plain_alias, "{read:?}");
        }
    }

    /// The out-of-step fallback of a switch (also the station and the
    /// recorder, which have no file name): a name KOI8-R cannot hold is kept
    /// as typed (#81).
    #[test]
    fn an_out_of_step_name_the_encoding_cannot_hold_survives_switches() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.text_enc = Some(Encoding::Koi8r);
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.osc.station = "Ї станція".into();
        d.name_raw.clear();
        for cp in [Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r] {
            d.set_codepage(cp);
        }
        assert_eq!(d.osc.station, "Ї станція");
    }

    /// The same fallback for a name shown in 866 holding a best-fitted
    /// pseudo-graphic: it is re-decoded from the 866 byte it was read as,
    /// not kept as typed (final review, Minor 3).
    #[test]
    fn an_out_of_step_name_with_a_pseudo_graphic_is_decoded_from_its_866_byte() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        d.osc.station = "A¦".into();
        d.name_raw.clear();
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.osc.station, "Aі", "the byte 0xB3 read in 1251");
    }

    /// A channel appended past the kept names (`move_appended_keys`, merge)
    /// whose name KOI8-R cannot hold is an alias (#81).
    #[test]
    fn an_appended_channel_the_encoding_cannot_hold_is_an_alias() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.text_enc = Some(Encoding::Koi8r);
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        let (nb, nd) = (d.osc.analog.len(), d.osc.digital.len());
        let mut c = d.osc.analog[0].clone();
        c.id = "Струм ї".into();
        d.osc.analog.push(c);
        let mut plain = d.osc.analog[0].clone();
        plain.id = "Струм".into();
        d.osc.analog.push(plain);
        d.move_appended_keys(nb, nb, nd, nd);
        assert!(d.name_raw[2 + nb].alias);
        assert!(!d.name_raw[2 + nb + 1].alias);
    }

    /// A pasted lane with no kept bytes whose name KOI8-R cannot hold keeps
    /// it across a switch (#81).
    #[test]
    fn a_pasted_lane_without_kept_bytes_keeps_a_letter_the_encoding_lacks() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.init_set_keys();
        d.selection = [ChanKey::Analog(3)].into();
        app.copy_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        d.osc.text_enc = Some(Encoding::Koi8r);
        d.name_raw.clear();
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.selection.clear();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
        d.computed[j].name = "Ї лінія".into();
        d.computed[j].name_raw = None;
        for cp in [Encoding::Cp1251, Encoding::Cp866, Encoding::Koi8r] {
            d.set_codepage(cp);
        }
        assert_eq!(d.computed[j].name, "Ї лінія");
    }

    /// A pasted lane's name is re-decoded too (a pasted lane's name read
    /// as 866 lists its best-fit form), and comes back.
    #[test]
    fn a_pasted_lane_is_re_decoded() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "IA ДОМНА 6".into();
        d.init_set_keys();
        d.selection = [ChanKey::Analog(3)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
        let pasted = d.computed[j].name.clone();
        assert!(pasted.starts_with("IA ДОМНА 6"), "{pasted}");
        d.set_codepage(Encoding::Cp866);
        let want: String = comtrade::decode_bytes(&comtrade::encode_text(&pasted, Encoding::Cp1251), Encoding::Cp866).chars().map(comtrade::best_fit_1251).collect();
        assert_eq!(d.computed[j].name, want);
        assert!(d.pending_of(j).is_some(), "still linked");
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.computed[j].name, pasted);
        // Renamed, it keeps its name.
        assert_eq!(crate::chandlg::rename(d, ChanKey::Computed(j), "Своё"), Ok(()));
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[j].name, "Своё");
    }

    /// Pasted while the record shows 866, a lane's raw name is its name in
    /// 866 bytes (a best-fit name pasted under 866 reads back in
    /// 1251 with «¦» as 0xB3, and itself again in 866).
    #[test]
    fn a_lane_pasted_while_866_is_shown_reads_its_866_bytes() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "IA ДОМНА 6".into();
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        d.selection = [ChanKey::Analog(3)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
        assert_eq!(d.computed[j].name, "IA -+¦=L 6 (вст.)");
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.computed[j].name, "IA -+і=L 6 (ўбв.)");
        assert_eq!(d.osc.analog[3].id, "IA ДОМНА 6");
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[j].name, "IA -+¦=L 6 (вст.)");
    }

    /// A lane pasted while 866 is shown into a UTF-8 record stores the name
    /// as read (UTF-8), not 866 bytes: the next switch would show U+FFFD.
    #[test]
    fn a_lane_pasted_while_866_is_shown_into_a_utf8_record_keeps_its_name() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.text_enc = Some(Encoding::Utf8);
        d.osc.analog[3].id = "Ток фази В".into();
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        d.selection = [ChanKey::Analog(3)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
        let under_866 = d.computed[j].name.clone();
        d.set_codepage(Encoding::Cp1251);
        let under_1251 = d.computed[j].name.clone();
        assert!(!under_1251.contains('\u{FFFD}'), "{under_1251}");
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[j].name, under_866, "866 → 1251 → 866");
        d.set_codepage(Encoding::Utf8);
        assert_eq!(d.computed[j].name, under_1251, "UTF-8 reads it as 1251 does");
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[j].name, under_866, "and 866 again");
    }

    /// The record comment saved in a `.cff` is the text without a `.hdr`'s
    /// BOM: not raw BOM bytes in a UTF-8 file, not a «?» in a 1251 one.
    #[test]
    fn a_boms_hdr_is_saved_in_a_cff_without_its_bom() {
        for (utf8, enc) in [(true, Encoding::Utf8), (false, Encoding::Cp1251)] {
            let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
            osc.rev_year = 2013;
            if utf8 {
                osc.text_enc = Some(Encoding::Utf8);
                osc.station = "Підстанція".into();
            }
            let mut d = Doc::new(osc, "x".into());
            d.codepage = enc;
            d.hdr = Some("\u{FEFF}Коментар".into());
            let bytes = comtrade::write_cff(&d.osc, &d.cff_sections(), d.codepage).unwrap();
            let mark = b"--- file type: HDR ---\r\n";
            let at = bytes.windows(mark.len()).position(|w| w == mark).expect("an HDR section") + mark.len();
            let body = &bytes[at..at + 16];
            let want = if utf8 { "Коментар".as_bytes().to_vec() } else { comtrade::encode_text("Коментар", Encoding::Cp1251) };
            assert!(body.starts_with(&want), "{enc:?}: {body:02x?}");
        }
    }

    /// A pasted lane renamed before any «Кодування» keeps its name (its raw
    /// name is set at the paste); emptied, it shows its name as pasted.
    #[test]
    fn a_pasted_lane_renamed_first_keeps_its_name() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "IA ДОМНА 6".into();
        d.init_set_keys();
        d.selection = [ChanKey::Analog(3)].into();
        app.copy_channels_for_merge();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let j = d.computed.iter().position(|c| c.formula == crate::merge_ui::PENDING).unwrap();
        let pasted = d.computed[j].name.clone();
        assert_eq!(crate::chandlg::rename(d, ChanKey::Computed(j), "Своё"), Ok(()));
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[j].name, "Своё");
        assert_eq!(crate::chandlg::rename(d, ChanKey::Computed(j), ""), Ok(()));
        let want: String = comtrade::decode_bytes(&comtrade::encode_text(&pasted, Encoding::Cp1251), Encoding::Cp866).chars().map(comtrade::best_fit_1251).collect();
        assert_eq!(d.computed[j].name, want, "its raw name, as read now");
        assert!(d.pending_of(j).is_some());
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.computed[j].name, pasted);
    }

    /// A merged channel keeps its lane's name as read: the bytes as pasted
    /// (866 → merge → 1251 gives the pasted name back), the alias of a
    /// rename (kept across a switch).
    #[test]
    fn a_merged_lane_keeps_its_name_as_read() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "IA ДОМНА 6".into();
        d.osc.analog[4].id = "IB ДОМНА 6".into();
        d.init_set_keys();
        d.selection = [ChanKey::Analog(3), ChanKey::Analog(4)].into();
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let lanes: Vec<usize> = (0..d.computed.len()).filter(|&j| d.computed[j].formula == crate::merge_ui::PENDING).collect();
        let pasted = d.computed[lanes[0]].name.clone();
        assert_eq!(crate::chandlg::rename(d, ChanKey::Computed(lanes[1]), "Своё"), Ok(()));
        d.set_codepage(Encoding::Cp866);
        let na = d.osc.analog.len();
        app.merge_records();
        let d = app.active_doc_mut().unwrap();
        d.set_codepage(Encoding::Cp1251);
        assert_eq!((d.osc.analog[na].id.as_str(), d.osc.analog[na + 1].id.as_str()), (pasted.as_str(), "Своё"));
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.osc.analog[na + 1].id, "Своё");
    }

    /// The names as read, taken from the names shown now (`ensure_name_raw`)
    /// or for channels a merge appends (`move_appended_keys`), keep a
    /// character 866 lacks but its reading shows as the 866 byte read so
    /// ([`comtrade::encode_shown`]), as a pasted lane's name does (#83).
    #[test]
    fn names_taken_from_the_shown_ones_use_the_shown_encoding() {
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.read_enc = Encoding::Cp1251;
        d.codepage = Encoding::Cp866;
        d.osc.analog[0].id = "A¦".into();
        d.name_raw.clear();
        d.ensure_name_raw();
        assert_eq!(d.name_raw[2].bytes, [b'A', 0xB3], "«¦» is the 866 byte it reads back from");
        // A channel appended by a merge, its name shown the same way.
        d.init_set_keys();
        let (na, nd) = (d.osc.analog.len(), d.osc.digital.len());
        let mut added = d.osc.analog[0].clone();
        added.id = "B¦".into();
        d.osc.analog.push(added);
        d.move_appended_keys(na, na, nd, nd);
        assert_eq!(d.name_raw[2 + na].bytes, [b'B', 0xB3]);
        assert_eq!(d.set.keys[na], "B\u{456}", "its file-name key: those bytes as 1251 text");
    }

    /// A rename on a document whose names as read were never taken (the
    /// demo) takes them first: an empty rename brings the file's name back.
    #[test]
    fn an_empty_rename_brings_the_name_back_without_kept_names() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        let own = d.osc.analog[0].id.clone();
        assert!(d.name_raw.is_empty());
        assert_eq!(crate::chandlg::rename(d, ChanKey::Analog(0), "X"), Ok(()));
        assert_eq!(crate::chandlg::rename(d, ChanKey::Analog(0), ""), Ok(()));
        assert_eq!(d.osc.analog[0].id, own);
    }

    /// An alias typed equal to the file's name as shown is still an alias
    /// (the alias field is non-empty): kept as typed across «Кодування».
    #[test]
    fn an_alias_equal_to_the_file_name_is_kept() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[0].id = "Ток".into();
        d.osc.analog[1].id = "Ток 2".into();
        d.init_set_keys();
        // The channel dialog renames it away and back to the same text.
        assert_eq!(crate::chandlg::rename(d, ChanKey::Analog(0), "X"), Ok(()));
        assert_eq!(crate::chandlg::rename(d, ChanKey::Analog(0), "Ток"), Ok(()));
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.osc.analog[0].id, "Ток", "the alias as typed");
        assert_ne!(d.osc.analog[1].id, "Ток 2", "the file's name re-decoded");
    }

    /// Two pasted lanes whose names decode alike stay linked to their own
    /// pasted channels (by the lane, not the name) and merge their own
    /// values.
    #[test]
    fn pasted_lanes_named_alike_keep_their_own_channels() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "Ток линии В".into();
        d.osc.analog[4].id = "Ток линии С".into();
        d.init_set_keys();
        let (b, c) = (d.osc.analog[3].samples.clone(), d.osc.analog[4].samples.clone());
        d.selection = [ChanKey::Analog(3), ChanKey::Analog(4)].into();
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        let d = app.active_doc_mut().unwrap();
        let lanes: Vec<usize> = (0..d.computed.len()).filter(|&j| d.computed[j].formula == crate::merge_ui::PENDING).collect();
        assert_eq!(lanes.len(), 2);
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.computed[lanes[0]].name, d.computed[lanes[1]].name, "alike in 866");
        let own = |d: &Doc, j: usize| match &d.pending_of(j).unwrap().pasted.channel {
            Ok(a) => a.samples.clone(),
            Err(_) => Default::default(),
        };
        assert_eq!((own(d, lanes[0]), own(d, lanes[1])), (b.clone(), c.clone()));
        // An offset change redraws each lane from its own channel.
        d.set_merge_offset(0.0);
        let m = b.len() / 2;
        assert!((d.computed[lanes[0]].samples[m] - b[m]).abs() < 1e-9 && (d.computed[lanes[1]].samples[m] - c[m]).abs() < 1e-9);
        let na = d.osc.analog.len();
        app.merge_records();
        let d = app.active_doc().unwrap();
        let k = d.osc.analog.len() - na;
        assert_eq!(k, 2);
        let mid = b.len() / 2;
        let (mb, mc) = (&d.osc.analog[na].samples, &d.osc.analog[na + 1].samples);
        assert!((mb[mid] - b[mid]).abs() < 1e-9 && (mc[mid] - c[mid]).abs() < 1e-9, "{} {} / {} {}", mb[mid], b[mid], mc[mid], c[mid]);
    }

    /// An undo past a merge takes the names' bytes back with the channels:
    /// a merge elsewhere after it leaves each name its own.
    #[test]
    fn an_undo_past_a_merge_takes_the_bytes_back() {
        use crate::app::ChanKey;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[0].id = "IA ДОМНА 6".into();
        d.set_codepage(Encoding::Cp866);
        d.init_set_keys();
        d.selection = [ChanKey::Analog(2)].into();
        app.copy_channels_for_merge();
        app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
        app.paste_channels_for_merge();
        app.merge_records();
        while !app.active_doc().unwrap().undo.is_empty() {
            app.dispatch(Command::Undo);
        }
        let n = app.active_doc().unwrap().osc.analog.len();
        app.active_doc_mut().unwrap().selection.clear();
        app.paste_channels_for_merge();
        app.merge_records();
        let d = app.active_doc_mut().unwrap();
        assert_eq!(d.osc.analog.len(), n + 1, "merged at the end");
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(d.osc.analog[0].id, "IA ДОМНА 6");
    }

    /// «В» and «С» read as 866 both show «T»: two names alike each take
    /// their own bytes back, also after a channel merged in before them.
    #[test]
    fn names_that_decode_alike_keep_their_own_bytes() {
        use crate::app::ChanKey;
        for merge in [false, true] {
            let mut app = demo_record_app();
            let d = app.active_doc_mut().unwrap();
            d.codepage = Encoding::Cp1251;
            d.osc.analog[0].id = "Ток линии В".into();
            d.osc.analog[1].id = "Ток линии С".into();
            d.set_codepage(Encoding::Cp866);
            d.init_set_keys();
            assert_eq!(d.osc.analog[0].id, d.osc.analog[1].id);
            if merge {
                d.selection = [ChanKey::Analog(2)].into();
                app.copy_channels_for_merge();
                app.active_doc_mut().unwrap().selection = [ChanKey::Analog(0)].into();
                app.paste_channels_for_merge();
                app.merge_records();
            }
            let d = app.active_doc_mut().unwrap();
            let k = usize::from(merge);
            d.set_codepage(Encoding::Cp1251);
            assert_eq!((d.osc.analog[k].id.as_str(), d.osc.analog[k + 1].id.as_str()), ("Ток линии В", "Ток линии С"), "merge: {merge}");
            d.set_codepage(Encoding::Cp866);
            // В renamed meanwhile: С still takes its own bytes.
            d.osc.analog[k].id = "IB".into();
            d.set_codepage(Encoding::Cp1251);
            assert_eq!((d.osc.analog[k].id.as_str(), d.osc.analog[k + 1].id.as_str()), ("IB", "Ток линии С"), "merge: {merge}");
        }
    }

    /// #7: what named a channel before «Кодування» names it after — a
    /// quick-analysis channel's formula keeps computing, a level stays on its
    /// channel, a page's pick and a pair follow (under the old names the next
    /// «Розрахувати» would fail and the level would no longer draw). A renamed
    /// channel's level simply stays.
    #[test]
    fn references_follow_their_channel_across_a_code_page_switch() {
        use crate::app::{AnalysisTab, ChanKey};
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        for (i, n) in [(3, "IA ДОМНА 6"), (4, "IB ДОМНА 6"), (5, "IC ДОМНА 6")] {
            d.osc.analog[i].id = n.into();
        }
        d.osc.analog[1].id = "Свой".into();
        d.osc.digital[0].id = "Пуск ДОМНА".into();
        d.init_set_keys();
        d.osc.analog[1].id = "Другой".into();
        for i in [3, 1] {
            d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(i), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        }
        d.dif_pairs.push(crate::diagram::ChanPair::new("IA ДОМНА 6", "IB ДОМНА 6"));
        app.analysis_tab = AnalysisTab::Zero;
        let z = crate::quick_ui::page_index(AnalysisTab::Zero).unwrap();
        let q = &mut app.quick[z];
        (q.ia, q.ib, q.ic) = ("IA ДОМНА 6".into(), "IB ДОМНА 6".into(), "IC ДОМНА 6".into());
        q.zero_u_off = true;
        let g = q.generate(AnalysisTab::Zero, &[]);
        app.apply_quick(&g);
        crate::quick_ui::save_page(z, &app.quick[z].clone(), app.active_doc_mut().unwrap().set.tree.section_mut(crate::quick_ui::PAGE_KEYS[z]));
        assert!(app.append_computed(&[("D".into(), "\"Пуск ДОМНА\"*2".into())]).is_some(), "{:?}", app.dlg.alert());
        let d = app.active_doc_mut().unwrap();
        // A differential arm's pick follows; a text that only equals a name
        // (an edit's) does not.
        let dif = d.set.tree.section_mut(crate::quick_ui::PAGE_KEYS[4]);
        dif.child_mut("Leg_0").set_str("IA", "IA ДОМНА 6");
        dif.set_str("brakeCoeff", "IA ДОМНА 6");
        let before = d.computed.iter().find(|c| c.name == "3I0").unwrap().samples.clone();
        d.set_codepage(Encoding::Cp866);
        let dif = d.set.tree.section(crate::quick_ui::PAGE_KEYS[4]).unwrap();
        assert_eq!(dif.children["Leg_0"].attrs["IA"], d.osc.analog[3].id);
        assert_eq!(dif.attrs["brakeCoeff"], "IA ДОМНА 6", "not a channel pick");
        let dig = d.osc.digital[0].id.clone();
        assert!(d.computed.iter().find(|c| c.name == "D").unwrap().formula.contains(&format!("\"{dig}\"")), "a digital channel's reference too");
        let ia = d.osc.analog[3].id.clone();
        assert_eq!(ia, "IA -+¦=L 6");
        let i0 = d.computed.iter().find(|c| c.name == "3I0").unwrap();
        assert!(i0.formula.contains(&format!("\"{ia}\"")), "{}", i0.formula);
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(3), .. }), "the level stays on IA");
        assert!(matches!(d.comments[1].kind, CommentKind::Level { chan: ChanKey::Analog(1), .. }), "the alias's too");
        assert_eq!(d.dif_pairs[0].a, ia);
        let pick = d.set.tree.section(crate::quick_ui::PAGE_KEYS[z]).and_then(|s| s.children.get("IA")).and_then(|c| c.attrs.get("channelName")).cloned();
        assert_eq!(pick.as_deref(), Some(ia.as_str()));
        // A new calculation re-evaluates the old one: it still computes.
        assert!(app.append_computed(&[("X".into(), "Ua*2".into())]).is_some(), "{:?}", app.dlg.alert());
        let d = app.active_doc_mut().unwrap();
        assert_eq!(d.computed.iter().find(|c| c.name == "3I0").unwrap().samples, before);
        d.set_codepage(Encoding::Cp1251);
        assert!(d.computed.iter().find(|c| c.name == "3I0").unwrap().formula.contains("\"IA ДОМНА 6\""));
    }

    /// Names that decode alike are not followed: a formula on one channel
    /// is not rewritten to the text it shares with another channel's name in 866
    /// (it would read В) — it fails there, and works again back in 1251; a
    /// level on С stays on С.
    #[test]
    fn names_that_decode_alike_are_not_followed() {
        use crate::app::ChanKey;
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.codepage = Encoding::Cp1251;
        d.osc.analog[3].id = "Ток линии В".into();
        d.osc.analog[4].id = "Ток линии С".into();
        d.init_set_keys();
        d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(4), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        assert!(app.append_computed(&[("X".into(), "\"Ток линии С\"*2".into())]).is_some());
        let d = app.active_doc_mut().unwrap();
        let before = d.computed[0].samples.clone();
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.osc.analog[3].id, d.osc.analog[4].id);
        assert_eq!(d.computed[0].formula, "\"Ток линии С\"*2", "not rewritten");
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(4), .. }));
        d.set_codepage(Encoding::Cp1251);
        assert!(app.append_computed(&[("Y".into(), "1".into())]).is_some(), "{:?}", app.dlg.alert());
        assert_eq!(app.active_doc().unwrap().computed[0].samples, before);
    }

    /// The formula editor resolves a renamed channel by its new name.
    #[test]
    fn the_formula_editor_takes_a_new_name() {
        let mut app = demo_record_app();
        assert_eq!(crate::chandlg::rename(app.active_doc_mut().unwrap(), crate::app::ChanKey::Analog(0), "Новое"), Ok(()));
        app.dispatch(Command::QuickAnalysis);
        app.formula_page.rows.push(("X".into(), "Новое*2".into()));
        app.formula_page.dirty = true;
        app.quick_calc();
        assert_eq!(app.dlg.alert(), None);
        let d = app.active_doc().unwrap();
        let x = d.computed.iter().find(|c| c.name == "X").expect("X computed");
        assert_eq!(x.samples[10], d.flagged.analog[0].samples[10] * 2.0);
    }

    /// Issue #7: after «Кодування» «Швидкий аналіз» works on the names as
    /// now shown — formulas look the channels up by their shown name, which
    /// the switch re-decodes in place. A formula on the old names no longer
    /// resolves.
    #[test]
    fn quick_analysis_takes_the_names_of_a_new_code_page() {
        use crate::app::AnalysisTab;
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        // A 1251 record whose names were read as 866 (the guess, or the
        // user's pick), and computed on.
        d.codepage = Encoding::Cp1251;
        for (i, n) in [(3, "IA ДОМНА 6"), (4, "IB ДОМНА 6"), (5, "IC ДОМНА 6")] {
            d.osc.analog[i].id = n.into();
        }
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        d.recompute(false);
        let old = d.osc.analog[3].id.clone();
        assert_eq!(old, "IA -+¦=L 6");
        d.set_codepage(Encoding::Cp1251);
        app.analysis_tab = AnalysisTab::Zero;
        let q = &mut app.quick[crate::quick_ui::page_index(AnalysisTab::Zero).unwrap()];
        (q.ia, q.ib, q.ic) = ("IA ДОМНА 6".into(), "IB ДОМНА 6".into(), "IC ДОМНА 6".into());
        (q.ua, q.ub, q.uc) = ("Ua".into(), "Ub".into(), "Uc".into());
        let g = q.generate(AnalysisTab::Zero, &[]);
        app.apply_quick(&g);
        assert_eq!(app.dlg.alert(), None);
        let d = app.active_doc().unwrap();
        let i0 = d.computed.iter().find(|c| c.name == "3I0").expect("3I0 computed");
        assert_eq!(i0.formula, "3I0: (\"IA ДОМНА 6\", \"IB ДОМНА 6\", \"IC ДОМНА 6\")");
        // The formula editor alike; the old name is the record's no more.
        assert!(app.append_computed(&[("X".into(), "\"IB ДОМНА 6\"*2".into())]).is_some());
        assert!(app.append_computed(&[("Y".into(), format!("\"{old}\"*2"))]).is_none());
        assert_eq!(app.dlg.alert(), Some(msg_bad_channel_name().as_str()), "the bare bad-channel-name box");
    }

    #[test]
    fn init_guesses_the_code_page_from_the_names() {
        let osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        let mut d = Doc::new(osc, "x".into());
        // Names as an 866 file read with the 1251 default.
        let as_1251 = |s: &str| comtrade::decode_bytes(&comtrade::encode_text(s, Encoding::Cp866), Encoding::Cp1251);
        let mut d866 = Doc::new(d.osc.clone(), "y".into());
        d866.osc.station = as_1251("Подстанция");
        d866.osc.analog[0].id = as_1251("Напряжение");
        d866.init_record_text(Encoding::Cp1251);
        assert_eq!(d866.codepage, Encoding::Cp866);
        assert_eq!((d866.osc.station.as_str(), d866.osc.analog[0].id.as_str()), ("Подстанция", "Напряжение"));
        // The demo: a 1251 station and Latin channel names stay 1251.
        d.init_record_text(Encoding::Cp1251);
        assert_eq!(d.codepage, Encoding::Cp1251);
        assert!(d.osc.station.starts_with("Демо"));
    }

    /// A record whose `.cfg` fixed UTF-8 (issue #8): that is its code page
    /// under any program encoding — no guess re-decodes its names, a U+FFFD
    /// kept —, «Кодування» lists it as a third entry, current, and a switch
    /// to 866 or 1251 (its bytes read so) comes back to the same names; its
    /// UTF-8 `.hdr` is read as UTF-8 and written back byte for byte, while
    /// `Comments/Codepage` keeps the guess under the program encoding.
    #[test]
    fn a_utf8_record_keeps_utf8_names_and_hdr() {
        let dir = std::env::temp_dir().join(format!("fv_utf8_hdr_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let hdr = "Коментар: синтетичний запис\r\nПримітка: тест\r\n";
        std::fs::write(dir.join("rec.hdr"), hdr).unwrap();
        let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        osc.text_enc = Some(Encoding::Utf8);
        osc.station = "Підстанція".into();
        osc.analog[0].id = "Струм фази А".into();
        osc.analog[1].id = "Шина 2 напр\u{FFFD}".into();
        let mut d = Doc::new(osc, "x".into());
        d.path = Some(dir.join("rec.cfg"));
        d.init_record_text(Encoding::Cp1251);
        let _ = std::fs::remove_dir_all(&dir);
        let names = |d: &Doc| [d.osc.station.clone(), d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone()];
        let read = ["Підстанція", "Струм фази А", "Шина 2 напр\u{FFFD}"].map(String::from);
        assert_eq!((d.codepage, d.read_enc, names(&d)), (Encoding::Utf8, Encoding::Utf8, read.clone()));
        assert_eq!((d.hdr.as_deref(), d.hdr_cp), (Some(hdr), Encoding::Utf8));
        assert_eq!(d.hdr_file_bytes().unwrap(), hdr.as_bytes());
        // A BOM is saved back but kept out of the text others take.
        d.hdr = Some(format!("\u{FEFF}{hdr}"));
        assert_eq!(d.hdr_text(), hdr);
        assert!(d.hdr_file_bytes().unwrap().starts_with(b"\xEF\xBB\xBF"));
        let guess = crate::setfile::cp_code(comtrade::detect_codepage(hdr.as_bytes()));
        assert_eq!(d.set.tree.section("Comments").unwrap().get_int("Codepage", -1), guess);
        // «Кодування»: the two code pages, then UTF-8 — current.
        let items = codepage_items(d.read_enc);
        assert_eq!(items, [(Encoding::Cp866, "866 MS-DOS"), (Encoding::Cp1251, "Windows-1251"), (Encoding::Utf8, "UTF-8")]);
        assert_eq!(items.iter().position(|(e, _)| *e == d.codepage), Some(2));
        assert_eq!(codepage_items(Encoding::Cp1251).len(), 2, "a 1251 / 866 record: the two code pages");
        // 1251 is ANSI — the names narrowed with Windows' best fit, «?» where
        // there is none («√ ─ ä ∆» show «v - a ?») —, 866 is OEM over those
        // bytes; UTF-8 gives the names back as read, «√»
        // and box-drawing included; none counts as renamed.
        d.osc.analog[2].id = "U√3 ─ Iä ∆".into();
        d.name_raw.clear();
        d.init_set_keys();
        let read = [read[0].clone(), read[1].clone(), read[2].clone(), "U√3 ─ Iä ∆".into()];
        let names = |d: &Doc| [d.osc.station.clone(), d.osc.analog[0].id.clone(), d.osc.analog[1].id.clone(), d.osc.analog[2].id.clone()];
        let ansi = ["Підстанція", "Струм фази А", "Шина 2 напр?", "Uv3 - Ia ?"].map(String::from);
        let oem = ansi.clone().map(|s| comtrade::recode(&s, Encoding::Cp1251, Encoding::Cp866).chars().map(comtrade::best_fit_1251).collect::<String>());
        for (cp, shown) in [(Encoding::Cp1251, &ansi), (Encoding::Cp866, &oem), (Encoding::Cp1251, &ansi)] {
            d.set_codepage(cp);
            assert_eq!((d.codepage, &names(&d)), (cp, shown), "{cp:?}");
            assert_eq!(d.original_name(crate::app::ChanKey::Analog(2)), None, "{cp:?}: the file's name");
            d.set_codepage(Encoding::Utf8);
            assert_eq!(names(&d), read, "{cp:?} and back");
        }
        // 866 straight from 1251 and back.
        d.set_codepage(Encoding::Cp1251);
        d.set_codepage(Encoding::Cp866);
        d.set_codepage(Encoding::Cp1251);
        assert_eq!(names(&d), ansi);
        d.set_codepage(Encoding::Utf8);
        assert_eq!(names(&d), read);
        // Read under the program's UTF-8 or KOI8-R: that encoding, listed.
        for program in [Encoding::Utf8, Encoding::Koi8r] {
            let mut d = Doc::new(comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap(), "y".into());
            d.init_record_text(program);
            assert_eq!((d.codepage, d.read_enc), (program, program));
            assert_eq!(codepage_items(d.read_enc).last().map(|e| e.0), Some(program));
        }
    }

    /// On a UTF-8 record the names «Кодування» shows carry what named the
    /// channels along (#7): a formula on «√» follows it to 866's name and
    /// back, a level stays on its channel.
    #[test]
    fn a_utf8_record_s_references_follow_the_code_page() {
        use crate::app::ChanKey;
        use crate::comments::{Comment, CommentKind};
        let mut app = demo_record_app();
        let d = app.active_doc_mut().unwrap();
        d.osc.text_enc = Some(Encoding::Utf8);
        d.osc.analog[0].id = "Uл√3".into();
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.comments.push(Comment { kind: CommentKind::Level { chan: ChanKey::Analog(0), value: 1.0, from: 10, to: 20 }, text: String::new(), locked: false, hidden: false, id: Default::default() });
        assert!(app.append_computed(&[("X".into(), "\"Uл√3\"*2".into())]).is_some());
        let formula = |app: &App| app.active_doc().unwrap().computed.iter().find(|c| c.name == "X").unwrap().formula.clone();
        let d = app.active_doc_mut().unwrap();
        d.set_codepage(Encoding::Cp866);
        let oem = decode_name("Uл√3".as_bytes(), Encoding::Utf8, Encoding::Cp866);
        assert_eq!(d.osc.analog[0].id, oem);
        assert_eq!(formula(&app), format!("\"{oem}\"*2"));
        let d = app.active_doc_mut().unwrap();
        d.set_codepage(Encoding::Utf8);
        assert_eq!(d.osc.analog[0].id, "Uл√3");
        assert!(matches!(d.comments[0].kind, CommentKind::Level { chan: ChanKey::Analog(0), .. }));
        assert_eq!(formula(&app), "\"Uл√3\"*2");
    }

    /// A channel renamed on a UTF-8 / KOI8-R record before any «Кодування»
    /// switch keeps its name through 866 and back (as on a 1251 record).
    #[test]
    fn a_utf8_record_s_alias_survives_the_first_switch() {
        for read in [Encoding::Utf8, Encoding::Koi8r] {
            let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
            osc.text_enc = Some(read);
            osc.analog[0].id = "Струм".into();
            let mut d = Doc::new(osc, "x".into());
            d.init_record_text(Encoding::Cp1251);
            d.init_set_keys();
            crate::chandlg::rename(&mut d, crate::app::ChanKey::Analog(0), "Ток").unwrap();
            d.set_codepage(Encoding::Cp866);
            assert_eq!(d.osc.analog[0].id, "Ток", "{read:?}: 866");
            d.set_codepage(read);
            assert_eq!(d.osc.analog[0].id, "Ток", "{read:?}: back");
            assert_eq!(d.original_name(crate::app::ChanKey::Analog(0)).as_deref(), Some("Струм"), "{read:?}");
        }
    }

    /// A channel merged into a UTF-8 record while «866» shows keeps its
    /// bytes as that record reads them: back in UTF-8 it shows what a 1251
    /// record would, 866 shows it as merged again, and it is no rename.
    #[test]
    fn a_channel_merged_under_866_into_a_utf8_record_round_trips() {
        use crate::app::ChanKey;
        let mut osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        osc.text_enc = Some(Encoding::Utf8);
        let mut d = Doc::new(osc, "x".into());
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        let (na, nd) = (d.osc.analog.len(), d.osc.digital.len());
        let samples = vec![false; d.osc.sample_count()];
        d.osc.digital.push(fvb_core::DigitalChannel { index: nd as u32 + 1, id: "Ток".into(), phase: String::new(), normal: 0, samples: samples.into(), own_rate: 0.0 });
        d.digital_visible.resize(nd + 1, true);
        d.move_appended(na, na, nd, nd);
        assert_eq!(d.original_name(ChanKey::Digital(nd)), None, "the file's name");
        d.set_codepage(Encoding::Utf8);
        let as_1251 = comtrade::recode("Ток", Encoding::Cp866, Encoding::Cp1251);
        assert_eq!(d.osc.digital[nd].id, as_1251, "what a 1251 record shows, no U+FFFD");
        assert_eq!(d.original_name(ChanKey::Digital(nd)), None);
        d.set_codepage(Encoding::Cp866);
        assert_eq!(d.osc.digital[nd].id, "Ток");
    }

    /// A stored `Oscillogram/Codepage` applies to a UTF-8 record too:
    /// 0 = OEM (its bytes read as 866), 1 = ANSI, the names
    /// as read — UTF-8.
    #[test]
    fn a_stored_code_page_applies_to_a_utf8_record() {
        let mut app = demo_record_app();
        let ai = app.active.unwrap();
        let d = &mut app.docs[ai];
        d.osc.text_enc = Some(Encoding::Utf8);
        d.osc.analog[0].id = "Струм".into();
        d.init_record_text(Encoding::Cp1251);
        d.init_set_keys();
        d.set.tree.section_mut("Oscillogram").set_int("Codepage", 0);
        app.apply_record_settings(ai, false);
        let d = &mut app.docs[ai];
        let oem = decode_name("Струм".as_bytes(), Encoding::Utf8, Encoding::Cp866);
        assert_eq!((d.codepage, d.osc.analog[0].id.as_str()), (Encoding::Cp866, oem.as_str()));
        assert_eq!(crate::setfile::cp_code(d.codepage), 0, "saved back as 0");
        d.set.tree.section_mut("Oscillogram").set_int("Codepage", 1);
        app.apply_record_settings(ai, false);
        let d = &mut app.docs[ai];
        assert_eq!((d.codepage, d.osc.analog[0].id.as_str()), (Encoding::Utf8, "Струм"));
        assert_eq!(crate::setfile::cp_code(d.codepage), 1, "saved back as 1");
        // Any other non-zero value is its own encoding too (no KOI8-R the
        // combo would not list).
        d.set_codepage(Encoding::Cp866);
        d.set.tree.section_mut("Oscillogram").set_int("Codepage", 20866);
        app.apply_record_settings(ai, false);
        assert_eq!(app.docs[ai].codepage, Encoding::Utf8);
        // The combo's third entry is current for it, so the stored value is
        // not kept as a raw one (#82): 1 is written back.
        let d = &app.docs[ai];
        assert_eq!(d.cp_raw, None);
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        assert_eq!(t.section("Oscillogram").unwrap().get_int("Codepage", -1), 1);
    }

    /// #82: a stored `Oscillogram/Codepage` other than 0 / 1 (65001, 20866,
    /// 866 …) is read as ANSI — only 0 means OEM — so a
    /// record read in 1251 / 866 shows its names as read, the combo shows
    /// no entry (`SetCurSel` out of range), and the value is written back
    /// as it is until «Кодування» is used.
    #[test]
    fn a_stored_65001_or_20866_is_ansi_and_written_back() {
        let saved = |d: &Doc| {
            let mut t = d.set.tree.clone();
            d.store_settings(&mut t, false);
            t.section("Oscillogram").unwrap().get_int("Codepage", -1)
        };
        for stored in [65001, 20866, 866, 2] {
            let mut app = demo_record_app();
            let ai = app.active.unwrap();
            let d = &mut app.docs[ai];
            d.osc.analog[0].id = "Струм".into();
            d.init_record_text(Encoding::Cp1251);
            d.init_set_keys();
            d.set_codepage(Encoding::Cp866);
            d.set.tree.section_mut("Oscillogram").set_int("Codepage", stored);
            app.apply_record_settings(ai, false);
            let d = &mut app.docs[ai];
            assert_eq!(d.codepage, Encoding::Cp1251, "{stored}: ANSI");
            assert_eq!(d.osc.analog[0].id, "Струм", "{stored}: the names as read");
            assert_eq!(codepage_items(d.read_enc).len(), 2);
            assert_eq!(d.cp_raw, Some(stored));
            assert_eq!(saved(d), stored, "written back as stored");
            // Using «Кодування» replaces it by the combo's index.
            d.cp_raw = None;
            assert_eq!(saved(d), 1);
            d.set_codepage(Encoding::Cp866);
            assert_eq!(saved(d), 0);
        }
        // 0 and 1 are the combo's own entries.
        let mut app = demo_record_app();
        let ai = app.active.unwrap();
        app.docs[ai].set.tree.section_mut("Oscillogram").set_int("Codepage", 1);
        app.apply_record_settings(ai, false);
        assert_eq!(app.docs[ai].cp_raw, None);
    }

    #[test]
    fn hdr_comment_only_for_cfg_and_cff() {
        let mut app = demo_record_app();
        assert!(!app.hdr_comment_enabled());
        app.active_doc_mut().unwrap().path = Some("/x/rec.osc".into());
        app.dispatch(Command::HdrComment);
        assert!(app.dlg.hdr_edit.is_none());
        app.active_doc_mut().unwrap().path = Some("/x/rec.CFG".into());
        app.dispatch(Command::HdrComment);
        assert!(app.dlg.hdr_edit.is_some());
        let d = app.active_doc_mut().unwrap();
        // The dialog edits `Comments/UserData`, never the `.hdr` text.
        d.hdr = Some("hdr".into());
        app.dlg.hdr_edit = None;
        app.dispatch(Command::HdrComment);
        assert_eq!(app.dlg.hdr_edit.as_ref().unwrap().text, "");
        app.dlg.hdr_edit.as_mut().unwrap().text = "a\r\nb".into();
        let d = app.active_doc_mut().unwrap();
        d.set.modified = false;
        let st = app.dlg.hdr_edit.take().unwrap();
        let d = app.active_doc_mut().unwrap();
        d.type_record_comment(&st.text);
        assert!(d.set.modified);
        assert_eq!(d.set.tree.section("Comments").unwrap().get_str("UserData", ""), "a\nb");
        assert_eq!(d.hdr.as_deref(), Some("hdr"));
        let d = app.active_doc_mut().unwrap();
        d.hdr = Some("строка 1\nстрока 2".into());
        d.hdr_cp = Encoding::Cp866;
        let b = d.hdr_file_bytes().unwrap();
        assert_eq!(comtrade::decode_bytes(&b, Encoding::Cp866), "строка 1\r\nстрока 2");
    }

    #[test]
    fn duration_is_percent_g_seconds() {
        let osc = comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap();
        let t = duration_text(&osc);
        assert!(t.ends_with(" с"), "{t}");
        assert_eq!(t, tr_args("fileparams-duration-value", &[("duration", fvb_core::views::fmt_g(osc.duration()).into())]));
    }

    /// #321: a record whose channel names are read in the wrong code page, with a stored formula on the right
    /// ones. The formula's rows stay in the definition list and fail on every batch.
    fn mojibake_app() -> App {
        let mut app = App::new();
        app.add_doc(mojibake_doc());
        app
    }

    fn mojibake_doc() -> Doc {
        let mut d = Doc::new(comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap(), "demo".into());
        d.codepage = Encoding::Cp1251;
        for (i, n) in [(3, "IA ДОМНА 6"), (4, "IB ДОМНА 6"), (5, "IC ДОМНА 6")] {
            d.osc.analog[i].id = n.into();
        }
        d.init_set_keys();
        d.set_codepage(Encoding::Cp866);
        d.loose_defs.push(("Q1".into(), "\"IA ДОМНА 6\"*2".into()));
        d
    }

    fn operations(app: &mut App) {
        app.run_definition_batch();
        app.after_flag_command(crate::chansel::ChanFlag::Invert);
        app.recompute_doc(0);
        assert_eq!(app.apply_file_rate(0, "1234"), Ok(()));
    }

    /// #321: the box of the names no formula resolves shows once per record, not after every operation.
    #[test]
    fn the_bad_name_box_shows_once_per_record() {
        let mut app = mojibake_app();
        app.run_definition_batch();
        assert_eq!(app.dlg.alert(), Some(msg_bad_channel_name().as_str()));
        assert_eq!(app.dlg.alerts.len(), 1);
        app.dlg.alerts.clear();
        operations(&mut app);
        assert!(app.dlg.alerts.is_empty(), "{:?}", app.dlg.alerts);
        // Another record has its own box.
        let mut other = mojibake_app();
        other.run_definition_batch();
        assert_eq!(other.dlg.alerts.len(), 1);
    }

    /// #321: the offer lists the code pages with how the names read in each; the current one is chosen.
    #[test]
    fn the_offer_lists_how_the_names_read_in_each_code_page() {
        let mut app = mojibake_app();
        app.run_definition_batch();
        let offer = app.dlg.names_offers.front().cloned().expect("an offer behind the box");
        assert_eq!(offer.choice, Encoding::Cp866, "the current one");
        let cps: Vec<Encoding> = offer.rows.iter().map(|r| r.0).collect();
        assert_eq!(cps, [Encoding::Cp866, Encoding::Cp1251, Encoding::Utf8, Encoding::Koi8r]);
        let row = |cp: Encoding| offer.rows.iter().find(|r| r.0 == cp).unwrap().2.clone();
        assert!(row(Encoding::Cp866).starts_with("IA -+¦=L 6"), "{}", row(Encoding::Cp866));
        assert!(row(Encoding::Cp1251).starts_with("IA ДОМНА 6 | IB ДОМНА 6 | IC ДОМНА 6"), "{}", row(Encoding::Cp1251));
        assert_ne!(row(Encoding::Koi8r), row(Encoding::Cp1251));
        // Names of plain ASCII make no offer: the encoding is not the cause.
        let mut plain = demo_record_app();
        plain.active_doc_mut().unwrap().loose_defs.push(("Q1".into(), "Нет*2".into()));
        plain.run_definition_batch();
        assert_eq!(plain.dlg.alert(), Some(msg_bad_channel_name().as_str()));
        assert!(plain.dlg.names_offers.is_empty());
    }

    /// #321: OK applies the code page as «Кодування» does (names re-decoded), the formulas resolve and the
    /// box does not come back; the offer waits for the box's OK and Cancel leaves the record.
    #[test]
    fn the_offer_applies_the_code_page_with_ok() {
        let mut app = mojibake_app();
        app.run_definition_batch();
        let ctx = egui::Context::default();
        // The box first: the offer is not up behind it (Enter closes the box only).
        let enter = |app: &mut App, ctx: &egui::Context| {
            let raw = key_input(egui::Key::Enter);
            let _ = ctx.run(raw, |ctx| app.record_dialogs_ui(ctx));
        };
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        enter(&mut app, &ctx);
        assert!(app.dlg.alerts.is_empty() && !app.dlg.names_offers.is_empty(), "the box answered, the offer next: {:?} {}", app.dlg.alerts, !app.dlg.names_offers.is_empty());
        app.dlg.names_offers.front_mut().unwrap().choice = Encoding::Cp1251;
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        enter(&mut app, &ctx);
        assert!(app.dlg.names_offers.is_empty());
        let d = app.active_doc().unwrap();
        assert_eq!(d.codepage, Encoding::Cp1251);
        assert_eq!(d.osc.analog[3].id, "IA ДОМНА 6");
        assert!(d.computed.iter().any(|c| c.name == "Q1"), "the stored formula resolved and became a channel");
        assert!(app.dlg.alerts.is_empty(), "{:?}", app.dlg.alerts);
        operations(&mut app);
        assert!(app.dlg.alerts.is_empty(), "no box afterwards: {:?}", app.dlg.alerts);
    }

    #[test]
    fn the_offer_cancelled_leaves_the_record_and_the_box_stays_away() {
        let mut app = mojibake_app();
        app.run_definition_batch();
        app.dlg.alerts.clear();
        let before = app.active_doc().unwrap().osc.analog[3].id.clone();
        app.dlg.names_offers.front_mut().unwrap().choice = Encoding::Cp1251;
        app.finish_names_offer(false);
        assert!(app.dlg.names_offers.is_empty());
        assert_eq!(app.active_doc().unwrap().osc.analog[3].id, before);
        assert_eq!(app.active_doc().unwrap().codepage, Encoding::Cp866);
        operations(&mut app);
        assert!(app.dlg.alerts.is_empty() && app.dlg.names_offers.is_empty());
    }

    /// A record whose names are `enc` bytes read as 1251, with a stored formula naming them right.
    fn enc_doc(enc: Encoding) -> Doc {
        let mut d = Doc::new(comtrade::parse(DEMO_CFG, DEMO_DAT).unwrap(), "demo".into());
        d.codepage = Encoding::Cp1251;
        for (i, n) in [(3, "IA ДОМНА 6"), (4, "IB ДОМНА 6"), (5, "IC ДОМНА 6")] {
            d.osc.analog[i].id = comtrade::decode_bytes(&comtrade::encode_text(n, enc), Encoding::Cp1251);
        }
        d.init_set_keys();
        d.loose_defs.push(("Q1".into(), "\"IA ДОМНА 6\"*2".into()));
        d
    }

    fn saved_tree(d: &Doc) -> fvb_core::recset::SetTree {
        let mut t = d.set.tree.clone();
        d.store_settings(&mut t, false);
        t
    }

    /// #325: UTF-8 / KOI8-R chosen on a record read in 1251 survive a `.set` save and reopen: no box, no offer,
    /// the names read right; the stored number stays 1 (ANSI).
    #[test]
    fn utf8_and_koi8r_round_trip_through_a_set() {
        for enc in [Encoding::Utf8, Encoding::Koi8r] {
            let mut app = App::new();
            app.add_doc(enc_doc(enc));
            app.apply_codepage(0, enc);
            assert_eq!(app.docs[0].osc.analog[3].id, "IA ДОМНА 6", "{enc:?}");
            let t = saved_tree(&app.docs[0]);
            assert_eq!(t.section("Oscillogram").unwrap().get_int("Codepage", -1), 1, "{enc:?}: ANSI, 1");
            // Reopen: the same record, settings from the saved tree.
            let mut again = App::new();
            let mut d = enc_doc(enc);
            d.set.tree = t;
            again.add_doc(d);
            again.apply_record_settings(0, false);
            let d = &again.docs[0];
            assert_eq!((d.codepage, d.osc.analog[3].id.as_str()), (enc, "IA ДОМНА 6"), "{enc:?}");
            again.run_definition_batch();
            assert!(again.dlg.alerts.is_empty() && again.dlg.names_offers.is_empty(), "{enc:?}: {:?}", again.dlg.alerts);
            assert!(again.docs[0].computed.iter().any(|c| c.name == "Q1"), "{enc:?}: the formula resolved");
        }
    }

    /// #325: 0 / 1 load as before; the key is dropped when the record is back in 1251 / 866; an unknown key
    /// value falls back to the number.
    #[test]
    fn the_number_still_decides_without_a_known_key() {
        let mut app = App::new();
        app.add_doc(enc_doc(Encoding::Utf8));
        app.apply_codepage(0, Encoding::Utf8);
        let mut t = saved_tree(&app.docs[0]);
        assert_eq!(t.section("Oscillogram").unwrap().attrs.get("CodepageEnc").map(String::as_str), Some("utf-8"));
        app.apply_codepage(0, Encoding::Cp866);
        let back = saved_tree(&app.docs[0]);
        assert!(!back.section("Oscillogram").unwrap().attrs.contains_key("CodepageEnc"));
        let open = |t: &fvb_core::recset::SetTree| {
            let mut a = App::new();
            let mut d = enc_doc(Encoding::Utf8);
            d.set.tree = t.clone();
            a.add_doc(d);
            a.apply_record_settings(0, false);
            a.docs[0].codepage
        };
        assert_eq!(open(&back), Encoding::Cp866, "0");
        t.section_mut("Oscillogram").set_str("CodepageEnc", "klingon");
        assert_eq!(open(&t), Encoding::Cp1251, "an unknown value: the number (1)");
        t.section_mut("Oscillogram").attrs.remove("CodepageEnc");
        assert_eq!(open(&t), Encoding::Cp1251, "an old file with 1");
        // A later 866 choice by a version that does not know the key leaves 0 beside the stale key: 866 wins.
        t.section_mut("Oscillogram").set_str("CodepageEnc", "utf-8");
        t.section_mut("Oscillogram").set_int("Codepage", 0);
        assert_eq!(open(&t), Encoding::Cp866, "0 beats a stale key");
    }

    /// #325: the key is written only when the code page differs from the encoding the record was read in.
    #[test]
    fn the_key_is_written_only_when_the_code_page_differs_from_the_read_encoding() {
        let mut d = enc_doc(Encoding::Utf8);
        d.read_enc = Encoding::Utf8;
        d.codepage = Encoding::Utf8;
        let t = saved_tree(&d);
        assert!(!t.section("Oscillogram").unwrap().attrs.contains_key("CodepageEnc"), "its own code page: no key");
        d.codepage = Encoding::Koi8r;
        let t = saved_tree(&d);
        assert_eq!(t.section("Oscillogram").unwrap().attrs.get("CodepageEnc").map(String::as_str), Some("koi8-r"));
    }

    /// Review of #156, Minor 4a: a code page switch renames a copy's choice of the record's channels and its pairs,
    /// as it renames the record's own.
    #[test]
    fn a_code_page_switch_renames_a_copys_channels_and_pairs() {
        use crate::app::{Pane, PaneId};
        use crate::diagram::{ChanPair, DiagCmd};
        let mut app = App::new();
        app.add_doc(enc_doc(Encoding::Utf8));
        let (v, c): (PaneId, PaneId) = (app.add_copy(Pane::Vector), app.add_copy(Pane::Circle));
        app.diag_cmd(v, DiagCmd::ToggleChan(3));
        let (a, b) = (app.docs[0].osc.analog[3].id.clone(), app.docs[0].osc.analog[4].id.clone());
        app.choice_mut(c).unwrap().rx_pairs.push(ChanPair::new(a, b));
        app.apply_codepage(0, Encoding::Utf8);
        assert_eq!(app.docs[0].osc.analog[3].id, "IA ДОМНА 6");
        assert!(app.shown(v).unwrap().analog(3), "the copy's pick follows its channel");
        assert_eq!(app.choice_mut(c).unwrap().rx_pairs, [ChanPair::new("IA ДОМНА 6", "IB ДОМНА 6")]);
    }

    /// #325: a code page switch (the file parameters' combo, the offer) marks the record modified.
    #[test]
    fn a_code_page_switch_marks_the_record_modified() {
        let mut app = App::new();
        app.add_doc(enc_doc(Encoding::Utf8));
        app.docs[0].set.modified = false;
        app.apply_codepage(0, Encoding::Cp1251);
        assert!(!app.docs[0].set.modified, "no change, no mark");
        app.apply_codepage(0, Encoding::Utf8);
        assert!(app.docs[0].set.modified);
        app.docs[0].set.modified = false;
        app.dlg.names_offers.push_back(NamesOffer { doc: app.docs[0].serial, choice: Encoding::Koi8r, rows: Vec::new() });
        app.finish_names_offer(true);
        assert!(app.docs[0].set.modified, "the offer's OK too");
    }

    /// A code page the combo has no entry for (the offer's UTF-8 on a 1251 record) shows as current.
    #[test]
    fn the_combo_shows_the_offers_code_page() {
        assert_eq!(codepage_items_for(Encoding::Cp1251, Encoding::Utf8).last().map(|x| x.0), Some(Encoding::Utf8));
        assert_eq!(codepage_items_for(Encoding::Cp1251, Encoding::Cp866), codepage_items(Encoding::Cp1251));
    }

    /// #321, several records: each has its own box and its own offer, shown one after another.
    #[test]
    fn two_records_each_get_their_offer() {
        let mut app = mojibake_app();
        app.add_doc(mojibake_doc());
        for ai in 0..2 {
            if let Err(e) = app.docs[ai].run_batch(false) {
                app.push_batch_alert(ai, e.text(&crate::i18n::tr_with));
            }
        }
        assert_eq!(app.dlg.alerts.len(), 2, "a box each");
        let serials: Vec<u64> = app.dlg.names_offers.iter().map(|o| o.doc).collect();
        assert_eq!(serials, [app.docs[0].serial, app.docs[1].serial], "an offer each");
        // The first one's OK applies to its own record only.
        app.dlg.alerts.clear();
        app.dlg.names_offers.front_mut().unwrap().choice = Encoding::Cp1251;
        app.finish_names_offer(true);
        assert_eq!(app.docs[0].codepage, Encoding::Cp1251);
        assert_eq!(app.docs[1].codepage, Encoding::Cp866);
        assert_eq!(app.dlg.names_offers.front().map(|o| o.doc), Some(app.docs[1].serial));
        // An offer of a closed record is dropped.
        app.docs.remove(1);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| app.record_dialogs_ui(ctx));
        assert!(app.dlg.names_offers.is_empty());
    }

    /// #321: «Завантажити набір параметрів…» is a batch too: its box counts as the record's one.
    #[test]
    fn loading_settings_shows_the_bad_name_box_once() {
        let mut app = mojibake_app();
        app.docs[0].set.tree.section_mut("CalculatedChannels").set_str("Channel0", "Q2,\"IB ДОМНА 6\"+1");
        app.apply_record_settings(0, true);
        assert_eq!(app.dlg.alerts.len(), 1, "the box on load");
        assert_eq!(app.dlg.names_offers.len(), 1, "with its offer");
        app.dlg.alerts.clear();
        app.apply_record_settings(0, true);
        app.after_flag_command(crate::chansel::ChanFlag::Invert);
        assert!(app.dlg.alerts.is_empty(), "{:?}", app.dlg.alerts);
        assert_eq!(app.dlg.names_offers.len(), 1);
    }
}
