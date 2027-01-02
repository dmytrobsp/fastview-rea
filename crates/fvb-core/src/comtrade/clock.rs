//! What a record of revision 2013 says of the clock that stamped it, its `tmq_code,leapsec` line, as text (#468).

/// The time quality `code` ([`super::Stamps::tmq_code`]): the indicator of IEEE C37.118, a hexadecimal digit. 0 is a clock locked to
/// its source; 1 to B one that runs free, its time within 10⁻⁹ s to 10 s of UTC, ten times more with each; F one that has failed.
/// Another code, which the standard leaves open, is shown as it is; `None` where the file has none.
pub fn time_quality_text(code: &str, tr: crate::TrArgs) -> Option<String> {
    let code = code.trim();
    let mut digits = code.chars();
    let one = digits.next()?.to_digit(16).filter(|_| digits.next().is_none());
    Some(match one {
        Some(0) => tr("time-quality-locked", &[]),
        Some(x @ 1..=11) => {
            let (count, unit) = (10u32.pow((x - 1) % 3), ["ns", "us", "ms", "s"][(x as usize - 1) / 3]);
            tr("time-quality-error", &[("count", (count as usize).into()), ("unit", unit.into())])
        }
        Some(15) => tr("time-quality-failed", &[]),
        _ => code.to_string(),
    })
}

/// The leap-second indicator `code` ([`super::Stamps::leapsec`]): 0 none, 1 a second added in the record, 2 one left out, 3 the time
/// source cannot say. Another one as it is; `None` where the file has none.
pub fn leap_second_text(code: &str, tr: crate::TrArgs) -> Option<String> {
    let code = code.trim();
    let key = match code {
        "" => return None,
        "0" => "leap-second-none",
        "1" => "leap-second-added",
        "2" => "leap-second-deleted",
        "3" => "leap-second-unknown",
        _ => return Some(code.to_string()),
    };
    Some(tr(key, &[]))
}
