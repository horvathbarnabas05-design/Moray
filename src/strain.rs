//! Whether the computer is short of something, so that background tabs should sleep sooner.

use windows::Win32::System::{
    Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

/// Percent of the memory in use. Windows starts to move programs to the disk a little above this.
const FULL: u32 = 85;

pub fn is_strained() -> bool {
    let (mut memory, mut power) = (MEMORYSTATUSEX::default(), SYSTEM_POWER_STATUS::default());
    memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: both pointers are valid locals, and the length is set. On failure the values stay zero.
    let known =
        unsafe { (GlobalMemoryStatusEx(&mut memory).is_ok(), GetSystemPowerStatus(&mut power).is_ok()) };
    is_short(if known.0 { memory.dwMemoryLoad } else { 0 }, if known.1 { power.ACLineStatus } else { 255 })
}

/// `line` is 0 on battery, 1 on mains and 255 if unknown, as on most desktop computers.
fn is_short(load: u32, line: u8) -> bool {
    load >= FULL || line == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_memory_or_a_battery_counts() {
        assert!(!is_short(84, 1) && !is_short(40, 255));
        assert!(is_short(85, 1) && is_short(40, 0));
        is_strained(); // Windows takes our questions
    }
}
