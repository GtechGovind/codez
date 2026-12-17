//! macOS and Linux.

/// How far local time is ahead of UTC, in seconds. Used to know when "today" starts.
pub fn utc_offset_s() -> i64 {
    // SAFETY: `time` accepts null, and `localtime_r` only writes to `local`. All zeros is a valid `tm`.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut local: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut local);
        local.tm_gmtoff
    }
}
