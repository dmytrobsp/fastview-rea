//! #652: in code page 866 the byte 0xA0 is the letter «а», which the reader, decoding in 1251, took for a blank.

use fvb_core::comtrade::{self, decode_bytes, encode_text, Encoding};

/// A record of the names `names` (station, device, an analog and a digital channel), their bytes in `page`.
fn cfg(names: [&str; 4], page: Encoding) -> Vec<u8> {
    let [station, device, analog, digital] = names.map(|n| encode_text(n, page));
    let text = |t: &str| t.as_bytes().to_vec();
    [
        station, text(","), device, text(",1999\r\n2,1A,1D\r\n1,"), analog, text(",,,V,1,0,0,-100,100,1,1,S\r\n1,"), digital,
        text(",,,0\r\n50\r\n1\r\n1000,1\r\n01/01/2024,00:00:00.000000\r\n01/01/2024,00:00:00.000000\r\nASCII\r\n1\r\n"),
    ]
    .concat()
}

/// The names read with the program code page `read`, as text in `page`.
fn names(bytes: &[u8], read: Encoding, page: Encoding) -> [String; 4] {
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!("fv_names_866_{}_{}", std::process::id(), N.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("r.cfg");
    std::fs::write(&path, bytes).unwrap();
    std::fs::write(path.with_extension("dat"), "1,0,5,0\r\n").unwrap();
    let r = comtrade::load_with(&path, read).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let as_page = |n: &str| if read == page { n.to_string() } else { decode_bytes(&encode_text(n, read), page) };
    [&r.station, &r.device, &r.analog[0].id, &r.digital[0].id].map(|n| as_page(n))
}

#[test]
fn an_866_name_keeps_its_letter_at_either_end() {
    for want in [["Фаза", "а1", "Напруга", "а"], ["Uа", "Iа", "Uа", "Iа"]] {
        assert_eq!(names(&cfg(want, Encoding::Cp866), Encoding::Cp1251, Encoding::Cp866), want);
    }
    // Blanks around a name still go.
    let spaced = cfg([" Фаза ", "\tа", "Фаза\t", " а "], Encoding::Cp866);
    assert_eq!(names(&spaced, Encoding::Cp1251, Encoding::Cp866), ["Фаза", "а", "Фаза", "а"]);
}

/// The byte 0xFF is a blank of 866 and «я» of 1251: read in 866, it stays at an end for the program, which may show the name in
/// 1251.
#[test]
fn a_1251_name_keeps_its_last_letter_when_read_in_866() {
    let want = ["Підстанція", "Лінія", "Напруга я", "я"];
    assert_eq!(names(&cfg(want, Encoding::Cp1251), Encoding::Cp866, Encoding::Cp1251), want);
    // Several of them too, and after a blank.
    let want = ["яя", "Ляя", "яяя", "Фаза яя"];
    assert_eq!(names(&cfg(want, Encoding::Cp1251), Encoding::Cp866, Encoding::Cp1251), want);
    let spaced = cfg([" яя ", "яя", "\tяя", "яя"], Encoding::Cp1251);
    assert_eq!(names(&spaced, Encoding::Cp866, Encoding::Cp1251), ["яя"; 4]);
}

/// A `.cff` is read alike.
#[test]
fn an_866_name_in_a_cff_keeps_its_letter() {
    let mut text = b"--- file type: CFG ---\r\n".to_vec();
    text.extend(cfg(["Фаза", "D", "Uа", "Да"], Encoding::Cp866));
    text.extend_from_slice(b"--- file type: DAT ASCII ---\r\n1,0,5,0\r\n");
    let (r, _) = comtrade::parse_cff(&text, Encoding::Cp1251).unwrap();
    let in_866 = |n: &str| decode_bytes(&encode_text(n, Encoding::Cp1251), Encoding::Cp866);
    assert_eq!([&r.station, &r.analog[0].id, &r.digital[0].id].map(|n| in_866(n)), ["Фаза", "Uа", "Да"]);
}

/// Read in UTF-8, U+00A0 is a blank as before; in KOI8-R the byte 0xA0 is none. Read in 1251 a lone one at an end stays,
/// for the program to settle with the code page, and two or more go.
#[test]
fn other_code_pages_read_as_before() {
    let blank = "\u{a0}";
    let named = |n: &str| format!("{blank}{n}{blank}");
    let want = ["Підстанція", "Рег", "Струм", "Дія"];
    let owned = want.map(named);
    let padded = [owned[0].as_str(), &owned[1], &owned[2], &owned[3]];
    assert_eq!(names(&cfg(padded, Encoding::Cp1251), Encoding::Cp1251, Encoding::Cp1251), padded);
    let many = want.map(|n| format!("{blank}{blank} {n} {blank}{blank}{blank}"));
    let many = [many[0].as_str(), &many[1], &many[2], &many[3]];
    assert_eq!(names(&cfg(many, Encoding::Cp1251), Encoding::Cp1251, Encoding::Cp1251), want);
    assert_eq!(names(&cfg(padded, Encoding::Utf8), Encoding::Utf8, Encoding::Utf8), want);
    // In KOI8-R 0xA0 is a line-drawing character: kept.
    let bytes: Vec<u8> = cfg(["~S", "D~", "~U~", "K~"], Encoding::Koi8r).into_iter().map(|b| if b == b'~' { 0xA0 } else { b }).collect();
    assert_eq!(names(&bytes, Encoding::Koi8r, Encoding::Koi8r), ["═S", "D═", "═U═", "K═"]);
}
