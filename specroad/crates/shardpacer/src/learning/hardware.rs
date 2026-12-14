//! Only a digest of stable Linux hardware attributes crosses the SSH channel.
use crate::domain::digest;
use std::collections::BTreeMap;
use std::sync::OnceLock;

pub(crate) fn fingerprint() -> Option<String> {
    static HARDWARE: OnceLock<String> = OnceLock::new();
    if let Some(key) = HARDWARE.get() {
        return Some(key.clone());
    }
    let raw = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    let mut attributes = BTreeMap::new();
    for (key, value) in raw.lines().filter_map(|line| line.split_once(':')) {
        let key = key.trim().to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "vendor_id"
                | "model name"
                | "cpu family"
                | "model"
                | "stepping"
                | "cpu cores"
                | "cpu implementer"
                | "cpu part"
                | "uarch"
                | "hardware"
        ) {
            *attributes.entry((key, value.trim())).or_insert(0_u32) += 1;
        }
    }
    if attributes.is_empty() {
        return None;
    }
    let list = attributes.into_iter().collect::<Vec<_>>();
    let cpus = std::thread::available_parallelism().ok()?.get();
    let encoded = serde_json::to_vec(&(1, std::env::consts::ARCH, cpus, list)).ok()?;
    Some(HARDWARE.get_or_init(|| digest(&encoded)).clone())
}
