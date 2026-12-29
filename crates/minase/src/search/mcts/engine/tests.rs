use super::*;
use crate::nn::Query;
use crate::nn::hash_evaluator::HashEvaluator;
use crate::nn::test_util::{NonUniformEvaluator, UniformEvaluator};
use crate::search::MATE;
use crate::search::mcts::test_support::*;
use crate::search::mcts::tree::{Edge, Node};
use crate::test_util::receive;
use minase_core::test_util::{position, sq};
use minase_core::{Color, Game, GameStatus, PieceKind, RepetitionRule};
use std::error::Error as _;
use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, Sender};

fn engine(evaluator: impl Evaluator + Send + 'static) -> Engine {
    Engine::with_evaluator(
        Some(Box::new(evaluator)),
        Config {
            search: crate::search::mcts::SearchConfig {
                capacity_bytes: CAPACITY,
                batch_size: NonZeroUsize::new(4).unwrap(),
                ..crate::search::mcts::SearchConfig::default()
            },
            ..Config::new(SCALE)
        },
    )
}

fn finish(handle: SearchHandle) -> (Engine, SearchEvent) {
    let event = receive(handle.events(), Duration::from_secs(5)).unwrap();
    assert!(matches!(
        event,
        SearchEvent::Finished {
            partial_score: None,
            ..
        }
    ));
    if let SearchEvent::Finished {
        lines,
        depth,
        score,
        ..
    } = &event
    {
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].depth, *depth);
        assert_eq!(lines[0].score, Some(*score));
    }
    assert_eq!(
        receive(handle.events(), Duration::from_secs(5)),
        Err(mpsc::RecvError)
    );
    let Searcher::Mcts(engine) = handle.join().unwrap() else {
        panic!()
    };
    (engine, event)
}

fn verbose(engine: &mut Engine) {
    engine
        .set_option("VerboseMoveStats", SearchOptionValue::Check(true))
        .unwrap();
}

fn assert_reused(engine: &Engine, input: &SearchSnapshot, visits: u64) {
    let stats = engine.move_stats(input.position(), Duration::ZERO).unwrap();
    assert!(
        stats[0].contains(&format!(" reused {visits} ")),
        "{}",
        stats[0]
    );
}

fn root_node(engine: &Engine) -> &Node {
    engine.driver.as_ref().unwrap().tree().root()
}

fn assert_not_prepared(engine: Engine) -> Engine {
    let Err(failure) = engine.start(initial(), nodes(2), 1, false) else {
        panic!("an unprepared engine started");
    };
    assert!(matches!(
        failure.error,
        StartError::Mcts(Error::MissingEvaluator)
    ));
    let Searcher::Mcts(engine) = failure.searcher else {
        panic!()
    };
    engine
}

#[test]
fn pipeline_regression_root_proof_applies_in_flight_and_cancels_collected_leaf() {
    let root = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(5, 4), Color::Black, PieceKind::Rook),
            (sq(5, 9), Color::White, PieceKind::King),
        ],
    );
    let mv = step(sq(5, 4), sq(5, 9));
    let mut input = snapshot(&root);
    input.root_moves = vec![
        step(sq(0, 0), sq(0, 1)),
        step(sq(0, 0), sq(1, 0)),
        step(sq(0, 0), sq(1, 1)),
        mv,
    ];
    let mut engine = engine(UniformEvaluator);
    engine.config.batch_size = NonZeroUsize::new(2).unwrap();
    let (engine, event) = finish(engine.start(input, nodes(5), 17, false).unwrap());
    let SearchEvent::Finished {
        search_id,
        best_move,
        score,
        depth,
        nodes,
        lines,
        stop_reason,
        ..
    } = event
    else {
        panic!()
    };
    assert_eq!(search_id, 17);
    assert_eq!(best_move, mv);
    assert_eq!(score, MATE - 1);
    assert_eq!(depth, 1);
    // 根・送信済みの2葉・王の捕獲だけが完了し、収集中の3番目の葉は取り消される。
    assert_eq!(nodes, 4);
    let driver = engine.driver.as_ref().unwrap();
    let edges = &driver.tree().root().edges;
    assert_eq!(
        [
            edges[0].visits,
            edges[1].visits,
            edges[2].visits,
            edges[3].visits
        ],
        [1, 1, 0, 1]
    );
    assert!(edges[2].child.is_none());
    assert_simulation_accounting(&engine);
    assert_eq!(
        lines,
        [PvLine {
            depth: 1,
            score: Some(MATE - 1),
            moves: vec![mv]
        }]
    );
    assert_eq!(stop_reason, StopReason::DepthCompleted);
}

#[test]
fn nodes_one_chooses_the_maximum_policy_logit_even_after_a_previous_search() {
    let input = initial();
    let mv = *input.root_moves().last().unwrap();
    let evaluator = ScriptedEvaluator::line(input.position(), &[mv]);
    let mut engine = engine(evaluator);
    verbose(&mut engine);
    let (engine, _) = finish(engine.start(input.clone(), nodes(8), 1, false).unwrap());
    assert!(root_node(&engine).edges.iter().any(|edge| edge.visits > 0));
    let (engine, event) = finish(engine.start(input.clone(), nodes(1), 2, false).unwrap());
    assert_reused(&engine, &input, 0);
    assert!(root_node(&engine).edges.iter().all(|edge| edge.visits == 0));
    assert!(
        matches!(event, SearchEvent::Finished { best_move, score: 0, depth: 1, nodes: 1, stop_reason: StopReason::NodeLimit, .. } if best_move == mv)
    );
}

// 設計書の「方策の温度の掛け方」に基づき、ln(4)と0のsoftmaxを確かめる。
#[cfg(not(feature = "tuning"))]
fn assert_policy_weights(node: &Node, first_weight: f32) {
    assert!(node.edges.len() > 1);
    let total = first_weight + (node.edges.len() - 1) as f32;
    for (index, edge) in node.edges.iter().enumerate() {
        let expected = if index == 0 { first_weight } else { 1.0 } / total;
        assert!(
            (edge.policy - expected).abs() < 1e-6,
            "edge {index}: expected {expected}, got {}",
            edge.policy
        );
    }
    assert_eq!(node.value, Some(0.5));
}

#[cfg(feature = "tuning")]
#[test]
fn refreshing_tuning_parameters_discards_the_tree_but_preserves_other_options() {
    let mut engine = Engine::new();
    engine.config.capacity_bytes = CAPACITY;
    engine.config.batch_size = NonZeroUsize::new(3).unwrap();
    engine.config.puct.c_base = 4096.0;
    engine.config.puct.c_base_root = 8192.0;
    engine.config.puct.c_fpu_root = 0.25;
    engine.driver = Some(Box::new(
        Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap(),
    ));

    engine.refresh_tuning_parameters();

    assert!(engine.driver.is_none());
    assert_eq!(engine.config.capacity_bytes, CAPACITY);
    assert_eq!(engine.config.batch_size.get(), 3);
    for (actual, expected) in [
        (engine.config.puct.c_base, 4096.0),
        (engine.config.puct.c_base_root, 8192.0),
        (engine.config.puct.c_fpu_root, 0.25),
    ] {
        assert!((actual - expected).abs() < 1e-6, "{actual} != {expected}");
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn configured_policy_temperature_controls_fixed_logit_ratios() {
    let mut engine = Engine::new();
    let logits = [4_f32.ln(), 0.0];
    let default = engine.policy_priors(&logits);
    let declared = engine
        .options()
        .into_iter()
        .find_map(|option| match (option.name, option.kind) {
            ("PolicyTemperature", SearchOptionKind::Spin { default, .. }) => Some(default),
            _ => None,
        })
        .unwrap();
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(declared))
        .unwrap();
    assert_eq!(engine.policy_priors(&logits), default);
    for (value, expected) in [
        (100, 4.0_f32),
        (150, 4.0_f32.powf(2.0 / 3.0)),
        (10, 1_048_576.0),
        (1000, 1.148_698_3),
    ] {
        engine
            .set_option("PolicyTemperature", SearchOptionValue::Spin(value))
            .unwrap();
        let priors = engine.policy_priors(&logits);
        let ratio = priors[0] / priors[1];
        assert!((ratio / expected - 1.0).abs() < 1e-6, "{value}: {ratio}");
    }
    let at_maximum = engine.policy_priors(&logits);
    for value in [9, 1001] {
        assert_eq!(
            engine.set_option("PolicyTemperature", SearchOptionValue::Spin(value)),
            Err(SetOptionError::OutOfRange {
                name: "PolicyTemperature",
                value,
                min: 10,
                max: 1000,
            })
        );
        assert_eq!(engine.policy_priors(&logits), at_maximum, "{value}");
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn policy_temperature_scales_priors_in_root_and_batched_leaves() {
    // exp(ln(4) / 1) = 4、exp(ln(4) / 2) = 2なので、残りの手との比を直接比較できる。
    for (temperature, first_weight) in [(100, 4.0), (200, 2.0)] {
        let mut engine = engine(NonUniformEvaluator);
        engine
            .set_option("PolicyTemperature", SearchOptionValue::Spin(temperature))
            .unwrap();
        let (engine, _) = finish(engine.start(initial(), nodes(10), 1, false).unwrap());
        let root = engine.driver.as_ref().unwrap().tree().root();
        assert_policy_weights(root, first_weight);
        let children: Vec<_> = root
            .edges
            .iter()
            .filter_map(|edge| edge.child.as_deref())
            .collect();
        assert!(children.len() > 1);
        for child in children {
            assert_policy_weights(child, first_weight);
        }
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn policy_temperature_change_discards_tree_and_rebuilds_priors() {
    let input = initial();
    let mut engine = engine(NonUniformEvaluator);
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(100))
        .unwrap();
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(40), 1, false).unwrap());
    let driver = engine.driver.as_ref().unwrap();
    assert_policy_weights(driver.tree().root(), 4.0);
    let visits: Vec<_> = driver
        .tree()
        .root()
        .edges
        .iter()
        .map(|edge| edge.visits)
        .collect();
    assert!(visits.iter().any(|&visits| visits > 0));
    let used_bytes = driver.tree().used_bytes();
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(100))
        .unwrap();
    let driver = engine.driver.as_ref().unwrap();
    assert_eq!(driver.tree().used_bytes(), used_bytes);
    assert_eq!(
        driver
            .tree()
            .root()
            .edges
            .iter()
            .map(|edge| edge.visits)
            .collect::<Vec<_>>(),
        visits
    );
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(200))
        .unwrap();
    assert!(engine.driver.is_none());
    assert!(engine.evaluator.is_some());
    // nodes 1は温度によらず木を作り直すため、再利用の起こるnodes 5で検査する。
    let (engine, _) = finish(engine.start(input, nodes(5), 2, false).unwrap());
    assert!(engine.profile.as_ref().unwrap().cache_hits > 0);
    let root = engine.driver.as_ref().unwrap().tree().root();
    assert_policy_weights(root, 2.0);
    assert_eq!(root.edges.iter().map(|edge| edge.visits).sum::<u32>(), 4);
    for child in root.edges.iter().filter_map(|edge| edge.child.as_deref()) {
        assert_policy_weights(child, 2.0);
    }
}

struct RecordingEvaluator {
    batches: Arc<Mutex<Vec<usize>>>,
    value: f32,
}
impl Evaluator for RecordingEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.batches.lock().unwrap().push(queries.len());
        UniformEvaluator.evaluate(queries, logits, values)?;
        values.fill(self.value);
        Ok(())
    }
}

struct EncodedRecordingEvaluator {
    inner: RecordingEvaluator,
    buffers: Arc<Mutex<Vec<usize>>>,
}

impl Evaluator for EncodedRecordingEvaluator {
    fn evaluate(
        &mut self,
        _: &[Query<'_>],
        _: &mut Vec<f32>,
        _: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        panic!("the game search must supply encoded rows");
    }

    fn evaluate_encoded(
        &mut self,
        queries: &[Query<'_>],
        input: &[u8],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        use crate::nn::{INPUT_SIZE, encode};

        let (rows, trailing) = input.as_chunks::<INPUT_SIZE>();
        assert!(trailing.is_empty());
        assert_eq!(rows.len(), queries.len());
        let mut expected = [0; INPUT_SIZE];
        for (query, row) in queries.iter().zip(rows) {
            encode(query.position, &mut expected);
            assert_eq!(row.as_slice(), expected.as_slice());
        }
        self.buffers.lock().unwrap().push(input.as_ptr() as usize);
        self.inner.evaluate(queries, logits, values)
    }
}

#[test]
fn pipeline_regression_alternates_encoded_buffers_and_honors_remaining_simulations() {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let buffers = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine(UniformEvaluator);
    engine.evaluator = Some(
        PreparedEvaluator::new(
            Box::new(EncodedRecordingEvaluator {
                inner: RecordingEvaluator {
                    batches: batches.clone(),
                    value: 0.5,
                },
                buffers: buffers.clone(),
            }),
            Some(engine.config.batch_size),
        )
        .unwrap(),
    );
    let inputs = engine
        .evaluator
        .as_ref()
        .unwrap()
        .input_buffers
        .as_ref()
        .unwrap();
    let mut prepared = inputs.each_ref().map(|buffer| buffer.as_ptr() as usize);
    prepared.sort_unstable();
    let (engine, event) = finish(engine.start(initial(), nodes(10), 1, false).unwrap());
    assert!(engine.profile.as_ref().unwrap().encode.is_some());
    assert_eq!(*batches.lock().unwrap(), [1, 4, 4, 1]);
    let observed = buffers.lock().unwrap();
    let &[first, second, third, fourth] = observed.as_slice() else {
        panic!("expected four buffer uses, got {observed:?}");
    };
    assert_ne!(first, second);
    assert_eq!((third, fourth), (first, second));
    let mut used = [first, second];
    used.sort_unstable();
    assert_eq!(used, prepared);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 10,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
}

#[test]
fn profile_counts_batches_and_conserves_simulations_at_node_limit() {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let (engine, event) = finish(
        engine(RecordingEvaluator {
            batches: batches.clone(),
            value: 0.5,
        })
        .start(initial(), nodes(10), 1, false)
        .unwrap(),
    );
    let profile = engine.profile.as_ref().unwrap();
    let simulations = engine.driver.as_ref().unwrap().simulations();
    let evaluated_from_sizes: u64 = profile
        .batch_sizes
        .iter()
        .enumerate()
        .map(|(index, &count)| (index as u64 + 1) * count)
        .sum();
    assert_eq!(evaluated_from_sizes, profile.evaluated);
    assert_eq!(
        simulations,
        profile.evaluated + profile.cache_hits + profile.batch_duplicates + profile.backed_up,
    );
    assert_eq!(profile.batches, profile.batch_sizes.iter().sum::<u64>());
    assert_eq!(profile.batches, batches.lock().unwrap().len() as u64);
    assert_eq!(
        profile.collection_ends.iter().sum::<u64>(),
        profile.batches - 1 + profile.empty_batches,
    );
    assert_eq!(profile.collection_ends, [3, 0, 0, 0]);
    assert_eq!(profile.stop, Some(StopReason::NodeLimit));
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 10,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
}

#[test]
fn a_small_tree_ends_the_collection_on_its_first_collision() {
    let mut input = initial();
    input.root_moves.truncate(1);
    let batches = Arc::new(Mutex::new(Vec::new()));
    let (engine, event) = finish(
        engine(RecordingEvaluator {
            batches: batches.clone(),
            value: 0.5,
        })
        .start(input, nodes(3), 1, false)
        .unwrap(),
    );
    // 根の辺が1つしかないので、1葉目を集めた収集と、その推論中の収集がともに衝突で終わる。
    assert_eq!(*batches.lock().unwrap(), [1, 1, 1]);
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.collection_ends, [1, 2, 0, 0]);
    assert_eq!(profile.empty_batches, 1);
    assert!(profile.line().contains(" end-collision 2 "));
    assert_eq!(
        profile.evaluated + profile.cache_hits + profile.batch_duplicates + profile.backed_up,
        3
    );
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 3,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
}

fn root_stats(engine: &Engine) -> Vec<(Move, u32, f64)> {
    engine
        .driver
        .as_ref()
        .unwrap()
        .tree()
        .root()
        .edges
        .iter()
        .map(|edge| (edge.mv, edge.visits, edge.value_sum))
        .collect()
}

fn assert_simulation_accounting(engine: &Engine) {
    let driver = engine.driver.as_ref().unwrap();
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(
        driver.simulations(),
        profile.evaluated + profile.cache_hits + profile.batch_duplicates + profile.backed_up,
    );
}

#[test]
fn pipeline_regression_fixed_nodes_repeats_root_visits_and_value_sums() {
    let search = || {
        let (engine, event) = finish(
            engine(HashEvaluator)
                .start(initial(), nodes(20), 1, false)
                .unwrap(),
        );
        assert!(matches!(
            event,
            SearchEvent::Finished {
                nodes: 20,
                stop_reason: StopReason::NodeLimit,
                ..
            }
        ));
        assert_simulation_accounting(&engine);
        root_stats(&engine)
    };
    assert_eq!(search(), search());
}

#[test]
fn clearing_the_tree_keeps_cached_outputs_and_repeats_single_slot_search_exactly() {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine(RecordingEvaluator {
        batches: batches.clone(),
        value: 31.0 / 32.0,
    });
    engine.config.batch_size = NonZeroUsize::MIN;
    let mut input = initial();
    input.root_moves.truncate(11);
    // 根のQは1/32で探索項の差より小さいため、反映待ちでも各未訪問手が先に選ばれる。
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(12), 1, false).unwrap());
    let expected = root_stats(&engine);
    assert!(!batches.lock().unwrap().is_empty());
    assert!(
        expected
            .iter()
            .any(|&(_, visits, sum)| visits > 0 && sum > 0.0)
    );
    batches.lock().unwrap().clear();
    engine.clear();

    let (engine, _) = finish(engine.start(input, nodes(12), 2, false).unwrap());
    assert!(batches.lock().unwrap().is_empty());
    assert_eq!(root_stats(&engine), expected);
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.cache_hits, 12);
    // 根を除く11件を、1収集あたり最大2件の当たりで処理する。
    assert_eq!(profile.empty_batches, 6);
    assert_eq!(profile.collection_ends, [5, 0, 0, 1]);
}

#[test]
fn a_cached_leaf_does_not_take_a_slot_in_a_full_batch() {
    let batches = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine(RecordingEvaluator {
        batches: batches.clone(),
        // 子の勝率1は根のQでは0。未訪問の辺が優先される。
        value: 1.0,
    });
    engine.config.batch_size = NonZeroUsize::new(2).unwrap();
    let input = initial();
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(2), 1, false).unwrap());
    assert_eq!(*batches.lock().unwrap(), [1, 1]);
    batches.lock().unwrap().clear();
    engine.clear();

    // 根と最初の葉は当たり、同じ収集で残りの2枠を使い切る。
    let (engine, event) = finish(engine.start(input, nodes(4), 2, false).unwrap());
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.cache_hits, 2);
    assert_eq!(*batches.lock().unwrap(), [2]);
    assert_eq!(profile.batch_sizes, [0, 1]);
    assert_eq!(profile.collection_ends, [1, 0, 0, 0]);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 4,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
}

#[test]
fn one_inference_backs_up_both_paths_to_the_same_position_at_the_node_limit() {
    let game = ambiguous_lion_game();
    let first = minase_core::notation::usi::parse(game.position(), "8h9i8h").unwrap();
    let second = minase_core::notation::usi::parse(game.position(), "4h5i4h").unwrap();
    let mut after_first = game.clone();
    let mut after_second = game.clone();
    assert_eq!(after_first.play(first), Ok(GameStatus::Ongoing));
    assert_eq!(after_second.play(second), Ok(GameStatus::Ongoing));
    assert_eq!(after_first.position(), after_second.position());
    assert_eq!(after_first.legal_moves(), after_second.legal_moves());
    let mut input = SearchSnapshot::from_game(&game).unwrap();
    input.root_moves = vec![first, second];
    let batches = Arc::new(Mutex::new(Vec::new()));
    let engine = engine(RecordingEvaluator {
        batches: batches.clone(),
        value: 0.75,
    });
    let (engine, _) = finish(engine.start(input.clone(), nodes(1), 1, false).unwrap());
    batches.lock().unwrap().clear();
    let (engine, event) = finish(engine.start(input, nodes(3), 2, false).unwrap());

    assert_eq!(*batches.lock().unwrap(), [1]);
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.cache_hits, 1);
    assert_eq!(profile.batch_duplicates, 1);
    assert_eq!(profile.collection_ends, [0, 0, 0, 1]);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 3,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
    let driver = engine.driver.as_ref().unwrap();
    assert_eq!(
        driver.simulations(),
        profile.evaluated + profile.cache_hits + profile.batch_duplicates + profile.backed_up,
    );
    for edge in &driver.tree().root().edges {
        assert_eq!((edge.visits, edge.value_sum), (1, 0.25));
        assert_eq!(edge.child.as_ref().unwrap().value, Some(0.75));
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn changing_only_the_order_of_root_candidates_requires_a_new_evaluation() {
    let mut input = initial();
    input.root_moves.truncate(2);
    let selected = input.root_moves()[1];
    let expected = [(input.root_moves()[0], 0.2), (selected, 0.8)];
    let mut engine = engine(MovePolicy(vec![(selected, 4.0_f32.ln())]));
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(100))
        .unwrap();
    for (search_id, hits) in [(1, 0), (2, 0), (3, 1)] {
        if search_id == 2 {
            input.root_moves.reverse();
        }
        let event;
        (engine, event) = finish(
            engine
                .start(input.clone(), nodes(1), search_id, false)
                .unwrap(),
        );
        assert!(matches!(event, SearchEvent::Finished { best_move, .. } if best_move == selected));
        assert_priors(&engine, &expected);
        let profile = engine.profile.as_ref().unwrap();
        assert_eq!(profile.cache_hits, hits);
        assert_eq!(profile.evaluated, 1 - hits);
    }
}

#[cfg(not(feature = "tuning"))]
struct MovePolicy(Vec<(Move, f32)>);

#[cfg(not(feature = "tuning"))]
impl Evaluator for MovePolicy {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        for query in queries {
            values.push(0.5);
            logits.extend(query.moves.iter().map(|mv| {
                self.0
                    .iter()
                    .find(|(known, _)| known == mv)
                    .map_or(0.0, |(_, value)| *value)
            }));
        }
        Ok(())
    }
}

#[cfg(not(feature = "tuning"))]
fn assert_priors(engine: &Engine, expected: &[(Move, f32)]) {
    let edges = &root_node(engine).edges;
    assert_eq!(edges.len(), expected.len());
    for &(mv, value) in expected {
        let prior = edges.iter().find(|edge| edge.mv == mv).unwrap().policy;
        assert!((prior - value).abs() < 1e-6, "{mv:?}: {prior} != {value}");
    }
}

fn single_lane(evaluator: impl Evaluator + Send + 'static) -> Engine {
    let mut engine = engine(evaluator);
    engine.config.batch_size = NonZeroUsize::new(1).unwrap();
    verbose(&mut engine);
    engine
}

#[test]
fn capacity_stops_after_evaluating_the_root_without_counting_a_failed_descent() {
    let input = initial();
    let mut engine = engine(UniformEvaluator);
    engine.config.capacity_bytes =
        std::mem::size_of::<Node>() + input.root_moves().len() * std::mem::size_of::<Edge>();
    let (engine, event) = finish(engine.start(input, nodes(100), 1, false).unwrap());
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 1,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.evaluated, 1);
    assert_eq!(profile.empty_batches, 1);
    assert_eq!(profile.collection_ends, [0, 0, 1, 0]);
}

#[test]
fn ambiguous_lion_reuse_matches_a_fresh_repetition_win() {
    let mut game = ambiguous_lion_game();
    let input = SearchSnapshot::from_game(&game).unwrap();
    // 非攻撃的な8hのじっとの下に引き分けを記録し、攻撃的な4hのじっとで再開する。
    let quiet = minase_core::notation::usi::parse(game.position(), "8h9i8h").unwrap();
    let mut after_quiet = game.position().clone();
    after_quiet.make_move_unchecked(quiet, input.rules());
    let reply = minase_core::notation::usi::parse(&after_quiet, "10c11d10c").unwrap();
    let mut previous = engine(ScriptedEvaluator::line(input.position(), &[quiet, reply]));
    previous.config.batch_size = NonZeroUsize::new(256).unwrap();
    verbose(&mut previous);
    let mut fresh_engine = engine(ScriptedEvaluator::line(input.position(), &[quiet, reply]));
    fresh_engine.config = previous.config;
    let (previous, _) = finish(previous.start(input, nodes(10_000), 1, false).unwrap());
    let quiet_child = root_node(&previous)
        .edges
        .iter()
        .find(|edge| edge.mv == quiet)
        .unwrap()
        .child
        .as_deref()
        .unwrap();
    let quiet_reply = quiet_child
        .edges
        .iter()
        .find(|edge| edge.mv == reply)
        .unwrap();
    assert!(quiet_reply.visits > 0);
    assert_eq!(
        quiet_reply.child.as_deref().unwrap().state,
        NodeState::Draw {
            value: 0.5,
            approximate: true,
        }
    );
    let mv = minase_core::notation::usi::parse(game.position(), "4h5i4h").unwrap();
    game.play(mv).unwrap();
    let next = SearchSnapshot::from_game(&game).unwrap();
    let (fresh, fresh_event) = finish(
        fresh_engine
            .start(next.clone(), nodes(128), 2, false)
            .unwrap(),
    );
    let (continued, continued_event) =
        finish(previous.start(next.clone(), nodes(128), 2, false).unwrap());
    assert_reused(&continued, &next, 0);
    let SearchEvent::Finished {
        score: fresh_score, ..
    } = fresh_event
    else {
        panic!();
    };
    let SearchEvent::Finished {
        score: continued_score,
        ..
    } = continued_event
    else {
        panic!();
    };
    // 相手の獅子のじっとで周回が閉じ、攻撃を続けた先手は反復近似の負けになるが、
    // 証明扱いしないため反復帯には入らず通常評価値の上限内（Q=1.0の換算値）を返す。
    assert_eq!(fresh_score, 7409);
    assert!(!crate::search::in_repetition_band(fresh_score));
    assert_eq!(continued_score, fresh_score);
    assert_eq!(
        fresh.driver.as_ref().unwrap().tree().root().state,
        NodeState::Expanded
    );
    assert_eq!(
        continued.driver.as_ref().unwrap().tree().root().state,
        fresh.driver.as_ref().unwrap().tree().root().state
    );
}

#[test]
fn played_subtree_is_reused_and_clear_or_draw_changes_discard_it() {
    for change in [0, 1, 2] {
        let mut game = Game::new(rules(RepetitionRule::FourfoldDraw));
        let input = SearchSnapshot::from_game(&game).unwrap();
        let mv = input.root_moves()[0];
        let (mut engine, _) = finish(
            single_lane(ScriptedEvaluator::line(input.position(), &[mv]))
                .start(input, nodes(8), 1, false)
                .unwrap(),
        );
        let child = root_node(&engine)
            .edges
            .iter()
            .find(|edge| edge.mv == mv)
            .unwrap()
            .child
            .as_deref()
            .unwrap();
        assert_eq!(child.state, NodeState::Expanded);
        let carried = child
            .edges
            .iter()
            .map(|edge| u64::from(edge.visits))
            .sum::<u64>();
        assert!(carried > 0);
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        let mut next = SearchSnapshot::from_game(&game).unwrap();
        if change == 1 {
            engine.clear();
        }
        if change == 2 {
            next = next.with_draw_value(100).unwrap();
        }
        let (engine, event) = finish(engine.start(next.clone(), nodes(2), 2, false).unwrap());
        assert_reused(&engine, &next, if change == 0 { carried } else { 0 });
        assert!(matches!(event, SearchEvent::Finished { nodes: 2, .. }));
    }
}

#[test]
fn new_root_at_a_repetition_terminal_is_rebuilt_from_snapshot_candidates() {
    let (root, line) = rook_cycle(false, false);
    let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
    let engine = single_lane(ScriptedEvaluator::line(&root, &line));
    let (engine, _) = finish(
        engine
            .start(
                SearchSnapshot::from_game(&game).unwrap(),
                nodes(5),
                1,
                false,
            )
            .unwrap(),
    );
    let driver = engine.driver.as_ref().unwrap();
    assert_eq!(
        driver.tree().node(&path(driver, &line)).unwrap().state,
        NodeState::Draw {
            value: 0.5,
            approximate: true
        }
    );
    for mv in line {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let input = SearchSnapshot::from_game(&game).unwrap();
    let expected = input.root_moves().to_vec();
    let (engine, _) = finish(engine.start(input.clone(), nodes(2), 2, false).unwrap());
    assert_reused(&engine, &input, 0);
    let driver = engine.driver.unwrap();
    assert_eq!(driver.tree().root().state, NodeState::Expanded);
    assert_eq!(
        driver
            .tree()
            .root()
            .edges
            .iter()
            .map(|edge| edge.mv)
            .collect::<Vec<_>>(),
        expected
    );
}

#[test]
fn node_limit_completes_full_budget_when_all_branches_hit_approximate_repetition() {
    use crate::search::mcts::tree::Outcome;
    // 新規探索: 全候補手が履歴一致で直接ApproximateRepetitionになってもNodeLimitまで進み切る。
    let (root, cycle) = rook_cycle(true, false);
    let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
    for &mv in &cycle[..3] {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let mut fresh_input = SearchSnapshot::from_game(&game).unwrap();
    fresh_input.root_moves = vec![cycle[3]];
    let fresh_engine = single_lane(UniformEvaluator);
    let (fresh_engine, fresh_event) = finish(
        fresh_engine
            .start(fresh_input.clone(), nodes(10), 1, false)
            .unwrap(),
    );
    assert!(matches!(
        fresh_event,
        SearchEvent::Finished {
            nodes: 10,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
    let fresh_root = root_node(&fresh_engine);
    assert_eq!(fresh_root.state, NodeState::Expanded);
    assert_eq!(
        fresh_root.edges[0].child.as_ref().unwrap().state,
        NodeState::ApproximateRepetition(Outcome::Loss)
    );
    assert_eq!(
        fresh_root
            .edges
            .iter()
            .map(|edge| u64::from(edge.visits))
            .sum::<u64>(),
        9
    );
    assert_reused(&fresh_engine, &fresh_input, 0);

    // 再利用時: 展開済みの子を持ち越した後にその配下が反復近似に達しても、持ち越し分 + (N - 1) になる。
    let mut parent_game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
    for &mv in &cycle[..2] {
        assert_eq!(parent_game.play(mv), Ok(GameStatus::Ongoing));
    }
    let parent_input = SearchSnapshot::from_game(&parent_game).unwrap();
    let engine = single_lane(ScriptedEvaluator::line(parent_game.position(), &cycle[2..]));
    let (engine, _) = finish(engine.start(parent_input, nodes(8), 1, false).unwrap());
    let carried_root = root_node(&engine)
        .edges
        .iter()
        .find(|edge| edge.mv == cycle[2])
        .unwrap()
        .child
        .as_ref()
        .unwrap();
    let carried = carried_root
        .edges
        .iter()
        .map(|edge| u64::from(edge.visits))
        .sum::<u64>();
    assert!(carried > 0);
    let repetition_edge = |node: &Node| {
        let edge = node.edges.iter().find(|edge| edge.mv == cycle[3]).unwrap();
        assert_eq!(
            edge.child.as_deref().unwrap().state,
            NodeState::ApproximateRepetition(Outcome::Loss)
        );
        assert_eq!(edge.q(), Some(1.0));
        edge.visits
    };
    let carried_repetition_visits = repetition_edge(carried_root);
    assert!(carried_repetition_visits > 0);

    assert_eq!(parent_game.play(cycle[2]), Ok(GameStatus::Ongoing));
    let reused_input = SearchSnapshot::from_game(&parent_game).unwrap();
    let (engine, reused_event) = finish(
        engine
            .start(reused_input.clone(), nodes(6), 2, false)
            .unwrap(),
    );
    assert!(matches!(
        reused_event,
        SearchEvent::Finished {
            nodes: 6,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
    assert_reused(&engine, &reused_input, carried);
    assert!(repetition_edge(root_node(&engine)) > carried_repetition_visits);
    assert_eq!(
        root_node(&engine)
            .edges
            .iter()
            .map(|edge| u64::from(edge.visits))
            .sum::<u64>(),
        carried + 5
    );
}

#[test]
fn reuse_rejects_changed_history_rules_position_candidates_and_draw_perspective() {
    for change in 0..6 {
        let input = initial()
            .with_draw_value(if change == 5 { 100 } else { 0 })
            .unwrap();
        let visited = input.root_moves()[0];
        let (engine, _) = finish(
            single_lane(ScriptedEvaluator::line(input.position(), &[visited]))
                .start(input.clone(), nodes(8), 1, false)
                .unwrap(),
        );
        let child = root_node(&engine).edges[0].child.as_deref().unwrap();
        assert!(child.edges.iter().any(|edge| edge.visits > 0));
        let mut next = input;
        match change {
            0 => {
                let mut game = Game::new(rules(RepetitionRule::FourfoldDraw));
                game.play(visited).unwrap();
                next = SearchSnapshot::from_game(&Game::from_position(
                    game.rules(),
                    game.position().clone(),
                ))
                .unwrap();
            }
            1 => {
                let mut configured = rules(RepetitionRule::FourfoldDraw);
                configured.moves.kirin_promotion_recapture =
                    !configured.moves.kirin_promotion_recapture;
                next = SearchSnapshot::from_game(&Game::new(configured)).unwrap();
            }
            2 => {
                next = SearchSnapshot::from_game(&Game::new(rules(RepetitionRule::ForbidFourth)))
                    .unwrap()
            }
            3 => {
                let mut game = Game::new(rules(RepetitionRule::FourfoldDraw));
                game.play(*game.legal_moves().last().unwrap()).unwrap();
                next = SearchSnapshot::from_game(&game).unwrap();
            }
            4 => {
                next.root_moves.pop();
            }
            5 => {
                let mut game = Game::new(rules(RepetitionRule::FourfoldDraw));
                game.play(visited).unwrap();
                next = SearchSnapshot::from_game(&game)
                    .unwrap()
                    .with_draw_value(100)
                    .unwrap();
            }
            _ => unreachable!(),
        }
        // 候補の変更以外は、実際のGameから入力を作って再利用を検査する。
        let (engine, _) = finish(engine.start(next.clone(), nodes(2), 2, false).unwrap());
        assert_reused(&engine, &next, 0);
        assert!(
            root_node(&engine)
                .edges
                .iter()
                .map(|edge| edge.mv)
                .eq(next.root_moves().iter().copied()),
            "case {change}"
        );
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn reordered_root_candidates_keep_the_reused_edge_logit_mapping() {
    let mut input = initial();
    input.root_moves.truncate(3);
    let [first, selected, third] = input.root_moves()[..] else {
        unreachable!()
    };
    let mut engine = single_lane(MovePolicy(vec![
        (first, 2.0_f32.ln()),
        (selected, 4.0_f32.ln()),
    ]));
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(100))
        .unwrap();
    let expected = [
        (first, 2.0 / 7.0),
        (selected, 4.0 / 7.0),
        (third, 1.0 / 7.0),
    ];
    let (engine, _) = finish(engine.start(input.clone(), nodes(4), 1, false).unwrap());
    assert_priors(&engine, &expected);
    let mut next = input;
    next.root_moves.reverse();
    let (engine, event) = finish(engine.start(next.clone(), nodes(2), 2, false).unwrap());
    assert_reused(&engine, &next, 3);
    assert_priors(&engine, &expected);
    assert!(
        matches!(event, SearchEvent::Finished { best_move, score: 0, .. } if best_move == selected)
    );
}

#[derive(Default)]
struct ManualClock(AtomicU64);
impl ManualClock {
    fn set(&self, ms: u64) {
        self.0.store(ms, Ordering::SeqCst);
    }
}
impl SearchClock for ManualClock {
    fn elapsed(&self) -> Duration {
        Duration::from_millis(self.0.load(Ordering::SeqCst))
    }
}

struct TimedEvaluator {
    clock: Arc<ManualClock>,
    batches: Arc<Mutex<Vec<usize>>>,
    milliseconds_per_leaf: u64,
}
impl Evaluator for TimedEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.batches.lock().unwrap().push(queries.len());
        self.clock.0.fetch_add(
            self.milliseconds_per_leaf * queries.len() as u64,
            Ordering::SeqCst,
        );
        UniformEvaluator.evaluate(queries, logits, values)
    }
}

#[test]
fn hard_limit_caps_the_batch_using_root_evaluation_time_per_leaf() {
    let clock = Arc::new(ManualClock::default());
    let batches = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine(TimedEvaluator {
        clock: clock.clone(),
        batches: batches.clone(),
        milliseconds_per_leaf: 21,
    });
    engine.config.batch_size = NonZeroUsize::new(256).unwrap();
    let limits = SearchLimits::new(None, None, Some(100), None).unwrap();
    let (engine, event) = finish(
        engine
            .start_with_clock(initial(), limits, 1, false, clock)
            .unwrap(),
    );
    // 根に21 ms、残り79 msなので次は3葉。残り16 msでは1葉も評価できない。
    assert_eq!(*batches.lock().unwrap(), [1, 3]);
    assert_eq!(engine.profile.as_ref().unwrap().time_capped, 1);
    assert!(matches!(event, SearchEvent::Finished {
        nodes: 4, elapsed, stop_reason: StopReason::HardLimit, ..
    } if elapsed == Duration::from_millis(84)));
}

#[test]
fn hard_limit_caps_the_first_batch_after_a_cached_root() {
    let clock = Arc::new(ManualClock::default());
    let batches = Arc::new(Mutex::new(Vec::new()));
    let engine = engine(TimedEvaluator {
        clock: clock.clone(),
        batches: batches.clone(),
        milliseconds_per_leaf: 21,
    });
    let input = initial();
    let (mut engine, _) = finish(
        engine
            .start_with_clock(input.clone(), nodes(2), 1, false, clock.clone())
            .unwrap(),
    );
    assert_eq!(*batches.lock().unwrap(), [1, 1]);
    batches.lock().unwrap().clear();
    engine.clear();
    clock.set(0);

    let limits = SearchLimits::new(None, None, Some(50), None).unwrap();
    let (engine, event) = finish(
        engine
            .start_with_clock(input, limits, 2, false, clock)
            .unwrap(),
    );
    assert_eq!(engine.profile.as_ref().unwrap().cache_hits, 2);
    // 根と最初の子はキャッシュに当たる。50 msには1葉21 msの推論が2葉分だけ収まる。
    assert_eq!(*batches.lock().unwrap(), [2]);
    assert!(matches!(event, SearchEvent::Finished {
        stop_reason: StopReason::HardLimit, elapsed, ..
    } if elapsed == Duration::from_millis(42)));
}

#[test]
fn hard_limit_uses_time_per_leaf_after_a_multi_leaf_batch() {
    let clock = Arc::new(ManualClock::default());
    let batches = Arc::new(Mutex::new(Vec::new()));
    let engine = engine(TimedEvaluator {
        clock: clock.clone(),
        batches: batches.clone(),
        milliseconds_per_leaf: 21,
    });
    let limits = SearchLimits::new(None, None, Some(150), None).unwrap();
    let (_, event) = finish(
        engine
            .start_with_clock(initial(), limits, 1, false, clock)
            .unwrap(),
    );
    // 105 msで残り45 ms。直前の84 msを4葉で割れば、もう2葉を評価できる。
    assert_eq!(*batches.lock().unwrap(), [1, 4, 2]);
    assert!(matches!(event, SearchEvent::Finished {
        nodes: 7, elapsed, stop_reason: StopReason::HardLimit, ..
    } if elapsed == Duration::from_millis(147)));
}

#[test]
fn time_does_not_reduce_batches_without_a_budget_or_before_ponderhit() {
    let clock = ManualClock::default();
    clock.set(80);
    let budget = TimeBudget {
        soft: Duration::from_millis(100),
        hard: Duration::from_millis(100),
        deadline: true,
    };
    let time_per_leaf = Duration::from_millis(10);
    let started = AtomicU64::new(0);
    let pondering = AtomicU64::new(u64::MAX);

    assert_eq!(
        timed_batch_size(4, None, time_per_leaf, &clock, &started),
        Ok(4)
    );
    assert_eq!(
        timed_batch_size(4, Some(budget), time_per_leaf, &clock, &pondering),
        Ok(4)
    );
    // 同じ時刻でも予算が適用されるなら、残り20 msに収まる2葉だけに絞る。
    assert_eq!(
        timed_batch_size(4, Some(budget), time_per_leaf, &clock, &started),
        Ok(2)
    );
}

fn search_cached_repetition(
    width: usize,
    limits: SearchLimits,
    time_per_leaf: &mut Duration,
) -> SearchProfile {
    let (root, line) = rook_cycle(false, false);
    let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
    for mv in line.into_iter().cycle().take(11) {
        game.play(mv).unwrap();
    }
    let mut input = SearchSnapshot::from_game(&game).unwrap();
    // repetition:fourfold-drawの4回目の同一局面で引き分ける着手だけを残す。
    input.root_moves = vec![line[3]];
    let config = SearchConfig {
        batch_size: NonZeroUsize::new(width).unwrap(),
        ..SearchConfig::default()
    };
    let mut cache = new_cache();
    let mut profile = SearchProfile::default();
    let clock = ManualClock::default();
    let hit = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
    let mut warmup = Driver::new(input.clone(), CAPACITY, DrawValue::SelfPlay).unwrap();
    run(
        &mut warmup,
        &mut UniformEvaluator,
        &mut cache,
        None,
        &config,
        nodes(1),
        &mut Duration::default(),
        &clock,
        &hit,
        &stop,
        &mut profile,
        None,
    )
    .unwrap();

    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    let reason = run(
        &mut driver,
        &mut UniformEvaluator,
        &mut cache,
        None,
        &config,
        limits,
        time_per_leaf,
        &clock,
        &hit,
        &stop,
        &mut profile,
        None,
    )
    .unwrap();
    assert_eq!(reason, StopReason::NodeLimit);
    assert_eq!(profile.cache_hits, 1);
    assert_eq!(profile.evaluated, 0);
    assert_eq!(profile.backed_up, 2);
    profile
}

#[test]
fn batches_without_evaluation_preserve_the_last_time_per_leaf() {
    let estimate = Duration::from_millis(60);
    let mut time_per_leaf = estimate;
    search_cached_repetition(1, nodes(3), &mut time_per_leaf);
    assert_eq!(time_per_leaf, estimate);
}

#[test]
fn empty_collection_counts_a_time_cap_on_collection_width() {
    let limits = SearchLimits::new(None, Some(3), Some(100), None).unwrap();
    let profile = search_cached_repetition(16, limits, &mut Duration::from_millis(60));
    // 根の後の残り2葉のうち、時間に収まるのは1葉だけ。次の収集の幅はノード上限で1葉。
    assert_eq!(profile.time_capped, 1);
    assert_eq!(profile.empty_batches, 2);
    assert_eq!(profile.collection_ends, [2, 0, 0, 0]);
}

fn sent_collections(
    input: SearchSnapshot,
    movetime: Option<u64>,
) -> (Vec<usize>, Box<SearchProfile>) {
    let clock = Arc::new(ManualClock::default());
    let batches = Arc::new(Mutex::new(Vec::new()));
    let mut engine = engine(TimedEvaluator {
        clock: clock.clone(),
        batches: batches.clone(),
        milliseconds_per_leaf: 21,
    });
    engine.config.batch_size = NonZeroUsize::new(16).unwrap();
    let limits = SearchLimits::new(None, Some(3), movetime, None).unwrap();
    let (engine, _) = finish(
        engine
            .start_with_clock(input, limits, 1, false, clock)
            .unwrap(),
    );
    let batches = std::mem::take(&mut *batches.lock().unwrap());
    (batches, engine.profile.unwrap())
}

#[test]
fn sent_collection_counts_only_time_caps_beyond_the_node_limit() {
    let (batches, profile) = sent_collections(initial(), Some(45));
    // 根の後の幅は2葉。45 msの予算があると残り24 msに1葉だけ収まる。
    assert_eq!(batches, [1, 1]);
    assert_eq!(profile.time_capped, 1);
}

#[test]
fn sent_collection_without_time_budget_fills_the_remaining_node_slots() {
    let (batches, profile) = sent_collections(initial(), None);
    assert_eq!(batches, [1, 2]);
    assert_eq!(profile.time_capped, 0);
    assert_eq!(profile.empty_batches, 0);
    assert_eq!(profile.collection_ends, [1, 0, 0, 0]);
}

#[test]
fn sent_collection_shortened_by_collision_is_not_counted_as_time_capped() {
    let mut input = initial();
    input.root_moves.truncate(1);
    let (batches, profile) = sent_collections(input, None);
    assert_eq!(batches, [1, 1, 1]);
    assert!(profile.collection_ends[CollectionEnd::Collision as usize] > 0);
    assert_eq!(profile.time_capped, 0);
}

struct GatedEvaluator {
    entered: Sender<usize>,
    release: Receiver<()>,
    dropped: Sender<()>,
    calls: usize,
}
impl Evaluator for GatedEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.calls += 1;
        self.entered.send(self.calls).unwrap();
        receive(&self.release, Duration::from_secs(5)).unwrap();
        UniformEvaluator.evaluate(queries, logits, values)
    }
}
impl Drop for GatedEvaluator {
    fn drop(&mut self) {
        let _ = self.dropped.send(());
    }
}

fn gated() -> (Engine, Receiver<usize>, Sender<()>, Receiver<()>) {
    let (entered_tx, entered) = mpsc::channel();
    let (release, release_rx) = mpsc::channel();
    let (dropped_tx, dropped) = mpsc::channel();
    let mut engine = engine(GatedEvaluator {
        entered: entered_tx,
        release: release_rx,
        dropped: dropped_tx,
        calls: 0,
    });
    engine.config.batch_size = NonZeroUsize::new(1).unwrap();
    (engine, entered, release, dropped)
}
fn entered(receiver: &Receiver<usize>, expected: usize) {
    assert_eq!(receive(receiver, Duration::from_secs(5)).unwrap(), expected);
}

fn with_staged_search<R>(
    input: SearchSnapshot,
    capacity: usize,
    limits: SearchLimits,
    evaluator: &mut (dyn Evaluator + Send),
    test: impl FnOnce(&mut SearchLoop<'_, '_>, &ManualClock, &AtomicBool) -> R,
) -> R {
    let config = SearchConfig {
        batch_size: NonZeroUsize::new(2).unwrap(),
        ..SearchConfig::default()
    };
    let mut driver = Driver::new(input, capacity, DrawValue::SelfPlay).unwrap();
    let mut cache = new_cache();
    let mut profile = SearchProfile::default();
    profile.reset(config.batch_size.get());
    let mut time_per_leaf = Duration::ZERO;
    let clock = ManualClock::default();
    let hit = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let (pipeline, _) = Pipeline::spawn(scope, evaluator, None);
        let mut search = SearchLoop::new(
            &mut driver,
            pipeline,
            &mut cache,
            &config,
            limits,
            &mut time_per_leaf,
            &clock,
            &hit,
            &stop,
            &mut profile,
            None,
        );
        search.evaluate_root().unwrap();
        test(&mut search, &clock, &stop)
    })
}

fn timing_position() -> SearchSnapshot {
    let mut input = initial();
    input.root_moves.truncate(4);
    input
}

fn descend_after_first_send(search: &mut SearchLoop<'_, '_>, descents: usize) {
    loop {
        let action = search.next_action();
        let sent = matches!(action, Action::Send { .. });
        assert!(matches!(search.execute(action), ControlFlow::Continue(())));
        if sent {
            break;
        }
    }
    for _ in 0..descents {
        let action = search.next_action();
        assert!(matches!(action, Action::Descend));
        assert!(matches!(search.execute(action), ControlFlow::Continue(())));
    }
}

fn finish_timing_search(search: &mut SearchLoop<'_, '_>) -> SearchEnd {
    loop {
        let action = search.next_action();
        if let ControlFlow::Break(end) = search.execute(action) {
            return end.unwrap();
        }
    }
}

fn assert_only_sent_leaves_remain(search: &SearchLoop<'_, '_>) {
    // 根の初回評価と送信した2葉だけが訪問数に入る。
    assert_eq!(search.driver.simulations(), 3);
    let edges = &search.driver.tree().root().edges;
    assert!(edges[..2].iter().all(|edge| edge.visits == 1));
    assert!(
        edges[2..]
            .iter()
            .all(|edge| edge.visits == 0 && edge.child.is_none())
    );
    assert!(edges.iter().all(|edge| edge.virtual_loss == 0));
}

#[test]
fn pipeline_regression_external_stop_applies_in_flight_and_cancels_collected_leaves() {
    with_staged_search(
        timing_position(),
        CAPACITY,
        SearchLimits::infinite(),
        &mut UniformEvaluator,
        |search, _, stop| {
            descend_after_first_send(search, 2);
            let receive = search.next_action();
            assert!(matches!(receive, Action::Receive { .. }));
            assert!(
                search.driver.tree().root().edges[2..]
                    .iter()
                    .all(|edge| edge.virtual_loss == 1)
            );
            stop.store(true, Ordering::Relaxed);
            assert!(matches!(search.execute(receive), ControlFlow::Continue(())));
            assert!(matches!(
                finish_timing_search(search),
                SearchEnd::Stopped(StopReason::ExternalStop)
            ));
            assert_only_sent_leaves_remain(search);
        },
    );
}

#[test]
fn pipeline_wait_time_starts_when_receive_is_chosen_not_when_sent() {
    with_staged_search(
        timing_position(),
        CAPACITY,
        SearchLimits::infinite(),
        &mut UniformEvaluator,
        |search, clock, stop| {
            descend_after_first_send(search, 2);
            let previous_wait = search.profile.wait;
            clock.set(3);
            let receive = search.next_action();
            assert!(matches!(receive, Action::Receive { .. }));
            clock.set(10);
            assert!(matches!(search.execute(receive), ControlFlow::Continue(())));
            assert_eq!(
                search.profile.wait - previous_wait,
                Duration::from_millis(7)
            );
            stop.store(true, Ordering::Relaxed);
            finish_timing_search(search);
        },
    );
}

#[test]
fn pipeline_regression_soft_limit_interrupts_collection_during_inference() {
    let limits = SearchLimits::new(None, None, Some(8), None).unwrap();
    with_staged_search(
        timing_position(),
        CAPACITY,
        limits,
        &mut UniformEvaluator,
        |search, clock, _| {
            descend_after_first_send(search, 1);
            assert_eq!(search.driver.tree().root().edges[2].virtual_loss, 1);
            clock.set(8);
            let receive = search.next_action();
            assert!(matches!(receive, Action::Receive { .. }));
            assert!(matches!(search.execute(receive), ControlFlow::Continue(())));
            assert!(matches!(
                finish_timing_search(search),
                SearchEnd::Stopped(StopReason::SoftLimit)
            ));
            assert_only_sent_leaves_remain(search);
            assert_eq!(
                search.profile.collection_ends[CollectionEnd::Limit as usize],
                1
            );
        },
    );
}

fn pipeline_capacity() -> (SearchSnapshot, usize) {
    let mut input = initial();
    input.root_moves.truncate(4);
    let node_bytes =
        |moves: usize| std::mem::size_of::<Node>() + moves * std::mem::size_of::<Edge>();
    // 根と最初の3葉が収まる。2葉を送信し、3葉目を集めてから4葉目で容量不足になる。
    let capacity = node_bytes(input.root_moves().len())
        + input.root_moves()[..3]
            .iter()
            .map(|&mv| {
                let mut game = input.game().unwrap().clone();
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
                node_bytes(game.legal_moves().len())
            })
            .sum::<usize>();
    (input, capacity)
}

#[test]
fn pipeline_finite_capacity_applies_in_flight_and_cancels_unsent_leaves() {
    let (input, capacity) = pipeline_capacity();
    let mut engine = engine(UniformEvaluator);
    engine.config.batch_size = NonZeroUsize::new(2).unwrap();
    engine.config.capacity_bytes = capacity;
    let (engine, event) = finish(engine.start(input, nodes(10), 1, false).unwrap());
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 3,
            stop_reason: StopReason::NodeLimit,
            ..
        }
    ));
    assert_simulation_accounting(&engine);
    let edges = &root_node(&engine).edges;
    assert!(edges[..2].iter().all(|edge| edge.visits == 1));
    assert!(edges[2..].iter().all(|edge| edge.child.is_none()));
    let profile = engine.profile.as_ref().unwrap();
    assert_eq!(profile.empty_batches, 1);
    assert_eq!(profile.collection_ends, [1, 0, 1, 0]);
}

#[test]
fn pipeline_regression_capacity_applies_in_flight_and_cancels_before_stopping() {
    let (input, capacity) = pipeline_capacity();
    let limits = SearchLimits::infinite();
    let end = with_staged_search(
        input,
        capacity,
        limits,
        &mut UniformEvaluator,
        |search, _, _| {
            let end = finish_timing_search(search);
            assert_only_sent_leaves_remain(search);
            assert_eq!(
                search.profile.collection_ends[CollectionEnd::Capacity as usize],
                1
            );
            end
        },
    );
    let stop = AtomicBool::new(false);
    let mut waits = 0;
    let reason = stop_reason(end, limits, &stop, || {
        waits += 1;
        if waits == 2 {
            stop.store(true, Ordering::Relaxed);
        }
    });
    assert_eq!(reason, StopReason::ExternalStop);
    assert_eq!(waits, 2);
}

#[test]
fn external_stop_still_evaluates_the_root_and_sends_only_finished() {
    let (engine, calls, release, _) = gated();
    let handle = engine
        .start(initial(), SearchLimits::infinite(), 1, false)
        .unwrap();
    entered(&calls, 1);
    handle.request_stop();
    release.send(()).unwrap();
    let (_, event) = finish(handle);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 1,
            stop_reason: StopReason::ExternalStop,
            ..
        }
    ));
}

struct DropProbe(Sender<()>);
impl Evaluator for DropProbe {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        UniformEvaluator.evaluate(queries, logits, values)
    }
}
impl Drop for DropProbe {
    fn drop(&mut self) {
        self.0.send(()).unwrap();
    }
}

#[test]
fn dropping_the_handle_stops_and_joins_the_mcts_thread() {
    let (dropped_tx, dropped) = mpsc::channel();
    let handle = engine(DropProbe(dropped_tx))
        .start(initial(), SearchLimits::infinite(), 1, false)
        .unwrap();
    drop(handle);
    assert_eq!(dropped.try_recv(), Ok(()));
}

#[test]
fn ponder_ignores_time_until_hit_then_finishes_once_at_the_budget() {
    let (engine, calls, release, _) = gated();
    let clock = Arc::new(ManualClock::default());
    let limits = SearchLimits::new(None, None, Some(100), None).unwrap();
    let handle = engine
        .start_with_clock(initial(), limits, 1, true, clock.clone())
        .unwrap();
    entered(&calls, 1);
    clock.set(10_000);
    release.send(()).unwrap();
    entered(&calls, 2);
    assert_eq!(handle.events().try_recv(), Err(mpsc::TryRecvError::Empty));
    handle.ponderhit();
    release.send(()).unwrap();
    entered(&calls, 3);
    clock.set(10_050);
    handle.ponderhit();
    clock.set(10_100);
    release.send(()).unwrap();
    let (_, event) = finish(handle);
    assert!(
        matches!(event, SearchEvent::Finished { nodes: 3, elapsed, stop_reason: StopReason::SoftLimit, .. } if elapsed == Duration::from_millis(10_100))
    );
}

#[test]
fn hard_limit_predicts_one_more_collection_and_inference_batch() {
    let (engine, calls, release, _) = gated();
    let clock = Arc::new(ManualClock::default());
    let limits = SearchLimits::new(None, None, Some(100), None).unwrap();
    let handle = engine
        .start_with_clock(initial(), limits, 1, false, clock.clone())
        .unwrap();
    entered(&calls, 1);
    release.send(()).unwrap();
    entered(&calls, 2);
    clock.set(60);
    release.send(()).unwrap();
    let (_, event) = finish(handle);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 2,
            stop_reason: StopReason::HardLimit,
            ..
        }
    ));
}

#[test]
fn finite_time_limits_use_the_shared_clock_budget() {
    let (engine, calls, release, _) = gated();
    let clock = Arc::new(ManualClock::default());
    // 秒読みだけ100 ms、安全余裕30 msなので、softとhardは70 msである。
    let limits = SearchLimits::new(
        None,
        None,
        None,
        Some(crate::search::ClockLimits::new(0, 0, 100, None, 0).unwrap()),
    )
    .unwrap();
    let handle = engine
        .start_with_clock(initial(), limits, 1, false, clock.clone())
        .unwrap();
    entered(&calls, 1);
    clock.set(70);
    release.send(()).unwrap();
    let (_, event) = finish(handle);
    assert!(matches!(
        event,
        SearchEvent::Finished {
            nodes: 1,
            stop_reason: StopReason::SoftLimit,
            ..
        }
    ));
}

#[test]
fn mcts_start_rejects_missing_evaluator_and_depth() {
    let no_evaluator = Engine::with_evaluator(None, Config::new(SCALE));
    let failure = match Searcher::Mcts(no_evaluator).start(initial(), nodes(1), 1, false) {
        Err(failure) => failure,
        Ok(_) => panic!(),
    };
    assert!(matches!(
        failure.error,
        StartError::Mcts(Error::MissingEvaluator)
    ));
    assert!(matches!(failure.searcher, Searcher::Mcts(_)));
    let limits = SearchLimits::new(Some(2), None, None, None).unwrap();
    let failure = match Searcher::Mcts(engine(UniformEvaluator)).start(initial(), limits, 1, false)
    {
        Err(failure) => failure,
        Ok(_) => panic!(),
    };
    assert!(matches!(
        failure.error,
        StartError::Mcts(Error::DepthLimitUnsupported)
    ));
    assert!(matches!(failure.searcher, Searcher::Mcts(_)));
}

// 探索開始の契約: 第30条promotion:one-move-recovery・promotion:zone-with-entry-delay・deferred-pawn-last-rank-onlyを採用した規則でも根の候補手から着手を返す。
#[test]
fn mcts_start_accepts_rules_that_track_deferred_promotion() {
    for codes in [
        "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none",
        "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:none",
        "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
    ] {
        let rules = codes.parse::<minase_core::Rules>().unwrap();
        let input =
            SearchSnapshot::from_game(&Game::from_position(rules, initial().position().clone()))
                .unwrap();
        assert!(input.position().promotion_deferred().is_empty());
        let candidates = input.root_moves().to_vec();
        let (_, event) = finish(
            engine(UniformEvaluator)
                .start(input, nodes(1), 1, false)
                .unwrap(),
        );
        let SearchEvent::Finished { best_move, .. } = event else {
            panic!("the search must finish")
        };
        assert!(candidates.contains(&best_move));
    }
}

#[cfg(not(feature = "tuning"))]
#[test]
fn mcts_options_are_bounded_and_prepare_does_not_allocate_a_transposition_table() {
    let mut searcher = Searcher::Mcts(engine(UniformEvaluator));
    let options: Vec<_> = searcher
        .options()
        .into_iter()
        .filter_map(|option| {
            let SearchOptionKind::Spin { default, min, max } = option.kind else {
                return None;
            };
            Some((option.name, default, min, max))
        })
        .collect();
    assert!(
        matches!(
            options.as_slice(),
            [
                ("USI_Hash", 256, 1, 65_536),
                ("Threads", 1, 1, 1),
                ("NnBatchSize", 256, 1, 1024),
                ("PolicyTemperature", default, 10, 1000)
            ] if (10..=1000).contains(default)
        ),
        "unexpected spin options: {options:?}"
    );
    searcher
        .set_option("USI_Hash", SearchOptionValue::Spin(1))
        .unwrap();
    assert_eq!(searcher.hash_size_mib(), 1);
    for (name, value) in [
        ("USI_Hash", 0),
        ("USI_Hash", 65_537),
        ("Threads", 0),
        ("Threads", 2),
    ] {
        assert!(matches!(
            searcher.set_option(name, SearchOptionValue::Spin(value)),
            Err(SetOptionError::OutOfRange { .. })
        ));
    }
    assert!(matches!(
        searcher.set_option("Unknown", SearchOptionValue::Spin(4)),
        Err(SetOptionError::UnknownOption { .. })
    ));
    assert_eq!(searcher.hash_size_mib(), 1);
    let upper = searcher.set_option("USI_Hash", SearchOptionValue::Spin(65_536));
    let (expected_result, expected_size) = if usize::BITS >= 64 {
        (Ok(()), 65_536)
    } else {
        (
            Err(SetOptionError::OutOfRange {
                name: "USI_Hash",
                value: 65_536,
                min: 1,
                max: 65_536,
            }),
            1,
        )
    };
    assert_eq!(upper, expected_result);
    assert_eq!(searcher.hash_size_mib(), expected_size);
    searcher
        .set_option("USI_Hash", SearchOptionValue::Spin(1))
        .unwrap();
    assert_eq!(searcher.hash_size_mib(), 1);
    searcher
        .set_option("Threads", SearchOptionValue::Spin(1))
        .unwrap();
    searcher.prepare().unwrap();
    assert!(searcher.transposition_table().is_none());
    assert_eq!(searcher.threads().get(), 1);
}

#[derive(Clone, Copy)]
enum BatchFailure {
    Evaluator,
    Shape,
    Value,
}

struct FailingEvaluator {
    calls: usize,
    failure: BatchFailure,
}
impl Evaluator for FailingEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.calls += 1;
        if self.calls != 2 {
            return UniformEvaluator.evaluate(queries, logits, values);
        }
        match self.failure {
            BatchFailure::Evaluator => Err(NnError::ReadNetwork {
                path: "test-network.onnx".into(),
                source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
            }),
            BatchFailure::Shape => {
                UniformEvaluator.evaluate(queries, logits, values)?;
                logits.clear();
                Ok(())
            }
            BatchFailure::Value => {
                UniformEvaluator.evaluate(queries, logits, values)?;
                *values.last_mut().unwrap() = 1.5;
                Ok(())
            }
        }
    }
}

#[test]
fn inference_failure_emits_no_finished_and_preserves_the_original_error() {
    let handle = engine(FailingEvaluator {
        calls: 0,
        failure: BatchFailure::Evaluator,
    })
    .start(initial(), nodes(10), 1, false)
    .unwrap();
    assert_eq!(
        receive(handle.events(), Duration::from_secs(5)),
        Err(mpsc::RecvError)
    );
    let error = match handle.join() {
        Err(error) => error,
        Ok(_) => panic!(),
    };
    assert!(error.to_string().contains("test-network.onnx"));
    assert!(error.source().unwrap().downcast_ref::<NnError>().is_some());
    let SearchJoinError::Inference(NnError::ReadNetwork { path, source }) = error else {
        panic!()
    };
    assert_eq!(path, PathBuf::from("test-network.onnx"));
    assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
}

#[test]
fn pipeline_regression_invalid_second_batch_cancels_both_batches_after_collision() {
    for failure in [
        BatchFailure::Evaluator,
        BatchFailure::Shape,
        BatchFailure::Value,
    ] {
        let mut input = initial();
        input.root_moves.truncate(3);
        with_staged_search(
            input,
            CAPACITY,
            nodes(5),
            &mut FailingEvaluator { calls: 0, failure },
            |search, _, _| {
                // 2葉を送信し、残る1葉の収集後に評価待ちの葉へ衝突する。
                descend_after_first_send(search, 2);
                assert!(matches!(
                    search.phase,
                    Phase::Collected(CollectionEnd::Collision, None)
                ));
                assert_eq!(search.pipeline.outstanding(), 2);
                assert_eq!(search.pipeline.collecting.pending_count(), 1);
                assert!(
                    search
                        .driver
                        .tree()
                        .root()
                        .edges
                        .iter()
                        .all(|edge| edge.virtual_loss == 1)
                );

                let receive = search.next_action();
                assert!(matches!(receive, Action::Receive { .. }));
                let ControlFlow::Break(Err(error)) = search.execute(receive) else {
                    panic!("expected the second evaluation to fail");
                };
                assert!(matches!(
                    (failure, error),
                    (
                        BatchFailure::Evaluator,
                        SearchJoinError::Inference(NnError::ReadNetwork { .. })
                    ) | (
                        BatchFailure::Shape,
                        SearchJoinError::Inference(NnError::OutputShape { name: "logits", .. })
                    ) | (
                        BatchFailure::Value,
                        SearchJoinError::Inference(NnError::ValueOutOfRange {
                            query: 1,
                            value: 1.5
                        })
                    )
                ));
                assert_eq!(search.driver.simulations(), 1);
                assert!(
                    search
                        .driver
                        .tree()
                        .root()
                        .edges
                        .iter()
                        .all(|edge| edge.child.is_none() && edge.virtual_loss == 0)
                );
            },
        );
    }
}

struct PanicEvaluator(usize);
impl Evaluator for PanicEvaluator {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        self.0 += 1;
        if self.0 == 2 {
            std::panic::panic_any(42_u32)
        }
        UniformEvaluator.evaluate(queries, logits, values)
    }
}

#[test]
fn pipeline_regression_worker_panic_is_distinct_and_keeps_its_payload() {
    let handle = engine(PanicEvaluator(0))
        .start(initial(), nodes(10), 1, false)
        .unwrap();
    assert_eq!(
        receive(handle.events(), Duration::from_secs(5)),
        Err(mpsc::RecvError)
    );
    let error = match handle.join() {
        Err(error) => error,
        Ok(_) => panic!(),
    };
    let SearchJoinError::Panic(payload) = error else {
        panic!()
    };
    assert_eq!(*payload.downcast::<u32>().unwrap(), 42);
}

#[test]
fn an_already_requested_stop_cannot_skip_the_root_evaluation() {
    let config = Config::new(SCALE);
    let mut driver = Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap();
    let clock = ManualClock::default();
    clock.set(1_000);
    let limits = SearchLimits::new(None, None, Some(100), None).unwrap();
    let reason = run(
        &mut driver,
        &mut UniformEvaluator,
        &mut new_cache(),
        None,
        &config.search,
        limits,
        &mut Duration::default(),
        &clock,
        &AtomicU64::new(0),
        &AtomicBool::new(true),
        &mut SearchProfile::default(),
        None,
    )
    .unwrap();
    assert_eq!(reason, StopReason::ExternalStop);
    assert_eq!(driver.simulations(), 1);
    assert_eq!(driver.tree().root().value, Some(0.5));
}

#[test]
fn invalid_scale_puct_and_root_capacity_return_the_engine_before_spawning() {
    for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let mut engine = engine(UniformEvaluator);
        engine.cp_per_logit = Some(scale);
        let failure = match engine.start(initial(), nodes(2), 1, false) {
            Err(failure) => failure,
            Ok(_) => panic!(),
        };
        assert!(matches!(
            failure.error,
            StartError::Mcts(Error::InvalidScale)
        ));
        assert!(matches!(failure.searcher, Searcher::Mcts(_)));
    }
    for capacity in [false, true] {
        let mut engine = engine(UniformEvaluator);
        if capacity {
            engine.config.capacity_bytes = 0;
        } else {
            engine.config.puct.c_base = 0.0;
        }
        let failure = match engine.start(initial(), nodes(2), 1, false) {
            Err(failure) => failure,
            Ok(_) => panic!(),
        };
        let expected = if capacity {
            super::super::tree::TreeError::CapacityExceeded
        } else {
            super::super::tree::TreeError::InvalidPuctConfig
        };
        assert!(matches!(failure.error, StartError::Mcts(Error::Tree(error)) if error == expected));
        assert!(matches!(failure.searcher, Searcher::Mcts(_)));
    }
}

struct WrongShapeEvaluator;
impl Evaluator for WrongShapeEvaluator {
    fn evaluate(
        &mut self,
        _: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        Ok(())
    }
}

#[test]
fn malformed_inference_output_is_an_error_without_panicking_or_finishing() {
    let handle = engine(WrongShapeEvaluator)
        .start(initial(), nodes(1), 1, false)
        .unwrap();
    assert_eq!(
        receive(handle.events(), Duration::from_secs(5)),
        Err(mpsc::RecvError)
    );
    assert!(matches!(
        handle.join(),
        Err(SearchJoinError::Inference(NnError::OutputShape {
            name: "values",
            ..
        }))
    ));
}

#[test]
fn cache_default_uses_only_nonempty_xdg_cache_home() {
    use crate::nn::tensorrt_cache::cache_root;
    for (input, expected) in [
        (None, None),
        (Some(""), None),
        (Some("/cache"), Some("/cache/minase/tensorrt")),
        (
            Some("/cache with spaces/"),
            Some("/cache with spaces/minase/tensorrt"),
        ),
    ] {
        assert_eq!(
            cache_root(input.map(OsStr::new)),
            expected.map(PathBuf::from)
        );
    }
}

#[test]
fn cache_directory_option_defaults_under_supplied_cache_home() {
    let option = Engine::with_cache_home(Some(OsStr::new("/cache with spaces")))
        .options()
        .into_iter()
        .find(|option| option.name == "NnCacheDir")
        .unwrap();
    let SearchOptionKind::String { default } = option.kind else {
        panic!("NnCacheDir must be a string option");
    };
    let expected = std::path::Path::new("/cache with spaces")
        .join("minase")
        .join("tensorrt");
    assert_eq!(std::path::Path::new(&default), expected);
}

#[test]
fn backend_option_maps_to_the_selected_execution_provider() {
    let mut engine = Engine::new();
    for (value, expected) in [("CuDa", "cuda"), ("CPU", "cpu"), ("TensorRT", "tensorrt")] {
        engine
            .set_option("NnBackend", SearchOptionValue::Combo(value.to_owned()))
            .unwrap();
        engine
            .set_option(
                "NnCacheDir",
                SearchOptionValue::String("/cache with spaces".to_owned()),
            )
            .unwrap();
        assert_eq!(engine.backend, expected);
        let provider = engine.execution_provider().unwrap();
        assert_eq!(provider.name(), expected);
        match provider {
            ExecutionProvider::TensorRt {
                cache_root,
                device_id,
            } => {
                assert_eq!(cache_root, PathBuf::from("/cache with spaces"));
                assert_eq!(device_id, 0);
            }
            ExecutionProvider::Cuda { device_id } => assert_eq!(device_id, 0),
            ExecutionProvider::Cpu => {}
        }
    }
    assert!(matches!(
        engine.set_option("NnBackend", SearchOptionValue::Combo("vulkan".to_owned())),
        Err(SetOptionError::InvalidValue { .. })
    ));
    assert_eq!(engine.backend, "tensorrt");
    let provider = engine.execution_provider().unwrap();
    let ExecutionProvider::TensorRt {
        cache_root,
        device_id,
    } = provider
    else {
        panic!(
            "expected TensorRT after rejecting invalid backend, got {}",
            provider.name()
        );
    };
    assert_eq!(cache_root, PathBuf::from("/cache with spaces"));
    assert_eq!(device_id, 0);
}

#[test]
fn batch_size_bounds_and_rejection_preserve_configuration() {
    let mut engine = Engine::new();
    for size in [1, 1024] {
        engine
            .set_option("NnBatchSize", SearchOptionValue::Spin(size))
            .unwrap();
        assert_eq!(engine.config.batch_size.get(), size);
    }
    for size in [0, 1025] {
        assert!(matches!(
            engine.set_option("NnBatchSize", SearchOptionValue::Spin(size)),
            Err(SetOptionError::OutOfRange { .. })
        ));
        assert_eq!(engine.config.batch_size.get(), 1024);
    }
}

#[test]
fn changed_inference_options_require_preparation_again_but_identical_values_do_not() {
    for (name, same, changed) in [
        (
            "NnBackend",
            SearchOptionValue::Combo("TENSORRT".to_owned()),
            SearchOptionValue::Combo("cpu".to_owned()),
        ),
        (
            "NnCacheDir",
            SearchOptionValue::String(String::new()),
            SearchOptionValue::String("/cache".to_owned()),
        ),
        (
            "NnBatchSize",
            SearchOptionValue::Spin(256),
            SearchOptionValue::Spin(1),
        ),
    ] {
        let mut engine = Engine::ready_for_test();
        verbose(&mut engine);
        let input = initial();
        let (mut engine, _) = finish(engine.start(input.clone(), nodes(4), 1, false).unwrap());
        engine.set_option(name, same).unwrap();
        engine.prepare().unwrap(); // 注入済みの推論器を保持しており、Runtimeは読まない。
        let (mut engine, _) = finish(engine.start(input.clone(), nodes(2), 2, false).unwrap());
        assert_reused(&engine, &input, 3);
        let checksum = *engine.network_sha256().unwrap();
        engine.set_option(name, changed).unwrap();
        let mut engine = assert_not_prepared(engine);
        assert_eq!(engine.network_sha256(), Some(&checksum), "{name}");
        engine.evaluator = Engine::ready_for_test().evaluator;
        let (engine, _) = finish(engine.start(input.clone(), nodes(2), 3, false).unwrap());
        assert_reused(&engine, &input, 4);
    }
}

#[test]
fn hash_capacity_change_discards_tree_and_keeps_evaluator() {
    let mut engine = Engine::ready_for_test();
    verbose(&mut engine);
    let input = initial();
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(4), 1, false).unwrap());
    engine
        .set_option("USI_Hash", SearchOptionValue::Spin(1))
        .unwrap();
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(2), 2, false).unwrap());
    assert_reused(&engine, &input, 3);
    engine
        .set_option("USI_Hash", SearchOptionValue::Spin(2))
        .unwrap();
    let (engine, _) = finish(engine.start(input.clone(), nodes(2), 3, false).unwrap());
    assert_reused(&engine, &input, 0);
    let stats = engine.move_stats(input.position(), Duration::ZERO).unwrap();
    assert!(
        stats[0].contains(" capacity-bytes 2097152 "),
        "{}",
        stats[0]
    );
}

// cli-to-usi.md: ネット変更時は木と推論器を破棄し、同値の再設定では保持する。
#[test]
fn model_change_discards_network_evaluator_and_tree_while_same_text_preserves_them() {
    let input = initial();
    let mut engine = engine(UniformEvaluator);
    verbose(&mut engine);
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(4), 1, false).unwrap());
    let checksum = engine.network_sha256().copied().unwrap();
    engine
        .set_option("NnModel", SearchOptionValue::String("test.onnx".to_owned()))
        .unwrap();
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(2), 2, false).unwrap());
    assert_reused(&engine, &input, 3);
    assert_eq!(engine.network_sha256(), Some(&checksum));
    engine
        .set_option(
            "NnModel",
            SearchOptionValue::String("other.onnx".to_owned()),
        )
        .unwrap();
    assert!(engine.network_sha256().is_none());
    // 再準備前に探索できず、以前の木も再準備の入力に持ち越さない。
    assert!(engine.driver.is_none());
    let mut searcher = Searcher::Mcts(assert_not_prepared(engine));
    assert!(matches!(
        searcher.evaluate(&[], &mut Vec::new(), &mut Vec::new()),
        Err(EvaluationError::NotPrepared)
    ));
}

#[cfg(not(feature = "tuning"))]
#[test]
fn inference_boundary_batches_queries_and_preserves_raw_logits_and_query_order() {
    struct RecordingPolicy {
        batches: Arc<Mutex<Vec<usize>>>,
        first: [Move; 2],
        second: [Move; 2],
    }
    impl Evaluator for RecordingPolicy {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), NnError> {
            self.batches.lock().unwrap().push(queries.len());
            logits.clear();
            values.clear();
            for query in queries {
                if query.position == &Position::initial() {
                    for mv in query.moves {
                        logits.push(if *mv == self.first[0] {
                            1.25
                        } else {
                            assert_eq!(*mv, self.first[1]);
                            -2.5
                        });
                    }
                    values.push(match query.moves.first() {
                        Some(mv) if *mv == self.first[0] => 0.25,
                        Some(_) => 0.375,
                        None => 0.5,
                    });
                } else {
                    for mv in query.moves {
                        logits.push(if *mv == self.second[0] {
                            -5.0
                        } else {
                            assert_eq!(*mv, self.second[1]);
                            3.0
                        });
                    }
                    values.push(if query.moves[0] == self.second[0] {
                        0.75
                    } else {
                        0.875
                    });
                }
            }
            Ok(())
        }
    }
    let batches = Arc::new(Mutex::new(Vec::new()));
    let root = initial();
    let other = snapshot(&rook_cycle(false, false).0);
    let first: [Move; 2] = root.root_moves()[..2].try_into().unwrap();
    let second: [Move; 2] = other.root_moves()[..2].try_into().unwrap();
    let mut engine = Engine::new();
    engine
        .set_option("NnBatchSize", SearchOptionValue::Spin(2))
        .unwrap();
    engine.evaluator = Some(
        PreparedEvaluator::new(
            Box::new(RecordingPolicy {
                batches: batches.clone(),
                first,
                second,
            }),
            None,
        )
        .unwrap(),
    );
    engine
        .set_option("PolicyTemperature", SearchOptionValue::Spin(200))
        .unwrap();
    let mut searcher = Searcher::Mcts(engine);
    let queries = [
        Query {
            position: root.position(),
            moves: &first,
        },
        Query {
            position: root.position(),
            moves: &[],
        },
        Query {
            position: other.position(),
            moves: &second,
        },
        Query {
            position: root.position(),
            moves: &[first[1], first[0]],
        },
        Query {
            position: other.position(),
            moves: &[second[1], second[0]],
        },
    ];
    let mut logits = vec![99.0];
    let mut values = vec![99.0];
    searcher
        .evaluate(&queries, &mut logits, &mut values)
        .unwrap();
    assert_eq!(*batches.lock().unwrap(), [2, 2, 1]);
    assert_eq!(values, [0.25, 0.5, 0.75, 0.375, 0.875]);
    assert_eq!(logits, [1.25, -2.5, -5.0, 3.0, -2.5, 1.25, 3.0, -5.0]);
    searcher.evaluate(&[], &mut logits, &mut values).unwrap();
    assert!(logits.is_empty() && values.is_empty());
    assert_eq!(*batches.lock().unwrap(), [2, 2, 1]);
}

#[test]
fn diagnostic_inference_does_not_change_search_visits_or_fixed_node_result() {
    let input = initial();
    let (engine, _) = finish(
        engine(NonUniformEvaluator)
            .start(input.clone(), nodes(40), 1, false)
            .unwrap(),
    );
    let visits = engine
        .driver
        .as_ref()
        .unwrap()
        .tree()
        .root()
        .edges
        .iter()
        .map(|edge| edge.visits)
        .collect::<Vec<_>>();
    let mut searcher = Searcher::Mcts(engine);
    searcher
        .evaluate(
            &[Query {
                position: input.position(),
                moves: input.root_moves(),
            }],
            &mut Vec::new(),
            &mut Vec::new(),
        )
        .unwrap();
    let Searcher::Mcts(engine) = searcher else {
        panic!()
    };
    assert_eq!(
        engine
            .driver
            .as_ref()
            .unwrap()
            .tree()
            .root()
            .edges
            .iter()
            .map(|edge| edge.visits)
            .collect::<Vec<_>>(),
        visits
    );
    let (_, after) = finish(engine.start(input.clone(), nodes(50), 2, false).unwrap());
    let (before, _) = finish(
        super::tests::engine(NonUniformEvaluator)
            .start(input.clone(), nodes(40), 1, false)
            .unwrap(),
    );
    let (_, before) = finish(before.start(input, nodes(50), 2, false).unwrap());
    let summary = |event| match event {
        SearchEvent::Finished {
            best_move,
            score,
            nodes,
            lines,
            ..
        } => (best_move, score, nodes, lines),
        _ => panic!(),
    };
    assert_eq!(summary(after), summary(before));
}

#[test]
fn inference_boundary_passes_deferred_promotion_positions_to_the_evaluator() {
    let rules =
        "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:standard".parse::<minase_core::Rules>().unwrap();
    let game = |deferred| {
        let sfen = format!("k11/12/4P7/12/9g2/5+o3n2/12/9R2/12/12/12/11K b 7f 41{deferred}");
        let setup = minase_core::notation::sfen::parse_extended_sfen(&sfen, rules.moves).unwrap();
        Game::from_position(rules, setup.restore_position().unwrap())
    };
    let deferred = game(" 8c");
    let ordinary = game("");
    assert!(!deferred.position().promotion_deferred().is_empty());
    assert!(ordinary.position().promotion_deferred().is_empty());
    let moves = deferred.legal_moves();
    let ordinary_moves = ordinary.legal_moves();
    struct ReadsPromotion;
    impl Evaluator for ReadsPromotion {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), NnError> {
            logits.clear();
            values.clear();
            for query in queries {
                let value = if query.position.promotion_deferred().is_empty() {
                    0.25
                } else {
                    0.75
                };
                values.push(value);
                logits.extend(std::iter::repeat_n(2.0 * value, query.moves.len()));
            }
            Ok(())
        }
    }
    let mut searcher = Searcher::Mcts(engine(ReadsPromotion));
    let mut logits = Vec::new();
    let mut values = Vec::new();
    searcher
        .evaluate(
            &[
                Query {
                    position: deferred.position(),
                    moves: &moves,
                },
                Query {
                    position: ordinary.position(),
                    moves: &ordinary_moves,
                },
            ],
            &mut logits,
            &mut values,
        )
        .unwrap();
    assert_eq!(values, [0.75, 0.25]);
    let (deferred_logits, ordinary_logits) = logits.split_at(moves.len());
    assert_eq!(deferred_logits, vec![1.5; moves.len()]);
    assert_eq!(ordinary_logits, vec![0.5; ordinary_moves.len()]);
}

#[test]
fn inference_boundary_rejects_nonfinite_logits_values_and_out_of_range_probabilities() {
    struct InvalidOutput {
        trigger: Move,
        logit: f32,
        value: f32,
    }
    impl Evaluator for InvalidOutput {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), NnError> {
            logits.clear();
            values.clear();
            for query in queries {
                let invalid = query.moves == [self.trigger];
                logits.extend(std::iter::repeat_n(
                    if invalid { self.logit } else { 0.0 },
                    query.moves.len(),
                ));
                values.push(if invalid { self.value } else { 0.5 });
            }
            Ok(())
        }
    }
    let root = initial();
    let trigger = root.root_moves()[0];
    let queries: [Query<'_>; 4] = std::array::from_fn(|index| Query {
        position: root.position(),
        moves: if index == 3 {
            &root.root_moves()[..1]
        } else {
            &root.root_moves()[1..2]
        },
    });
    for (logit, value, nonfinite) in [
        (f32::NAN, 0.5, true),
        (0.0, f32::INFINITY, true),
        (0.0, -0.1, false),
        (0.0, 1.1, false),
    ] {
        let mut engine = engine(InvalidOutput {
            trigger,
            logit,
            value,
        });
        engine.config.batch_size = NonZeroUsize::new(2).unwrap();
        let mut searcher = Searcher::Mcts(engine);
        let error = searcher
            .evaluate(&queries, &mut Vec::new(), &mut Vec::new())
            .unwrap_err();
        if nonfinite {
            assert!(matches!(
                error,
                EvaluationError::Inference(NnError::NonFiniteOutput { query: 3 })
            ));
        } else {
            assert!(matches!(
                error,
                EvaluationError::Inference(NnError::ValueOutOfRange { query: 3, value: reported }) if reported == value
            ));
        }
    }
}

#[test]
fn multipv_nodes_one_preserves_first_line_and_uses_root_value_only_for_it() {
    struct RootEvaluator;
    impl Evaluator for RootEvaluator {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), NnError> {
            NonUniformEvaluator.evaluate(queries, logits, values)?;
            values.fill(0.75);
            Ok(())
        }
    }
    let input = initial();
    let expected_moves = input.root_moves()[..3].to_vec();
    for count in [1, 3] {
        let mut engine = engine(RootEvaluator);
        engine.cp_per_logit = Some(100.0);
        let handle = engine
            .start(
                input.clone().with_multi_pv(count).unwrap(),
                nodes(1),
                1,
                false,
            )
            .unwrap();
        let event = receive(handle.events(), Duration::from_secs(5)).unwrap();
        let SearchEvent::Finished {
            best_move,
            score,
            depth,
            nodes,
            lines,
            stop_reason,
            partial_score,
            ..
        } = event
        else {
            panic!("only Finished is sent");
        };
        assert_eq!(lines.len(), count);
        for (rank, line) in lines.iter().enumerate() {
            assert_eq!(line.moves, [expected_moves[rank]]);
            assert_eq!(line.depth, 1);
            assert_eq!(line.score, if rank == 0 { Some(110) } else { None });
        }
        assert_eq!(score, 110); // round(100 ln 3)
        assert_eq!(best_move, expected_moves[0]);
        assert_eq!(nodes, 1);
        assert_eq!(depth, 1);
        assert_eq!(stop_reason, StopReason::NodeLimit);
        assert_eq!(partial_score, None);
        assert_eq!(
            receive(handle.events(), Duration::from_secs(5)),
            Err(mpsc::RecvError)
        );
        let Searcher::Mcts(engine) = handle.join().unwrap() else {
            panic!()
        };
        let driver = engine.driver.unwrap();
        let ranking = driver.tree().visit_ranking_for_test();
        assert_eq!(score, ranking.score(100.0).unwrap());
        assert_eq!(lines[0].moves, ranking.principal_variation());
    }
}

// NnCpPerLogitの変更で引き分けの換算が変わるため、前の探索木を再利用しない。
#[test]
fn scale_option_invalidates_tree_until_preparation_and_uses_the_new_scale() {
    let input = initial();
    let mut engine = engine(RecordingEvaluator {
        batches: Arc::default(),
        value: 0.75,
    });
    verbose(&mut engine);
    let set_scale = |engine: &mut Engine, text: &str| {
        engine
            .set_option("NnCpPerLogit", SearchOptionValue::String(text.to_owned()))
            .unwrap();
    };
    set_scale(&mut engine, "100");
    engine.prepare().unwrap();
    let (engine, event) = finish(engine.start(input.clone(), nodes(1), 1, false).unwrap());
    assert!(matches!(event, SearchEvent::Finished { score: 110, .. }));

    let (mut engine, _) = finish(engine.start(input.clone(), nodes(4), 2, false).unwrap());
    set_scale(&mut engine, "100");
    let (mut engine, _) = finish(engine.start(input.clone(), nodes(2), 3, false).unwrap());
    assert_reused(&engine, &input, 3);
    set_scale(&mut engine, "200");
    let mut engine = assert_not_prepared(engine);
    engine.prepare().unwrap();
    let (engine, _) = finish(engine.start(input.clone(), nodes(2), 4, false).unwrap());
    assert_reused(&engine, &input, 0);
    let (_, event) = finish(engine.start(input, nodes(1), 5, false).unwrap());
    assert!(matches!(event, SearchEvent::Finished { score: 220, .. }));
}
