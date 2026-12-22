//! Pure helpers for per-app startup measurement (kept testable; the sysinfo
//! plumbing that feeds them lives in the monitor loop).

/// Bytes of disk I/O treated as equivalent to one millisecond of CPU time when
/// combining into a single impact magnitude. Rough by design — impact is shown
/// relative to other apps, so the exact constant only sets the CPU/disk balance.
pub const DISK_BYTES_PER_MS: f64 = 1_048_576.0; // 1 MiB ≈ 1 "ms" of weight

/// Seconds after sign-in that a process appeared. Both inputs are seconds since
/// the UNIX epoch. Anything already running at sign-in clamps to 0.
pub fn start_offset(start_time: u64, logon_time: u64) -> u32 {
    start_time.saturating_sub(logon_time).min(u32::MAX as u64) as u32
}

/// When the current Windows session was signed in to, in seconds since the UNIX
/// epoch. Not the system boot time: with Fast Startup (the Windows default) that
/// survives a shutdown, so it can be days before the startup being measured.
pub fn session_logon_time() -> Option<u64> {
    use windows::core::PWSTR;
    use windows::Win32::System::RemoteDesktop::{
        WTSFreeMemory, WTSQuerySessionInformationW, WTSSessionInfo, WTSINFOW,
        WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION,
    };
    unsafe {
        let mut buf = PWSTR::null();
        let mut len = 0u32;
        WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSSessionInfo,
            &mut buf,
            &mut len,
        )
        .ok()?;
        let filetime = (len as usize >= std::mem::size_of::<WTSINFOW>())
            .then(|| (*(buf.0 as *const WTSINFOW)).LogonTime);
        WTSFreeMemory(buf.0 as *mut _);
        filetime_to_unix(filetime?)
    }
}

/// Whether the app is starting as part of sign-in (as opposed to being opened by
/// hand later). True when the sign-in time can't be read.
pub fn is_startup_run() -> bool {
    const STARTUP_WINDOW_SECS: u64 = 10 * 60;
    let now = std::time::UNIX_EPOCH.elapsed().map(|d| d.as_secs()).unwrap_or(0);
    session_logon_time().map_or(true, |t| now.saturating_sub(t) < STARTUP_WINDOW_SECS)
}

/// FILETIME (100 ns ticks since 1601) to UNIX seconds; None for "not set" (0).
fn filetime_to_unix(filetime: i64) -> Option<u64> {
    u64::try_from(filetime / 10_000_000 - 11_644_473_600).ok()
}

/// One scalar impact magnitude from CPU milliseconds and total disk bytes.
pub fn impact_score(cpu_ms: u64, disk_bytes: u64) -> f64 {
    cpu_ms as f64 + (disk_bytes as f64 / DISK_BYTES_PER_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_offset_subtracts_logon_time() {
        assert_eq!(start_offset(1_000_042, 1_000_000), 42);
    }

    #[test]
    fn start_offset_clamps_negative_to_zero() {
        assert_eq!(start_offset(1_000_000, 1_000_050), 0);
    }

    #[test]
    fn filetime_converts_and_rejects_unset() {
        assert_eq!(filetime_to_unix(116_444_736_000_000_000), Some(0));
        assert_eq!(filetime_to_unix(116_444_736_420_000_000), Some(42));
        assert_eq!(filetime_to_unix(0), None);
    }

    #[test]
    fn session_logon_time_is_in_the_past_when_known() {
        // None in a service session (some CI runners).
        if let Some(t) = session_logon_time() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs();
            assert!(t > 1_600_000_000 && t <= now, "logon {t}, now {now}");
        }
    }

    #[test]
    fn impact_combines_cpu_and_disk() {
        // 50ms CPU + 1 MiB disk = 50 + 1 = 51.0
        assert_eq!(impact_score(50, 1_048_576), 51.0);
    }

    #[test]
    fn impact_zero_when_no_activity() {
        assert_eq!(impact_score(0, 0), 0.0);
    }
}
