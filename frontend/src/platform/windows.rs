//! What only Windows can tell. GPUI Kit already follows "Show animations".
//!
//! Later: taskbar progress, and a notification when a task ends in the background (story F15).

use windows_sys::Win32::System::{
    SystemServices::TIME_ZONE_ID_DAYLIGHT,
    Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION},
};

/// How far local time is ahead of UTC, in seconds. Used to know when "today" starts.
pub fn utc_offset_s() -> i64 {
    let mut zone = TIME_ZONE_INFORMATION::default();
    // SAFETY: the function only writes to `zone`.
    let season = unsafe { GetTimeZoneInformation(&mut zone) };
    let season_bias = if season == TIME_ZONE_ID_DAYLIGHT { zone.DaylightBias } else { zone.StandardBias };
    // Windows counts the minutes from local time to UTC.
    -60 * i64::from(zone.Bias + season_bias)
}
