//! ISO 8601 values stored in OOXML date cells.

use super::{Cell, DateTime, Time};

/// Excel strict OOXML writes elapsed times as PT... values in date cells.
/// Hours may exceed 23; use the existing duration representation.
fn iso_duration(s: &str) -> Option<Cell> {
    let mut rest = s.strip_prefix("PT")?;
    if rest.is_empty() {
        return None;
    }
    let integer = |s: &str| -> Option<i64> {
        if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        s.parse().ok()
    };
    let mut micros = 0i64;
    for (suffix, unit) in [('H', 3_600_000_000), ('M', 60_000_000)] {
        if let Some((part, remaining)) = rest.split_once(suffix) {
            micros = micros.checked_add(integer(part)?.checked_mul(unit)?)?;
            rest = remaining;
        }
    }
    if !rest.is_empty() {
        let secs = rest.strip_suffix('S')?;
        let (whole, fraction) = secs.split_once('.').unwrap_or((secs, ""));
        micros = micros.checked_add(integer(whole)?.checked_mul(1_000_000)?)?;
        if secs.contains('.') {
            if fraction.len() > 3 {
                return None;
            }
            let frac = integer(fraction)?;
            micros = micros.checked_add(frac * 10i64.pow(6 - fraction.len() as u32))?;
        }
    }
    Some(Cell::Duration(micros))
}

/// `openpyxl.utils.datetime.from_ISO8601` for the common forms.
pub(super) fn from_iso8601(s: &str) -> Option<Cell> {
    let s = s.trim();
    if s.starts_with("PT") {
        return iso_duration(s);
    }
    let (date, time) = match s.split_once(['T', ' ']) {
        Some((d, t)) => (Some(d), Some(t)),
        None if s.contains(':') => (None, Some(s)),
        None => (Some(s), None),
    };
    let parse_time = |t: &str| -> Option<Time> {
        let t = t.trim_end_matches('Z');
        let mut it = t.split(':');
        let hour = it.next()?.parse().ok()?;
        let minute = it.next().unwrap_or("0").parse().ok()?;
        let sec = it.next().unwrap_or("0");
        let (s, frac) = sec.split_once('.').unwrap_or((sec, ""));
        let micro = format!("{frac:0<6}").get(..6)?.parse().ok()?;
        Some(Time {
            hour,
            minute,
            second: s.parse().ok()?,
            micro,
        })
    };
    match (date, time) {
        (Some(d), t) => {
            let mut it = d.split('-');
            let (y, m, dd) = (
                it.next()?.parse().ok()?,
                it.next()?.parse().ok()?,
                it.next()?.parse().ok()?,
            );
            // A Python date is not a midnight datetime: pandas keeps it
            // as an object, even when the entire column contains dates.
            let Some(t) = t else {
                return Some(Cell::Date {
                    year: y,
                    month: m,
                    day: dd,
                });
            };
            let time = parse_time(t)?;
            Some(Cell::DateTime(DateTime {
                year: y,
                month: m,
                day: dd,
                time,
            }))
        }
        (None, Some(t)) => parse_time(t).map(Cell::Time),
        (None, None) => None,
    }
}

#[test]
fn iso_date_stays_a_date_in_a_mixed_column() {
    let html = crate::sheet::frame::to_html(&[
        vec![Cell::Str("Due".into())],
        vec![from_iso8601("2026-02-01").unwrap()],
        vec![from_iso8601("2026-02-02T12:30:00").unwrap()],
        vec![Cell::Str("Pending".into())],
    ]);
    assert!(html.contains("<td>2026-02-01</td>"));
    assert!(html.contains("<td>2026-02-02 12:30:00</td>"));
}

#[test]
fn iso_date_column_has_object_missing_values() {
    let html = crate::sheet::frame::to_html(&[
        vec![from_iso8601("2026-01-01").unwrap()],
        vec![from_iso8601("2026-02-01").unwrap()],
        vec![Cell::Empty],
    ]);
    assert!(html.contains("<th>2026-01-01</th>"));
    assert!(html.contains("<td>NaN</td>"));
}

#[test]
fn iso_date_explicit_midnight_still_has_datetime_semantics() {
    let html = crate::sheet::frame::to_html(&[
        vec![Cell::Str("Recorded".into())],
        vec![from_iso8601("2026-02-01T00:00:00").unwrap()],
        vec![Cell::Empty],
    ]);
    assert!(html.contains("<td>2026-02-01</td>"));
    assert!(html.contains("<td>NaT</td>"));
}
