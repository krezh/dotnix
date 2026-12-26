#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;

pub(super) fn read_net() -> Option<(u64, u64)> {
    let dev = fs::read_to_string("/proc/net/dev").ok()?;
    let mut totals = (0u64, 0u64);
    for line in dev.lines().skip(2) {
        let Some((name, counters)) = line.split_once(':') else {
            continue;
        };
        let name = name.trim();
        if !Path::new("/sys/class/net")
            .join(name)
            .join("device")
            .exists()
        {
            continue;
        }
        let mut fields = counters.split_whitespace();
        if let (Some(rx), Some(tx)) = (
            fields.next().and_then(|field| field.parse::<u64>().ok()),
            fields.nth(7).and_then(|field| field.parse::<u64>().ok()),
        ) {
            totals.0 += rx;
            totals.1 += tx;
        }
    }
    Some(totals)
}
