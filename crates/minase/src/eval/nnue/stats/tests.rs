use super::*;

#[test]
fn joined_workers_add_distinct_accumulator_counts() {
    let destination = SharedStats::default();
    std::thread::scope(|scope| {
        let destination = &destination;
        let workers = [(3, 1), (5, 2)].map(|(incremental, refreshes)| {
            scope.spawn(move || {
                attach(destination);
                for _ in 0..incremental {
                    record(false);
                }
                for _ in 0..refreshes {
                    record(true);
                }
            })
        });
        // スコープの自動joinだけではスレッドローカルの回収がまだ終わっていないことがある。
        for worker in workers {
            worker.join().unwrap();
        }
    });
    assert_eq!(
        take(&destination),
        AccumulatorStats {
            incremental_updates: 8,
            refreshes: 3,
        }
    );
    assert_eq!(take(&destination), AccumulatorStats::default());
}
