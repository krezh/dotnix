#![forbid(unsafe_code)]

use super::{sources::push, stats::SysStats};
use std::fs;

pub(super) fn update(stats: &mut SysStats, meminfo: &str, watched: bool) {
    let (mut mem_total, mut mem_avail, mut swap_total, mut swap_free) = (None, None, None, None);
    for line in meminfo.lines() {
        let parse = |rest: &str| rest.split_whitespace().next()?.parse::<u64>().ok();
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            mem_total = parse(rest);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            mem_avail = parse(rest);
            if !watched && mem_total.is_some() {
                break;
            }
        } else if watched && let Some(rest) = line.strip_prefix("SwapTotal:") {
            swap_total = parse(rest);
        } else if watched && let Some(rest) = line.strip_prefix("SwapFree:") {
            swap_free = parse(rest);
        }
        if mem_total.is_some()
            && mem_avail.is_some()
            && (!watched || (swap_total.is_some() && swap_free.is_some()))
        {
            break;
        }
    }
    if let (Some(total), Some(available)) = (mem_total, mem_avail) {
        stats.mem_total_kib = total;
        stats.mem_used_kib = total.saturating_sub(available);
    }
    if let (Some(total), Some(free)) = (swap_total, swap_free) {
        stats.swap_total_kib = total;
        stats.swap_used_kib = total.saturating_sub(free);
    }
}

pub(super) fn sample(stats: &mut SysStats, watched: bool) {
    if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
        update(stats, &meminfo, watched);
    }
    if stats.mem_total_kib > 0 {
        push(
            &mut stats.mem_history,
            stats.mem_used_kib as f32 / stats.mem_total_kib as f32,
        );
    }
}

#[cfg(test)]
#[path = "memory_test.rs"]
mod tests;
