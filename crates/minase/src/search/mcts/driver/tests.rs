mod lcb;

use super::*;
use crate::nn::test_util::UniformEvaluator;
use crate::search::mcts::gumbel::Gumbel;
use crate::search::mcts::puct::PuctConfig;
use crate::search::mcts::test_support::*;
use crate::search::{MATE, MATE_THRESHOLD, MAX_PLY, REPETITION_WIN, in_repetition_band};
use minase_core::test_util::{position, sq};
use minase_core::{Game, GameStatus, PieceKind, PositionBuilder, RepetitionRule, Rules, Square};

impl Driver {
    fn score_for_test(&self, scale: f32) -> Result<i32, Error> {
        self.tree().visit_ranking_for_test().score(scale)
    }
}

const WIN_IN_ONE: NodeState = NodeState::Proven(Proof {
    outcome: Outcome::Win,
    distance: 1,
    repetition: false,
});

// 第21条第1項・第5項の神託。補題を呼ばず、審判が受理した捕獲手の結果を調べる。
fn has_royal_capture(game: &Game) -> bool {
    game.legal_moves().into_iter().any(|mv| {
        game.clone().play(mv).unwrap()
            == win(game.position().side_to_move(), WinReason::RoyalCapture)
    })
}

// 黒王の合法手は3手で、(1, 1)へ進む手だけが白角に取られる（第8条）。
fn exposed_king_game() -> (Game, Move) {
    (
        Game::from_position(
            Rules {
                royal_capture_only: true,
                ..rules(RepetitionRule::FourfoldDraw)
            },
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(3, 3), Color::White, PieceKind::Bishop),
                    (sq(11, 11), Color::White, PieceKind::King),
                ],
            ),
        ),
        step(sq(0, 0), sq(1, 1)),
    )
}

fn advance(driver: &mut Driver, evaluator: &mut dyn crate::nn::Evaluator) -> Option<Vec<usize>> {
    match driver
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    {
        Step::Evaluate(request) => {
            let path = request.path.clone();
            evaluate(driver, evaluator, &request);
            Some(path)
        }
        Step::BackedUp => None,
        _ => panic!("sequential search has capacity and no pending requests"),
    }
}

fn evaluate_ongoing(driver: &mut Driver, oracle: &Game, evaluator: &mut dyn crate::nn::Evaluator) {
    let Step::Evaluate(request) = driver
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    else {
        panic!("expected a request for the ongoing position");
    };
    assert_eq!(request.query().position, oracle.position());
    evaluate(driver, evaluator, &request);
}

const DRAW_SCALE: f32 = 1000.0;
// 1/(1+e⁻¹) と 1/(1+e¹)。いずれも根の手番側から見た勝率。
const DRAW_FAVORED: f32 = 0.731_058_6;
const DRAW_UNFAVORED: f32 = 0.268_941_43;

fn draw_cases() -> [(i32, DrawValue, [f32; 2]); 4] {
    let game = DrawValue::Game {
        cp_per_logit: DRAW_SCALE,
    };
    [
        (1000, game, [DRAW_FAVORED, DRAW_UNFAVORED]),
        (-1000, game, [DRAW_UNFAVORED, DRAW_FAVORED]),
        (1000, DrawValue::SelfPlay, [0.5; 2]),
        (-1000, DrawValue::SelfPlay, [0.5; 2]),
    ]
}

fn assert_draw(state: NodeState, expected: f32, approximate: bool) {
    let NodeState::Draw {
        value,
        approximate: actual,
    } = state
    else {
        panic!("{state:?}")
    };
    assert_eq!(actual, approximate);
    assert!((value - expected).abs() < 1e-7, "{value} != {expected}");
}

// 指示書3: 根を必ず評価し、最後の王駒の捕獲は子の評価なしでMATE - 1となる。
#[test]
fn article_21_1_last_royal_capture_is_proven_without_evaluating_the_child() {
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
    input.root_moves = vec![mv];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    let mut evaluator = UniformEvaluator;
    advance(&mut driver, &mut evaluator);
    assert_eq!(driver.simulations(), 1);
    assert_eq!(advance(&mut driver, &mut evaluator), None);
    assert_eq!(driver.simulations(), 2);
    assert_eq!(driver.score_for_test(SCALE).unwrap(), MATE - 1);
    let tree = driver.tree();
    let ranking = tree.visit_ranking_for_test();
    assert_eq!(ranking.best_move(), Some(mv));
    assert_eq!(ranking.principal_variation(), [mv]);
    assert_eq!(driver.tree().node(&[0]).unwrap().value, None);
}

// 第20条・第21条第5項: 2枚の王駒を別々に取れるだけでは1手の勝ちにならない。
#[test]
fn article_21_5_royal_capture_in_one_requires_both_royals_in_a_single_lion_move() {
    use minase_core::PieceCode;
    use minase_core::test_util::position_from_codes;
    for (king, prince, expected) in [(sq(5, 6), sq(6, 6), true), (sq(4, 7), sq(6, 7), false)] {
        let game = Game::from_position(
            Rules {
                royal_capture_only: true,
                ..rules(RepetitionRule::FourfoldDraw)
            },
            position_from_codes(
                Color::White,
                &[
                    (
                        sq(0, 0),
                        PieceCode::new(Color::Black, PieceKind::King).unwrap(),
                    ),
                    (
                        sq(5, 5),
                        PieceCode::new(Color::Black, PieceKind::Lion).unwrap(),
                    ),
                    (king, PieceCode::new(Color::White, PieceKind::King).unwrap()),
                    (
                        prince,
                        PieceCode::new_promoted(Color::White, PieceKind::CrownPrince).unwrap(),
                    ),
                    (
                        sq(11, 6),
                        PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                    ),
                ],
            ),
        );
        let mv = step(sq(11, 6), sq(11, 5));
        let driver = check_ongoing(
            &game,
            mv,
            if expected {
                WIN_IN_ONE
            } else {
                NodeState::Expanded
            },
        );
        if expected {
            assert_eq!(driver.score_for_test(SCALE).unwrap(), -(MATE - 2));
        }
    }
}

#[test]
fn royal_capture_in_one_precedes_a_repetition_loss() {
    // 黒飛車は両局面で毎手白駒を攻撃するが、片方の局面だけ王に届く。
    let cycle = [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ];
    for (king, expected, score) in [
        (sq(3, 7), WIN_IN_ONE, -(MATE - 2)),
        (
            sq(11, 11),
            NodeState::ApproximateRepetition(Outcome::Loss),
            7409,
        ),
    ] {
        let mut game = Game::from_position(
            Rules {
                royal_capture_only: true,
                ..rules(RepetitionRule::FourfoldDraw)
            },
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(3, 3), Color::Black, PieceKind::Rook),
                    (sq(8, 8), Color::White, PieceKind::Rook),
                    (sq(3, 9), Color::White, PieceKind::Pawn),
                    (king, Color::White, PieceKind::King),
                ],
            ),
        );
        for &mv in &cycle[..3] {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let driver = check_ongoing(&game, cycle[3], expected);
        assert_eq!(
            driver.tree().root().has_approximate_result(),
            expected != WIN_IN_ONE
        );
        if expected == WIN_IN_ONE {
            assert!(matches!(driver.tree().root().state, NodeState::Proven(_)));
        } else {
            assert_eq!(driver.tree().root().state, NodeState::Expanded);
            assert!(!in_repetition_band(driver.score_for_test(SCALE).unwrap()));
        }
        assert_eq!(driver.score_for_test(SCALE).unwrap(), score);
    }
}

#[test]
fn royal_capture_in_one_at_the_depth_limit_still_requests_evaluation() {
    let (game, mv) = exposed_king_game();
    let mut next = game.clone();
    assert_eq!(next.play(mv), Ok(GameStatus::Ongoing));
    assert!(has_royal_capture(&next));
    let mut input = SearchSnapshot::from_game(&game).unwrap();
    input.root_moves = vec![mv];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    driver.tree.depth_limit = 1;
    advance(&mut driver, &mut UniformEvaluator);
    let Step::Evaluate(request) = driver
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    else {
        panic!("the depth-limit leaf must request evaluation even with a royal capture");
    };
    assert_eq!(request.path, [0]);
    assert_eq!(request.query().position, next.position());
    assert!(request.query().moves.is_empty());
    assert_eq!(
        driver.tree().node(&[0]).unwrap().state,
        NodeState::Pending { unexpanded: true }
    );
    evaluate(&mut driver, &mut UniformEvaluator, &request);
    let child = driver.tree().node(&[0]).unwrap();
    assert_eq!(child.state, NodeState::Unexpanded);
    assert_eq!(child.value, Some(0.5));
    assert!(child.edges.is_empty());
    assert_eq!(driver.tree().root().state, NodeState::Expanded);
}

#[test]
fn puct_never_revisits_the_only_move_allowing_royal_capture() {
    let (game, losing) = exposed_king_game();
    let legal = game.legal_moves();
    let capturable: Vec<_> = legal
        .iter()
        .copied()
        .filter(|&mv| {
            let mut next = game.clone();
            assert_eq!(next.play(mv), Ok(GameStatus::Ongoing));
            has_royal_capture(&next)
        })
        .collect();
    assert_eq!(legal.len(), 3);
    assert_eq!(capturable, [losing]);
    let mut driver = Driver::new(
        SearchSnapshot::from_game(&game).unwrap(),
        CAPACITY,
        DrawValue::SelfPlay,
    )
    .unwrap();
    let index = driver
        .tree()
        .root()
        .edges
        .iter()
        .position(|edge| edge.mv == losing)
        .unwrap();
    // 一様な方策・価値で全3辺を1回ずつ訪問する。
    for _ in 0..=legal.len() {
        advance(&mut driver, &mut UniformEvaluator);
    }
    assert_eq!(driver.tree().root().edges[index].visits, 1);
    for _ in 0..64 {
        advance(&mut driver, &mut UniformEvaluator);
        assert_eq!(
            driver.tree().root().edges[index].visits,
            1,
            "PUCT revisited the move allowing immediate royal capture"
        );
    }
    let edge = &driver.tree().root().edges[index];
    assert_eq!(edge.child.as_ref().unwrap().state, WIN_IN_ONE);
    assert_eq!(edge.child.as_ref().unwrap().value, None);
    assert_eq!(edge.q(), Some(0.0));
    let tree = driver.tree();
    let best = tree.visit_ranking_for_test().best_move().unwrap();
    assert!(legal.iter().any(|&mv| mv != losing && mv == best));
}

#[test]
fn puct_returns_a_move_when_every_move_allows_royal_capture() {
    let game = Game::from_position(
        Rules {
            royal_capture_only: true,
            ..rules(RepetitionRule::FourfoldDraw)
        },
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(0, 2), Color::White, PieceKind::Rook),
                (sq(1, 2), Color::White, PieceKind::Rook),
                (sq(11, 11), Color::White, PieceKind::King),
            ],
        ),
    );
    let legal = game.legal_moves();
    assert_eq!(legal.len(), 3);
    for &mv in &legal {
        let mut next = game.clone();
        assert_eq!(next.play(mv), Ok(GameStatus::Ongoing));
        assert!(has_royal_capture(&next));
    }
    let mut driver = Driver::new(
        SearchSnapshot::from_game(&game).unwrap(),
        CAPACITY,
        DrawValue::SelfPlay,
    )
    .unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    for _ in &legal {
        assert_eq!(advance(&mut driver, &mut UniformEvaluator), None);
    }
    assert_eq!(
        driver.tree().root().state,
        NodeState::Proven(Proof {
            outcome: Outcome::Loss,
            distance: 2,
            repetition: false,
        })
    );
    assert_eq!(driver.score_for_test(SCALE).unwrap(), -(MATE - 2));
    let tree = driver.tree();
    assert!(legal.contains(&tree.visit_ranking_for_test().best_move().unwrap()));
    for edge in &driver.tree().root().edges {
        assert_eq!(edge.visits, 1);
        assert_eq!(edge.child.as_ref().unwrap().state, WIN_IN_ONE);
        assert_eq!(edge.q(), Some(0.0));
    }
    // 根が確定した後も、選べる辺がないというエラーにはしない。
    assert_eq!(advance(&mut driver, &mut UniformEvaluator), None);
}

// repetition:fourfold-drawは直近の周回の一方だけが攻撃を続けた場合に、その側の負けとする。
// 2者のどちらが攻撃側でも、根を4か所へ回転しても、終端を推論へ送らない。
#[test]
fn fourfold_path_cycles_classify_both_attackers_and_draws_without_inference() {
    for attacks in [[true, false], [false, true], [false, false], [true, true]] {
        let (mut root, cycle) = rook_cycle(attacks[0], attacks[1]);
        for offset in 0..4 {
            let line: Vec<_> = (0..4).map(|i| cycle[(offset + i) % 4]).collect();
            let mut evaluator = ScriptedEvaluator::line(&root, &line);
            let mut driver = Driver::new(snapshot(&root), CAPACITY, DrawValue::SelfPlay).unwrap();
            let mut oracle = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
            for &mv in &line {
                evaluate_ongoing(&mut driver, &oracle, &mut evaluator);
                assert_eq!(oracle.play(mv), Ok(GameStatus::Ongoing));
            }
            assert_eq!(advance(&mut driver, &mut evaluator), None);
            let terminal = driver.tree().node(&path(&driver, &line)).unwrap();
            let expected = if attacks[0] == attacks[1] {
                NodeState::Draw {
                    value: 0.5,
                    approximate: true,
                }
            } else {
                let side_attacks = attacks[root.side_to_move().index()];
                NodeState::ApproximateRepetition(if side_attacks {
                    Outcome::Loss
                } else {
                    Outcome::Win
                })
            };
            assert_eq!(terminal.state, expected);
            assert_eq!(terminal.value, None);
            assert_eq!(driver.tree().root().state, NodeState::Expanded);
            assert_eq!(driver.simulations(), 5);
            root.make_move_unchecked(cycle[offset], Rules::JCSA.moves);
        }
    }
}

// 履歴部分もGame::playで作り、攻撃連続数を手作業で注入しない。
#[test]
fn fourfold_history_counts_cover_the_history_segment_and_current_move() {
    for attacks in [[true, false], [false, true], [false, false], [true, true]] {
        let (root, line) = rook_cycle(attacks[0], attacks[1]);
        for prefix in [2, 3] {
            let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
            for &mv in &line[..prefix] {
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
            }
            let mut driver = Driver::new(
                SearchSnapshot::from_game(&game).unwrap(),
                CAPACITY,
                DrawValue::SelfPlay,
            )
            .unwrap();
            let mut evaluator = ScriptedEvaluator::line(game.position(), &line[prefix..]);
            for &mv in &line[prefix..] {
                evaluate_ongoing(&mut driver, &game, &mut evaluator);
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
            }
            assert_eq!(advance(&mut driver, &mut evaluator), None);
            let terminal = driver.tree().node(&path(&driver, &line[prefix..])).unwrap();
            let expected = match attacks {
                [true, false] => NodeState::ApproximateRepetition(Outcome::Loss),
                [false, true] => NodeState::ApproximateRepetition(Outcome::Win),
                _ => NodeState::Draw {
                    value: 0.5,
                    approximate: true,
                },
            };
            assert_eq!(terminal.state, expected);
            assert_eq!(terminal.value, None);
            assert_eq!(driver.tree().root().state, NodeState::Expanded);
        }
    }
}

#[test]
fn fourfold_uses_the_nearest_occurrence_in_history() {
    let (root, cycle) = rook_cycle(true, false);
    let detour = [
        step(sq(3, 3), sq(4, 3)),
        cycle[1],
        step(sq(4, 3), sq(3, 3)),
        cycle[3],
    ];
    let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
    for &mv in detour.iter().chain(&cycle[..3]) {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let mut input = SearchSnapshot::from_game(&game).unwrap();
    input.root_moves = vec![cycle[3]];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    advance(&mut driver, &mut UniformEvaluator);
    assert_eq!(
        driver.tree().node(&[0]).unwrap().state,
        NodeState::ApproximateRepetition(Outcome::Loss)
    );
    assert_eq!(driver.tree().root().state, NodeState::Expanded);
    assert_eq!(driver.tree().root().edges[0].q(), Some(1.0));
    assert_eq!(driver.score_for_test(SCALE).unwrap(), 7409);
    assert!(!in_repetition_band(driver.score_for_test(SCALE).unwrap()));
}

// 根は対局管理層の候補を保ち、内部節点ではrepetition:forbid-anyの1回、repetition:forbid-fourthの3回を禁止の閾値にする。
#[test]
fn article_31_forbid_any_forbid_fourth_root_moves_exclude_the_forbidden_return() {
    for (rule, rounds) in [
        (RepetitionRule::ForbidAny, 0),
        (RepetitionRule::ForbidFourth, 2),
    ] {
        let (root, cycle) = rook_cycle(false, false);
        let mut game = Game::from_position(rules(rule), root);
        for _ in 0..rounds {
            for &mv in &cycle {
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
            }
        }
        for &mv in &cycle[..3] {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let input = SearchSnapshot::from_game(&game).unwrap();
        let mut expected = legal_moves(game.position());
        expected.retain(|&mv| mv != cycle[3]);
        assert_eq!(input.root_moves(), expected);
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let Step::Evaluate(request) = driver
            .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(request.query().moves, expected);
        evaluate(&mut driver, &mut UniformEvaluator, &request);
    }
}

// 過去の周回とは異なる迂回を通り、初出の子から既出局面へ戻る応手を調べる。
#[test]
fn article_31_forbid_any_forbid_fourth_child_moves_filter_exact_history_thresholds() {
    for (rule, threshold) in [
        (RepetitionRule::ForbidAny, 1),
        (RepetitionRule::ForbidFourth, 3),
    ] {
        for count in 1..=threshold {
            let (root, cycle) = rook_cycle(false, false);
            let mut game = Game::from_position(rules(rule), root);
            let old_cycle = [
                cycle[0],
                step(sq(8, 8), sq(8, 6)),
                cycle[2],
                step(sq(8, 6), sq(8, 8)),
            ];
            for _ in 1..count {
                for mv in old_cycle {
                    assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
                }
            }
            for &mv in &cycle[..2] {
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
            }
            let mut driver = Driver::new(
                SearchSnapshot::from_game(&game).unwrap(),
                CAPACITY,
                DrawValue::SelfPlay,
            )
            .unwrap();
            let mut evaluator = ScriptedEvaluator::line(game.position(), &cycle[2..]);
            advance(&mut driver, &mut evaluator);
            let Step::Evaluate(request) = driver
                .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(game.play(cycle[2]), Ok(GameStatus::Ongoing));
            assert_eq!(request.query().moves, game.legal_moves());
            assert_eq!(request.query().moves.contains(&cycle[3]), count < threshold);
            evaluate(&mut driver, &mut evaluator, &request);
        }
    }
}

// 根は履歴末尾と経路先頭の両方にあるが、repetition:forbid-fourthの合法な2回目は辺に残す。
#[test]
fn article_31_prohibition_counts_the_root_once_and_includes_the_child_path() {
    let (root, line) = rook_cycle(false, false);
    for rule in [RepetitionRule::ForbidAny, RepetitionRule::ForbidFourth] {
        let input =
            SearchSnapshot::from_game(&Game::from_position(rules(rule), root.clone())).unwrap();
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let mut evaluator = ScriptedEvaluator::line(&root, &line);
        for _ in 0..4 {
            advance(&mut driver, &mut evaluator);
        }
        let parent = driver.tree().node(&path(&driver, &line[..3])).unwrap();
        assert_eq!(
            parent.edges.iter().any(|edge| edge.mv == line[3]),
            rule == RepetitionRule::ForbidFourth
        );
        if rule == RepetitionRule::ForbidFourth {
            assert_eq!(advance(&mut driver, &mut evaluator), None);
            assert_eq!(
                driver.tree().node(&path(&driver, &line)).unwrap().state,
                NodeState::Draw {
                    value: 0.5,
                    approximate: true
                }
            );
        }
    }
}

fn promotion_game(codes: &str, kind: PieceKind, extra: &[(Square, Color, PieceKind)]) -> Game {
    let rules = codes.parse::<minase_core::Rules>().unwrap();
    let mut pieces = vec![
        (sq(0, 0), Color::Black, PieceKind::King),
        (sq(11, 11), Color::White, PieceKind::King),
        (sq(10, 6), Color::White, PieceKind::GoBetween),
        (sq(5, 7), Color::Black, kind),
    ];
    pieces.extend_from_slice(extra);
    Game::from_position(rules, position(Color::Black, &pieces))
}

fn promotion_line() -> [Move; 6] {
    [
        step(sq(5, 7), sq(5, 8)),
        step(sq(10, 6), sq(10, 5)),
        step(sq(5, 8), sq(5, 9)),
        step(sq(10, 5), sq(10, 6)),
        step(sq(5, 9), sq(5, 10)),
        step(sq(10, 6), sq(10, 5)),
    ]
}

fn expand_line(game: &Game, line: &[Move]) -> (Driver, Position) {
    let mut driver = Driver::new(
        SearchSnapshot::from_game(game).unwrap(),
        CAPACITY,
        DrawValue::SelfPlay,
    )
    .unwrap();
    let mut evaluator =
        ScriptedEvaluator::line_with_rules(game.position(), line, game.rules().moves);
    for ply in 0..=line.len() {
        let selected = advance(&mut driver, &mut evaluator).unwrap();
        assert_eq!(selected, path(&driver, &line[..ply]));
    }
    (driver, evaluator.seen.pop().unwrap())
}

fn assert_promotion_moves(moves: &[Move], mv: Move, unpromoted: bool, promoted: bool) {
    assert_eq!(moves.contains(&mv), unpromoted, "{mv:?}");
    let promotion = Move {
        promote: true,
        ..mv
    };
    assert_eq!(moves.contains(&promotion), promoted, "{promotion:?}");
}

fn assert_tree_and_root_promotion(
    game: &Game,
    line: &[Move],
    mv: Move,
    unpromoted: bool,
    promoted: bool,
) {
    let (driver, leaf_position) = expand_line(game, line);
    let mut replayed = game.clone();
    for &mv in line {
        assert_eq!(replayed.play(mv), Ok(GameStatus::Ongoing));
    }
    assert_eq!(&leaf_position, replayed.position());
    let expected = replayed.legal_moves();
    let node = driver.tree().node(&path(&driver, line)).unwrap();
    let moves: Vec<_> = node.edges.iter().map(|edge| edge.mv).collect();
    assert_eq!(moves, expected);
    assert_promotion_moves(&moves, mv, unpromoted, promoted);

    let mut root = Driver::new(
        SearchSnapshot::from_game(&replayed).unwrap(),
        CAPACITY,
        DrawValue::SelfPlay,
    )
    .unwrap();
    let Step::Evaluate(request) = root
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    else {
        panic!("the root requires evaluation")
    };
    assert_eq!(request.query().moves, expected);
}

// 第30条promotion:one-move-recovery: 回復には、不成を選んだ駒自身の追加の1回の移動が要る。
#[test]
fn article_30_one_move_recovery_tree_and_root_restore_promotion_after_the_piece_moves_once_more() {
    let game = promotion_game(
        "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none",
        PieceKind::FerociousLeopard,
        &[],
    );
    let line = promotion_line();
    assert_tree_and_root_promotion(&game, &line[..2], step(sq(5, 8), sq(5, 9)), true, false);
    assert_tree_and_root_promotion(&game, &line[..4], step(sq(5, 9), sq(5, 10)), true, true);
    let other_piece = [line[0], line[1], step(sq(0, 0), sq(0, 1)), line[3]];
    assert_tree_and_root_promotion(&game, &other_piece, step(sq(5, 8), sq(5, 9)), true, false);
}

// 第30条promotion:zone-with-entry-delay: 直後の自分の1手番が過ぎれば、別の駒を動かした場合も待機は満了する。
#[test]
fn article_30_zone_with_entry_delay_tree_and_root_block_quiet_promotion_for_one_own_turn() {
    let game = promotion_game(
        "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:none",
        PieceKind::FerociousLeopard,
        &[],
    );
    let line = promotion_line();
    assert_tree_and_root_promotion(&game, &line[..2], step(sq(5, 8), sq(5, 9)), true, false);
    assert_tree_and_root_promotion(&game, &line[..4], step(sq(5, 9), sq(5, 10)), true, true);
    let other_piece = [line[0], line[1], step(sq(0, 0), sq(0, 1)), line[3]];
    assert_tree_and_root_promotion(&game, &other_piece, step(sq(5, 8), sq(5, 9)), true, true);
}

// 第30条deferred-pawn-last-rank-only: 保留した歩兵は、併用する成り規則で成れる最奥段への着手だけが強制成りとなる。
#[test]
fn article_30_deferred_pawn_last_rank_only_tree_and_root_limit_a_deferred_pawn_to_forced_last_rank_promotion()
 {
    let line = promotion_line();
    // 第18条第2項aの捕獲でも、最奥段以外への成りはdeferred-pawn-last-rank-onlyが禁じる。
    let capture = promotion_game(
        "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
        PieceKind::Pawn,
        &[(sq(5, 9), Color::White, PieceKind::Pawn)],
    );
    assert_tree_and_root_promotion(&capture, &line[..2], step(sq(5, 8), sq(5, 9)), true, false);
    // deferred-pawn-last-rank-onlyでは、第19条第1項の非捕獲による成りの機会がない。
    let quiet = promotion_game(
        "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
        PieceKind::Pawn,
        &[],
    );
    assert_tree_and_root_promotion(&quiet, &line, step(sq(5, 10), sq(5, 11)), true, false);
    let last_rank_capture = promotion_game(
        "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
        PieceKind::Pawn,
        &[(sq(5, 11), Color::White, PieceKind::Lance)],
    );
    assert_tree_and_root_promotion(
        &last_rank_capture,
        &line,
        step(sq(5, 10), sq(5, 11)),
        false,
        true,
    );
    let zone_delay = promotion_game(
        "lion-counter:protected+promotion:zone-with-entry-delay+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
        PieceKind::Pawn,
        &[],
    );
    assert_tree_and_root_promotion(&zone_delay, &line, step(sq(5, 10), sq(5, 11)), false, true);
}

// 駆動部の契約: 同じ159面でも、辺は各対局の審判層に従う。
// 第18条第2項a・第5項と第30条deferred-pawn-last-rank-onlyにより、最奥段での捕獲は保留の有無で選択が異なる。
#[test]
fn article_30_deferred_pawn_last_rank_only_positions_differing_only_in_deferred_promotion_expand_to_their_own_legal_moves()
 {
    let mut game_x = promotion_game(
        "lion-counter:protected+promotion:standard+deferred-pawn-last-rank-only+repetition:fourfold-draw+exhaustion:none",
        PieceKind::Pawn,
        &[(sq(5, 11), Color::White, PieceKind::Lance)],
    );
    let mut game_y = Game::from_position(
        game_x.rules(),
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
                (sq(10, 5), Color::White, PieceKind::GoBetween),
                (sq(5, 8), Color::Black, PieceKind::Pawn),
                (sq(5, 11), Color::White, PieceKind::Lance),
            ],
        ),
    );
    let line = promotion_line();
    let (driver_x, leaf_x) = expand_line(&game_x, &line);
    let (driver_y, leaf_y) = expand_line(&game_y, &line[2..]);
    assert_ne!(leaf_x, leaf_y);
    assert!(leaf_x.promotion_deferred().contains(sq(5, 10)));
    assert!(leaf_y.promotion_deferred().is_empty());
    let mut input_x = vec![0; crate::nn::INPUT_SIZE];
    let mut input_y = vec![0; crate::nn::INPUT_SIZE];
    crate::nn::encode(&leaf_x, &mut input_x);
    crate::nn::encode(&leaf_y, &mut input_y);
    assert_eq!(input_x, input_y);

    for (game, driver, leaf, moves, unpromoted) in [
        (&mut game_x, &driver_x, &leaf_x, line.as_slice(), false),
        (&mut game_y, &driver_y, &leaf_y, &line[2..], true),
    ] {
        for &mv in moves {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        assert_eq!(leaf, game.position());
        let node = driver.tree().node(&path(driver, moves)).unwrap();
        let edges: Vec<_> = node.edges.iter().map(|edge| edge.mv).collect();
        assert_eq!(edges, game.legal_moves());
        assert_promotion_moves(&edges, step(sq(5, 10), sq(5, 11)), unpromoted, true);
    }
}

// [`Driver::reuse`]の契約: 第31条repetition:forbid-anyのキー列が同じでも、保留を含む局面の一致を要する。
#[test]
fn reuse_requires_the_same_deferred_promotion_state() {
    let rules =
        "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+exhaustion:none+royal-capture-only".parse::<minase_core::Rules>().unwrap();
    let without_deferred = position(
        Color::Black,
        &[
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(11, 11), Color::White, PieceKind::King),
            (sq(10, 5), Color::White, PieceKind::GoBetween),
            (sq(5, 8), Color::Black, PieceKind::Pawn),
        ],
    );
    let mut builder = PositionBuilder::new(Color::Black);
    for square in without_deferred.occupied() {
        builder
            .put(square, without_deferred.piece_at(square).unwrap())
            .unwrap();
    }
    builder.mark_promotion_deferred(sq(5, 8)).unwrap();
    let mut game_a = Game::from_position(rules, builder.finish().unwrap());
    let mut game_b = Game::from_position(rules, without_deferred);
    let mv = step(sq(5, 8), sq(5, 9));
    let (mut driver, _) = expand_line(&game_a, &[mv]);
    let root_b = SearchSnapshot::from_game(&game_b).unwrap();
    assert_eq!(driver.snapshot.history_keys(), root_b.history_keys());
    assert!(!driver.reuse(&root_b, DrawValue::SelfPlay).unwrap());
    assert_eq!(game_b.play(mv), Ok(GameStatus::Ongoing));
    let child_b = SearchSnapshot::from_game(&game_b).unwrap();
    assert!(!driver.reuse(&child_b, DrawValue::SelfPlay).unwrap());
    assert_eq!(game_a.play(mv), Ok(GameStatus::Ongoing));
    let child_a = SearchSnapshot::from_game(&game_a).unwrap();
    assert_eq!(child_a.history_keys(), child_b.history_keys());
    assert!(driver.reuse(&child_a, DrawValue::SelfPlay).unwrap());
}

// 第23条: 局面合法手がすべて反復で禁止される場合も、審判層の合法手なしで確定する。
#[test]
fn article_23_31_all_forbidden_replies_are_an_exact_stalemate_in_the_mate_band() {
    let mut pieces = vec![
        (sq(0, 0), Color::Black, PieceKind::GoBetween),
        (sq(11, 11), Color::Black, PieceKind::King),
        (sq(10, 10), Color::Black, PieceKind::Pawn),
        (sq(10, 11), Color::Black, PieceKind::Pawn),
        (sq(11, 10), Color::Black, PieceKind::Pawn),
        (sq(5, 5), Color::White, PieceKind::King),
    ];
    pieces.extend((2..=11).map(|rank| (sq(0, rank), Color::Black, PieceKind::Pawn)));
    let cycle = [
        step(sq(5, 5), sq(5, 4)),
        step(sq(0, 0), sq(0, 1)),
        step(sq(5, 4), sq(5, 5)),
        step(sq(0, 1), sq(0, 0)),
    ];
    for (rule, rounds) in [
        (RepetitionRule::ForbidAny, 0),
        (RepetitionRule::ForbidFourth, 2),
    ] {
        for royal_capture_only in [false, true] {
            let mut configured = rules(rule);
            configured.royal_capture_only = royal_capture_only;
            let mut game = Game::from_position(configured, position(Color::White, &pieces));
            for mv in cycle.into_iter().cycle().take(rounds * 4 + 2) {
                assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
            }
            check_transition(
                &game,
                cycle[2],
                GameStatus::Finished(GameResult::Win {
                    winner: Color::White,
                    reason: WinReason::Stalemate,
                }),
            );
        }
    }
}

#[test]
fn repetition_loss_at_the_root_uses_its_own_score_band_only_when_exact() {
    let (root, line) = rook_cycle(true, false);
    let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
    for mv in [line[0], line[1], line[2], line[3], line[0], line[1]] {
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let mut approximate_input = SearchSnapshot::from_game(&game).unwrap();
    approximate_input.root_moves = vec![line[2]];
    let mut approximate_driver =
        Driver::new(approximate_input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut approximate_driver, &mut UniformEvaluator);
    assert_eq!(
        advance(&mut approximate_driver, &mut UniformEvaluator),
        None
    );
    assert_eq!(
        approximate_driver.tree().node(&[0]).unwrap().state,
        NodeState::ApproximateRepetition(Outcome::Win)
    );
    assert_eq!(approximate_driver.tree().root().state, NodeState::Expanded);
    let approximate_score = approximate_driver.score_for_test(SCALE).unwrap();
    assert_eq!(approximate_score, -7409);
    assert!(!in_repetition_band(approximate_score));

    // 12手目で白が4回目の同一局面を作り、連続攻撃による白の反復負けが確定する。
    let (exact_root, exact_line) = rook_cycle(false, true);
    let mut exact_game = Game::from_position(rules(RepetitionRule::FourfoldDraw), exact_root);
    for mv in exact_line.into_iter().cycle().take(11) {
        assert_eq!(exact_game.play(mv), Ok(GameStatus::Ongoing));
    }
    let mut input = SearchSnapshot::from_game(&exact_game).unwrap();
    input.root_moves = vec![exact_line[3]];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    assert_eq!(advance(&mut driver, &mut UniformEvaluator), None);
    let score = driver.score_for_test(SCALE).unwrap();
    assert_eq!(score, -(REPETITION_WIN - 1));
    assert!(in_repetition_band(score));
    assert!(score.abs() < MATE_THRESHOLD);
}

#[test]
fn draws_use_root_perspective_and_selfplay_stays_neutral() {
    let (root, line) = rook_cycle(false, false);
    for prefix in [0, 1] {
        let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
        for &mv in &line[..prefix] {
            game.play(mv).unwrap();
        }
        for (cp, draw, expected) in draw_cases() {
            let input = SearchSnapshot::from_game(&game)
                .unwrap()
                .with_draw_value(cp)
                .unwrap();
            let mut evaluator = ScriptedEvaluator::line(game.position(), &line[prefix..]);
            let mut driver = Driver::new(input, CAPACITY, draw).unwrap();
            for _ in prefix..=4 {
                advance(&mut driver, &mut evaluator);
            }
            let state = driver
                .tree()
                .node(&path(&driver, &line[prefix..]))
                .unwrap()
                .state;
            assert_draw(state, expected[prefix], true);
        }
    }
    // repetition:forbid-fourthの合法な2回目の再現にも、対局用の引き分け値を適用する。
    let input = SearchSnapshot::from_game(&Game::from_position(
        rules(RepetitionRule::ForbidFourth),
        root.clone(),
    ))
    .unwrap()
    .with_draw_value(1000)
    .unwrap();
    let mut driver = Driver::new(
        input,
        CAPACITY,
        DrawValue::Game {
            cp_per_logit: DRAW_SCALE,
        },
    )
    .unwrap();
    let mut evaluator = ScriptedEvaluator::line(&root, &line);
    for _ in 0..5 {
        advance(&mut driver, &mut evaluator);
    }
    assert_draw(
        driver.tree().node(&path(&driver, &line)).unwrap().state,
        DRAW_FAVORED,
        true,
    );
}

#[test]
fn depth_limit_is_a_network_leaf_and_score_bands_include_max_ply() {
    let mut input = initial();
    input.root_moves.truncate(1);
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    assert_eq!(driver.tree.depth_limit, MAX_PLY);
    driver.tree.depth_limit = 2;
    advance(&mut driver, &mut UniformEvaluator);
    advance(&mut driver, &mut UniformEvaluator);
    let Step::Evaluate(request) = driver
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    else {
        panic!()
    };
    assert_eq!(request.path.len(), 2);
    assert!(request.query().moves.is_empty());
    evaluate(&mut driver, &mut UniformEvaluator, &request);
    let leaf = driver.tree.node(&request.path).unwrap();
    assert_eq!(leaf.state, NodeState::Unexpanded);
    assert!(leaf.edges.is_empty());
    for repetition in [false, true] {
        for outcome in [Outcome::Win, Outcome::Loss] {
            let score = Proof {
                outcome,
                distance: MAX_PLY,
                repetition,
            }
            .score();
            assert_eq!(in_repetition_band(score), repetition);
            assert_eq!(score.abs() >= MATE_THRESHOLD, !repetition);
        }
    }
}

#[test]
fn reuse_rejects_ambiguous_keys_even_when_only_one_edge_has_a_child() {
    for children in 1..=2 {
        let mut game = ambiguous_lion_game();
        let moves = ["8h9i8h", "4h5i4h"]
            .map(|text| minase_core::notation::usi::parse(game.position(), text).unwrap());
        let mut input = SearchSnapshot::from_game(&game).unwrap();
        assert!(moves.iter().all(|mv| input.root_moves().contains(mv)));
        input.root_moves = moves.to_vec();
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        advance(&mut driver, &mut UniformEvaluator);
        let config = PuctConfig::default();
        let requests: Vec<_> = (0..children)
            .map(|_| {
                let Step::Evaluate(request) =
                    driver.select_leaf(SelectionRule::Puct(&config)).unwrap()
                else {
                    panic!("each distinct move must have its own child");
                };
                request
            })
            .collect();
        for request in requests {
            evaluate(&mut driver, &mut UniformEvaluator, &request);
        }
        assert_eq!(
            driver
                .tree()
                .root()
                .edges
                .iter()
                .filter(|edge| edge.child.is_some())
                .count(),
            children
        );
        game.play(moves[1]).unwrap();
        let next = SearchSnapshot::from_game(&game).unwrap();
        for mv in moves {
            let mut position = driver.snapshot.position().clone();
            position.make_move_unchecked(mv, next.rules());
            assert_eq!(
                repetition_key(RepetitionRule::FourfoldDraw, &position),
                *next.history_keys().last().unwrap()
            );
        }
        assert!(!driver.reuse(&next, DrawValue::SelfPlay).unwrap());
    }
}

#[test]
fn reroot_preserves_repetition_judgments_against_fresh_history() {
    for attacks in [[false, false], [true, false], [false, true]] {
        let (root, line) = rook_cycle(attacks[0], attacks[1]);
        let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root.clone());
        let mut driver = Driver::new(
            SearchSnapshot::from_game(&game).unwrap(),
            CAPACITY,
            DrawValue::SelfPlay,
        )
        .unwrap();
        let mut evaluator = ScriptedEvaluator::line(&root, &line);
        for _ in 0..5 {
            advance(&mut driver, &mut evaluator);
        }
        let before = driver.tree().node(&path(&driver, &line)).unwrap().state;
        game.play(line[0]).unwrap();
        let input = SearchSnapshot::from_game(&game).unwrap();
        assert!(driver.reuse(&input, DrawValue::SelfPlay).unwrap());
        assert_eq!(driver.simulations(), 0);
        assert_eq!(
            driver
                .tree()
                .node(&path(&driver, &line[1..]))
                .unwrap()
                .state,
            before
        );
        let mut fresh = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let mut evaluator = ScriptedEvaluator::line(game.position(), &line[1..]);
        for _ in 0..4 {
            advance(&mut fresh, &mut evaluator);
        }
        assert_eq!(
            fresh.tree().node(&path(&fresh, &line[1..])).unwrap().state,
            before
        );
    }
}

#[test]
fn gumbel_driver_completes_32_simulations_and_targets_all_legal_moves() {
    let input = initial().with_draw_value(1200).unwrap();
    let moves = input.root_moves().to_vec();
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    let gumbel = Gumbel::new(vec![0.0; moves.len()], 32, 1.0).unwrap();
    for _ in 0..32 {
        match driver.select_leaf(SelectionRule::Gumbel(&gumbel)).unwrap() {
            Step::Evaluate(request) => evaluate(&mut driver, &mut UniformEvaluator, &request),
            Step::BackedUp => {}
            _ => panic!("Gumbel is sequential and has sufficient capacity"),
        }
    }
    assert_eq!(driver.simulations(), 33);
    let root = driver.tree().root();
    let target = gumbel.policy_target(root).unwrap();
    assert_eq!(target.len(), moves.len());
    assert!(target.iter().all(|p| *p > 0.0));
    assert!((target.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    assert!(matches!(
        driver.select_leaf(SelectionRule::Gumbel(&gumbel)),
        Err(Error::Tree(TreeError::BudgetExhausted))
    ));
}

#[test]
fn driver_applies_distinct_rows_from_a_shared_inference_batch() {
    struct PositionPolicy([Position; 3]);
    impl crate::nn::Evaluator for PositionPolicy {
        fn evaluate(
            &mut self,
            queries: &[Query<'_>],
            logits: &mut Vec<f32>,
            values: &mut Vec<f32>,
        ) -> Result<(), crate::nn::NnError> {
            for query in queries {
                let row = self
                    .0
                    .iter()
                    .position(|position| position == query.position)
                    .unwrap();
                logits.extend(
                    (0..query.moves.len()).map(|index| if index == row { 1.0 } else { 0.0 }),
                );
                values.push([0.25, 0.5, 0.75][row]);
            }
            Ok(())
        }
    }
    let positions = [
        Position::initial(),
        rook_cycle(true, false).0,
        rook_cycle(false, true).0,
    ];
    let mut drivers = positions
        .iter()
        .enumerate()
        .map(|(index, position)| {
            let mut input = snapshot(position);
            input.root_moves.truncate(index + 2);
            Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap()
        })
        .collect::<Vec<_>>();
    let config = PuctConfig::default();
    let requests: Vec<_> = drivers
        .iter_mut()
        .map(|driver| {
            let Step::Evaluate(request) = driver.select_leaf(SelectionRule::Puct(&config)).unwrap()
            else {
                panic!()
            };
            request
        })
        .collect();
    let queries: Vec<_> = requests.iter().map(EvaluationRequest::query).collect();
    let mut logits = Vec::new();
    let mut values = Vec::new();
    crate::nn::Evaluator::evaluate(
        &mut PositionPolicy(positions),
        &queries,
        &mut logits,
        &mut values,
    )
    .unwrap();
    let mut offset = 0;
    for (index, ((driver, request), value)) in
        drivers.iter_mut().zip(&requests).zip(values).enumerate()
    {
        let end = offset + request.query().moves.len();
        driver
            .evaluate(request, &logits[offset..end], value)
            .unwrap();
        assert_eq!(driver.simulations(), 1);
        assert_eq!(driver.tree().root().value, Some([0.25, 0.5, 0.75][index]));
        assert_eq!(
            driver.tree().visit_ranking_for_test().best_move(),
            Some(request.query().moves[index])
        );
        offset = end;
    }
    assert_eq!(offset, logits.len());
}

#[test]
fn score_uses_best_q_root_value_and_probability_clamps() {
    for (value, expected) in [
        (0.0, -6907),
        (0.2, -1386),
        (0.5, 0),
        (0.8, 1386),
        (1.0, 6907),
    ] {
        let mut input = initial();
        input.root_moves.truncate(1);
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let config = PuctConfig::default();
        let Step::Evaluate(root) = driver.select_leaf(SelectionRule::Puct(&config)).unwrap() else {
            panic!()
        };
        driver.evaluate(&root, &[0.0], value).unwrap();
        assert_eq!(driver.score_for_test(1000.0).unwrap(), expected);
    }

    let mut input = initial();
    input.root_moves.truncate(2);
    let child_position = |mv| {
        let mut position = input.position().clone();
        position.make_move_unchecked(mv, input.rules());
        position
    };
    let first_position = child_position(input.root_moves[0]);
    let second_position = child_position(input.root_moves[1]);
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    let config = PuctConfig::default();
    let rule = SelectionRule::Puct(&config);
    let Step::Evaluate(root) = driver.select_leaf(rule).unwrap() else {
        panic!("expected a root evaluation");
    };
    driver.evaluate(&root, &[0.0, 0.0], 0.2).unwrap();
    let Step::Evaluate(first) = driver.select_leaf(rule).unwrap() else {
        panic!("expected a child evaluation");
    };
    let Step::Evaluate(second) = driver.select_leaf(rule).unwrap() else {
        panic!("expected a sibling evaluation while the first child is pending");
    };
    let requests = if first.query().position == &first_position {
        [first, second]
    } else {
        [second, first]
    };
    for ((position, value), child) in [(first_position, 0.5), (second_position, 0.25)]
        .into_iter()
        .zip(requests)
    {
        let query = child.query();
        assert_eq!(query.position, &position);
        driver
            .evaluate(&child, &vec![0.0; query.moves.len()], value)
            .unwrap();
    }
    // 同訪問数ならQの高い第2辺が最善で、勝率0.75は round(1000 ln 3) に対応する。
    assert_eq!(driver.tree().root().edges[0].q(), Some(0.5));
    assert_eq!(driver.tree().root().edges[1].q(), Some(0.75));
    assert_eq!(driver.score_for_test(1000.0).unwrap(), 1099);
}

#[test]
fn score_switches_from_root_value_to_q_after_evaluating_its_only_child() {
    let mut input = initial();
    input.root_moves.truncate(1);
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    let config = PuctConfig::default();
    let rule = SelectionRule::Puct(&config);
    let Step::Evaluate(root) = driver.select_leaf(rule).unwrap() else {
        panic!("expected a root evaluation");
    };
    driver.evaluate(&root, &[0.0], 0.2).unwrap();
    assert_eq!(driver.score_for_test(1000.0).unwrap(), -1386);

    let Step::Evaluate(child) = driver.select_leaf(rule).unwrap() else {
        panic!("expected a child evaluation");
    };
    driver
        .evaluate(&child, &vec![0.0; child.query().moves.len()], 0.25)
        .unwrap();
    // 子の勝率0.25は根から見た勝率0.75なので、round(1000 ln 3)に変換される。
    assert_eq!(driver.score_for_test(1000.0).unwrap(), 1099);
}

// 第23条: 反復禁止を適用する前から合法手がなければ、詰みの印を付ける。
#[test]
fn article_23_no_legal_moves_lose_before_repetition_filtering() {
    let root = position(
        Color::White,
        &[
            (sq(0, 11), Color::Black, PieceKind::King),
            (sq(1, 11), Color::Black, PieceKind::Pawn),
            (sq(0, 10), Color::Black, PieceKind::Lance),
            (sq(1, 10), Color::Black, PieceKind::Lance),
            (sq(10, 0), Color::White, PieceKind::King),
        ],
    );
    let mv = step(sq(10, 0), sq(10, 1));
    let mut input =
        SearchSnapshot::from_game(&Game::from_position(rules(RepetitionRule::ForbidAny), root))
            .unwrap();
    input.root_moves = vec![mv];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    assert_eq!(advance(&mut driver, &mut UniformEvaluator), None);
    assert_eq!(
        driver.tree().node(&[0]).unwrap().state,
        proven(Outcome::Loss, false)
    );
    assert_eq!(driver.score_for_test(SCALE).unwrap(), MATE - 1);
}

// 駆動部の依頼は取消し後に再選択でき、誤った推論結果では回数を増やさない。
#[test]
fn invalid_evaluation_and_cancel_leave_simulations_and_virtual_losses_consistent() {
    let mut input = initial();
    input.root_moves.truncate(1);
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    let config = PuctConfig::default();
    let rule = SelectionRule::Puct(&config);
    let Step::Evaluate(root) = driver.select_leaf(rule).unwrap() else {
        panic!()
    };
    assert!(matches!(driver.select_leaf(rule), Ok(Step::Collision)));
    assert!(matches!(
        driver.evaluate(&root, &[], 0.5),
        Err(Error::Tree(TreeError::InvalidEvaluation))
    ));
    assert_eq!(driver.simulations(), 0);
    driver.cancel(&root).unwrap();
    assert!(matches!(
        driver.evaluate(&root, &[0.0], 0.5),
        Err(Error::Tree(TreeError::InvalidSelection))
    ));
    advance(&mut driver, &mut UniformEvaluator);
    let Step::Evaluate(child) = driver.select_leaf(rule).unwrap() else {
        panic!()
    };
    assert!(matches!(driver.select_leaf(rule), Ok(Step::Collision)));
    driver.cancel(&child).unwrap();
    assert_eq!(driver.simulations(), 1);
    assert_eq!(driver.tree().root().edges[0].virtual_loss, 0);
    assert!(driver.tree().root().edges[0].child.is_none());
    advance(&mut driver, &mut UniformEvaluator);
    assert_eq!(driver.simulations(), 2);
}

#[test]
fn reroot_preserves_forbid_any_forbid_fourth_prohibitions_when_path_becomes_history() {
    for rule in [RepetitionRule::ForbidAny, RepetitionRule::ForbidFourth] {
        let (root, line) = rook_cycle(false, false);
        let mut game = Game::from_position(rules(rule), root.clone());
        let mut driver = Driver::new(
            SearchSnapshot::from_game(&game).unwrap(),
            CAPACITY,
            DrawValue::SelfPlay,
        )
        .unwrap();
        let mut evaluator = ScriptedEvaluator::line(&root, &line);
        for _ in 0..4 {
            advance(&mut driver, &mut evaluator);
        }
        let before: Vec<_> = driver
            .tree()
            .node(&path(&driver, &line[..3]))
            .unwrap()
            .edges
            .iter()
            .map(|edge| edge.mv)
            .collect();
        assert_eq!(
            before.contains(&line[3]),
            rule == RepetitionRule::ForbidFourth
        );
        game.play(line[0]).unwrap();
        let input = SearchSnapshot::from_game(&game).unwrap();
        assert!(driver.reuse(&input, DrawValue::SelfPlay).unwrap());
        let after: Vec<_> = driver
            .tree()
            .node(&path(&driver, &line[1..3]))
            .unwrap()
            .edges
            .iter()
            .map(|edge| edge.mv)
            .collect();
        assert_eq!(before, after);
        let mut fresh = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let mut evaluator = ScriptedEvaluator::line(game.position(), &line[1..]);
        for _ in 0..3 {
            advance(&mut fresh, &mut evaluator);
        }
        let expected: Vec<_> = fresh
            .tree()
            .node(&path(&fresh, &line[1..3]))
            .unwrap()
            .edges
            .iter()
            .map(|edge| edge.mv)
            .collect();
        assert_eq!(after, expected);
    }
}

// 正確な終局裁定をGameと照合する。継続時の探索独自の終点は固定例で別途指定する。
fn check_transition(game: &Game, mv: Move, expected: GameStatus) -> Driver {
    let depth_limit = matches!(expected, GameStatus::Finished(_)).then_some(1);
    check_leaf(game, mv, expected, None, depth_limit)
}

fn exact_proof(outcome: Outcome, repetition: bool) -> NodeState {
    NodeState::Proven(Proof {
        outcome,
        distance: 0,
        repetition,
    })
}

fn check_ongoing(game: &Game, mv: Move, expected_leaf: NodeState) -> Driver {
    check_leaf(game, mv, GameStatus::Ongoing, Some(expected_leaf), None)
}

fn check_leaf(
    game: &Game,
    mv: Move,
    expected: GameStatus,
    expected_leaf: Option<NodeState>,
    depth_limit: Option<u32>,
) -> Driver {
    let before = game.clone();
    let mut oracle = game.clone();
    assert_eq!(oracle.play(mv), Ok(expected), "fixture move: {mv:?}");
    let mut input = SearchSnapshot::from_game(game).unwrap();
    input.root_moves = vec![mv];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    if let Some(depth_limit) = depth_limit {
        driver.tree.depth_limit = depth_limit;
    }
    advance(&mut driver, &mut UniformEvaluator);
    let config = PuctConfig::default();
    let evaluated = match driver.select_leaf(SelectionRule::Puct(&config)).unwrap() {
        Step::Evaluate(request) => {
            assert_eq!(request.query().position, oracle.position());
            assert_eq!(request.query().moves, oracle.legal_moves());
            evaluate(&mut driver, &mut UniformEvaluator, &request);
            true
        }
        Step::BackedUp => false,
        _ => panic!("expected evaluation or backup for {mv:?}"),
    };
    let child = driver.tree().node(&[0]).unwrap();
    match expected {
        GameStatus::Finished(result) => {
            assert!(
                !evaluated,
                "a terminal child must not request inference: {result:?}"
            );
            assert_eq!(child.value, None);
            assert!(child.edges.is_empty());
            assert!(!child.has_approximate_result());
            match result {
                GameResult::Win { winner, reason } => {
                    let outcome = if winner == oracle.position().side_to_move() {
                        Outcome::Win
                    } else {
                        Outcome::Loss
                    };
                    assert_eq!(
                        child.state,
                        exact_proof(outcome, reason == WinReason::Repetition)
                    );
                    assert_eq!(
                        driver.tree().root().edges[0].q(),
                        Some(if winner == game.position().side_to_move() {
                            1.0
                        } else {
                            0.0
                        })
                    );
                    let NodeState::Proven(parent) = driver.tree().root().state else {
                        panic!()
                    };
                    assert_eq!(parent.distance, 1);
                    assert_eq!(parent.repetition, reason == WinReason::Repetition);
                    assert_eq!(
                        parent.outcome,
                        if outcome == Outcome::Win {
                            Outcome::Loss
                        } else {
                            Outcome::Win
                        }
                    );
                }
                GameResult::Draw { .. } => {
                    assert_eq!(
                        child.state,
                        NodeState::Draw {
                            value: 0.5,
                            approximate: false
                        }
                    );
                    assert_eq!(driver.tree().root().edges[0].q(), Some(0.5));
                }
            }
        }
        GameStatus::Ongoing => {
            let captures_royal = has_royal_capture(&oracle);
            assert_eq!(child.state == WIN_IN_ONE, captures_royal);
            if let Some(expected) = expected_leaf {
                assert_eq!(child.state, expected);
            }
            if evaluated {
                assert_eq!(child.state, NodeState::Expanded);
            } else {
                assert_eq!(child.value, None);
                assert!(child.edges.is_empty());
                // 固定シード対局では審判が規定する終局と王駒捕獲だけを照合する。
                assert!(captures_royal || child.has_approximate_result());
            }
        }
    }
    assert!(before.same_state(game));
    assert!(before.same_state(driver.snapshot.game().unwrap()));
    driver
}

fn win(winner: Color, reason: WinReason) -> GameStatus {
    GameStatus::Finished(GameResult::Win { winner, reason })
}

fn draw(reason: minase_core::DrawReason) -> GameStatus {
    GameStatus::Finished(GameResult::Draw { reason })
}

// 監査の3例。royal-capture-onlyは詰みだけを止め、exhaustion:noneは駒枯れだけを止める。
#[test]
fn article_32_royal_capture_only_no_exhaustion_alter_only_their_own_endgame_adjudication() {
    use minase_core::{DrawReason, ExhaustionRule};
    let cases = [
        (
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(11, 11), Color::White, PieceKind::King),
                    (sq(4, 4), Color::Black, PieceKind::Rook),
                    (sq(4, 5), Color::White, PieceKind::Pawn),
                ],
            ),
            step(sq(4, 4), sq(4, 5)),
            win(Color::Black, WinReason::PieceExhaustion),
        ),
        (
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(11, 11), Color::White, PieceKind::King),
                    (sq(0, 1), Color::White, PieceKind::Pawn),
                ],
            ),
            step(sq(0, 0), sq(0, 1)),
            draw(DrawReason::PieceExhaustion),
        ),
        (
            position(
                Color::Black,
                &[
                    (sq(2, 2), Color::Black, PieceKind::King),
                    (sq(0, 0), Color::White, PieceKind::King),
                    (sq(1, 2), Color::Black, PieceKind::FreeKing),
                    (sq(11, 5), Color::White, PieceKind::Pawn),
                ],
            ),
            step(sq(1, 2), sq(1, 1)),
            win(Color::Black, WinReason::Mate),
        ),
    ];
    for (position, mv, result) in cases {
        for royal_capture_only in [false, true] {
            for exhaustion in [ExhaustionRule::Standard, ExhaustionRule::None] {
                let configured = Rules {
                    royal_capture_only,
                    exhaustion,
                    ..Rules::JCSA
                };
                let expected = if (result == win(Color::Black, WinReason::Mate)
                    && royal_capture_only)
                    || (result != win(Color::Black, WinReason::Mate)
                        && exhaustion == ExhaustionRule::None)
                {
                    GameStatus::Ongoing
                } else {
                    result
                };
                let game = Game::from_position(configured, position.clone());
                if expected == GameStatus::Ongoing {
                    check_ongoing(&game, mv, NodeState::Expanded);
                } else {
                    check_transition(&game, mv, expected);
                }
            }
        }
    }
}

#[test]
fn article_21_1_5_royal_capture_handles_the_prince_and_both_steps_of_a_lion_move() {
    use minase_core::PieceCode;
    use minase_core::test_util::position_from_codes;
    let position = position_from_codes(
        Color::Black,
        &[
            (
                sq(0, 0),
                PieceCode::new(Color::Black, PieceKind::King).unwrap(),
            ),
            (
                sq(5, 5),
                PieceCode::new(Color::Black, PieceKind::Lion).unwrap(),
            ),
            (
                sq(5, 6),
                PieceCode::new(Color::White, PieceKind::King).unwrap(),
            ),
            (
                sq(6, 6),
                PieceCode::new_promoted(Color::White, PieceKind::CrownPrince).unwrap(),
            ),
        ],
    );
    let game = Game::from_position(Rules::JCSA, position);
    for to in [sq(5, 6), sq(6, 6)] {
        check_ongoing(&game, step(sq(5, 5), to), NodeState::Expanded);
    }
    // 王駒捕獲と駒枯れがともに成立しても、捕獲を理由とする。
    check_transition(
        &game,
        Move {
            from: sq(5, 5),
            mid: Some(sq(5, 6)),
            to: sq(6, 6),
            promote: false,
        },
        win(Color::Black, WinReason::RoyalCapture),
    );
}

fn grace_game() -> (Game, Move) {
    (
        Game::from_position(
            Rules::JCSA,
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(5, 5), Color::Black, PieceKind::GoldGeneral),
                    (sq(4, 7), Color::White, PieceKind::King),
                    (sq(5, 6), Color::White, PieceKind::Pawn),
                ],
            ),
        ),
        step(sq(5, 5), sq(5, 6)),
    )
}

#[test]
fn article_22_grace_is_carried_from_the_root_and_isolated_between_branches() {
    use minase_core::DrawReason;
    let (mut game, establish) = grace_game();
    let miss = step(sq(4, 7), sq(3, 7));
    let capture = step(sq(4, 7), sq(5, 6));
    let mut driver = grace_driver(&game, establish, &[miss, capture]);
    assert_eq!(driver.tree().node(&[0]).unwrap().state, NodeState::Expanded);
    for _ in 0..2 {
        assert!(matches!(
            driver.select_leaf(SelectionRule::Puct(&exploring_puct())),
            Ok(Step::BackedUp)
        ));
    }
    for (mv, expected) in [
        (miss, exact_proof(Outcome::Win, false)),
        (
            capture,
            NodeState::Draw {
                value: 0.5,
                approximate: false,
            },
        ),
    ] {
        let child = driver
            .tree()
            .node(&path(&driver, &[establish, mv]))
            .unwrap();
        assert_eq!(child.state, expected);
        assert!(child.edges.is_empty());
        assert_eq!(child.value, None);
    }
    assert!(game.same_state(driver.snapshot.game().unwrap()));
    assert_eq!(game.play(establish), Ok(GameStatus::Ongoing));
    // 裸側の根で同じ猶予を引き継ぎ、捕獲しない応手は敗北となる。
    check_transition(
        &game,
        step(sq(4, 7), sq(3, 7)),
        win(Color::Black, WinReason::PieceExhaustion),
    );
    check_transition(
        &game,
        step(sq(4, 7), sq(5, 6)),
        draw(DrawReason::PieceExhaustion),
    );
    // 余分な駒を取っても王駒同士が隣接していれば、対局は継続する。
    let mut adjacent = Game::from_position(
        Rules::JCSA,
        position(
            Color::Black,
            &[
                (sq(4, 5), Color::Black, PieceKind::King),
                (sq(5, 5), Color::Black, PieceKind::GoldGeneral),
                (sq(4, 7), Color::White, PieceKind::King),
                (sq(5, 6), Color::White, PieceKind::Pawn),
            ],
        ),
    );
    check_ongoing(&adjacent, establish, NodeState::Expanded);
    adjacent.play(establish).unwrap();
    check_ongoing(&adjacent, step(sq(4, 7), sq(5, 6)), WIN_IN_ONE);
}

#[test]
fn article_22_32_immediate_bare_king_material_counts_dead_pieces_unpromoted_pieces_and_capturable_bare_kings()
 {
    for kind in [PieceKind::Pawn, PieceKind::Lance] {
        for (color, rank) in [(Color::Black, 11), (Color::White, 0)] {
            let game = Game::from_position(
                Rules::JCSA,
                position(
                    Color::Black,
                    &[
                        (sq(2, 2), Color::Black, PieceKind::King),
                        (sq(9, 9), Color::White, PieceKind::King),
                        (sq(5, 5), Color::Black, PieceKind::GoldGeneral),
                        (sq(0, rank), color, kind),
                    ],
                ),
            );
            check_transition(
                &game,
                step(sq(2, 2), sq(2, 3)),
                win(Color::Black, WinReason::PieceExhaustion),
            );
        }
    }
    for kind in [PieceKind::Pawn, PieceKind::GoBetween] {
        let game = Game::from_position(
            Rules::JCSA,
            position(
                Color::Black,
                &[
                    (sq(0, 0), Color::Black, PieceKind::King),
                    (sq(11, 11), Color::White, PieceKind::King),
                    (sq(4, 4), Color::Black, kind),
                ],
            ),
        );
        check_ongoing(&game, step(sq(4, 4), sq(4, 5)), NodeState::Expanded);
    }
    for exhaustion in [
        minase_core::ExhaustionRule::Standard,
        minase_core::ExhaustionRule::ImmediateBareKing,
    ] {
        let game = Game::from_position(
            Rules {
                exhaustion,
                ..Rules::JCSA
            },
            position(
                Color::Black,
                &[
                    (sq(4, 4), Color::Black, PieceKind::King),
                    (sq(4, 6), Color::White, PieceKind::King),
                ],
            ),
        );
        check_ongoing(&game, step(sq(4, 4), sq(4, 5)), WIN_IN_ONE);
    }
}

#[test]
fn article_32_immediate_bare_king_bare_king_wins_and_draws_are_exact() {
    use minase_core::{DrawReason, ExhaustionRule};
    let configured = Rules {
        exhaustion: ExhaustionRule::ImmediateBareKing,
        ..Rules::JCSA
    };
    let game = Game::from_position(
        configured,
        position(
            Color::Black,
            &[
                (sq(5, 4), Color::Black, PieceKind::King),
                (sq(9, 9), Color::White, PieceKind::Rook),
                (sq(11, 11), Color::White, PieceKind::King),
            ],
        ),
    );
    check_transition(
        &game,
        step(sq(5, 4), sq(5, 5)),
        win(Color::White, WinReason::BareKing),
    );
    let game = Game::from_position(
        configured,
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
            ],
        ),
    );
    check_transition(&game, step(sq(0, 0), sq(0, 1)), draw(DrawReason::BareKing));
}

#[test]
fn article_31_exact_fourfold_wins_losses_and_draws_precede_the_cycle_approximation() {
    use minase_core::DrawReason;
    for attacks in [[true, false], [false, true], [false, false], [true, true]] {
        let (start, cycle) = rook_cycle(attacks[0], attacks[1]);
        let mut game = Game::from_position(Rules::JCSA, start);
        for ply in 0..12 {
            let mv = cycle[ply % 4];
            let expected = if ply < 11 {
                GameStatus::Ongoing
            } else {
                match attacks {
                    [true, false] => win(Color::White, WinReason::Repetition),
                    [false, true] => win(Color::Black, WinReason::Repetition),
                    _ => draw(DrawReason::Repetition),
                }
            };
            if ply == 10 {
                let state = match attacks {
                    [true, false] => NodeState::ApproximateRepetition(Outcome::Win),
                    [false, true] => NodeState::ApproximateRepetition(Outcome::Loss),
                    _ => NodeState::Draw {
                        value: 0.5,
                        approximate: true,
                    },
                };
                check_ongoing(&game, mv, state);
            } else if ply == 11 {
                check_transition(&game, mv, expected);
            }
            if ply == 11 && attacks == [false, true] {
                // 白の自滅は根から除くが、Gameでは受理して黒の勝ちにする。
                let input = SearchSnapshot::from_game(&game).unwrap();
                assert!(!input.root_moves().contains(&mv));
                assert!(game.repetition_root_moves().losing().contains(&mv));
            }
            assert_eq!(game.play(mv), Ok(expected));
        }
    }
}

// 訪問済みの辺より、同等の事前確率を持つ未訪問の兄弟を先に調べる。
fn exploring_puct() -> PuctConfig {
    PuctConfig {
        c_init: 10.0,
        c_init_root: 10.0,
        ..PuctConfig::default()
    }
}

fn grace_driver(game: &Game, establish: Move, replies: &[Move]) -> Driver {
    let mut input = SearchSnapshot::from_game(game).unwrap();
    input.root_moves = vec![establish];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    let Step::Evaluate(request) = driver
        .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
        .unwrap()
    else {
        panic!("the grace period must be searched")
    };
    let mut oracle = game.clone();
    assert_eq!(oracle.play(establish), Ok(GameStatus::Ongoing));
    assert_eq!(request.query().position, oracle.position());
    assert_eq!(request.query().moves, oracle.legal_moves());
    let logits = request
        .query()
        .moves
        .iter()
        .map(|mv| if replies.contains(mv) { 0.0 } else { -100.0 })
        .collect::<Vec<_>>();
    driver.evaluate(&request, &logits, 0.5).unwrap();
    driver
}

#[test]
fn exact_terminal_and_approximate_repetition_precede_the_depth_limit() {
    let (game, establish) = grace_game();
    let reply = step(sq(4, 7), sq(3, 7));
    let mut driver = grace_driver(&game, establish, &[reply]);
    driver.tree.depth_limit = 2;
    assert!(matches!(
        driver.select_leaf(SelectionRule::Puct(&PuctConfig::default())),
        Ok(Step::BackedUp)
    ));
    let terminal = driver
        .tree()
        .node(&path(&driver, &[establish, reply]))
        .unwrap();
    assert_eq!(terminal.state, exact_proof(Outcome::Win, false));
    assert_eq!(terminal.value, None);
    let (start, cycle) = rook_cycle(false, false);
    let mut driver = Driver::new(snapshot(&start), CAPACITY, DrawValue::SelfPlay).unwrap();
    driver.tree.depth_limit = 4;
    let mut evaluator = ScriptedEvaluator::line(&start, &cycle);
    for _ in 0..4 {
        advance(&mut driver, &mut evaluator);
    }
    assert_eq!(advance(&mut driver, &mut evaluator), None);
    let terminal = driver.tree().node(&path(&driver, &cycle)).unwrap();
    assert_draw(terminal.state, 0.5, true);
    assert_eq!(terminal.value, None);
}

#[test]
fn exact_draws_use_the_configured_probability_from_either_side() {
    use minase_core::ExhaustionRule;
    for exhaustion in [ExhaustionRule::Standard, ExhaustionRule::ImmediateBareKing] {
        let (mut game, establish) = grace_game();
        if exhaustion == ExhaustionRule::ImmediateBareKing {
            game = Game::from_position(
                Rules {
                    exhaustion,
                    ..Rules::JCSA
                },
                game.position().clone(),
            );
        }
        for prefix in [false, true] {
            let mut root = game.clone();
            if prefix {
                root.play(establish).unwrap();
            }
            let line = if prefix {
                vec![step(sq(4, 7), sq(5, 6))]
            } else {
                vec![establish, step(sq(4, 7), sq(5, 6))]
            };
            for (cp, draw_value, expected) in draw_cases() {
                let input = SearchSnapshot::from_game(&root)
                    .unwrap()
                    .with_draw_value(cp)
                    .unwrap();
                let mut driver = Driver::new(input, CAPACITY, draw_value).unwrap();
                let mut evaluator = ScriptedEvaluator::line(root.position(), &line);
                for _ in 0..line.len() {
                    advance(&mut driver, &mut evaluator);
                }
                assert_eq!(advance(&mut driver, &mut evaluator), None);
                let terminal = driver.tree().node(&path(&driver, &line)).unwrap();
                assert_draw(terminal.state, expected[usize::from(prefix)], false);
                assert_eq!(terminal.value, None);
            }
        }
    }
}

#[test]
fn seeded_games_match_the_referee_without_terminal_inference() {
    use minase_core::rng::XorShift64;
    use std::num::{NonZeroU64, NonZeroUsize};
    let mut checked = 0;
    let mut terminal = 0;
    let mut captures_in_one = 0;
    let mut no_capture = 0;
    for repetition in [
        RepetitionRule::FourfoldDraw,
        RepetitionRule::ForbidAny,
        RepetitionRule::ForbidFourth,
    ] {
        for seed in [1, 17, 123, 20261028] {
            let mut rng = XorShift64::new(NonZeroU64::new(seed).unwrap());
            let mut game = Game::new(Rules {
                repetition,
                ..Rules::JCSA
            });
            for _ in 0..600 {
                let moves = game.legal_moves();
                let mv = moves[rng.index(NonZeroUsize::new(moves.len()).unwrap())];
                let mut next = game.clone();
                let expected = next.play(mv).unwrap();
                let driver = check_transition(&game, mv, expected);
                if expected == GameStatus::Ongoing {
                    if driver.tree().node(&[0]).unwrap().state == WIN_IN_ONE {
                        captures_in_one += 1;
                    } else {
                        no_capture += 1;
                    }
                }
                checked += 1;
                game = next;
                if matches!(expected, GameStatus::Finished(_)) {
                    terminal += 1;
                    break;
                }
            }
        }
    }
    eprintln!(
        "referee comparison: checked={checked}, terminal={terminal}, captures_in_one={captures_in_one}, no_capture={no_capture}"
    );
    assert!(terminal > 0, "random coverage must include a terminal move");
    assert!(
        captures_in_one > 0,
        "random coverage must include a win in one"
    );
    assert!(
        no_capture > 0,
        "random coverage must include a position without a win in one"
    );
}

#[test]
fn reuse_compares_full_rules_and_the_draw_perspective() {
    let game = Game::new(Rules::JCSA);
    let mut driver = Driver::new(
        SearchSnapshot::from_game(&game).unwrap(),
        CAPACITY,
        DrawValue::SelfPlay,
    )
    .unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    assert!(
        driver
            .reuse(
                &SearchSnapshot::from_game(&game).unwrap(),
                DrawValue::SelfPlay
            )
            .unwrap()
    );
    advance(&mut driver, &mut UniformEvaluator);
    for configured in [
        Rules {
            royal_capture_only: true,
            ..game.rules()
        },
        Rules {
            exhaustion: minase_core::ExhaustionRule::None,
            ..game.rules()
        },
    ] {
        let different = Game::from_position(configured, game.position().clone());
        assert!(
            !driver
                .reuse(
                    &SearchSnapshot::from_game(&different).unwrap(),
                    DrawValue::SelfPlay
                )
                .unwrap()
        );
    }
    let draw_value = DrawValue::Game {
        cp_per_logit: SCALE,
    };
    let input = SearchSnapshot::from_game(&game)
        .unwrap()
        .with_draw_value(1200)
        .unwrap();
    let mut driver = Driver::new(input, CAPACITY, draw_value).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    let path = advance(&mut driver, &mut UniformEvaluator).unwrap();
    let mv = driver.tree().root().edges[path[0]].mv;
    let mut next = game.clone();
    next.play(mv).unwrap();
    let input = SearchSnapshot::from_game(&next)
        .unwrap()
        .with_draw_value(1200)
        .unwrap();
    assert!(!driver.reuse(&input, draw_value).unwrap());
}

#[test]
fn snapshots_without_a_game_are_rejected_by_mcts() {
    let source = initial();
    let synthetic = SearchSnapshot::from_parts(
        source.position.clone(),
        source.rules,
        source.repetition,
        source.history_keys.clone(),
        source.root_moves.clone(),
    )
    .unwrap();
    assert!(matches!(
        Driver::new(synthetic, CAPACITY, DrawValue::SelfPlay),
        Err(Error::MissingGame)
    ));
}

#[test]
fn illegal_replay_returns_the_original_error_and_cancels_virtual_loss() {
    use minase_core::{GameError, IllegalMoveCause};
    use std::error::Error as _;
    let invalid = step(sq(5, 5), sq(5, 6));
    let mut input = initial();
    input.root_moves = vec![invalid];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    let expected = GameError::IllegalMove {
        mv: invalid,
        cause: IllegalMoveCause::Movement,
    };
    for _ in 0..2 {
        let error = match driver.select_leaf(SelectionRule::Puct(&PuctConfig::default())) {
            Err(error) => error,
            _ => panic!(),
        };
        assert_eq!(
            error.source().unwrap().downcast_ref::<GameError>(),
            Some(&expected)
        );
        assert_eq!(
            error,
            Error::Replay {
                path: vec![invalid],
                ply: 1,
                source: expected
            }
        );
        assert_eq!(driver.simulations(), 1);
        assert_eq!(driver.tree().root().edges[0].virtual_loss, 0);
        assert!(driver.tree().root().edges[0].child.is_none());
    }
}

#[test]
fn an_existing_path_cannot_continue_after_an_exact_terminal() {
    let game = Game::from_position(
        Rules::JCSA,
        position(
            Color::Black,
            &[
                (sq(0, 0), Color::Black, PieceKind::King),
                (sq(11, 11), Color::White, PieceKind::King),
                (sq(0, 1), Color::White, PieceKind::Pawn),
            ],
        ),
    );
    let first = step(sq(0, 0), sq(0, 1));
    let second = step(sq(11, 11), sq(10, 11));
    let mut input = SearchSnapshot::from_game(&game).unwrap();
    input.root_moves = vec![first];
    let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    let config = PuctConfig::default();
    // 既存の子を故意に継続扱いにして、不整合な木を作る。
    let selection = driver
        .tree
        .select_leaf(SelectionRule::Puct(&config))
        .unwrap();
    driver
        .tree
        .create_child(&selection.path, Child::Pending(&[second]))
        .unwrap();
    driver.tree.evaluate(&selection.path, &[0.0], 0.5).unwrap();
    let error = match driver.select_leaf(SelectionRule::Puct(&config)) {
        Err(error) => error,
        _ => panic!(),
    };
    assert_eq!(
        error,
        Error::PrematureTerminal {
            path: vec![first, second],
            ply: 1,
            result: GameResult::Draw {
                reason: minase_core::DrawReason::PieceExhaustion
            }
        }
    );
    assert_eq!(driver.tree().root().edges[0].virtual_loss, 0);
    assert_eq!(driver.tree().node(&[0]).unwrap().edges[0].virtual_loss, 0);
}

// 第21条第3項c・d: 正確なrepetition:fourfold-drawの勝利と引き分けだけが詰みの回避手となる。
#[test]
fn article_21_3_31_exact_repetition_can_rescue_mate_but_a_fresh_position_cannot() {
    for drawn in [false, true] {
        let mut pieces = vec![
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(1, 8), Color::Black, PieceKind::Rook),
            (sq(3, 9), Color::Black, PieceKind::Rook),
            (sq(2, 9), Color::Black, PieceKind::Pawn),
            (sq(0, 5), Color::White, PieceKind::Rook),
            (sq(2, 1), Color::White, PieceKind::GoldGeneral),
            (sq(1, 11), Color::White, PieceKind::Pawn),
            (sq(7, 10), Color::White, PieceKind::Pawn),
            (sq(11, 0), Color::White, PieceKind::King),
        ];
        if drawn {
            pieces.push((sq(7, 9), Color::White, PieceKind::Pawn));
        }
        let mut game = Game::from_position(Rules::JCSA, position(Color::White, &pieces));
        let w_out = step(sq(0, 5), sq(2, 5));
        let w_back = step(sq(2, 5), sq(0, 5));
        let z_out = step(sq(1, 8), sq(1, 2));
        let z_back = step(sq(1, 2), sq(1, 8));
        let y_out = step(sq(3, 9), sq(3, 10));
        for mv in [
            w_out, z_out, w_back, z_back, w_out, z_out, w_back, z_back, w_out, y_out,
        ] {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let fresh = Game::from_position(game.rules(), game.position().clone());
        check_transition(&fresh, w_back, win(Color::White, WinReason::Mate));
        check_ongoing(&game, w_back, NodeState::Expanded);
        game.play(w_back).unwrap();
        check_transition(
            &game,
            step(sq(3, 10), sq(3, 9)),
            if drawn {
                draw(minase_core::DrawReason::Repetition)
            } else {
                win(Color::Black, WinReason::Repetition)
            },
        );
    }
}

// 猶予の開始時は、守られた駒の捕獲でも認めるため、詰みを先に裁定しない。
#[test]
fn article_22_grace_precedes_mate_and_its_consumption_precedes_capture_search() {
    use minase_core::PieceCode;
    use minase_core::test_util::position_from_codes;
    let game = Game::from_position(
        Rules::JCSA,
        position_from_codes(
            Color::Black,
            &[
                (
                    sq(0, 0),
                    PieceCode::new(Color::White, PieceKind::King).unwrap(),
                ),
                (
                    sq(1, 2),
                    PieceCode::new(Color::Black, PieceKind::King).unwrap(),
                ),
                (
                    sq(1, 1),
                    PieceCode::new_promoted(Color::Black, PieceKind::CrownPrince).unwrap(),
                ),
                (
                    sq(0, 1),
                    PieceCode::new(Color::White, PieceKind::Pawn).unwrap(),
                ),
            ],
        ),
    );
    let mv = step(sq(1, 2), sq(0, 1));
    check_ongoing(&game, mv, NodeState::Expanded);
    let mut next = game.clone();
    next.play(mv).unwrap();
    let miss = step(sq(0, 0), sq(1, 0));
    let exhausted = win(Color::Black, WinReason::PieceExhaustion);
    let mut after_miss = next.clone();
    assert_eq!(after_miss.play(miss), Ok(exhausted));
    assert!(after_miss.can_capture_last_royal());
    check_transition(&next, miss, exhausted);
    check_leaf(&next, miss, exhausted, None, None);
    check_ongoing(&next, step(sq(0, 0), sq(0, 1)), WIN_IN_ONE);
}

// 2手周期のじっとでは4回目の出現が6手目に来るが、repetition:fourfold-drawの12可逆手条件を満たすまで裁定しない。
#[test]
fn article_31_four_or_more_occurrences_at_eleven_reversible_plies_are_still_only_approximate() {
    use minase_core::DrawReason;
    for black_attacks in [false, true] {
        let mut pieces = vec![
            (sq(0, 0), Color::Black, PieceKind::King),
            (sq(3, 3), Color::Black, PieceKind::Lion),
            (sq(8, 8), Color::White, PieceKind::Lion),
            (sq(11, 11), Color::White, PieceKind::King),
        ];
        if black_attacks {
            pieces.push((sq(3, 4), Color::White, PieceKind::Pawn));
        }
        let mut game = Game::from_position(Rules::JCSA, position(Color::Black, &pieces));
        let cycle = [step(sq(3, 3), sq(3, 3)), step(sq(8, 8), sq(8, 8))];
        for ply in 0..10 {
            assert_eq!(game.play(cycle[ply % 2]), Ok(GameStatus::Ongoing));
        }
        let eleventh_leaf = if black_attacks {
            NodeState::ApproximateRepetition(Outcome::Win)
        } else {
            NodeState::Draw {
                value: 0.5,
                approximate: true,
            }
        };
        check_ongoing(&game, cycle[0], eleventh_leaf);
        assert_eq!(game.play(cycle[0]), Ok(GameStatus::Ongoing));
        let twelfth_status = if black_attacks {
            win(Color::White, WinReason::Repetition)
        } else {
            draw(DrawReason::Repetition)
        };
        check_transition(&game, cycle[1], twelfth_status);
    }
}

#[test]
fn approximate_repetition_leaf_creates_and_revisits_without_inference() {
    for (attacks, expected_outcome, expected_parent_q) in [
        ([true, false], Outcome::Loss, 1.0),
        ([false, true], Outcome::Win, 0.0),
    ] {
        let (root, cycle) = rook_cycle(attacks[0], attacks[1]);
        let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
        for &mv in &cycle[..3] {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let mut input = SearchSnapshot::from_game(&game).unwrap();
        input.root_moves = vec![cycle[3]];
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let config = PuctConfig::default();
        let rule = SelectionRule::Puct(&config);
        let Step::Evaluate(root_req) = driver.select_leaf(rule).unwrap() else {
            panic!("root must request evaluation");
        };
        driver.evaluate(&root_req, &[0.0], 0.5).unwrap();
        assert_eq!(driver.simulations(), 1);

        // 初回訪問（葉の作成）: 推論要求を出さずに固定値を逆伝播し、訪問数が1増える。
        assert!(matches!(driver.select_leaf(rule).unwrap(), Step::BackedUp));
        assert_eq!(driver.simulations(), 2);
        let leaf = driver.tree().node(&[0]).unwrap();
        assert_eq!(
            leaf.state,
            NodeState::ApproximateRepetition(expected_outcome)
        );
        assert_eq!(leaf.value, None);
        assert!(leaf.edges.is_empty());
        assert_eq!(driver.tree().root().edges[0].visits, 1);
        assert_eq!(driver.tree().root().edges[0].q(), Some(expected_parent_q));
        assert_eq!(driver.tree().root().state, NodeState::Expanded);

        // 再訪: 同じく推論要求を出さずに固定値を逆伝播し、訪問数が1増える。
        assert!(matches!(driver.select_leaf(rule).unwrap(), Step::BackedUp));
        assert_eq!(driver.simulations(), 3);
        assert_eq!(driver.tree().root().edges[0].visits, 2);
        assert_eq!(driver.tree().root().edges[0].q(), Some(expected_parent_q));
        assert_eq!(driver.tree().root().state, NodeState::Expanded);
        driver.assert_finished();
    }
}

#[test]
fn score_clamps_extreme_scales_within_normal_evaluation_band() {
    for (attacks, expected_score) in [([false, true], -28_999), ([true, false], 28_999)] {
        let (root, cycle) = rook_cycle(attacks[0], attacks[1]);
        let mut game = Game::from_position(rules(RepetitionRule::FourfoldDraw), root);
        for &mv in &cycle[..3] {
            assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
        }
        let mut input = SearchSnapshot::from_game(&game).unwrap();
        input.root_moves = vec![cycle[3]];
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        advance(&mut driver, &mut UniformEvaluator);
        assert_eq!(advance(&mut driver, &mut UniformEvaluator), None);
        let score = driver.score_for_test(5000.0).unwrap();
        assert_eq!(score, expected_score);
        assert!(!in_repetition_band(score));
        assert!(score.abs() < MATE_THRESHOLD);
    }
}

#[test]
fn approximate_repetition_win_and_loss_precede_depth_limit_and_ignore_draw_value() {
    for (attacks, expected_outcome, expected_parent_q) in [
        ([true, false], Outcome::Loss, 1.0),
        ([false, true], Outcome::Win, 0.0),
    ] {
        let (start, cycle) = rook_cycle(attacks[0], attacks[1]);
        let input = snapshot(&start).with_draw_value(1200).unwrap();
        let mut driver = Driver::new(
            input,
            CAPACITY,
            DrawValue::Game {
                cp_per_logit: DRAW_SCALE,
            },
        )
        .unwrap();
        driver.tree.depth_limit = 4;
        let mut evaluator = ScriptedEvaluator::line(&start, &cycle);
        for _ in 0..4 {
            advance(&mut driver, &mut evaluator);
        }
        assert_eq!(advance(&mut driver, &mut evaluator), None);
        let terminal = driver.tree().node(&path(&driver, &cycle)).unwrap();
        assert_eq!(
            terminal.state,
            NodeState::ApproximateRepetition(expected_outcome)
        );
        assert_eq!(terminal.value, None);
        let parent_path = path(&driver, &cycle[..3]);
        let parent = driver.tree().node(&parent_path).unwrap();
        let edge = parent.edges.iter().find(|e| e.mv == cycle[3]).unwrap();
        assert_eq!(edge.q(), Some(expected_parent_q));
    }
}

#[test]
fn sibling_replays_do_not_share_repetition_history() {
    let (start, cycle) = rook_cycle(false, false);
    let mut game = Game::from_position(Rules::JCSA, start);
    for &mv in &cycle[..3] {
        game.play(mv).unwrap();
    }
    let before = game.clone();
    let back = cycle[3];
    let other = step(sq(8, 7), sq(7, 7));
    let mut oracle = game.clone();
    assert_eq!(oracle.play(other), Ok(GameStatus::Ongoing));
    let config = exploring_puct();
    let rule = SelectionRule::Puct(&config);
    for first in [back, other] {
        let mut input = SearchSnapshot::from_game(&game).unwrap();
        input.root_moves = vec![back, other];
        let mut driver = Driver::new(input, CAPACITY, DrawValue::SelfPlay).unwrap();
        let Step::Evaluate(root) = driver.select_leaf(rule).unwrap() else {
            panic!("expected root evaluation")
        };
        let logits = if first == back {
            [0.1, 0.0]
        } else {
            [0.0, 0.1]
        };
        driver.evaluate(&root, &logits, 0.5).unwrap();
        let mut pending = None;
        for mv in [first, if first == back { other } else { back }] {
            let selected = driver.select_leaf(rule).unwrap();
            if mv == back {
                assert!(matches!(selected, Step::BackedUp));
                let child = driver.tree().node(&[0]).unwrap();
                assert_draw(child.state, 0.5, true);
                assert_eq!(child.value, None);
            } else {
                let Step::Evaluate(request) = selected else {
                    panic!("the sibling must request evaluation")
                };
                assert_eq!(request.query().position, oracle.position());
                assert_eq!(request.query().moves, oracle.legal_moves());
                pending = Some(request);
            }
        }
        driver.cancel(&pending.unwrap()).unwrap();
        assert!(before.same_state(driver.snapshot.game().unwrap()));
    }
}

#[test]
#[should_panic(expected = "pending selections")]
fn finished_check_rejects_pending_leaf_accepted_by_validate() {
    let mut driver = Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap();
    advance(&mut driver, &mut UniformEvaluator);
    assert!(matches!(
        driver
            .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
            .unwrap(),
        Step::Evaluate(_)
    ));
    assert_eq!(driver.tree.validate(), Ok(()));
    driver.assert_finished();
}

#[test]
#[should_panic(expected = "root_pending=true")]
fn finished_check_rejects_pending_root_accepted_by_validate() {
    let mut driver = Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap();
    assert!(matches!(
        driver
            .select_leaf(SelectionRule::Puct(&PuctConfig::default()))
            .unwrap(),
        Step::Evaluate(_)
    ));
    assert_eq!(driver.tree.validate(), Ok(()));
    driver.assert_finished();
}

#[test]
#[should_panic(expected = "MCTS condition 1")]
fn run_checks_tree_before_successful_return() {
    use crate::search::clock::test_support::ManualClock;
    use crate::search::mcts::{SearchConfig, SearchProfile, new_cache, run};
    use std::sync::atomic::{AtomicBool, AtomicU64};
    let mut driver = Driver::new(initial(), CAPACITY, DrawValue::SelfPlay).unwrap();
    driver.tree.corrupt_unvisited_edge_for_test();
    run(
        &mut driver,
        &mut UniformEvaluator,
        &mut new_cache(),
        None,
        &SearchConfig::default(),
        nodes(1),
        &mut std::time::Duration::default(),
        &ManualClock::new(std::time::Duration::ZERO),
        &AtomicU64::new(0),
        &AtomicBool::new(false),
        &mut SearchProfile::default(),
        None,
    )
    .unwrap();
}
