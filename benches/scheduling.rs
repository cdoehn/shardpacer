use super::{fixture, greedy::Plan};
use criterion::{BatchSize, Criterion};

pub(super) fn initial_plan(c: &mut Criterion) {
    c.bench_function("initial_plan/30000_units_12_slots", |b| {
        b.iter_batched(
            fixture,
            |(rows, lanes)| Plan::build(rows, &lanes),
            BatchSize::LargeInput,
        )
    });
}
