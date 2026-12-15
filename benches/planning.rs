mod scheduling;
mod throughput;

use criterion::{criterion_group, criterion_main};

// The benchmark uses the private production scheduler directly. Its search and
// recovery methods are exercised by the library and system tests.
#[allow(dead_code)]
#[path = "../src/scheduler/optimization/mod.rs"]
mod greedy;
use greedy::{Lane, Row};

fn fixture() -> (Vec<Row>, Vec<Lane>) {
    let lanes = (0..12)
        .map(|slot| Lane {
            host: slot / 4,
            free_at: if slot < 4 { 6_000 } else { 0 },
            warm: slot < 8,
        })
        .collect();
    let rows = (0..30_000u64)
        .map(|id| Row {
            cost: (0..12)
                .map(|slot| Some(1_000 + id.wrapping_mul(3 + slot / 4) % 4_997))
                .collect(),
            module: None,
        })
        .collect();
    (rows, lanes)
}

criterion_group!(benches, scheduling::initial_plan, throughput::ready_event);
criterion_main!(benches);
