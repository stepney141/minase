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

fn ambiguous_prince_root() -> SearchSnapshot {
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
    snapshot_for(&position)
}

const AMBIGUOUS_PRINCES: AnchorError = AnchorError::PrinceCandidates {
    color: Color::Black,
};

fn simple_search_network() -> &'static Network {
    static SIMPLE: std::sync::LazyLock<Network> =
        std::sync::LazyLock::new(|| Network::Simple(fixed_simple()));
    &SIMPLE
}

#[test]
fn synchronous_search_propagates_an_unsupported_root() {
    assert_eq!(
        crate::search::search(
            simple_search_network(),
            &ambiguous_prince_root(),
            &depth_limits(1),
            DEFAULT_THREADS,
            &mut small_tt(),
            &mut HistoryTables::new(DEFAULT_THREADS),
        ),
        Err(SearchError::UnsupportedRoot(AMBIGUOUS_PRINCES))
    );
}

#[test]
fn current_thread_search_propagates_an_unsupported_root() {
    let result = crate::search::search_on_current_thread(
        simple_search_network(),
        &ambiguous_prince_root(),
        &depth_limits(1),
        &mut small_tt(),
        &mut HistoryTables::new(DEFAULT_THREADS),
        &ManualClock::new(Duration::ZERO),
        &crate::search::CurrentThreadSearchControl::new(false),
        None,
        None,
    );
    assert_eq!(
        result.unwrap_err(),
        SearchError::UnsupportedRoot(AMBIGUOUS_PRINCES)
    );
}

#[test]
fn background_search_propagates_an_unsupported_root() {
    use crate::eval::nnue::decode_network_file;
    use crate::eval::search::PreparedEvaluation;

    let mut engine = crate::search::alphabeta::Engine::new();
    let file = decode_network_file(&simple_search_network().encode()).unwrap();
    engine.evaluation = Some(PreparedEvaluation::Nnue(file));
    let searcher = crate::search::Searcher::AlphaBeta(engine);
    let network_id = *searcher
        .network_sha256()
        .expect("the input network is loaded");

    let failure = searcher
        .start(ambiguous_prince_root(), depth_limits(1), 1, false)
        .err()
        .expect("ambiguous candidates must be rejected before launching");
    let StartError::UnsupportedRoot(cause) = failure.error else {
        panic!("expected UnsupportedRoot, got {:?}", failure.error);
    };
    assert_eq!(cause, AMBIGUOUS_PRINCES);
    assert_eq!(failure.searcher.network_sha256(), Some(&network_id));
    assert!(failure.searcher.transposition_table().is_none());
    assert!(!failure.searcher.has_histories_for_test());
}

#[test]
fn layer_stack_accepts_a_root_without_unique_half_kp_anchors() {
    let snapshot = ambiguous_prince_root();
    let result = crate::search::search(
        test_network(),
        &snapshot,
        &depth_limits(1),
        DEFAULT_THREADS,
        &mut small_tt(),
        &mut HistoryTables::new(DEFAULT_THREADS),
    )
    .unwrap();
    assert_eq!(result.depth, 1);
    assert!(snapshot.root_moves().contains(&result.best_move));
}

#[test]
fn eval_file_switch_empties_history_and_tt_but_keeps_their_allocations() {
    use crate::search::alphabeta::tt::{Hit, TtValue};
    use crate::search::history_test_support::{
        TT_SENTINEL, assert_initial_history_samples, seed_histories,
    };
    let mut engine = prepared(std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/nets/test-layer-stack.bin"
    )));
    let table = engine.transposition_table().unwrap();
    let capacity = table.capacity_mib();
    let position = Position::initial();
    let mv = legal_moves(&position)[0];
    let value = TtValue {
        score: 42,
        depth: 1,
        bound: Bound::Exact,
    };
    table.seed_test_entry(
        &position,
        Hit {
            best_move: Some(mv),
            static_eval: Some(TT_SENTINEL),
            value: Some(value),
            is_pv: false,
        },
    );
    let entry = table
        .inspect(&position, 0)
        .expect("the seeded entry must exist");
    assert_eq!(entry.best_move, Some(mv));
    assert_eq!(entry.static_eval, Some(TT_SENTINEL));
    assert_eq!(entry.value, Some(value));
    seed_histories(engine.histories_mut_for_test());
    engine
        .set_option(
            "EvalFile",
            SearchOptionValue::String("unloaded.bin".to_owned()),
        )
        .unwrap();
    assert!(engine.network().is_none());
    let table = engine
        .transposition_table()
        .expect("the table must stay allocated");
    assert_eq!(table.capacity_mib(), capacity);
    let entry = table.inspect(&position, 0);
    assert!(
        entry.is_none(),
        "the old network left a TT entry: {entry:?}"
    );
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
