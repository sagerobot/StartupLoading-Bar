//! Pure helpers for per-app startup measurement (kept testable; the sysinfo
//! plumbing that feeds them lives in the monitor loop).

/// Bytes of disk I/O treated as equivalent to one millisecond of CPU time when
/// combining into a single impact magnitude. Rough by design — impact is shown
/// relative to other apps, so the exact constant only sets the CPU/disk balance.
pub const DISK_BYTES_PER_MS: f64 = 1_048_576.0; // 1 MiB ≈ 1 "ms" of weight

/// Seconds after system boot that a process appeared. Both inputs are seconds
/// since the UNIX epoch (sysinfo `Process::start_time` and `System::boot_time`).
/// Clock skew that would make this negative clamps to 0.
pub fn start_offset(start_time: u64, boot_time: u64) -> u32 {
    start_time.saturating_sub(boot_time).min(u32::MAX as u64) as u32
}

/// One scalar impact magnitude from CPU milliseconds and total disk bytes.
pub fn impact_score(cpu_ms: u64, disk_bytes: u64) -> f64 {
    cpu_ms as f64 + (disk_bytes as f64 / DISK_BYTES_PER_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_offset_subtracts_boot_time() {
        assert_eq!(start_offset(1_000_042, 1_000_000), 42);
    }

    #[test]
    fn start_offset_clamps_negative_to_zero() {
        assert_eq!(start_offset(1_000_000, 1_000_050), 0);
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
