//! Channel unit normalisation (`0x422b10`, ledger L9.34): the COMTRADE unit
//! as written in the file (`ch+0x78`) becomes a canonical Latin base unit
//! (`ch+0x7c`) and a multiplier (`ch+0x98`) folded into the sample values,
//! so «кА» is "A" ×1000. Every eligibility test (vector / circle diagrams,
//! the «Каналы» dialog) and the SI-prefixed readouts work on the canonical
//! unit.
//!
//! The original compares CP1251 literals case-sensitively against the unit
//! and an upper-cased copy (`MakeUpper`, which folds Cyrillic too under the
//! ru-RU locale — seen on the VM, L9.210); nothing is trimmed.

/// A normalised unit.
#[derive(Debug, Clone, PartialEq)]
pub struct Unit {
    /// The canonical unit (`ch+0x7c`), or the raw unit when unrecognised.
    pub unit: String,
    /// The SI-prefix multiplier applied to the sample values.
    pub mult: f64,
    /// A trailing «/с» or "/s" was removed (`ch+0x154`).
    pub per_second: bool,
    /// No mapping matched (`ch+0x155`).
    pub unknown: bool,
}

fn ends_per_second(s: &str) -> bool {
    s.ends_with("/с") || s.ends_with("/s") // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
}

fn is_nom(s: &str) -> bool {
    matches!(s, "ном" | "Ном" | "НОМ") || s.eq_ignore_ascii_case("NOM") // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
}

/// The SI prefix of `raw` (in the original's test order): its length in
/// characters and its multiplier.
fn prefix(raw: &str) -> Option<(usize, f64)> {
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let first = chars.first().copied()?;
    // 3 chars ending in /с or /s: a prefix letter that is the whole unit.
    let short_rate = |n: usize| len == n && ends_per_second(raw);
    if raw.starts_with("мк") || raw.starts_with("mk") { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        return Some((2, 1e-6));
    }
    if matches!(first, 'u' | 'µ') {
        return Some((1, 1e-6));
    }
    if matches!(first, 'м' | 'm') { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        return (!(len == 1 || short_rate(3))).then_some((1, 1e-3));
    }
    if matches!(first, 'н' | 'Н' | 'n' | 'N') { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        let nom_rate = len == 5 && ends_per_second(raw) && is_nom(&chars[..3].iter().collect::<String>());
        return (!(len == 1 || short_rate(3) || is_nom(raw) || nom_rate)).then_some((1, 1e-9));
    }
    if matches!(first, 'к' | 'К' | 'k' | 'K') { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        return Some((1, 1e3));
    }
    if matches!(first, 'М' | 'M') { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        return (!(len == 1 || short_rate(3))).then_some((1, 1e6));
    }
    if matches!(first, 'Г' | 'G') { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        let two: String = chars.iter().take(2).collect::<String>().to_uppercase();
        let base = len == 2 && matches!(two.as_str(), "ГН" | "ГЦ" | "ГР"); // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        return (!(base || short_rate(4))).then_some((1, 1e9));
    }
    None
}

/// Normalise a COMTRADE unit as the channel constructor does (`0x422b10`).
pub fn normalize(raw: &str) -> Unit {
    let plain = |unit: &str, unknown: bool| Unit { unit: unit.to_string(), mult: 1.0, per_second: false, unknown };
    if raw.is_empty() || raw.eq_ignore_ascii_case("NONE") {
        return plain("", false);
    }
    let (mut s, mult) = match prefix(raw) {
        Some((n, m)) => (raw.chars().skip(n).collect::<String>(), m),
        None => (raw.to_string(), 1.0),
    };
    let mut per_second = false;
    for tail in ["/с", "/s"] { // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        if let Some(head) = s.strip_suffix(tail) {
            s = head.to_string();
            per_second = true;
            break;
        }
    }
    // MakeUpper folds Cyrillic too (a VM run, L9.210: «МВт» is W ×1e6).
    let u = s.to_uppercase();
    let canon = |c: &str| Unit { unit: c.to_string(), mult, per_second, unknown: false };
    match () {
        _ if matches!(u.as_str(), "А" | "A") => canon("A"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "В" | "V") => canon("V"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "ВА" | "В·А" | "V·A" | "VA") => canon("VA"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "ВТ" | "W") => canon("W"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "ВАР" | "VAR") => canon("var"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if s == "Ом" || s == "Ω" || u == "OHM" => canon("Ohm"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "Ф" | "F") => canon("F"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "ГН" | "H") => canon("H"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        // Degrees, nominal and per-unit drop the prefix again; string 3105
        // «°» is the fifth degree spelling (`0x42314c`).
        _ if matches!(s.as_str(), "гр" | "ГР" | "Гр" | "гР" | "°") || u == "DEG" => plain("DEG", false), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(s.as_str(), "н" | "Н" | "ном" | "Ном" | "НОМ") || u == "NOM" => plain("nom", false), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "О. Е." | "О.Е." | "ОЕ" | "О Е" | "P. U." | "P.U." | "PU" | "P U") => plain("p. u.", false), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(u.as_str(), "ГЦ" | "HZ") => canon("Hz"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(s.as_str(), "м" | "М" | "m" | "M") => canon("m"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(s.as_str(), "с" | "s") => canon("s"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ if matches!(s.as_str(), "См" | "S") => canon("S"), // not translated: the unit parser's spellings (Cyrillic and Latin), compared with the unit a record carries
        _ => plain(raw, true),
    }
}

/// The unit as the interface shows it (`0x42b740`; the original's language global `0x4ed17c` is never written, so it
/// is always Russian; ours follows the interface language): "DEG" → «°» (string 3105), then each Latin spelling
/// replaced in this order wherever it occurs (`CString::Replace`), then "Ohm" → «Ω» (string 3546, a no-op by then).
/// Applied to recognised units only (`0x42bc50` skips `ch+0x155`). `tr` makes the texts (keys `unit-*`, `prefix-*`);
/// the canonical unit itself stays Latin.
pub fn localise(unit: &str, tr: crate::Tr) -> String {
    const PAIRS: [(&str, &str); 23] = [
        ("OHM", "unit-ohm"),
        ("var", "unit-var"),
        ("VAr", "unit-var-cap"),
        ("Ohm", "unit-ohm"),
        ("nom", "unit-nom"),
        ("VA", "unit-va"),
        ("Hz", "unit-hz"),
        ("mk", "prefix-micro"),
        ("A", "unit-a"),
        ("V", "unit-v"),
        ("W", "unit-w"),
        ("F", "unit-f"),
        ("H", "unit-h"),
        ("m", "prefix-milli"),
        ("n", "prefix-nano"),
        ("K", "prefix-kilo"),
        ("k", "prefix-kilo"),
        ("M", "prefix-mega"),
        ("G", "prefix-giga"),
        ("s", "unit-s"),
        ("S", "unit-siemens"),
        ("p. u.", "unit-pu"),
        ("µ", "prefix-micro"),
    ];
    // One left-to-right pass: at each position the first pattern of the list that matches is replaced and the
    // translation is emitted as it is, never scanned again (a language's text may hold a later pattern's letters).
    let deg = tr("unit-deg");
    let mut out = String::new();
    let mut rest = unit;
    'next: while !rest.is_empty() {
        if let Some(r) = rest.strip_prefix("DEG") {
            out.push_str(&deg);
            rest = r;
            continue;
        }
        for (from, key) in PAIRS {
            if let Some(r) = rest.strip_prefix(from) {
                out.push_str(&tr(key));
                rest = r;
                continue 'next;
            }
        }
        let c = rest.chars().next().expect("not empty");
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// Is `unit` one of the normaliser's canonical outputs (a recognised unit,
/// `ch+0x155` clear)?
pub fn is_canonical(unit: &str) -> bool {
    matches!(unit, "A" | "V" | "VA" | "W" | "var" | "Ohm" | "F" | "H" | "DEG" | "nom" | "p. u." | "Hz" | "m" | "s" | "S")
}

/// A channel's unit as the readouts show it (`0x42bc50`): the canonical unit (`0x414c30`), which picks the SI prefix
/// (`0x43d960`), and what is needed to print the text after the prefix in the interface language ([`Shown::text`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shown {
    /// The canonical unit (Latin), or the raw unit when unrecognised.
    pub canon: String,
    /// A «/с» (`ch+0x154`) follows the unit.
    per_second: bool,
    /// The unit is shown as the record has it (unrecognised, `ch+0x155`).
    as_recorded: bool,
}

impl Shown {
    /// A file channel's: an unrecognised unit (`ch+0x155`) as is, else the unit with «/с» (string `0x4c5eac`) when
    /// per-second (`ch+0x154`), through [`localise`].
    pub fn file(unit: &str, per_second: bool) -> Shown {
        let as_recorded = !(is_canonical(unit) || unit.is_empty());
        Shown { canon: unit.to_string(), per_second: per_second && !as_recorded, as_recorded }
    }

    /// A computed channel's: its unit is stored as the formula gave it with both flags clear (`0x424504`,
    /// `0x425db0`), so any text is translated (`[kV]` → «кВ»).
    pub fn computed(unit: &str) -> Shown {
        Shown { canon: unit.to_string(), per_second: false, as_recorded: false }
    }

    /// The text after the SI prefix, in the interface language (`tr` makes the keys `unit-*`, `prefix-*`,
    /// `unit-per-second`): an unrecognised unit exactly as the record has it.
    pub fn text(&self, tr: crate::Tr) -> String {
        if self.as_recorded {
            return self.canon.clone();
        }
        let mut t = localise(&self.canon, tr);
        if self.per_second {
            t.push_str(&tr("unit-per-second"));
        }
        t
    }
}

impl From<&str> for Shown {
    fn from(unit: &str) -> Shown {
        Shown::file(unit, false)
    }
}

impl From<&String> for Shown {
    fn from(unit: &String) -> Shown {
        Shown::file(unit, false)
    }
}

impl From<&Shown> for Shown {
    fn from(s: &Shown) -> Shown {
        s.clone()
    }
}

/// The Ukrainian and the English unit texts the tests print with: the same words as `lang/uk.ftl` / `lang/en.ftl` (the
/// GUI's tests pin the files themselves), so this crate's tests need no GUI.
#[cfg(test)]
pub(crate) mod test_tr {
    const UNITS: [(&str, &str, &str); 24] = [
        ("unit-a", "А", "A"),
        ("unit-v", "В", "V"),
        ("unit-va", "ВА", "VA"),
        ("unit-w", "Вт", "W"),
        ("unit-var", "вар", "var"),
        ("unit-var-cap", "ВАр", "VAr"),
        ("unit-ohm", "Ом", "Ω"),
        ("unit-f", "Ф", "F"),
        ("unit-h", "Гн", "H"),
        ("unit-hz", "Гц", "Hz"),
        ("unit-s", "с", "s"),
        ("unit-siemens", "См", "S"),
        ("unit-deg", "°", "°"),
        ("unit-nom", "ном", "nom"),
        ("unit-pu", "в.о.", "p.u."),
        ("unit-per-second", "/с", "/s"),
        ("prefix-nano", "н", "n"),
        ("prefix-micro", "мк", "µ"),
        ("prefix-milli", "м", "m"),
        ("prefix-kilo", "к", "k"),
        ("prefix-mega", "М", "M"),
        ("prefix-giga", "Г", "G"),
        ("prefix-tera", "Т", "T"),
        ("prefix-peta", "П", "P"),
    ];

    fn table(key: &str, uk: bool) -> String {
        if key == "group-stat-rms" {
            return if uk { "СКЗ:" } else { "RMS:" }.to_string();
        }
        UNITS.iter().find(|u| u.0 == key).map_or_else(|| panic!("no test text for {key}"), |u| if uk { u.1 } else { u.2 }.to_string())
    }

    pub fn uk(key: &str) -> String {
        table(key, true)
    }

    pub fn en(key: &str) -> String {
        table(key, false)
    }
}

#[cfg(test)]
mod tests {
    use super::test_tr::{en, uk};
    use super::*;

    #[test]
    fn ukrainian_display_units() {
        let ru = |u: &str| localise(u, &uk);
        assert_eq!(ru("V"), "В");
        assert_eq!(ru("A"), "А");
        assert_eq!(ru("VA"), "ВА");
        assert_eq!(ru("var"), "вар");
        assert_eq!(ru("Ohm"), "Ом");
        assert_eq!(ru("Hz"), "Гц");
        assert_eq!(ru("W"), "Вт");
        assert_eq!(ru("nom"), "ном");
        assert_eq!(ru("DEG"), "°");
        assert_eq!(normalize("°").unit, "DEG", "string 3105");
        assert_eq!(ru("S"), "См");
        assert_eq!(ru("p. u."), "в.о.");
    }

    #[test]
    fn english_display_units() {
        let e = |u: &str| localise(u, &en);
        assert_eq!((e("V"), e("A"), e("VA"), e("var"), e("W")), ("V".into(), "A".into(), "VA".into(), "var".into(), "W".into()));
        assert_eq!((e("Ohm"), e("Hz"), e("nom"), e("DEG"), e("S")), ("Ω".into(), "Hz".into(), "nom".into(), "°".into(), "S".into()));
        assert_eq!(e("p. u."), "p.u.");
        assert_eq!(e("kV"), "kV");
        assert_eq!(Shown::file("V", true).text(&en), "V/s");
    }

    /// A translation is emitted as it is: a language's text that holds a later pattern's letters is not scanned again.
    #[test]
    fn a_translated_unit_is_not_translated_again() {
        let odd = |k: &str| match k {
            "unit-hz" => "Hn".to_string(),
            "prefix-nano" => "nn".to_string(),
            "prefix-kilo" => "kk".to_string(),
            other => en(other),
        };
        assert_eq!(localise("Hz", &odd), "Hn");
        assert_eq!(localise("kHz", &odd), "kkHn");
        assert_eq!(localise("n", &odd), "nn");
    }

    #[test]
    fn shown_unit_texts() {
        // A file channel: «кВ/с» is V per second, shown «В/с».
        let n = normalize("кВ/с");
        let s = Shown::file(&n.unit, n.per_second);
        assert_eq!((s.canon.as_str(), s.text(&uk).as_str(), s.text(&en).as_str()), ("V", "В/с", "V/s"));
        // An unrecognised file unit is shown as written, in every language.
        assert_eq!((Shown::file("kVs", false).text(&uk), Shown::file("kVs", false).text(&en)), ("kVs".into(), "kVs".into()));
        // A computed channel's unit is always translated, but only the
        // canonical one picks a prefix.
        let c = Shown::computed("kV");
        assert_eq!((c.canon.as_str(), c.text(&uk).as_str(), c.text(&en).as_str()), ("kV", "кВ", "kV"));
        assert_eq!(Shown::computed("В").text(&uk), "В");
    }

    #[test]
    fn prefixes_and_cyrillic_map_to_latin_base_units() {
        let n = |r: &str| {
            let u = normalize(r);
            (u.unit, u.mult)
        };
        assert_eq!(n("кА"), ("A".into(), 1e3));
        assert_eq!(n("кВ"), ("V".into(), 1e3));
        assert_eq!(n("А"), ("A".into(), 1.0));
        assert_eq!(n("В"), ("V".into(), 1.0));
        assert_eq!(n("a"), ("A".into(), 1.0), "Latin case folds");
        assert_eq!(n("мА"), ("A".into(), 1e-3));
        assert_eq!(n("мкА"), ("A".into(), 1e-6));
        assert_eq!(n("МВТ"), ("W".into(), 1e6));
        // MakeUpper folds Cyrillic (the original on the VM shows «МВт» at
        // 0.0005 as «500 Вт», L9.210).
        assert_eq!(n("МВт"), ("W".into(), 1e6));
        assert_eq!(n("вт"), ("W".into(), 1.0));
        assert_eq!(n("Ом"), ("Ohm".into(), 1.0));
        assert_eq!(n("кОм"), ("Ohm".into(), 1e3));
        assert_eq!(n("m"), ("m".into(), 1.0), "a lone prefix letter is the unit");
        assert_eq!(n("ном"), ("nom".into(), 1.0));
        assert_eq!(n("B"), ("B".into(), 1.0), "a Latin B is not a volt");
        assert!(normalize("B").unknown);
        assert_eq!(n(""), ("".into(), 1.0));
        assert_eq!(n("none"), ("".into(), 1.0));
        let r = normalize("м/с");
        assert_eq!((r.unit.as_str(), r.mult, r.per_second), ("m", 1.0, true), "a lone м before /с is the metre");
    }
}
