//! The time of day where the person is.

use chrono::{DateTime, Datelike, Days, Local, NaiveTime, TimeZone};

fn local(ms: i64) -> DateTime<Local> {
    Local.timestamp_millis_opt(ms).earliest().unwrap_or_default()
}

/// `hour:min` local time, `days` days after the day of `now`. In an hour the
/// clocks skip, the moment they do.
pub fn at(now: i64, days: u64, hour: u32, min: u32) -> i64 {
    let day = local(now).date_naive() + Days::new(days);
    let Some(t) = NaiveTime::from_hms_opt(hour, min, 0) else { return now };
    (0..4).find_map(|h| Local.from_local_datetime(&(day.and_time(t) + chrono::Duration::hours(h))).earliest()).map_or(now, |t| t.timestamp_millis())
}

/// The next `text` ("9:30", "930", "9点"), or none.
pub fn next(now: i64, text: &str) -> Option<i64> {
    let t = text.trim();
    let (h, m) = match t.split_once([':', '：', '点']) {
        Some((h, m)) => (h, if m.is_empty() { "0" } else { m.trim_end_matches('分') }),
        None if t.len() > 2 && t.is_ascii() => t.split_at(t.len() - 2),
        None => (t, "0"),
    };
    let (h, m) = (h.trim().parse().ok().filter(|h| *h < 24u32)?, m.trim().parse().ok().filter(|m| *m < 60u32)?);
    let today = at(now, 0, h, m);
    Some(if today > now { today } else { at(now, 1, h, m) })
}

/// `ms` as said today.
pub fn said(ms: i64, now: i64) -> String {
    let t = local(ms);
    let clock = t.format("%H:%M");
    match (t.date_naive() - local(now).date_naive()).num_days() {
        0 => clock.to_string(),
        1 => format!("明天 {clock}"),
        _ => format!("{} 月 {} 日 {clock}", t.month(), t.day()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_typed_is_the_next_one() {
        // Whatever the machine's zone: noon there.
        let noon = at(1_798_160_000_000, 0, 12, 0);
        let when = |s: &str| next(noon, s).map(|t| said(t, noon));
        assert_eq!(when("15:30").as_deref(), Some("15:30"));
        assert_eq!(when("930").as_deref(), Some("明天 09:30"));
        assert_eq!(when("9点").as_deref(), Some("明天 09:00"));
        assert_eq!(when("12").as_deref(), Some("明天 12:00"));
        assert_eq!((when("25:00"), when("soon"), when("")), (None, None, None));
    }
}
