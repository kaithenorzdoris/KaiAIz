use criterion::{black_box, criterion_group, criterion_main, Criterion};
use kai_economy::EconomyCoordinator;

fn benchmark_coordinator(c: &mut Criterion) {
    let rt = tokio::runtime::Runtime::new().expect("benchmark runtime");
    let coordinator = EconomyCoordinator::new();

    c.bench_function("economy/atomic_transfer", |b| {
        b.to_async(&rt).iter(|| async {
            let result = coordinator
                .atomic_transfer(
                    black_box(1),
                    black_box(2),
                    black_box(1_000),
                    Some("benchmark-transfer"),
                )
                .await
                .expect("benchmark transfer");
            black_box(result);
        });
    });
}

criterion_group!(benches, benchmark_coordinator);
criterion_main!(benches);
