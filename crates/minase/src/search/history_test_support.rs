//! 各履歴表と置換表から、状態遷移に必要な少数の番兵だけを観測する。

use std::sync::atomic::Ordering;

use minase_core::Position;

use super::{HistoryTables, Hit, Searcher};

const INDEX: usize = 17;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct HistorySamples {
    pub(crate) quiet: Vec<i32>,
    pub(crate) capture: Vec<i16>,
    pub(crate) continuation_correction: Vec<i16>,
    pub(crate) shared: [i16; 3],
    pub(crate) previous: (Option<(i32, i32)>, i32, bool),
}

pub(crate) fn history_samples(tables: &HistoryTables) -> HistorySamples {
    HistorySamples {
        quiet: tables
            .workers
            .iter()
            .map(|history| history[0][60][60])
            .collect(),
        capture: tables
            .capture
            .iter()
            .map(|history| history.values()[INDEX])
            .collect(),
        continuation_correction: tables
            .continuation_correction
            .iter()
            .map(|history| history.values()[INDEX])
            .collect(),
        shared: [
            tables.correction.values(),
            tables.continuation.values(),
            tables.pawn.values(),
        ]
        .map(|values| values[INDEX].load(Ordering::Relaxed)),
        previous: (
            tables.previous_search.score_and_average,
            tables.previous_search.time_reduction,
            tables.previous_search.ponder_search_started,
        ),
    }
}

pub(crate) fn seed_histories(tables: &mut HistoryTables) -> HistorySamples {
    for (index, history) in tables.workers.iter_mut().enumerate() {
        history[0][60][60] = 160 + index as i32 * 16;
    }
    for (index, history) in tables.capture.iter_mut().enumerate() {
        history.values_mut()[INDEX] = 200 + index as i16 * 16;
    }
    for (index, history) in tables.continuation_correction.iter_mut().enumerate() {
        history.store(INDEX, 400 + index as i16);
    }
    tables.correction.values()[INDEX].store(321, Ordering::Relaxed);
    tables.continuation.store(INDEX, 654);
    tables.pawn.values()[INDEX].store(987, Ordering::Relaxed);
    tables.previous_search.score_and_average = Some((123, 456));
    tables.previous_search.time_reduction = 777;
    tables.previous_search.ponder_search_started = true;
    history_samples(tables)
}

pub(crate) fn assert_initial_history_samples(tables: &HistoryTables, threads: usize) {
    assert_eq!(
        history_samples(tables),
        HistorySamples {
            quiet: vec![-5; threads],
            capture: vec![-742; threads],
            continuation_correction: vec![5; threads],
            shared: [-5, -586, -1338],
            previous: (None, 850, false),
        }
    );
    let shared_entries = match threads {
        1 => (65_536, 1_024),
        2 => (131_072, 2_048),
        _ => panic!("no expected shared history sizes for {threads} workers"),
    };
    assert_eq!(
        (tables.correction.entry_count(), tables.pawn.entry_count()),
        shared_entries,
        "position correction and pawn history entry counts"
    );
}

pub(crate) const TT_SENTINEL: i32 = 713;

pub(crate) fn seed_tt(searcher: &Searcher) {
    searcher.transposition_table().unwrap().seed_test_entry(
        &Position::initial(),
        Hit {
            best_move: None,
            static_eval: Some(TT_SENTINEL),
            value: None,
            is_pv: false,
        },
    );
}

pub(crate) fn tt_sample(searcher: &Searcher) -> Option<i32> {
    searcher
        .transposition_table()
        .unwrap()
        .inspect(&Position::initial(), 0)
        .and_then(|hit| hit.static_eval)
}
