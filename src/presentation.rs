//! Formatting is the last operation before rendering. Keep byte counts, time
//! stamps and durations intact for ordering, limits and machine-readable data.
use chrono::{DateTime, Local};

const DISK: &[(&str, u128)] = &[
    ("B", 1),
    ("kB", 1_000),
    ("MB", 1_000_000),
    ("GB", 1_000_000_000),
    ("TB", 1_000_000_000_000),
];
const MEMORY: &[(&str, u128)] = &[
    ("B", 1),
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];
const TIME: &[(&str, u128)] = &[
    ("ns", 1),
    ("µs", 1_000),
    ("ms", 1_000_000),
    ("s", 1_000_000_000),
    ("min", 60_000_000_000),
    ("h", 3_600_000_000_000),
    ("d", 86_400_000_000_000),
];

fn hundredths(n: u128) -> String {
    let whole = n / 100;
    match n % 100 {
        0 => whole.to_string(),
        f if f % 10 == 0 => format!("{whole}.{}", f / 10),
        f => format!("{whole}.{f:02}"),
    }
}

fn scale(raw: u128, units: &[(&str, u128)]) -> String {
    // Round exactly once in the unit we print. A rounded boundary promotes
    // the unit, then the original value is used again.
    for (i, (unit, divisor)) in units.iter().copied().enumerate() {
        let scaled = (raw * 100 + divisor / 2) / divisor;
        if units
            .get(i + 1)
            .is_none_or(|&(_, next)| scaled * divisor < next * 100)
        {
            return format!("{} {unit}", hundredths(scaled));
        }
    }
    unreachable!("all unit tables have a final entry")
}
pub fn disk(bytes: u64) -> String {
    scale(bytes.into(), DISK)
}
pub fn memory(bytes: u64) -> String {
    scale(bytes.into(), MEMORY)
}
fn duration(ns: u128) -> String {
    if ns == 0 {
        return "0 s".into();
    }
    scale(ns, TIME)
}
pub fn nanos(ns: u64) -> String {
    duration(ns.into())
}
pub fn micros(us: u64) -> String {
    duration(u128::from(us) * 1000)
}
pub fn millis(ms: u64) -> String {
    duration(u128::from(ms) * 1_000_000)
}
pub fn factor(n: f64) -> String {
    if !n.is_finite() {
        return "—".into();
    }
    format!("{n:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}
pub fn percent(part: u64, total: u64) -> String {
    if total == 0 {
        return "—".into();
    }
    let denom = u128::from(total);
    format!(
        "{} %",
        hundredths((u128::from(part) * 10_000 + denom / 2) / denom)
    )
}
fn local(ms: u64, pattern: &str) -> String {
    i64::try_from(ms)
        .ok()
        .and_then(DateTime::from_timestamp_millis)
        .map(|t| t.with_timezone(&Local).format(pattern).to_string())
        .unwrap_or_else(|| "—".into())
}
pub fn local_time(ms: u64) -> String {
    local(ms, "%H:%M")
}
pub fn local_date_time(ms: u64) -> String {
    local(ms, "%d %b %Y %H:%M:%S")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn examples_use_decimal_disk_binary_memory_and_promote_a_rounded_minute() {
        assert_eq!(disk(3_310_000_000), "3.31 GB");
        assert_eq!(memory(8_117_000_000), "7.56 GiB");
        assert_eq!(nanos(59_999_000_000), "1 min");
        assert_eq!(millis(59_999), "1 min");
        assert_eq!(micros(3310), "3.31 ms");
        assert_eq!(nanos(932), "932 ns");
        assert_eq!(nanos(85_200_000_000), "1.42 min");
        assert_eq!(percent(1, 3), "33.33 %");
        assert_eq!(factor(1.50), "1.5");
    }

    #[test]
    fn raw_limits_and_order_are_distinct_even_if_the_display_strings_match() {
        let reserve = 10_000_000_000_u64;
        let below = reserve - 1;
        assert_eq!(disk(reserve), disk(below));
        assert!(below < reserve);
        let mut raw = [1_000_002, 1_000_001];
        assert_eq!(nanos(raw[0]), nanos(raw[1]));
        raw.sort_unstable();
        assert_eq!(raw, [1_000_001, 1_000_002]);
        assert_eq!(nanos(0), "0 s");
        assert_eq!(disk(0), "0 B");
        assert_eq!(memory(0), "0 B");
        assert_eq!(percent(0, 0), "—");
        assert_eq!(percent(0, 1), "0 %");
        assert_eq!(percent(u64::MAX, u64::MAX), "100 %");
        assert_eq!(percent(1, 8), "12.5 %");
        assert_eq!(factor(f64::NAN), "—");
        assert_eq!(factor(10.0), "10");
        assert_eq!(factor(1.256), "1.26");
        assert_eq!(disk(u64::MAX), "18446744.07 TB");
        assert_eq!(memory(u64::MAX), "16777216 TiB");
        assert_eq!(millis(u64::MAX), "213503982334.6 d");
    }
    #[test]
    fn every_boundary_uses_original_units_for_rounding() {
        for (fmt, base, labels) in [
            (
                disk as fn(u64) -> String,
                1000,
                ["B", "kB", "MB", "GB", "TB"],
            ),
            (
                memory as fn(u64) -> String,
                1024,
                ["B", "KiB", "MiB", "GiB", "TiB"],
            ),
        ] {
            let mut unit = 1;
            for i in 1..labels.len() {
                let limit = unit * base;
                assert_eq!(fmt(limit), format!("1 {}", labels[i]));
                assert_eq!(fmt(limit + 1), format!("1 {}", labels[i]));
                assert_eq!(
                    fmt(limit - 1),
                    if unit == 1 {
                        format!("{} B", base - 1)
                    } else {
                        format!("1 {}", labels[i])
                    }
                );
                assert_eq!(fmt(limit - unit), format!("{} {}", base - 1, labels[i - 1]));
                unit = limit;
            }
        }
        for (ns, below, next) in [
            (1_000, "999 ns", "1 µs"),
            (1_000_000, "999.99 µs", "1 ms"),
            (1_000_000_000, "999.99 ms", "1 s"),
            (60_000_000_000, "59.99 s", "1 min"),
            (3_600_000_000_000, "59.99 min", "1 h"),
            (86_400_000_000_000, "23.99 h", "1 d"),
        ] {
            let prev = match ns {
                1_000 => 1,
                1_000_000 => 1_000,
                1_000_000_000 => 1_000_000,
                60_000_000_000 => 1_000_000_000,
                3_600_000_000_000 => 60_000_000_000,
                _ => 3_600_000_000_000,
            };
            let edge = ns - prev / 200;
            assert_eq!(nanos(edge - 1), below);
            for v in [edge, ns, ns + 1] {
                assert_eq!(nanos(v), next);
            }
        }
    }

    #[test]
    fn local_clock_uses_english_months_and_observes_dst_in_each_process() {
        const CHILD: &str = "SP_TEST_LOCAL_CLOCK";
        if let Ok(expected) = std::env::var(CHILD) {
            assert_eq!(local_date_time(1_783_036_800_000), expected);
            assert_eq!(local_date_time(u64::MAX), "—");
            return;
        }
        for (zone, expected) in [
            ("Europe/Berlin", "03 Jul 2026 02:00:00"),
            ("America/New_York", "02 Jul 2026 20:00:00"),
            ("UTC", "03 Jul 2026 00:00:00"),
        ] {
            let child = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    &format!(
                        "presentation::tests::{}",
                        stringify!(
                            local_clock_uses_english_months_and_observes_dst_in_each_process
                        )
                    ),
                ])
                .env(CHILD, expected)
                .env("TZ", zone)
                .env("LC_ALL", "de_DE.UTF-8")
                .output()
                .unwrap();
            assert!(
                child.status.success()
                    && String::from_utf8_lossy(&child.stdout).contains("1 passed"),
                "{zone} {child:?}"
            );
        }
    }
}
