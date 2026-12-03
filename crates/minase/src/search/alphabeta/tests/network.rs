//! 構造の異なるネットで探索の入口と差し替えの契約を検査する。
use super::*;
use crate::eval::nnue::{
    input::{AnchorError, FeatureSet},
    network::test_util::fixed_simple,
};
use crate::search::{HistoryTables, SearchOptionValue, StartError};

struct NetworkPath(std::path::PathBuf);
impl NetworkPath {
    fn new(network: &Network, tag: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("minase-phase2b-{}-{tag}.bin", std::process::id()));
        std::fs::write(&path, network.encode()).unwrap();
        Self(path)
    }
}
impl Drop for NetworkPath {
    fn drop(&mut self) {
        std::fs::remove_file(&self.0).unwrap();
    }
}
fn prepared(path: &std::path::Path) -> crate::search::Searcher {
    let mut engine = crate::search::Searcher::alpha_beta();
    engine
        .set_option("USI_Hash", SearchOptionValue::Spin(1))
        .unwrap();
    engine
        .set_option(
            "EvalFile",
            SearchOptionValue::String(path.to_str().unwrap().to_owned()),
        )
        .unwrap();
    engine.prepare().unwrap();
    engine
}
fn finish(engine: crate::search::Searcher, snapshot: SearchSnapshot) -> crate::search::Searcher {
    let handle = engine.start(snapshot, depth_limits(1), 1, false).unwrap();
    loop {
        if matches!(
            handle.events().recv().unwrap(),
            SearchEvent::Finished { .. }
        ) {
            break;
        }
    }
    handle.join().unwrap()
}

#[test]
fn both_structures_search_all_bench_positions_to_depth_three() {
    for network in [fixed_network(), Network::Simple(fixed_simple())] {
        for (index, position) in minase_core::test_util::bench_positions().iter().enumerate() {
            network
                .check_search_root(position)
                .unwrap_or_else(|error| panic!("bench position {}: {error}", index + 1));
            let snapshot = snapshot_for(position);
            let result = crate::search::search(
                &network,
                &snapshot,
                &depth_limits(3),
                DEFAULT_THREADS,
                &mut small_tt(),
                &mut HistoryTables::new(DEFAULT_THREADS),
            )
            .unwrap();
            assert_eq!(result.depth, 3, "bench position {}", index + 1);
            assert!(legal_moves(position).contains(&result.best_move));
        }
    }
}

#[test]
fn ambiguous_prince_candidates_are_rejected_at_all_search_entries() {
    let piece = |kind| PieceCode::new(Color::Black, kind).unwrap();
    let position = minase_core::test_util::position_from_codes(
        Color::Black,
        &[
            (sq(0, 11), piece(PieceKind::King)),
            (
                sq(1, 10),
                PieceCode::new_promoted(Color::Black, PieceKind::CrownPrince).unwrap(),
            ),
            (sq(2, 10), piece(PieceKind::DrunkElephant)),
            (
                sq(11, 0),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            ),
        ],
    );
    let expected = AnchorError::PrinceCandidates {
        color: Color::Black,
    };
    for network in [fixed_network(), Network::Simple(fixed_simple())] {
        let simple = network.feature_set() == FeatureSet::HalfKpVm;
        let mut tt = small_tt();
        let mut histories = HistoryTables::new(DEFAULT_THREADS);
        let result = crate::search::search(
            &network,
            &snapshot_for(&position),
            &depth_limits(1),
            DEFAULT_THREADS,
            &mut tt,
            &mut histories,
        );
        if simple {
            assert_eq!(result.unwrap_err(), SearchError::UnsupportedRoot(expected));
        } else {
            assert!(legal_moves(&position).contains(&result.unwrap().best_move));
        }
        tt.clear();
        histories.clear();
        let inline_result = crate::search::search_on_current_thread(
            &network,
            &snapshot_for(&position),
            &depth_limits(1),
            &mut tt,
            &mut histories,
            &ManualClock::new(Duration::ZERO),
            &crate::search::CurrentThreadSearchControl::new(false),
            None,
            None,
        );
        if simple {
            assert_eq!(
                inline_result.unwrap_err(),
                SearchError::UnsupportedRoot(expected)
            );
        } else {
            assert!(legal_moves(&position).contains(&inline_result.unwrap().result.best_move));
        }
        let path = NetworkPath::new(&network, "root");
        let engine = prepared(&path.0);
        if simple {
            let error = engine
                .start(snapshot_for(&position), depth_limits(1), 1, false)
                .err()
                .unwrap()
                .error;
            assert!(matches!(error, StartError::UnsupportedRoot(cause) if cause == expected));
        } else {
            finish(engine, snapshot_for(&position));
        }
    }
}

#[test]
fn eval_file_switch_empties_history_and_tt_but_keeps_their_allocations() {
    use crate::search::history_test_support::{
        assert_initial_history_samples, seed_histories, seed_tt, tt_sample,
    };
    let mut engine = prepared(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin"
    )));
    let table = engine.transposition_table().unwrap();
    let capacity = table.capacity_mib();
    seed_tt(&engine);
    seed_histories(engine.histories_mut_for_test());
    engine
        .set_option(
            "EvalFile",
            SearchOptionValue::String("unloaded.bin".to_owned()),
        )
        .unwrap();
    assert!(engine.network().is_none());
    assert_eq!(
        engine.transposition_table().unwrap().capacity_mib(),
        capacity
    );
    assert_eq!(tt_sample(&engine), None);
    assert_initial_history_samples(engine.histories_for_test(), 1);
}

#[test]
fn eval_file_reprepare_uses_the_replacement_network_score() {
    let position = bare_kings();
    let replacement = Network::Simple(fixed_simple());
    let mut child = position.clone();
    let (root_move, expected) = legal_moves(&position)
        .into_iter()
        .find_map(|mv| {
            let undo = child.make_move_unchecked(mv, engine_rules());
            let after = evaluate(&replacement, &child);
            let before = evaluate(test_network(), &child);
            child.unmake_move(undo);
            (after != before).then_some((mv, -after))
        })
        .expect("the two fixed networks must disagree on the child");
    let file = NetworkPath::new(&replacement, "switch");
    drop(replacement);
    let mut engine = prepared(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin"
    )));
    engine
        .set_option(
            "EvalFile",
            SearchOptionValue::String(file.0.to_str().unwrap().to_owned()),
        )
        .unwrap();
    engine.prepare().unwrap();
    assert_eq!(
        engine.network().unwrap().feature_set(),
        FeatureSet::HalfKpVm
    );
    let mut snapshot = snapshot_for(&position);
    snapshot.root_moves = vec![root_move];
    zero_correction_histories(engine.histories_mut_for_test());
    let handle = engine.start(snapshot, depth_limits(1), 1, false).unwrap();
    let (_, finished) = event_reports(drain_raw(&handle));
    assert_eq!(finished.depth, 1);
    assert_eq!(finished.best_move, root_move);
    assert_eq!(finished.score, expected);
    let engine = handle.join().unwrap();
    assert_eq!(
        engine.network().unwrap().feature_set(),
        FeatureSet::HalfKpVm
    );
}
