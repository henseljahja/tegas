//! Unix seconds and `2026-12-24T10:00:00Z`. No clock is read here.

/// Days since 1970-01-01 of a Gregorian date.
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let year_of_era = y - era * 400;
    let day_of_year = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719468
}

fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        yoe + era * 400 + i64::from(m <= 2),
        m,
        doy - (153 * mp + 2) / 5 + 1,
    )
}

/// The last second of the year 9999.
pub const MAX: i64 = 253_402_300_799;

/// Unix seconds as text. Times outside the years 1970 to 9999 are moved to the edge.
pub fn to_text(unix: i64) -> String {
    let unix = unix.clamp(0, MAX);
    let (y, m, d) = date(unix.div_euclid(86400));
    let s = unix.rem_euclid(86400);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        s / 3600,
        s / 60 % 60,
        s % 60
    )
}

/// Makes a time from six numbers, if it is a real one from 1970 on.
pub fn from_parts(y: i64, m: i64, d: i64, h: i64, min: i64, s: i64) -> Option<i64> {
    let fits = (1970..=9999).contains(&y)
        && (1..=12).contains(&m)
        && (1..=31).contains(&d)
        && (0..24).contains(&h)
        && (0..60).contains(&min)
        && (0..60).contains(&s);
    if !fits {
        return None;
    }
    let day = days(y, m, d);
    (date(day) == (y, m, d)).then_some(day * 86400 + h * 3600 + min * 60 + s)
}

/// Reads the one spelling that `to_text` writes.
pub fn from_text(text: &str) -> Option<i64> {
    let part = |from: usize, len: usize| text.get(from..from + len)?.parse::<i64>().ok();
    let unix = from_parts(
        part(0, 4)?,
        part(5, 2)?,
        part(8, 2)?,
        part(11, 2)?,
        part(14, 2)?,
        part(17, 2)?,
    )?;
    (to_text(unix) == text).then_some(unix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_times() {
        for (unix, text) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_798_106_400, "2026-12-24T10:00:00Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
            (MAX, "9999-12-31T23:59:59Z"),
        ] {
            assert_eq!(to_text(unix), text);
            assert_eq!(from_text(text), Some(unix));
        }
        for bad in [
            "2026-02-29T00:00:00Z",
            "2026-12-24T10:00:00",
            "2026-12-24 10:00:00Z",
            "2026-12-24T24:00:00Z",
            "+026-12-24T10:00:00Z",
            "",
            "2026-12-24T10:00:00é",
        ] {
            assert_eq!(from_text(bad), None, "{bad}");
        }
    }
}
