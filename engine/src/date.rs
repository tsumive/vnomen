//! The date and time on this computer's clock (local time, not UTC), for
//! `{date}` in headers and for file names.

/// Year, month, day, hour, minute, second.
pub type Local = (i32, u32, u32, u32, u32, u32);

/// Local time now.
#[cfg(windows)]
pub fn now() -> Local {
    /// `SYSTEMTIME` of the Windows API.
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        _day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        _milliseconds: u16,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetLocalTime(time: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: `t` is a valid SYSTEMTIME for the call to fill in
    unsafe { GetLocalTime(&mut t) };
    (
        i32::from(t.year),
        t.month.into(),
        t.day.into(),
        t.hour.into(),
        t.minute.into(),
        t.second.into(),
    )
}

/// Local time now.
#[cfg(unix)]
pub fn now() -> Local {
    // SAFETY: `time` takes a null pointer; `localtime_r` fills in the `tm` it is given
    let t = unsafe {
        let secs = libc::time(std::ptr::null_mut());
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&secs, &mut t);
        t
    };
    (
        t.tm_year + 1900,
        t.tm_mon as u32 + 1,
        t.tm_mday as u32,
        t.tm_hour as u32,
        t.tm_min as u32,
        t.tm_sec as u32,
    )
}

/// Today, as `2026-12-22`.
pub fn today() -> String {
    let (y, m, d, ..) = now();
    format!("{y}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_plausible_date() {
        let (y, m, d, h, mi, s) = super::now();
        assert!((2024..2200).contains(&y) && (1..=12).contains(&m) && (1..=31).contains(&d));
        assert!(h < 24 && mi < 60 && s <= 60);
        assert_eq!(super::today().len(), 10);
    }
}
