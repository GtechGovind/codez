//! Days and ages in local time.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::platform::windows::utc_offset_s;

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// The current time. Dates are in milliseconds since 1970, in UTC.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pub now_ms: u64,
    pub utc_offset_s: i64,
}

impl Clock {
    pub fn read() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
        Self { now_ms: now.as_millis() as u64, utc_offset_s: utc_offset_s() }
    }

    /// 0 is today, 1 is yesterday.
    pub fn days_ago(&self, date_ms: u64) -> i64 {
        self.local_day(self.now_ms) - self.local_day(date_ms)
    }

    /// `now`, `42m`, `1h`, `Mon` within a week, then `Dec 12`.
    pub fn age(&self, date_ms: u64) -> String {
        match self.now_ms.saturating_sub(date_ms) / 1000 {
            seconds if seconds < MINUTE => "now".into(),
            seconds if seconds < HOUR => format!("{}m", seconds / MINUTE),
            seconds if seconds < DAY => format!("{}h", seconds / HOUR),
            _ => self.day_name(date_ms),
        }
    }

    fn day_name(&self, date_ms: u64) -> String {
        let day = self.local_day(date_ms);
        if self.days_ago(date_ms) < 7 {
            // 1 January 1970 was a Thursday.
            return WEEKDAYS[(day + 4).rem_euclid(7) as usize].into();
        }
        let (month, day) = month_and_day(day);
        format!("{} {day}", MONTHS[month])
    }

    /// Days since 1970, where a day starts at local midnight.
    fn local_day(&self, date_ms: u64) -> i64 {
        (date_ms as i64 / 1000 + self.utc_offset_s).div_euclid(DAY as i64)
    }
}

/// The month from 0 and the day from 1, for a number of days since 1970.
fn month_and_day(mut day: i64) -> (usize, i64) {
    let days_in = |year: i64| if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) { 366 } else { 365 };
    let mut year = 1970;
    while day >= days_in(year) {
        day -= days_in(year);
        year += 1;
    }
    let february = days_in(year) - 337;
    let mut month = 0;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if day < length {
            break;
        }
        day -= length;
        month += 1;
    }
    (month, day + 1)
}
