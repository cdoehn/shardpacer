use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use std::hint::black_box;

// The benchmark uses the private production scheduler directly. Its search and
// recovery methods are exercised by the library and system tests.
#[allow(dead_code)]
#[path = "../src/flow/planning/greedy.rs"]
mod greedy;
use greedy::{Lane, Plan, Row};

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

fn planning(c: &mut Criterion) {
    c.bench_function("initial_plan/30000_units_12_slots", |b| {
        b.iter_batched(
            fixture,
            |(rows, lanes)| Plan::build(rows, &lanes),
            BatchSize::LargeInput,
        )
    });
    let (rows, lanes) = fixture();
    let mut plan = Plan::build(rows, &lanes);
    let mut count = 0;
    c.bench_function("ready_event/30000_units_12_slots", |b| {
        b.iter_custom(|iterations| {
            let mut duration = std::time::Duration::ZERO;
            for _ in 0..iterations {
                if count == 30_000 {
                    let (rows, lanes) = fixture();
                    plan = Plan::build(rows, &lanes);
                    count = 0;
                }
                let start = std::time::Instant::now();
                let (row, slot) = plan
                    .next(black_box(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]), 0)
                    .unwrap();
                plan.take(row, slot, 0);
                duration += start.elapsed();
                count += 1;
            }
            duration
        })
    });
}
criterion_group!(benches, planning);
criterion_main!(benches);
