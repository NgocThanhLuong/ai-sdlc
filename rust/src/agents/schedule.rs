//! Working hours and report slots (docs/design/ai-sdlc-workers.md section 5). Pure functions of a Unix
//! time: no clock is read here, so every case is testable. Time zones without daylight saving only: a
//! fixed `utc_offset` such as "+07:00", or one of the names in `ZONES`.
use crate::json::Json;

const ZONES: [(&str, i64); 9] = [
    ("UTC", 0),
    ("Asia/Ho_Chi_Minh", 7 * 3600),
    ("Asia/Bangkok", 7 * 3600),
    ("Asia/Jakarta", 7 * 3600),
    ("Asia/Singapore", 8 * 3600),
    ("Asia/Shanghai", 8 * 3600),
    ("Asia/Tokyo", 9 * 3600),
    ("Asia/Seoul", 9 * 3600),
    ("Asia/Kolkata", 5 * 3600 + 1800),
];
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Debug, Clone, PartialEq)]
pub struct Schedule {
    pub offset: i64,
    pub workdays: [bool; 7],
    pub start: i64,
    pub end: i64,
    pub report_every: i64,
    pub finish_current: bool,
}

impl Default for Schedule {
    fn default() -> Schedule {
        Schedule { offset: 7 * 3600, workdays: [true, true, true, true, true, false, false], start: 8 * 3600, end: 18 * 3600, report_every: 3600, finish_current: true }
    }
}

fn clock(text: &str) -> Result<i64, String> {
    let (h, m) = text.trim().split_once(':').ok_or_else(|| format!("'{text}' is not HH:MM"))?;
    let (h, m): (i64, i64) = (h.parse().map_err(|_| format!("'{text}' is not HH:MM"))?, m.parse().map_err(|_| format!("'{text}' is not HH:MM"))?);
    if !(0..24).contains(&h) || !(0..60).contains(&m) {
        return Err(format!("'{text}' is not a time of day"));
    }
    Ok(h * 3600 + m * 60)
}

fn offset(text: &str) -> Result<i64, String> {
    let sign = match text.chars().next() {
        Some('+') => 1,
        Some('-') => -1,
        _ => return Err(format!("utc_offset '{text}' must look like +07:00")),
    };
    let secs = clock(&text[1..])?;
    Ok(sign * secs)
}

pub fn duration(text: &str) -> Result<i64, String> {
    let t = text.trim();
    let (n, unit) = t.split_at(t.len().saturating_sub(1));
    let n: i64 = n.parse().map_err(|_| format!("'{t}' is not a duration like 30m or 1h"))?;
    let mult = match unit {
        "m" => 60,
        "h" => 3600,
        "d" => 86_400,
        _ => return Err(format!("'{t}' is not a duration like 30m or 1h")),
    };
    if n <= 0 {
        return Err("a duration must be positive".into());
    }
    Ok(n * mult)
}

impl Schedule {
    pub fn parse(j: &Json) -> Result<Schedule, String> {
        let mut s = Schedule::default();
        if let Some(o) = j.get("utc_offset").and_then(Json::as_str) {
            s.offset = offset(o)?;
        } else if let Some(z) = j.get("timezone").and_then(Json::as_str) {
            s.offset = ZONES.iter().find(|(n, _)| *n == z).map(|(_, o)| *o).ok_or_else(|| format!("time zone '{z}' is not known (zones with daylight saving are not supported): use utc_offset such as \"+07:00\""))?;
        }
        if let Some(Json::Arr(days)) = j.get("workdays") {
            s.workdays = [false; 7];
            for d in days {
                let name = d.as_str().unwrap_or("");
                let i = DAYS.iter().position(|x| *x == name).ok_or_else(|| format!("'{name}' is not a day: mon, tue, wed, thu, fri, sat, sun"))?;
                s.workdays[i] = true;
            }
        }
        if let Some(h) = j.get("hours").and_then(Json::as_str) {
            let (a, b) = h.split_once('-').ok_or("hours must look like 08:00-18:00")?;
            (s.start, s.end) = (clock(a)?, clock(b)?);
            if s.start >= s.end {
                return Err("the working day must end after it starts".into());
            }
        }
        if let Some(r) = j.get("report_every").and_then(Json::as_str) {
            s.report_every = duration(r)?;
        }
        match j.get("outside_hours").and_then(Json::as_str) {
            None | Some("finish-current-task") => {}
            Some("stop") => s.finish_current = false,
            Some(other) => return Err(format!("outside_hours '{other}' is not finish-current-task or stop")),
        }
        Ok(s)
    }

    /// (weekday with Monday = 0, seconds since local midnight, local date as days since 1970).
    pub fn local(&self, now: i64) -> (usize, i64, i64) {
        let t = now + self.offset;
        let days = t.div_euclid(86_400);
        (((days + 3).rem_euclid(7)) as usize, t.rem_euclid(86_400), days)
    }

    /// True during working hours of a working day: new tasks may be assigned and claimed.
    pub fn is_working(&self, now: i64) -> bool {
        let (wd, sec, _) = self.local(now);
        self.workdays[wd] && sec >= self.start && sec < self.end
    }

    /// The local date as text, for "one daily report per day".
    pub fn date(&self, now: i64) -> String {
        crate::clock::date_of_days(self.local(now).2)
    }

    /// The end of a working day has passed and the day report is due.
    pub fn day_over(&self, now: i64) -> bool {
        let (wd, sec, _) = self.local(now);
        self.workdays[wd] && sec >= self.end
    }

    /// The start of a working day has passed (the day plan is due).
    pub fn day_started(&self, now: i64) -> bool {
        let (wd, sec, _) = self.local(now);
        self.workdays[wd] && sec >= self.start
    }

    /// Number of the report slot `now` is in; a new number means an hourly report is due.
    pub fn slot(&self, now: i64) -> i64 {
        (now + self.offset).div_euclid(self.report_every)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(day_offset: i64, hh: i64, mm: i64) -> i64 {
        // local time hh:mm (+07:00) on Wednesday 2026-12-23 plus `day_offset` days
        let midnight_utc = 1_797_984_000; // 2026-12-23 00:00 UTC
        midnight_utc + day_offset * 86_400 + hh * 3600 + mm * 60 - 7 * 3600
    }

    #[test]
    fn the_anchor_is_a_wednesday() {
        let s = Schedule::default();
        let (wd, sec, _) = s.local(at(0, 10, 0));
        assert_eq!((wd, sec), (2, 10 * 3600), "Wednesday 10:00 local");
        assert_eq!(s.date(at(0, 10, 0)), "2026-12-23");
    }

    #[test]
    fn working_hours_and_days() {
        let s = Schedule::default();
        assert!(s.is_working(at(0, 8, 0)) && s.is_working(at(0, 17, 59)));
        assert!(!s.is_working(at(0, 7, 59)) && !s.is_working(at(0, 18, 0)), "18:00 is already outside");
        assert!(!s.is_working(at(3, 10, 0)), "Saturday");
        assert!(!s.is_working(at(4, 10, 0)), "Sunday");
        assert!(s.is_working(at(5, 10, 0)), "Monday");
        assert!(s.day_over(at(0, 18, 0)) && !s.day_over(at(0, 17, 59)) && !s.day_over(at(3, 19, 0)), "no day report on a weekend");
        assert!(s.day_started(at(0, 8, 0)) && !s.day_started(at(0, 7, 0)));
    }

    #[test]
    fn report_slots_change_every_hour_of_local_time() {
        let s = Schedule::default();
        assert_eq!(s.slot(at(0, 9, 0)), s.slot(at(0, 9, 59)));
        assert_ne!(s.slot(at(0, 9, 59)), s.slot(at(0, 10, 0)));
        let half = Schedule { report_every: 1800, ..Schedule::default() };
        assert_ne!(half.slot(at(0, 9, 29)), half.slot(at(0, 9, 30)));
    }

    #[test]
    fn parsing() {
        let j = Json::parse(r#"{"timezone":"Asia/Tokyo","workdays":["mon","wed"],"hours":"09:30-17:00","report_every":"30m","outside_hours":"stop"}"#).unwrap();
        let s = Schedule::parse(&j).unwrap();
        assert_eq!((s.offset, s.start, s.end, s.report_every, s.finish_current), (9 * 3600, 9 * 3600 + 1800, 17 * 3600, 1800, false));
        assert_eq!(s.workdays, [true, false, true, false, false, false, false]);
        assert_eq!(Schedule::parse(&Json::parse(r#"{"utc_offset":"-05:30"}"#).unwrap()).unwrap().offset, -(5 * 3600 + 1800));
        assert_eq!(Schedule::parse(&Json::parse("{}").unwrap()).unwrap(), Schedule::default());
        for bad in [r#"{"timezone":"America/New_York"}"#, r#"{"utc_offset":"7"}"#, r#"{"hours":"18:00-08:00"}"#, r#"{"hours":"25:00-26:00"}"#, r#"{"workdays":["funday"]}"#, r#"{"report_every":"0h"}"#, r#"{"outside_hours":"never"}"#] {
            assert!(Schedule::parse(&Json::parse(bad).unwrap()).is_err(), "{bad}");
        }
    }
}
