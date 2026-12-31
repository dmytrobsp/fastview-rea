//! What the record keeps for the parameters bar and the dialogs: time
//! stamps, the COMTRADE 2013 local code, the time-stamp formatting
//! and the code-page tools.

use fvb_core::comtrade::{self, detect_codepage, encode_text, format_stamp, raw_stamp, recode, Encoding};

const CFG: &str = include_str!("../../../assets/demo/demo_fault.uk.cfg");
const DAT: &[u8] = include_bytes!("../../../assets/demo/demo_fault.uk.dat");

/// The interface text of the local-time mark (the GUI's Ukrainian one), so the tests need no GUI.
fn tr(key: &str) -> String {
    assert_eq!(key, "record-local-time");
    "Місцевий час".to_string()
}

#[test]
fn loader_keeps_station_device_and_stamps() {
    let rec = comtrade::parse(CFG, DAT).unwrap();
    assert_eq!(rec.device, "REC-1");
    assert!(rec.station.starts_with("Демо"));
    assert_eq!(rec.stamps.start_date, "01/01/2024");
    assert_eq!(rec.stamps.start_time, "00:00:00.000000");
    assert_eq!(rec.stamps.trigger_time, "00:00:00.030000");
    // Only revision 2013 has the time-code line.
    assert_eq!(rec.stamps.local_code, "");
}

/// Primary / secondary / PS are fields 11–13 of an analog line (the
/// coefficient dialog edits them); the writer's lines read back the same.
#[test]
fn analog_line_primary_secondary_ps() {
    let cfg = CFG.replacen("1,Ua,A,,V,1.0,0.0,0.0,-1000000,1000000,1.0,1.0,S", "1,Ua,A,,V,1.0,0.0,0.0,-1000000,1000000,110000,100,P", 1);
    let rec = comtrade::parse(&cfg, DAT).unwrap();
    let ua = &rec.analog[0];
    assert_eq!((ua.primary, ua.secondary, ua.is_primary), (110000.0, 100.0, true));
    assert_eq!((rec.analog[1].primary, rec.analog[1].secondary, rec.analog[1].is_primary), (1.0, 1.0, false));
    let (c, d) = comtrade::write(&rec, comtrade::Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, comtrade::Encoding::Cp1251);
    let back = comtrade::parse(&c, &d).unwrap();
    assert_eq!((back.analog[0].primary, back.analog[0].secondary, back.analog[0].is_primary), (110000.0, 100.0, true));
    // The tokens go back as read.
    assert!(c.contains(",110000,100,P\r\n"));
}

#[test]
fn rev_2013_reads_time_code_line_and_writer_keeps_stamps() {
    let cfg = CFG.replace("\r\n", "\n").replacen(",1999", ",2013", 1).replacen("ASCII\n1\n", "ASCII\n1\n+3h30,+3h30\n0,0\n", 1);
    let rec = comtrade::parse(&cfg, DAT).unwrap();
    assert_eq!(rec.stamps.time_code, "+3h30");
    assert_eq!(rec.stamps.local_code, "+3h30");
    assert_eq!((rec.stamps.tmq_code.as_str(), rec.stamps.leapsec.as_str()), ("0", "0"));
    let (c, d) = comtrade::write(&rec, comtrade::Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, comtrade::Encoding::Cp1251);
    assert!(c.contains("01/01/2024,00:00:00.030000\r\n"));
    // The writer keeps the revision as read and, at 2013, writes the
    // time-code and time-quality lines back as read.
    assert!(c.lines().next().unwrap().ends_with(",2013"));
    assert!(c.ends_with("ASCII\r\n1\r\n+3h30,+3h30\r\n0,0\r\n"), "{c}");
    let back = comtrade::parse(&c, &d).unwrap();
    assert_eq!(back.stamps, rec.stamps);
}

/// Revision 1999 has no time-code lines: none are written.
#[test]
fn rev_1999_writes_no_time_code_line() {
    let rec = comtrade::parse(CFG, DAT).unwrap();
    let (c, _) = comtrade::write(&rec, comtrade::Encoding::Cp1251);
    let c = comtrade::decode_bytes(&c, comtrade::Encoding::Cp1251);
    assert!(c.ends_with("ASCII\r\n1\r\n"), "{c}");
}

#[test]
fn raw_form_without_local_code() {
    // 1991: first field = month; "01/02/2024" is 2 January.
    assert_eq!(format_stamp("01/02/2024", "10:20:30.5", 1991, "", "", true, &tr), "02/01/2024, 10:20:30.5");
    // From 1999 the first field is the day (IEEE C37.111-1999): 1 February.
    assert_eq!(format_stamp("01/02/2024", "10:20:30.5", 1999, "", "", true, &tr), "01/02/2024, 10:20:30.5");
    // A "month" over 12 swaps; a two-digit year is one of 1970 to 2069.
    assert_eq!(raw_stamp("25/12/24", "t", 1991), "25/12/2024, t");
    assert_eq!(raw_stamp("12/25/24", "t", 1999), "25/12/2024, t");
    for (year, full) in [("98", "1998"), ("70", "1970"), ("99", "1999"), ("69", "2069"), ("00", "2000"), ("1998", "1998")] {
        assert_eq!(raw_stamp(&format!("12/25/{year}"), "t", 1991), format!("25/12/{full}, t"));
    }
    // Unparsable date → empty date part.
    assert_eq!(raw_stamp("x", "t", 1999), ", t");
}

/// The 2013 stamps are in the zone of `time_code`: UTC is the stamp less
/// it, local time UTC plus `local_code`; the fraction is shown as written.
#[test]
fn formatted_2013_stamp_utc_and_local() {
    let f = |tc: &str, lc: &str, utc: bool| format_stamp("31/12/2023", "23:30:00.012500", 2013, tc, lc, utc, &tr);
    // Stamps in UTC (time code 0), site at +3h30.
    assert_eq!(f("0", "+3h30", true), "31.12.2023, 23:30:00.012500 (UTC)");
    assert_eq!(f("0", "+3h30", false), "01.01.2024, 03:00:00.012500 (Місцевий час)");
    // Stamps in the site's own zone (+3h30): UTC is 3h30 earlier, local time is the stamp.
    assert_eq!(f("+3h30", "+3h30", true), "31.12.2023, 20:00:00.012500 (UTC)");
    assert_eq!(f("+3h30", "+3h30", false), "31.12.2023, 23:30:00.012500 (Місцевий час)");
    // Stamps at −5, site at +2: UTC 04:30 on the next day, local 06:30.
    assert_eq!(f("-5", "+2", true), "01.01.2024, 04:30:00.012500 (UTC)");
    assert_eq!(f("-5", "+2", false), "01.01.2024, 06:30:00.012500 (Місцевий час)");
    // An unknown time code (x, empty) counts as UTC; an unknown local code leaves the stamps' own zone.
    assert_eq!(f("x", "+3h30", false), "01.01.2024, 03:00:00.012500 (Місцевий час)");
    assert_eq!(f("-5", "x", false), "31.12.2023, 23:30:00.012500 (Місцевий час)");
    assert_eq!(format_stamp("01/01/2024", "01:00:00.0", 2013, "", "3", false, &tr), "01.01.2024, 01:00:00.0 (Місцевий час)");
    // Nanoseconds and leading zeros kept.
    assert_eq!(format_stamp("01/01/2024", "01:00:00.000000050", 2013, "0", "0", true, &tr), "01.01.2024, 01:00:00.000000050 (UTC)");
    // Time without a fraction → raw form.
    assert_eq!(format_stamp("01/01/2024", "01:00:00", 2013, "0", "+3", true, &tr), "01/01/2024, 01:00:00");
    assert_eq!(comtrade::zone_offset("-7h15"), Some(-(7 * 3600 + 15 * 60)));
    assert_eq!(comtrade::zone_offset("+10"), Some(36000));
    assert_eq!(comtrade::zone_offset(" 0 "), Some(0));
    assert_eq!(comtrade::zone_offset("x"), None);
}

#[test]
fn code_page_tables_round_trip_and_recode() {
    for enc in [Encoding::Cp1251, Encoding::Cp866] {
        let all: Vec<u8> = (0u8..=255).collect();
        let text = comtrade::decode_bytes(&all, enc);
        assert_eq!(encode_text(&text, enc), all, "{enc:?}");
    }
    // An 866 name read as 1251 is restored by switching to 866.
    let raw = encode_text("Ток линии А", Encoding::Cp866);
    let wrong = comtrade::decode_bytes(&raw, Encoding::Cp1251);
    assert_ne!(wrong, "Ток линии А");
    assert_eq!(recode(&wrong, Encoding::Cp1251, Encoding::Cp866), "Ток линии А");
}

#[test]
fn code_page_guess_counts_letters() {
    assert_eq!(detect_codepage(&encode_text("Напряжение Ua", Encoding::Cp1251)), Encoding::Cp1251);
    assert_eq!(detect_codepage(&encode_text("Напряжение Ua", Encoding::Cp866)), Encoding::Cp866);
    // A tie (ASCII only) gives 866.
    assert_eq!(detect_codepage(b"Ua Ub"), Encoding::Cp866);
}

#[test]
fn a_new_rate_keeps_the_time_axis() {
    let mut rec = comtrade::parse(CFG, DAT).unwrap();
    let (time, rate, dur) = (rec.time.clone(), rec.sample_rate, rec.duration());
    rec.set_rate_r(4000.0);
    assert_eq!(rec.rate_r, 4000.0);
    assert_eq!((rec.time.clone(), rec.sample_rate, rec.duration()), (time, rate, dur));
    assert_eq!(rec.samples_per_cycle(), 80);
}
