//! 反復による投了の抑止、手数の境界、および自己対局の引き分け値の契約。

use super::*;
use minase::nn::test_util::UniformEvaluator;
use minase::nn::{Evaluator, NnError, Query};
use minase::search::mcts::tree::{Child, Outcome as ProofOutcome, Proof, Tree};
use minase_core::test_util::{position, sq};
use minase_core::{ExhaustionRule, GameResult, GameStatus, PieceKind, WinReason};

fn play_to_end(game: &mut PlayingGame, evaluator: &mut impl Evaluator) {
    let mut logits = Vec::new();
    let mut values = Vec::new();
    while let Some(request) = game.advance().unwrap() {
        evaluator
            .evaluate(&[request.query()], &mut logits, &mut values)
            .unwrap();
        game.evaluate(&request, &logits, values[0]).unwrap();
    }
}

fn at_position(start: Position, settings: Settings) -> PlayingGame {
    let mut playing = PlayingGame::new(2, settings).unwrap();
    playing.game = Game::from_position(settings.rules, start.clone());
    playing.start_position = start;
    playing
}

fn round_trip(playing: PlayingGame) -> CompletedGame {
    use minase::training::records::{Header, Reader, TeacherKind, Writer};
    use std::io::Cursor;
    let header = Header::new(
        playing.settings.rules,
        "0".repeat(40),
        [0; 32],
        TeacherKind::Mcts,
        u64::from(playing.settings.simulations),
        playing.settings.seed,
    )
    .unwrap();
    let mut replay = Game::from_position(playing.settings.rules, playing.start_position.clone());
    let expected_last = playing.game.position().clone();
    let completed = playing.finish().unwrap();
    let mut writer = Writer::new(Cursor::new(Vec::new()), header).unwrap();
    writer.write_game(&completed.record).unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    let mut reader = Reader::new(bytes.as_slice()).unwrap();
    let decoded = reader.read_game().unwrap().unwrap();
    assert!(reader.read_game().unwrap().is_none());
    assert_eq!(decoded.record(), &completed.record);
    assert_eq!(decoded.positions().first(), Some(replay.position()));
    for entry in decoded.record().entries() {
        if let Some(mv) = entry.played_move() {
            replay.play(mv).unwrap();
        }
    }
    assert_eq!(decoded.positions().last(), Some(replay.position()));
    assert_eq!(decoded.positions().last(), Some(&expected_last));
    completed
}

fn assert_terminal_entry(entry: &Entry) {
    assert_eq!(entry.played_move(), None);
    assert_eq!(entry.value(), Value::None);
    assert_eq!(entry.policy(), &Policy::None);
    assert_eq!(entry.visits(), Some(0));
}

#[test]
fn a_searched_move_can_end_in_a_mate_in_three_win_for_the_next_side() {
    // 白が遠方の歩兵を指すと、黒は飛車を捨てて3手で勝てる。
    // 白の探索した着手の直後に黒の勝ちを記録し、手数上限による引き分けより先に扱う。
    let start = position(
        Color::White,
        &[
            (sq(2, 2), Color::Black, PieceKind::King),
            (sq(3, 1), Color::Black, PieceKind::Rook),
            (sq(2, 5), Color::Black, PieceKind::Rook),
            (sq(0, 0), Color::White, PieceKind::King),
            (sq(0, 1), Color::White, PieceKind::Pawn),
            (sq(1, 0), Color::White, PieceKind::Pawn),
            (sq(11, 5), Color::White, PieceKind::Pawn),
        ],
    );
    let mut game = at_position(
        start,
        Settings {
            simulations: 4,
            resign_threshold: 0.0,
            ..settings(1)
        },
    );
    let mv = step(sq(11, 5), sq(11, 4));
    play_to_end(&mut game, &mut FavorMove(mv));
    assert!(game.game.result().is_none());
    let completed = round_trip(game);
    assert_eq!(completed.plies, 1);
    assert_eq!(completed.searches, 1);
    let record = completed.record;
    assert_eq!(
        record.outcome(),
        Outcome::MateInThree {
            winner: Color::Black
        }
    );
    assert_eq!(record.entries().len(), 2);
    assert_eq!(record.entries()[0].played_move(), Some(mv));
    assert_terminal_entry(&record.entries()[1]);
}

#[test]
fn two_royals_do_not_cut_off_a_game_after_a_searched_move() {
    let mut builder = minase_core::PositionBuilder::new(Color::White);
    for (square, color, kind) in [
        (sq(0, 0), Color::Black, PieceKind::King),
        (sq(11, 11), Color::White, PieceKind::King),
        (sq(11, 5), Color::White, PieceKind::Pawn),
    ] {
        builder
            .put(square, minase_core::PieceCode::new(color, kind).unwrap())
            .unwrap();
    }
    builder
        .put(
            sq(10, 10),
            minase_core::PieceCode::new_promoted(Color::White, PieceKind::CrownPrince).unwrap(),
        )
        .unwrap();
    let mut game = at_position(
        builder.finish().unwrap(),
        Settings {
            rules: Rules {
                exhaustion: ExhaustionRule::None,
                ..Rules::JCSA
            },
            simulations: 4,
            resign_threshold: 0.0,
            ..settings(1)
        },
    );
    let mv = step(sq(11, 5), sq(11, 4));
    play_to_end(&mut game, &mut FavorMove(mv));
    assert_eq!(game.game.ply_count(), 1);
    assert_eq!(game.mate_winner, None);
    assert_eq!(mate_in_three(&game.game).unwrap(), Verdict::TwoRoyals);
    let record = round_trip(game).record;
    assert_eq!(record.outcome(), Outcome::MaxPlyDraw);
    assert_eq!(record.entries()[0].played_move(), Some(mv));
    assert_terminal_entry(&record.entries()[1]);
}

#[test]
fn gumbel_noise_is_finite_at_both_uniform_endpoints() {
    // 設計書の中点による乱数では、最小・最大の入力も有限なGumbel乱数に写る。
    let minimum = gumbel_noise(0);
    let maximum = gumbel_noise(u64::MAX);
    assert!(minimum.is_finite() && minimum < 0.0);
    assert!(maximum.is_finite() && maximum > 30.0);
    assert!(minimum < gumbel_noise(1_u64 << 63));
    assert!(gumbel_noise(1_u64 << 63) < maximum);
}

fn small_tree(count: usize) -> Tree {
    let moves = Game::new(Rules::JCSA).legal_moves();
    let mut tree = Tree::new(&moves[..count], TREE_CAPACITY).unwrap();
    tree.evaluate(&[], &vec![0.0; count], 0.001).unwrap();
    tree
}

fn exact_winning_child(repetition: bool) -> Child<'static> {
    Child::Proven(Proof {
        outcome: ProofOutcome::Win,
        distance: 0,
        repetition,
    })
}

#[test]
fn approximate_repetition_loss_keeps_root_unproven_and_suppresses_resignation() {
    let mut tree = small_tree(2);
    let gumbel = Gumbel::new(vec![1.0, 0.0], 2, 1.0).unwrap();
    for _ in 0..2 {
        let selected = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        tree.create_child(
            &selected.path,
            Child::ApproximateRepetition(ProofOutcome::Win),
        )
        .unwrap();
    }
    assert_eq!(tree.root().state, NodeState::Expanded);
    assert!(tree.root().has_approximate_result());
    let action = gumbel.action(tree.root(), 1.0).unwrap();
    assert_eq!(action, 0);
    assert_eq!(tree.root().edges[action].q(), Some(0.0));
    assert_eq!(selected_value(tree.root(), action).unwrap(), 0.0);
    assert!(!should_resign(
        tree.root(),
        selected_value(tree.root(), action).unwrap(),
        10,
        0.01
    ));
}

#[test]
fn unvisited_final_action_is_chosen_only_for_exact_proven_losses_not_approximate_ones() {
    // 厳密な負け（詰み・厳密repetition:fourfold-draw）の訪問済み辺は除外され、未訪問辺が混合価値つきで選ばれる。
    for repetition in [false, true] {
        let mut tree = small_tree(3);
        let gumbel = Gumbel::new(vec![100.0, 10.0, 0.0], 2, 1.0).unwrap();
        for _ in 0..2 {
            let selected = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
            tree.create_child(&selected.path, exact_winning_child(repetition))
                .unwrap();
        }
        let root = tree.root();
        assert_eq!(root.state, NodeState::Expanded);
        assert_eq!(root.edges.iter().filter(|edge| edge.visits > 0).count(), 2);
        let action = gumbel.action(root, 1.0).unwrap();
        assert_eq!(action, 2);
        assert_eq!(root.edges[action].visits, 0);
        assert_eq!(root.edges[action].q(), None);
        let value = selected_value(root, action).unwrap();
        assert!((value - 0.001 / 3.0).abs() < 1e-8);
        assert!(!should_resign(root, value, 10, 0.0003));
        assert!(should_resign(root, value, 10, 0.0004));
    }

    // 反復近似による負けの訪問済み辺は除外されず、最多訪問の候補に残って選ばれる。
    let mut approx_tree = small_tree(3);
    let gumbel = Gumbel::new(vec![100.0, 10.0, 0.0], 2, 1.0).unwrap();
    for _ in 0..2 {
        let selected = approx_tree
            .select_leaf(SelectionRule::Gumbel(&gumbel))
            .unwrap();
        approx_tree
            .create_child(
                &selected.path,
                Child::ApproximateRepetition(ProofOutcome::Win),
            )
            .unwrap();
    }
    let root = approx_tree.root();
    assert_eq!(root.state, NodeState::Expanded);
    let action = gumbel.action(root, 1.0).unwrap();
    assert_eq!(action, 0);
    assert_eq!(root.edges[action].visits, 1);
    assert_eq!(selected_value(root, action).unwrap(), 0.0);
    assert!(!should_resign(root, 0.0, 10, 0.01));
}

#[test]
fn unresolved_root_with_unvisited_edges_resigns_only_without_repetition_cutoffs() {
    for (child, expected) in [
        (
            Child::Draw {
                value: 0.5,
                approximate: true,
            },
            false,
        ),
        (Child::ApproximateRepetition(ProofOutcome::Win), false),
        (Child::ApproximateRepetition(ProofOutcome::Loss), false),
        (exact_winning_child(false), true),
        (
            Child::Draw {
                value: 0.5,
                approximate: false,
            },
            true,
        ),
        (exact_winning_child(true), true),
    ] {
        let mut tree = small_tree(3);
        let gumbel = Gumbel::new(vec![100.0, 10.0, 0.0], 2, 1.0).unwrap();
        let first = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        let moves = Game::new(Rules::JCSA).legal_moves();
        tree.create_child(&first.path, Child::Pending(&moves[..2]))
            .unwrap();
        tree.evaluate(&first.path, &[0.0, 0.0], 0.999).unwrap();
        let second = tree.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap();
        tree.create_child(&second.path, child).unwrap();
        assert_eq!(tree.root().state, NodeState::Expanded);
        assert!(tree.root().edges.iter().any(|edge| edge.visits == 0));
        let selected = first.path[0];
        assert!(tree.root().edges[selected].q().unwrap() < 0.01);
        assert_eq!(
            should_resign(
                tree.root(),
                selected_value(tree.root(), selected).unwrap(),
                10,
                0.01
            ),
            expected
        );
    }

    // 未選択の展開済み兄弟の孫（2手目）に近似葉がある場合でも投了を抑止する。
    for outcome in [ProofOutcome::Win, ProofOutcome::Loss] {
        let mut root = root_with_visits(&[2, 1]);
        root.edges[0].value_sum = 0.002;
        root.edges[0].child = Some(Box::new(root_with_visits(&[])));
        let mut unselected_sibling = root_with_visits(&[1]);
        unselected_sibling.edges[0].child = Some(Box::new(Node {
            value: None,
            state: NodeState::ApproximateRepetition(outcome),
            ..root_with_visits(&[])
        }));
        root.edges[1].child = Some(Box::new(unselected_sibling));
        assert!(selected_value(&root, 0).unwrap() < 0.01);
        assert!(!should_resign(
            &root,
            selected_value(&root, 0).unwrap(),
            10,
            0.01
        ));
    }
}

struct FavorMove(Move);

impl Evaluator for FavorMove {
    fn evaluate(
        &mut self,
        queries: &[Query<'_>],
        logits: &mut Vec<f32>,
        values: &mut Vec<f32>,
    ) -> Result<(), NnError> {
        logits.clear();
        values.clear();
        for query in queries {
            logits.extend(
                query
                    .moves
                    .iter()
                    .map(|&mv| if mv == self.0 { 1000.0 } else { 0.0 }),
            );
            values.push(0.5);
        }
        Ok(())
    }
}

fn step(from: minase_core::Square, to: minase_core::Square) -> Move {
    Move {
        from,
        mid: None,
        to,
        promote: false,
    }
}

#[test]
fn selfplay_driver_keeps_repetition_draw_at_half_despite_nonzero_draw_option() {
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(3, 3), Color::Black, PieceKind::Rook),
            (sq(8, 8), Color::White, PieceKind::Rook),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    let line = [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ];
    let rules = Rules {
        exhaustion: ExhaustionRule::None,
        ..Rules::JCSA
    };
    let mut game = Game::from_position(rules, start);
    for &mv in &line[..3] {
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
    }
    for draw_value in [-1200, 1200] {
        let snapshot = SearchSnapshot::from_game(&game)
            .unwrap()
            .with_draw_value(draw_value)
            .unwrap();
        // 本番と同じSearch::newを通し、DrawValue::SelfPlayの配線を検査する。
        let mut search = Search::new(snapshot, &mut XorShift64::new(derive_seed(7, 1)), 1).unwrap();
        let Step::Evaluate(request) = search
            .driver
            .select_leaf(SelectionRule::Gumbel(&search.gumbel))
            .unwrap()
        else {
            panic!("the root needs evaluation");
        };
        let mut logits = Vec::new();
        let mut values = Vec::new();
        FavorMove(line[3])
            .evaluate(&[request.query()], &mut logits, &mut values)
            .unwrap();
        search
            .driver
            .evaluate(&request, &logits, values[0])
            .unwrap();
        assert!(matches!(
            search
                .driver
                .select_leaf(SelectionRule::Gumbel(&search.gumbel))
                .unwrap(),
            Step::BackedUp
        ));
        let root = search.driver.tree().root();
        let edge = root.edges.iter().find(|edge| edge.mv == line[3]).unwrap();
        assert_eq!(
            edge.child.as_ref().unwrap().state,
            NodeState::Draw {
                value: 0.5,
                approximate: true
            }
        );
        assert_eq!(edge.visits, 1);
        assert!(search.finished());
    }
}

#[test]
fn proven_root_stops_before_budget_and_terminal_move_has_an_unsearched_last_entry() {
    // 既知の王駒捕獲を持つ局面で、駆動部から着手・終局の記録までを通す。
    let capture = step(sq(4, 7), sq(4, 8));
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(4, 7), Color::Black, PieceKind::Rook),
            (sq(4, 8), Color::White, PieceKind::King),
        ],
    );
    let budget = 8;
    let mut game = at_position(
        start,
        Settings {
            rules: Rules {
                exhaustion: ExhaustionRule::None,
                ..Rules::JCSA
            },
            simulations: budget,
            resign_threshold: 0.0,
            ..settings(1)
        },
    );
    play_to_end(&mut game, &mut FavorMove(capture));
    let completed = round_trip(game);
    assert_eq!(
        completed.record.outcome(),
        Outcome::Game(GameResult::Win {
            winner: Color::Black,
            reason: WinReason::RoyalCapture
        })
    );
    let record = completed.record;
    assert_eq!(record.entries().len(), 2);
    assert_eq!(record.entries()[0].played_move(), Some(capture));
    assert_eq!(record.entries()[0].value(), Value::Mcts(65535));
    assert!((1..budget).contains(&record.entries()[0].visits().unwrap()));
    assert_terminal_entry(&record.entries()[1]);
}

// 第8条・第21条: 王手放置後の1手の勝ちは、探索の確定と着手後の打ち切りの双方に効く。

fn settings(max_ply: u32) -> Settings {
    Settings {
        rules: Rules::JCSA,
        seed: 7,
        start_position: StartPosition::Initial,
        simulations: 1,
        resign_threshold: 1.0,
        max_ply,
    }
}

fn root_with_visits(visits: &[u32]) -> Node {
    use minase::search::mcts::tree::Edge;
    let moves = Game::new(Rules::JCSA).legal_moves();
    let count = visits.len();
    Node {
        value: Some(0.5),
        state: NodeState::Expanded,
        value_uncertainty_sum: 0.0,
        edges: visits
            .iter()
            .enumerate()
            .map(|(i, &visits)| Edge {
                mv: moves[i],
                logit: 0.0,
                policy: 1.0 / count as f32,
                visits,
                virtual_loss: 0,
                value_sum: f64::from(visits) * 0.5,
                child: None,
            })
            .collect(),
    }
}

#[test]
fn explorative_actions_use_all_visits_at_29_and_final_selection_at_30() {
    let root = root_with_visits(&[0, 1, 3, 0]);
    let seed = derive_seed(7, 2);
    let mut rng = XorShift64::new(seed);
    let mut counts = [0; 4];
    for _ in 0..16384 {
        let actual = explorative_action(&root, 2, 29, &mut rng);
        counts[actual] += 1;
    }
    assert_eq!(counts[0], 0);
    assert_eq!(counts[3], 0);
    assert!((counts[1] as f64 / 16384.0 - 0.25).abs() < 0.02);
    let unvisited = root_with_visits(&[0, 0]);
    for (root, ply) in [(&root, 30), (&unvisited, 29)] {
        let mut rng = XorShift64::new(seed);
        assert_eq!(explorative_action(root, 1, ply, &mut rng), 1);
        assert_eq!(rng.next(), XorShift64::new(seed).next());
    }
}

#[test]
fn resignation_obeys_ply_threshold_and_approximation_boundaries() {
    let mut root = root_with_visits(&[0]);
    assert!(!should_resign(&root, 0.0, 9, 0.5));
    assert!(should_resign(&root, 0.0, 10, 0.5));
    assert!(!should_resign(&root, 0.5, 10, 0.5));
    assert!(should_resign(&root, 0.5, 10, 0.5000000001));
    assert!(!should_resign(&root, 0.0, 10, 0.0));
    root.edges[0].child = Some(Box::new(Node {
        state: NodeState::Draw {
            value: 0.5,
            approximate: true,
        },
        ..root_with_visits(&[])
    }));
    assert!(!should_resign(&root, 0.0, 10, 0.5));
}

#[test]
fn resignation_calibration_is_selected_by_game_number() {
    for (number, no_resign) in [
        (1, true),
        (2, false),
        (10, false),
        (11, true),
        (12, false),
        (20, false),
        (21, true),
    ] {
        let playing = PlayingGame::new(number, settings(12)).unwrap();
        assert_eq!(playing.no_resign, no_resign, "game {number}");
    }
}

#[test]
fn generated_resignation_does_not_record_a_played_move() {
    let mut playing = PlayingGame::new(2, settings(12)).unwrap();
    play_to_end(&mut playing, &mut UniformEvaluator);
    let completed = round_trip(playing);
    assert_eq!(completed.plies, 10);
    assert_eq!(completed.searches, 11);
    assert!(completed.calibration.is_none());
    assert_eq!(
        completed.record.outcome(),
        Outcome::Game(GameResult::Win {
            winner: Color::White,
            reason: WinReason::Resignation,
        })
    );
    let entries = completed.record.entries();
    assert_eq!(entries.len(), 11);
    assert!(
        entries[..10]
            .iter()
            .all(|entry| entry.played_move().is_some())
    );
    assert_eq!(entries[10].played_move(), None);
    assert_eq!(entries[10].value(), Value::Mcts(32768));
    assert!(matches!(entries[10].policy(), Policy::Candidates(_)));
    assert_eq!(entries[10].visits(), Some(1));
}

#[test]
fn only_exact_proofs_override_q_while_approximate_children_and_grandchildren_keep_edge_q() {
    for repetition in [false, true] {
        for (outcome, expected) in [(ProofOutcome::Loss, 1.0), (ProofOutcome::Win, 0.0)] {
            let mut root = root_with_visits(&[1]);
            root.edges[0].value_sum = 0.37;
            root.edges[0].child = Some(Box::new(Node {
                state: NodeState::Proven(Proof {
                    outcome,
                    distance: 0,
                    repetition,
                }),
                ..root_with_visits(&[])
            }));
            assert_eq!(selected_value(&root, 0).unwrap(), expected);
        }
    }

    for outcome in [ProofOutcome::Loss, ProofOutcome::Win] {
        let mut direct = root_with_visits(&[1]);
        direct.edges[0].value_sum = 0.37;
        direct.edges[0].child = Some(Box::new(Node {
            value: None,
            state: NodeState::ApproximateRepetition(outcome),
            ..root_with_visits(&[])
        }));
        assert_eq!(selected_value(&direct, 0).unwrap(), 0.37);

        // 近似の孫を持つ展開済みの子でもEdge::q()がそのまま教師値として保たれる。
        let mut expanded_child = root_with_visits(&[1]);
        expanded_child.edges[0].child = Some(Box::new(Node {
            value: None,
            state: NodeState::ApproximateRepetition(outcome),
            ..root_with_visits(&[])
        }));
        let mut root = root_with_visits(&[2]);
        root.edges[0].value_sum = 1.25;
        root.edges[0].child = Some(Box::new(expanded_child));
        assert_eq!(root.edges[0].q(), Some(0.625));
        assert_eq!(selected_value(&root, 0).unwrap(), 0.625);
        assert!(root.has_approximate_result());
    }
}

#[test]
fn selfplay_search_consumes_full_budget_even_with_direct_approximate_repetition_win() {
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(3, 3), Color::Black, PieceKind::Rook),
            (sq(8, 8), Color::White, PieceKind::Rook),
            (sq(3, 9), Color::White, PieceKind::Pawn),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    let line = [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ];
    let rules = Rules {
        exhaustion: ExhaustionRule::None,
        ..Rules::JCSA
    };
    let mut game = Game::from_position(rules, start);
    for &mv in &line[..3] {
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let budget = 8;
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    let mut search =
        Search::new(snapshot, &mut XorShift64::new(derive_seed(7, 1)), budget).unwrap();
    let mut evaluator = FavorMove(line[3]);
    let mut logits = Vec::new();
    let mut values = Vec::new();
    while !search.finished() {
        match search
            .driver
            .select_leaf(SelectionRule::Gumbel(&search.gumbel))
            .unwrap()
        {
            Step::Evaluate(request) => {
                evaluator
                    .evaluate(&[request.query()], &mut logits, &mut values)
                    .unwrap();
                search
                    .driver
                    .evaluate(&request, &logits, values[0])
                    .unwrap();
            }
            Step::BackedUp => {}
            _ => panic!("sequential Gumbel search must not collide or exhaust capacity"),
        }
    }
    let root = search.driver.tree().root();
    assert_eq!(root.state, NodeState::Expanded);
    let approx_edge = root.edges.iter().find(|edge| edge.mv == line[3]).unwrap();
    assert_eq!(
        approx_edge.child.as_ref().unwrap().state,
        NodeState::ApproximateRepetition(ProofOutcome::Loss)
    );
    assert!(approx_edge.visits >= 1);
    let total_visits: u32 = root.edges.iter().map(|edge| edge.visits).sum();
    assert_eq!(total_visits, budget);
    let decision = search
        .decision(&game, &mut XorShift64::new(derive_seed(7, 2)), 0.0)
        .unwrap();
    assert_eq!(decision.visits, budget);
}

#[test]
fn selected_values_reject_nonfinite_and_out_of_range_values() {
    for value in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        let mut root = root_with_visits(&[1]);
        root.edges[0].value_sum = value;
        assert!(matches!(
            selected_value(&root, 0),
            Err(Error::InvalidValue(_))
        ));
    }
}

#[test]
fn calibration_uses_each_sides_minimum_including_the_first_ten_positions() {
    let mut playing = PlayingGame::new(1, settings(12)).unwrap();
    // 両色とも最初の10局面から、それぞれの最小値を取る。
    for (side, value) in [
        (Color::Black, 0.75),
        (Color::White, 0.5),
        (Color::Black, 0.125),
        (Color::White, 0.75),
        (Color::Black, 0.5),
        (Color::White, 0.25),
    ] {
        playing.record_calibration_value(side, value);
    }
    assert_eq!(playing.min_values[Color::Black as usize], Some(0.125));
    assert_eq!(playing.min_values[Color::White as usize], Some(0.25));

    let mut ordinary = PlayingGame::new(2, settings(12)).unwrap();
    ordinary.record_calibration_value(Color::Black, 0.125);
    assert_eq!(ordinary.min_values, [None, None]);
}

#[test]
fn missing_side_in_calibration_is_a_typed_error() {
    let mut playing = PlayingGame::new(1, settings(1)).unwrap();
    play_to_end(&mut playing, &mut UniformEvaluator);
    assert!(matches!(
        playing.finish(),
        Err(Error::MissingCalibrationValue {
            game: 1,
            side: Color::White
        })
    ));
}

#[test]
fn decision_keeps_final_selection_value_and_policy_when_exploration_plays_another_move() {
    let mut game = Game::new(Rules::JCSA);
    for text in [
        "1i1h", "1d1e", "2i2h", "2d2e", "3i3h", "3d3e", "5i5h", "5d5e", "6i6h", "6d6e",
    ] {
        let mv = minase_core::notation::usi::parse(game.position(), text).unwrap();
        game.play(mv).unwrap();
    }
    assert_eq!(game.ply_count(), 10);
    let snapshot = SearchSnapshot::from_game(&game).unwrap();
    let first_two = &snapshot.root_moves()[..2];
    let destinations: Vec<_> = first_two
        .iter()
        .map(|&mv| {
            let mut child = game.clone();
            child.play(mv).unwrap();
            child.position().clone()
        })
        .collect();
    let high_move = first_two[0];
    let low_move = first_two[1];
    let mut search = Search::new(
        SearchSnapshot::from_game(&game).unwrap(),
        &mut XorShift64::new(derive_seed(7, 1)),
        2,
    )
    .unwrap();
    for simulation in 0..=2 {
        let Step::Evaluate(request) = search
            .driver
            .select_leaf(SelectionRule::Gumbel(&search.gumbel))
            .unwrap()
        else {
            panic!("evaluation expected")
        };
        let mut logits = vec![0.0; request.query().moves.len()];
        if simulation == 0 {
            logits.fill(-1000.0);
            logits[0] = 0.0;
            logits[1] = 48.0;
        }
        let value = if simulation == 0 {
            0.5
        } else if request.query().position == &destinations[0] {
            0.25
        } else {
            assert_eq!(request.query().position, &destinations[1]);
            0.75
        };
        search.driver.evaluate(&request, &logits, value).unwrap();
    }
    // Q=3/4と1/4を正規化すると1と0。最大訪問数1なので最大σは51。
    // 補完後のlogitは51対48。softmaxと最大剰余法で62,427対3,108となる。
    let completed = search
        .gumbel
        .completed_qvalues(search.driver.tree().root())
        .unwrap();
    let max = completed.into_iter().fold(f32::NEG_INFINITY, f32::max);
    assert!((max - 51.0).abs() < 1e-5);
    let mut expected_policy = vec![(high_move, 62_427), (low_move, 3_108)];
    let legal = records::sorted_legal_moves(&game).unwrap();
    expected_policy.sort_unstable_by_key(|&(mv, _)| legal.iter().position(|&m| m == mv).unwrap());
    let expected_policy = Policy::Candidates(expected_policy);
    let mut played = std::collections::HashSet::new();
    for seed in 1..32 {
        let decision = search
            .decision(&game, &mut XorShift64::new(derive_seed(seed, 2)), 0.5)
            .unwrap();
        played.insert(decision.mv);
        assert_eq!(decision.raw_value, 0.75, "seed {seed}");
        assert!(!decision.resign, "seed {seed}");
        assert_eq!(decision.value, Value::Mcts(49151));
        assert_eq!(decision.policy, expected_policy);
    }
    assert_eq!(played, [high_move, low_move].into_iter().collect());
}

#[test]
fn proven_loss_records_zero_and_mate_takes_precedence_over_the_ply_limit() {
    let rules = Rules {
        royal_capture_only: true,
        exhaustion: ExhaustionRule::None,
        ..Rules::JCSA
    };
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(0, 2), Color::White, PieceKind::Rook),
            (sq(1, 2), Color::White, PieceKind::Rook),
            (sq(11, 11), Color::White, PieceKind::King),
        ],
    );
    let budget = 32;
    let mut playing = at_position(
        start,
        Settings {
            rules,
            simulations: budget,
            ..settings(1)
        },
    );
    play_to_end(&mut playing, &mut UniformEvaluator);
    let completed = round_trip(playing);
    assert_eq!(
        completed.record.outcome(),
        Outcome::MateInThree {
            winner: Color::White
        }
    );
    assert_eq!(completed.record.entries()[0].value(), Value::Mcts(0));
    assert!(matches!(
        completed.record.entries()[0].policy(),
        Policy::Candidates(_)
    ));
    let entries = completed.record.entries();
    assert_eq!(entries.len(), 2);
    assert!(
        [sq(0, 1), sq(1, 0), sq(1, 1)]
            .into_iter()
            .any(|to| entries[0].played_move() == Some(step(sq(0, 0), to)))
    );
    assert!((1..budget).contains(&entries[0].visits().unwrap()));
    assert_terminal_entry(&entries[1]);
}

#[test]
fn decision_uses_exploration_at_29_and_gumbel_scale_one_at_30() {
    let mut game = Game::new(Rules::JCSA);
    let input: serde_json::Value = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/lishogi_import_cases.ndjson"
    ))
    .lines()
    .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
    .find(|game| game["id"] == "Lqyj1bLC")
    .unwrap();
    let moves: Vec<_> = input["moves"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .take(30)
        .collect();
    for text in &moves[..29] {
        game.play(minase_core::notation::usi::parse(game.position(), text).unwrap())
            .unwrap();
    }
    for ply in [29, 30] {
        if ply == 30 {
            game.play(minase_core::notation::usi::parse(game.position(), moves[29]).unwrap())
                .unwrap();
        }
        let game = &game;
        let snapshot = SearchSnapshot::from_game(game).unwrap();
        let moves = snapshot.root_moves().to_vec();
        let mut search = Search::new(snapshot, &mut XorShift64::new(derive_seed(7, 1)), 2).unwrap();
        let mut noise = vec![0.0; moves.len()];
        noise[0] = 1.0;
        search.gumbel = Gumbel::new(noise, 2, 1.0).unwrap();
        for simulation in 0..=2 {
            let Step::Evaluate(request) = search
                .driver
                .select_leaf(SelectionRule::Gumbel(&search.gumbel))
                .unwrap()
            else {
                panic!("evaluation expected")
            };
            let mut logits = vec![0.0; request.query().moves.len()];
            if simulation == 0 {
                logits.fill(-1000.0);
                logits[0] = 0.0;
                logits[1] = 0.75;
            }
            search.driver.evaluate(&request, &logits, 0.5).unwrap();
        }
        let mut rng = XorShift64::new(derive_seed(7, 2));
        let mut played_first = false;
        let mut played_second = false;
        for _ in 0..16 {
            let decision = search.decision(game, &mut rng, 0.0).unwrap();
            assert!(moves[..2].contains(&decision.mv));
            played_first |= decision.mv == moves[0];
            played_second |= decision.mv == moves[1];
        }
        assert!(played_first);
        assert_eq!(played_second, ply == 29);
    }
}

#[test]
fn exploration_rng_uses_the_game_seed_with_derivation_two() {
    // splitmix64(7+2)から派生した第2系列の最初のxorshift値は偶数。
    // 第0・第1系列では奇数。訪問1対1なら第2系列だけ先頭の手を指す。
    let mut playing = PlayingGame::new(
        2,
        Settings {
            simulations: 2,
            ..settings(1)
        },
    )
    .unwrap();
    let snapshot = SearchSnapshot::from_game(&playing.game).unwrap();
    let expected = snapshot.root_moves()[0];
    while let Some(request) = playing.advance().unwrap() {
        let query = request.query();
        let mut logits = vec![0.0; query.moves.len()];
        if query.position == playing.game.position() {
            logits[2..].fill(-1000.0);
        }
        playing.evaluate(&request, &logits, 0.5).unwrap();
    }
    let record = playing.finish().unwrap().record;
    assert_eq!(record.entries()[0].played_move(), Some(expected));
    assert_eq!(record.entries()[0].visits(), Some(2));
}
