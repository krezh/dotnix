use super::{SysStats, update};

#[test]
fn background_samples_leave_swap_until_the_panel_opens() {
    let mut stats = SysStats::default();
    let input = "MemTotal: 1024 kB\nMemAvailable: 600 kB\nSwapTotal: 512 kB\nSwapFree: 128 kB";
    update(&mut stats, input, false);
    assert_eq!((stats.mem_used_kib, stats.swap_used_kib), (424, 0));
    update(&mut stats, input, true);
    assert_eq!((stats.mem_used_kib, stats.swap_used_kib), (424, 384));
}

#[test]
fn incomplete_reading_keeps_the_last_known_memory_usage() {
    let mut stats = SysStats::default();
    update(&mut stats, "MemTotal: 100 kB\nMemAvailable: 25 kB", true);
    update(&mut stats, "MemTotal: 80 kB", true);
    assert_eq!((stats.mem_total_kib, stats.mem_used_kib), (100, 75));
}
