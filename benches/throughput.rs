use super::{fixture, greedy::Plan};
use criterion::Criterion;
use std::hint::black_box;

pub(super) fn ready_event(c: &mut Criterion) {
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
