//! The start stamp of a record that gets samples in front.

use super::{civil_from_days, days_from_civil, stamp_date, Oscillogram, Rules};

/// A time field `h:m:s[.fraction]` in units of 10⁻ᵈ s of the day, `d` its fraction's digits.
fn time_units(time: &str) -> Option<(i128, usize)> {
    let mut f = time.trim().splitn(3, ':');
    let whole = |s: &str| (!s.is_empty() && s.len() < 10 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<i128>().ok()).flatten();
    let (h, m, s) = (whole(f.next()?.trim())?, whole(f.next()?.trim())?, f.next()?.trim());
    let (s, fraction) = s.split_once('.').unwrap_or((s, ""));
    let d = fraction.len();
    if d > 15 {
        return None;
    }
    let fraction = if d == 0 { 0 } else { fraction.bytes().all(|b| b.is_ascii_digit()).then(|| fraction.parse::<i128>().ok()).flatten()? };
    Some(((h * 3600 + m * 60 + whole(s)?) * 10i128.pow(d as u32) + fraction, d))
}

fn time_text(units: i128, d: usize) -> String {
    let one = 10i128.pow(d as u32);
    let s = units / one;
    let time = format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60);
    if d == 0 { time } else { format!("{time}.{:0d$}", units % one) }
}

/// The date `days` days after `date`, in the revision's order (a field over 12 in the month's place reads as the day only
/// while it is one, so the order is not copied) and with the widths of its fields.
fn moved_date(date: &str, rev_year: i32, days: i64) -> Option<String> {
    let (y, m, d) = stamp_date(date, rev_year)?;
    let (y, m, d) = civil_from_days(days_from_civil(y, m, d) + days);
    let year = date.rsplit('/').next()?.trim();
    // Two digits are a year of 2000–2099.
    let year = if year.len() <= 2 && (2000..2100).contains(&y) { format!("{:02}", y - 2000) } else { format!("{y:04}") };
    Some(if Rules::of(rev_year).day_first { format!("{d:02}/{m:02}/{year}") } else { format!("{m:02}/{d:02}/{year}") })
}

impl Oscillogram {
    /// The record begins `seconds` earlier: its start stamp goes back by as much, over a midnight or a new year too, and
    /// the trigger's stays. The fraction gets as many digits as the shift needs, but not more than six unless it had them:
    /// seven would make the data file's time stamps nanoseconds ([`Oscillogram::stamp_per_second`]).
    ///
    /// A stamp whose time cannot be read stays as it is. One without a date (`00/00/0000`) has no day before: if the
    /// shift goes past its midnight, the trigger's time goes on instead, so that the time between the two is right.
    pub fn move_start_back(&mut self, seconds: f64) {
        let ns = (seconds * 1e9).round() as i128;
        let Some((units, digits)) = time_units(&self.stamps.start_time).filter(|_| ns > 0) else { return };
        // As many digits as the shift has, six or nine.
        let need = if ns % 1_000_000_000 == 0 { 0 } else if ns % 1_000_000 == 0 { 3 } else if ns % 1000 == 0 || self.stamp_per_second() == 1e6 { 6 } else { 9 };
        let d = digits.max(need);
        let day = 86_400 * 10i128.pow(d as u32);
        let back = if d >= 9 { ns * 10i128.pow(d as u32 - 9) } else { (ns + 10i128.pow(9 - d as u32) / 2) / 10i128.pow(9 - d as u32) };
        let start = units * 10i128.pow((d - digits) as u32) - back;
        let days = start.div_euclid(day) as i64;
        let rev = self.rev_year;
        let dated = |date: &str| stamp_date(date, rev).is_some_and(|(_, m, d)| (1..=12).contains(&m) && (1..=31).contains(&d));
        let st = &mut self.stamps;
        if days != 0 && !dated(&st.start_date) {
            let Some((t, td)) = time_units(&st.trigger_time) else { return };
            let td2 = td.max(d);
            let on = t * 10i128.pow((td2 - td) as u32) + back * 10i128.pow((td2 - d) as u32);
            st.trigger_time = time_text(on, td2);
            return;
        }
        if days != 0 {
            let Some(date) = moved_date(&st.start_date, rev, days) else { return };
            st.start_date = date;
        }
        st.start_time = time_text(start.rem_euclid(day), d);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{parse, stamp_seconds, Oscillogram};

    fn rec(rev: &str, start: &str, trigger: &str) -> Oscillogram {
        let cfg = format!("S,D,{rev}\n1,1A,0D\n1,A,,,V,1,0,0,-32768,32767,1,1,S\n50\n1\n1000,2\n{start}\n{trigger}\nASCII\n1\n");
        parse(&cfg, b"1,0,1\n2,1000,2\n").unwrap()
    }

    /// The start `back` seconds earlier, and what it reads as with the trigger where it was.
    #[test]
    fn the_start_goes_back_and_the_trigger_stays() {
        for (rev, start, back, date, time) in [
            ("1999", "04/03/2024,10:20:30.500000", 0.02, "04/03/2024", "10:20:30.480000"),
            // A shift finer than the stamp gives it digits.
            ("1999", "04/03/2024,10:20:30.5", 0.020_833, "04/03/2024", "10:20:30.479167"),
            ("1999", "04/03/2024,10:20:30", 0.02, "04/03/2024", "10:20:29.980"),
            ("1999", "04/03/2024,9:05:03.614", 0.02, "04/03/2024", "09:05:03.594"),
            // Midnight, the first of March of a leap year and of a common one, a new year.
            ("1999", "04/03/2024,00:00:00.000000", 0.02, "03/03/2024", "23:59:59.980000"),
            ("1999", "01/03/2024,00:00:00.010", 0.02, "29/02/2024", "23:59:59.990"),
            ("1999", "01/03/2023,00:00:00.010", 0.02, "28/02/2023", "23:59:59.990"),
            ("2013", "01/01/2024,00:00:00.010000", 0.02, "31/12/2023", "23:59:59.990000"),
            // More than a day.
            ("1999", "04/03/2024,00:00:10.000000", 100_000.0, "02/03/2024", "20:13:30.000000"),
            // Revision 1991: the month first, two digits of the year.
            ("1991", "03/01/24,00:00:00.010000", 0.02, "02/29/24", "23:59:59.990000"),
            ("1991", "01/01/00,00:00:00.010000", 0.02, "12/31/1999", "23:59:59.990000"),
            // A day over 12 in the month's place: the new date is written in the revision's order.
            ("1991", "13/01/2024,00:00:00.010000", 0.02, "01/12/2024", "23:59:59.990000"),
            ("1999", "03/13/2024,00:00:00.010000", 0.02, "12/03/2024", "23:59:59.990000"),
            // Nanoseconds.
            ("2013", "04/03/2024,10:20:30.000000500", 0.000_000_7, "04/03/2024", "10:20:29.999999800"),
            ("2013", "04/03/2024,10:20:30.000000", 0.000_833, "04/03/2024", "10:20:29.999167"),
        ] {
            let trigger = "05/03/2024,10:20:31.000000";
            let mut r = rec(rev, start, trigger);
            let (unit, was) = (r.stamp_per_second(), r.stamps.clone());
            r.move_start_back(back);
            assert_eq!((r.stamps.start_date.as_str(), r.stamps.start_time.as_str()), (date, time), "{rev} {start}");
            assert_eq!((&r.stamps.trigger_date, &r.stamps.trigger_time), (&was.trigger_date, &was.trigger_time), "{rev} {start}");
            assert_eq!(r.stamp_per_second(), unit, "{rev} {start}: the unit of the data file's stamps");
            let at = |s: &super::super::Stamps| stamp_seconds(&s.start_date, &s.start_time, r.rev_year).unwrap();
            assert!((at(&was) - at(&r.stamps) - back).abs() < 2e-6, "{rev} {start}");
        }
    }

    /// Stamps that say nothing stay so; without a date the time from the start to the trigger is what counts.
    #[test]
    fn stamps_without_a_time_or_a_date() {
        for (start, trigger) in [(",", ","), ("04/03/2024,", "04/03/2024,"), ("x,125959", "x,125959")] {
            let mut r = rec("1999", start, trigger);
            let was = r.stamps.clone();
            r.move_start_back(0.02);
            assert_eq!(r.stamps, was, "{start}");
        }
        let mut r = rec("1999", "00/00/0000,00:00:00.000000", "00/00/0000,00:00:00.050000");
        r.move_start_back(0.02);
        assert_eq!((r.stamps.start_date.as_str(), r.stamps.start_time.as_str()), ("00/00/0000", "00:00:00.000000"));
        assert_eq!(r.stamps.trigger_time, "00:00:00.070000");
        let mut r = rec("1999", "00/00/0000,10:00:00.000000", "00/00/0000,10:00:00.050000");
        r.move_start_back(0.02);
        assert_eq!((r.stamps.start_time.as_str(), r.stamps.trigger_time.as_str()), ("09:59:59.980000", "10:00:00.050000"));
    }
}
