use minase_core::movegen::CheckContext;
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::rules::parse_rule_set;
use minase_core::{
    DrawReason, GameResult, GameStatus, MoveGenerator, Position, RepetitionRule, WinReason,
    repetition_key,
};

use super::*;
use crate::search::mate::reference::{Reference, search};
use crate::search::mate::verifier::{
    Advice, Claim, Failure, Research, Verification, Verified, VerifyClaim, VerifyRequest, Work,
    verify,
};

fn request(
    game: &Game,
    claim: Claim,
    max_ply: u32,
    cutoff: bool,
    root_witness: Option<Move>,
) -> VerifyRequest<'_> {
    VerifyRequest {
        game,
        attacker: game.position().side_to_move(),
        claim: match claim {
            Claim::Proof => VerifyClaim::UnboundedProof,
            Claim::Disproof => VerifyClaim::UnboundedDisproof,
        },
        max_ply,
        used_max_ply_cutoff: cutoff,
        root_history_len: game.repetition_key_history().len(),
        prefer_escaping_reply: false,
        root_witness,
        disproof_line: None,
    }
}

const BOUNDARY: &str = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
const E2: &str = "L0,P0,R1,E2";
const CAPTURE_END: &str = "L0,P0,R1,E1,E2";
const BLACK: Color = Color::Black;
const WHITE: Color = Color::White;
static RUNNING: AtomicBool = AtomicBool::new(false);

fn game(sfen: &str, rules_text: &str) -> Game {
    let rules = rules(rules_text);
    let position = parse_extended_sfen(sfen, rules.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    Game::from_position(rules, position)
}

fn rules(text: &str) -> Rules {
    Rules::from_codes(&parse_rule_set(text).unwrap()).unwrap()
}

fn mv(game: &Game, text: &str) -> Move {
    usi::parse(game.position(), text).unwrap()
}

fn play(game: &mut Game, text: &str) -> GameStatus {
    game.play(mv(game, text)).unwrap()
}

fn win(winner: Color, reason: WinReason) -> GameResult {
    GameResult::Win { winner, reason }
}

fn draw(reason: DrawReason) -> GameResult {
    GameResult::Draw { reason }
}

fn key(game: &Game) -> u64 {
    game.position().zobrist() ^ game.position().rights_zobrist()
}

fn work(stop: &AtomicBool) -> Work<'_, '_, '_> {
    Work {
        limit: 8_192,
        stats: MateStats::EMPTY,
        stop,
        clock: &ZeroClock,
        on_poll: None,
        on_progress: None,
    }
}

struct EmptyAdvice;

impl Advice for EmptyAdvice {
    fn lookup(&mut self, _: &mut Position, _: Move, _: u32) -> Option<(Claim, u32)> {
        None
    }

    fn research(
        &mut self,
        _: Research<'_>,
        _: &mut Work<'_, '_, '_>,
    ) -> Option<(Claim, Option<Move>, bool)> {
        None
    }
}

fn verified(game: &Game, claim: Claim, max_ply: u32, cutoff: bool) -> (Verification, MateStats) {
    let mut work = work(&RUNNING);
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(game, claim, max_ply, cutoff, None),
        &mut work,
        &mut EmptyAdvice,
    );
    (result, work.stats)
}

fn reference(game: &Game, max_ply: u32) -> Reference {
    search(game, NonZeroU32::new(max_ply).unwrap()).unwrap().0
}

fn proved(game: &Game, max_ply: u32, result: GameResult) -> Vec<String> {
    let Reference::Proved(line) = reference(game, max_ply) else {
        panic!("reference search did not find the forced win");
    };
    let mut replay = game.clone();
    let mut text = Vec::new();
    let attacker = game.position().side_to_move();
    for mv in line {
        if replay.position().side_to_move() != attacker {
            assert_eq!(mv, replay.legal_moves()[0]);
        }
        text.push(usi::text_generated(replay.position(), mv));
        replay.play(mv).unwrap();
    }
    assert_eq!(replay.result(), Some(result));
    text
}

fn assert_upper_bound_line(game: &Game, line: &[Move], result: GameResult) -> Vec<String> {
    let mut replay = game.clone();
    let mut text = Vec::with_capacity(line.len());
    let attacker = game.position().side_to_move();
    assert!(!line.is_empty());
    for (ply, &mv) in line.iter().enumerate() {
        if ply + 2 == line.len() && result == win(attacker, WinReason::RoyalCapture) {
            assert_ne!(replay.position().side_to_move(), attacker);
            let escape = replay.legal_moves().into_iter().find(|&reply| {
                let mut child = replay.clone();
                child.play(reply).unwrap() == GameStatus::Ongoing && !child.can_capture_last_royal()
            });
            assert_eq!(
                escape, None,
                "the defender could have escaped immediate capture"
            );
        }
        text.push(usi::text_generated(replay.position(), mv));
        let expected = if ply + 1 == line.len() {
            GameStatus::Finished(result)
        } else {
            GameStatus::Ongoing
        };
        assert_eq!(replay.play(mv), Ok(expected), "{text:?}");
    }
    text
}

fn disproved(game: &Game, max_ply: u32) {
    assert_eq!(reference(game, max_ply), Reference::Disproved);
    let result = solve(game, max_ply);
    assert_eq!(result.core_status(), MateCoreStatus::NoMate, "{result:?}");
    assert_eq!(result.verified_status(), MateStatus::NoMate, "{result:?}");
    assert_eq!(result.reason(), None);
    assert_eq!(result.failure_key(), None);
    assert!(result.moves().is_empty());
}

fn solve(game: &Game, max_ply: u32) -> MateResult {
    let result = MateSolver::new(1)
        .unwrap()
        .solve(
            game,
            MateGoal::Any,
            8_192,
            NonZeroU32::new(max_ply).unwrap(),
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.stats().contradictions(), 0, "{result:?}");
    result
}

fn solver_mate(game: &Game, max_ply: u32, result: GameResult) -> Vec<String> {
    let solved = solve(game, max_ply);
    assert!(
        matches!(solved.core_status(), MateCoreStatus::Mate(_)),
        "{solved:?}"
    );
    assert_eq!(solved.verified_status(), MateStatus::Mate, "{solved:?}");
    assert_eq!(solved.reason(), None);
    assert_eq!(solved.failure_key(), None);
    assert_eq!(solved.upper_bound_moves(), Some(solved.moves()));
    assert_eq!(solved.upper_bound(), Some(solved.moves().len() as u32));
    assert_upper_bound_line(game, solved.moves(), result)
}

fn solver_unknown(
    game: &Game,
    max_ply: u32,
    verification: VerificationStatus,
    reason: MateReason,
) -> MateResult {
    let solved = solve(game, max_ply);
    assert_eq!(solved.core_status(), MateCoreStatus::NoMate, "{solved:?}");
    assert_eq!(solved.verified_status(), MateStatus::Unknown, "{solved:?}");
    assert_eq!(solved.verification_status(), verification, "{solved:?}");
    assert_eq!(solved.reason(), Some(reason), "{solved:?}");
    assert!(solved.failure_key().is_some());
    assert!(solved.moves().is_empty());
    solved
}

#[test]
fn article_8_4_and_21_1_unanswered_check_is_captured_under_e1() {
    let game = game(BOUNDARY, CAPTURE_END);
    let mut ignored = game.clone();
    assert_eq!(play(&mut ignored, "2c1c"), GameStatus::Ongoing);
    assert_eq!(play(&mut ignored, "1a1b"), GameStatus::Ongoing);
    assert_eq!(
        play(&mut ignored, "1c1b"),
        GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
    );
    assert_eq!(
        proved(&game, 3, win(BLACK, WinReason::RoyalCapture)).len(),
        3
    );
    assert_eq!(
        solver_mate(&game, 3, win(BLACK, WinReason::RoyalCapture)).len(),
        3
    );
}

#[test]
fn article_21_3_b_checked_defender_can_capture_the_last_attacking_royal() {
    let game = game("K11/12/12/12/12/12/12/7B4/12/9p2/12/r10k b - 1", E2);
    let mut line = game.clone();
    assert_eq!(play(&mut line, "5h3j"), GameStatus::Ongoing);
    assert_eq!(
        play(&mut line, "12l12a"),
        GameStatus::Finished(win(WHITE, WinReason::RoyalCapture))
    );
    disproved(&game, 3);
}

#[test]
fn article_20_3_capture_of_the_attacking_king_does_not_remove_the_prince() {
    let game = game(
        "K10k/9+EI1/10R1/12/12/12/12/12/12/12/12/r11 b - 1",
        CAPTURE_END,
    );
    let mut line = game.clone();
    assert_eq!(play(&mut line, "2c1c"), GameStatus::Ongoing);
    assert_eq!(play(&mut line, "12l12a"), GameStatus::Ongoing);
    assert_eq!(
        play(&mut line, "1c1a"),
        GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
    );
    proved(&game, 3, win(BLACK, WinReason::RoyalCapture));
    solver_mate(&game, 3, win(BLACK, WinReason::RoyalCapture));
}

#[test]
fn article_12_4_and_12_8_lion_can_check_and_capture_on_either_stage() {
    let mut nearby = game("12/12/7k4/12/12/7N4/12/12/12/12/12/K11 b - 1", CAPTURE_END);
    let generator = MoveGenerator::new(nearby.rules().moves);
    let checking = mv(&nearby, "5f5e");
    assert!(nearby.position().gives_check(&generator, checking));
    let mut checks = CheckContext::default();
    let legal_moves = nearby.legal_moves();
    assert!(!legal_moves.is_empty());
    let disagreements: Vec<_> = legal_moves
        .into_iter()
        .filter_map(|legal| {
            let mut after = nearby.clone();
            after.play(legal).unwrap();
            let position = after.position();
            let expected = position.royal_pieces(WHITE).into_iter().any(|royal| {
                !position
                    .attackers_to_by(BLACK, royal, position.occupied())
                    .is_empty()
            });
            let actual = checks.gives_check(nearby.position(), &generator, legal);
            (actual != expected).then_some((legal, expected, actual))
        })
        .collect();
    assert_eq!(disagreements, [], "(move, expected check, actual check)");
    assert_eq!(nearby.play(checking), Ok(GameStatus::Ongoing));
    assert_eq!(play(&mut nearby, "5c5d"), GameStatus::Ongoing);
    for capture in ["5e5d5e", "5e4e5d"] {
        let mut line = nearby.clone();
        assert_eq!(
            play(&mut line, capture),
            GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
        );
    }
    proved(&nearby, 1, win(BLACK, WinReason::RoyalCapture));
    assert_eq!(
        solver_mate(&nearby, 1, win(BLACK, WinReason::RoyalCapture)).len(),
        1
    );

    // Article 12(5): this position instead requires a distance-two lion move
    // both to give check and to capture the defending royal after any reply.
    let distant = game(
        "11k/10p1/12/12/7N4/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let mut checked = distant.clone();
    assert_eq!(play(&mut checked, "5e3c"), GameStatus::Ongoing);
    let replies = checked.legal_moves();
    assert_eq!(replies.len(), 3);
    let won = win(BLACK, WinReason::RoyalCapture);
    for (reply, capture) in [("1a2a", "3c2a"), ("1a1b", "3c1b"), ("2b2c", "3c1a")] {
        let mut continuation = checked.clone();
        assert_eq!(
            play(&mut continuation, reply),
            GameStatus::Ongoing,
            "{reply}"
        );
        assert_eq!(
            play(&mut continuation, capture),
            GameStatus::Finished(won),
            "{reply}"
        );
    }
    for line in [proved(&distant, 3, won), solver_mate(&distant, 3, won)] {
        assert_eq!(line.len(), 3);
        assert_eq!(line[0], "5e3c");
    }
}

#[test]
fn article_15_and_29_l1_protects_an_unsupported_lion_from_a_checking_capture() {
    let sfen = "K11/12/12/12/12/12/12/7B4/12/9n2/12/2p8k b 10l 1";
    let mut l0 = game(sfen, "L0,P0,R1,E3");
    let l1 = game(sfen, "L1,P0,R1,E3");
    proved(&l0, 1, win(BLACK, WinReason::BareKing));
    let (result, stats) = verified(&l0, Claim::Disproof, 3, false);
    assert!(matches!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxImmediateWin,
            ..
        })
    ));
    assert_eq!(stats.contradictions(), 0);
    solver_unknown(
        &l0,
        3,
        VerificationStatus::Rejected,
        MateReason::ApproxImmediateWin,
    );
    assert_eq!(
        play(&mut l0, "5h3j"),
        GameStatus::Finished(win(BLACK, WinReason::BareKing))
    );
    assert!(!l1.legal_moves().contains(&mv(&l1, "5h3j")));
    disproved(&l1, 1);
}

#[test]
fn article_20_2_defending_prince_escapes_mate() {
    let game = game(
        "11k/9KI1/10R1/12/12/12/12/3e8/12/12/12/12 b - 1",
        CAPTURE_END,
    );
    let mut promoted = game.clone();
    assert_eq!(play(&mut promoted, "2c1c"), GameStatus::Ongoing);
    assert_eq!(play(&mut promoted, "9h9i+"), GameStatus::Ongoing);
    disproved(&game, 3);
}

#[test]
fn articles_20_2_and_21_5_promotion_does_not_escape_dual_capture_mate() {
    let game = game(
        "K9R1/12/12/12/12/12/12/11e/12/11k/12/8N3 b - 1",
        CAPTURE_END,
    );
    let mut promoted = game.clone();
    let won = win(BLACK, WinReason::RoyalCapture);
    assert_eq!(play(&mut promoted, "4l2j"), GameStatus::Ongoing);
    assert_eq!(play(&mut promoted, "1h1i+"), GameStatus::Ongoing);
    assert_eq!(play(&mut promoted, "2j1i1j"), GameStatus::Finished(won));

    assert_eq!(proved(&game, 3, won).len(), 3);
    assert_eq!(solver_mate(&game, 3, won).len(), 3);
}

#[test]
fn articles_8_1_and_20_3_capture_of_one_royal_can_checkmate_the_other() {
    let game = game(
        "11k/9KI1/10R+e/12/12/12/12/12/12/12/12/12 b - 1",
        CAPTURE_END,
    );
    let won = win(BLACK, WinReason::RoyalCapture);
    for line in [proved(&game, 3, won), solver_mate(&game, 3, won)] {
        assert_eq!(line.len(), 3);
        assert_eq!(line[0], "2c1c");
    }
}

#[test]
fn articles_21_1_and_21_5_accepts_captures_of_all_remaining_royals() {
    for sfen in [
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        "11k/11+e/10N1/12/12/12/12/12/12/12/12/K11 b - 1",
    ] {
        let game = game(sfen, CAPTURE_END);
        let won = win(BLACK, WinReason::RoyalCapture);
        assert_eq!(proved(&game, 1, won).len(), 1, "{sfen}");
        assert_eq!(solver_mate(&game, 1, won).len(), 1, "{sfen}");
    }
}

#[test]
fn articles_8_1_and_8_7_excludes_separate_attacks_on_two_royals() {
    // 11d12d attacks the prince with one rook and leaves the other rook attacking
    // the king. The royals are separated and neither rook can capture both.
    let game = game(
        "11k/+e11/12/1R9R/12/12/12/12/12/12/12/6K5 b - 1",
        CAPTURE_END,
    );
    let mut after = game.clone();
    assert_eq!(play(&mut after, "11d12d"), GameStatus::Ongoing);
    assert_eq!(reference(&game, 1), Reference::Disproved);
    // With no checking child, one visit each is enough to search and verify the root.
    let result = MateSolver::with_entry_count(1)
        .unwrap()
        .solve(
            &game,
            MateGoal::Any,
            2,
            NonZeroU32::MIN,
            &RUNNING,
            &ZeroClock,
        )
        .unwrap();
    assert_eq!(result.verified_status(), MateStatus::NoMate, "{result:?}");
    assert_eq!(result.reason(), None);
    assert_eq!(result.upper_bound_moves(), None);
}

#[test]
fn article_23_1_a_check_can_win_by_leaving_no_legal_reply() {
    let game = game(
        "10PK/10PP/8n3/12/12/12/12/12/12/12/12/k11 w - 1",
        CAPTURE_END,
    );
    let mut line = game.clone();
    assert_eq!(
        play(&mut line, "4c3c"),
        GameStatus::Finished(win(WHITE, WinReason::Stalemate))
    );
    proved(&game, 1, win(WHITE, WinReason::Stalemate));
    assert_eq!(
        solver_mate(&game, 2, win(WHITE, WinReason::Stalemate)).len(),
        1
    );
}

#[test]
fn article_8_1_nonchecking_legal_moves_do_not_prevent_disproof() {
    let game = game("K11/12/12/12/12/12/12/12/12/12/12/11k b - 1", CAPTURE_END);
    assert!(game.legal_moves().contains(&mv(&game, "12a12b")));
    disproved(&game, 1);
    let (result, stats) = verified(&game, Claim::Proof, 1, false);
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::Contradiction,
            key: key(&game)
        })
    );
    assert_eq!(stats.contradictions(), 1);
}

const NONCHECKING_MATE: &str = "11k/9R2/9K2/12/12/12/12/12/12/12/12/12 b - 1";

#[test]
fn article_8_1_and_21_3_excludes_nonchecking_mate() {
    let game = game(NONCHECKING_MATE, E2);
    let mut noncheck = game.clone();
    assert_eq!(
        play(&mut noncheck, "3b2b"),
        GameStatus::Finished(win(BLACK, WinReason::Mate))
    );
    // A single-ply search cannot claim mate: the legal checks still have replies.
    assert_eq!(reference(&game, 1), Reference::Unknown);
    solver_unknown(&game, 1, VerificationStatus::Incomplete, MateReason::MaxPly);
    // With no fixed history, disproof need not wait for the referee's fourth occurrence.
    disproved(&game, 13);
}

#[test]
fn article_21_3_and_32_e1_mate_and_capture_at_the_ply_boundary() {
    let early = game(BOUNDARY, E2);
    let capture = game(BOUNDARY, CAPTURE_END);
    let mut mated = early.clone();
    assert_eq!(
        play(&mut mated, "2c1c"),
        GameStatus::Finished(win(BLACK, WinReason::Mate))
    );
    for max_ply in [1, 2] {
        let (result, stats) = verified(&early, Claim::Disproof, max_ply, true);
        assert_eq!(
            result,
            Verification::Rejected(Failure {
                reason: MateReason::ApproxMaxPly,
                key: key(&mated)
            })
        );
        assert_eq!(stats.contradictions(), 0);
        let solved = solver_unknown(
            &early,
            max_ply,
            VerificationStatus::Rejected,
            MateReason::ApproxMaxPly,
        );
        assert_eq!(solved.failure_key(), Some(key(&mated)));
        assert_eq!(
            proved(&early, max_ply, win(BLACK, WinReason::Mate)),
            ["2c1c"]
        );
        assert_eq!(reference(&capture, max_ply), Reference::Unknown);
        let (result, stats) = verified(&capture, Claim::Disproof, max_ply, true);
        assert!(matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::MaxPly,
                ..
            })
        ));
        assert_eq!(stats.contradictions(), 0);
        solver_unknown(
            &capture,
            max_ply,
            VerificationStatus::Incomplete,
            MateReason::MaxPly,
        );
    }
    assert_eq!(proved(&early, 3, win(BLACK, WinReason::Mate)), ["2c1c"]);
    assert_eq!(
        proved(&capture, 3, win(BLACK, WinReason::RoyalCapture)).len(),
        3
    );
    assert_eq!(
        solver_mate(&early, 3, win(BLACK, WinReason::Mate)),
        ["2c1c"]
    );
    assert_eq!(
        solver_mate(&capture, 3, win(BLACK, WinReason::RoyalCapture)).len(),
        3
    );
}

#[test]
fn articles_8_and_21_any_upper_bound_prefers_an_escape_over_royal_capture() {
    let game = game("11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1", E2);
    let mut checked = game.clone();
    assert_eq!(play(&mut checked, "2d1c"), GameStatus::Ongoing);
    let capture_reply = mv(&checked, "1a2b");
    let escape_reply = mv(&checked, "1a2a");
    let replies = checked.legal_moves();
    assert!(
        replies.iter().position(|&mv| mv == capture_reply).unwrap()
            < replies.iter().position(|&mv| mv == escape_reply).unwrap()
    );
    let mut ignored = checked.clone();
    assert_eq!(ignored.play(capture_reply), Ok(GameStatus::Ongoing));
    assert_eq!(
        play(&mut ignored, "1c2b"),
        GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
    );
    assert_eq!(checked.play(escape_reply), Ok(GameStatus::Ongoing));
    assert!(!checked.can_capture_last_royal());
    let mate = win(BLACK, WinReason::Mate);
    assert_eq!(play(&mut checked, "3d3a"), GameStatus::Finished(mate));

    // The core still needs room for two more plies to prove the final check
    // wins by royal capture; the referee adjudicates mate on the check itself.
    assert_eq!(solver_mate(&game, 5, mate), ["2d1c", "1a2a", "3d3a"]);
}

#[test]
fn article_22_1_a_defending_move_can_end_the_proof_line() {
    let game = game(BOUNDARY, "L0,P0,R1,E0,E1");
    let mut checked = game.clone();
    assert_eq!(play(&mut checked, "2c1c"), GameStatus::Ongoing);
    let reply = mv(&checked, "1a2b");
    assert_eq!(
        checked.play(reply),
        Ok(GameStatus::Finished(win(BLACK, WinReason::PieceExhaustion)))
    );
    assert_eq!(
        solver_mate(&game, 3, win(BLACK, WinReason::RoyalCapture)).len(),
        3
    );

    // Here 1l1k captures the lance and 1l2k captures the bishop. Either way the
    // defender has only the king and a dead pawn, and Black has one valuable piece.
    let forced = self::game(
        "K11/12/12/12/12/12/12/12/12/9B2/10pL/10pk b - 1",
        "L0,P0,R1,E0,E1",
    );
    let exhaustion = win(BLACK, WinReason::PieceExhaustion);
    let line = proved(&forced, 2, exhaustion);
    assert_eq!(line.len(), 2);
    assert_eq!(line[0], "3j2k");
    assert!(["1l1k", "1l2k"].contains(&line[1].as_str()));

    // With Black's king on 2j, either reply would allow a royal capture on ply 3
    // without exhaustion. A silver replaces the lance to remove its promotion check.
    let solver_forced = self::game(
        "12/12/12/12/12/12/12/12/12/9BK1/10pS/10pk b - 1",
        "L0,P0,R1,E0,E1",
    );
    let mut checked = solver_forced.clone();
    assert_eq!(play(&mut checked, "3j2k"), GameStatus::Ongoing);
    let replies = checked.legal_moves();
    assert_eq!(replies.len(), 2);
    for reply in replies {
        assert_eq!(
            checked.clone().play(reply),
            Ok(GameStatus::Finished(exhaustion))
        );
    }
    let line = solver_mate(&solver_forced, 3, exhaustion);
    assert_eq!(line.len(), 2);
    assert_eq!(line[0], "3j2k");
}

#[test]
fn article_22_1_immediate_exhaustion_invalidates_a_disproof() {
    let game = game(
        "K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1",
        "L0,P0,R1,E0",
    );
    let mut terminal = game.clone();
    assert_eq!(
        play(&mut terminal, "5h3j"),
        GameStatus::Finished(win(BLACK, WinReason::PieceExhaustion))
    );
    assert_eq!(
        proved(&game, 3, win(BLACK, WinReason::PieceExhaustion)),
        ["5h3j"]
    );
    let (result, stats) = verified(&game, Claim::Disproof, 3, false);
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxImmediateWin,
            key: key(&terminal)
        })
    );
    assert_eq!(stats.contradictions(), 0);
    let solved = solver_unknown(
        &game,
        3,
        VerificationStatus::Rejected,
        MateReason::ApproxImmediateWin,
    );
    assert_eq!(solved.failure_key(), Some(key(&terminal)));
}

#[test]
fn article_21_3_d_and_22_8_a_bare_king_can_capture_to_draw() {
    let game = game(
        "K11/12/12/12/12/12/12/12/12/12/12/9B1k b - 1",
        "L0,P0,R1,E0",
    );
    let mut checked = game.clone();
    assert_eq!(play(&mut checked, "3l2k"), GameStatus::Ongoing);
    assert_eq!(
        play(&mut checked, "1l2k"),
        GameStatus::Finished(draw(DrawReason::PieceExhaustion))
    );
    disproved(&game, 3);
    let mut ledger = work(&RUNNING);
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(&game, Claim::Proof, 3, false, Some(mv(&game, "3l2k"))),
        &mut ledger,
        &mut EmptyAdvice,
    );
    let stats = ledger.stats;
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxImmediateDraw,
            key: key(&checked)
        })
    );
    assert_eq!(stats.contradictions(), 0);
}

#[test]
fn article_21_3_c_mate_can_depend_on_an_omitted_exhaustion_win() {
    let sfen = "K11/12/12/12/12/12/12/12/12/10R1/10I1/10pk b - 1";
    let early = game(sfen, "L0,P0,R1,E0");
    let mut terminal = early.clone();
    assert_eq!(
        play(&mut terminal, "2j1j"),
        GameStatus::Finished(win(BLACK, WinReason::Mate))
    );
    assert_eq!(proved(&early, 3, win(BLACK, WinReason::Mate)), ["2j1j"]);

    // 1l2k avoids the rook's line, but loses to E0 rather than escaping the mate.
    let mut capture_end = game(sfen, "L0,P0,R1,E0,E1");
    assert_eq!(play(&mut capture_end, "2j1j"), GameStatus::Ongoing);
    assert_eq!(
        play(&mut capture_end, "1l2k"),
        GameStatus::Finished(win(BLACK, WinReason::PieceExhaustion))
    );
    assert!(!capture_end.can_capture_last_royal());

    let (result, stats) = verified(&early, Claim::Disproof, 3, false);
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxImmediateWin,
            key: key(&terminal),
        })
    );
    assert_eq!(stats.contradictions(), 0);
    solver_unknown(
        &early,
        3,
        VerificationStatus::Rejected,
        MateReason::ApproxImmediateWin,
    );
}

#[test]
fn article_21_3_d_and_31_r1_fourfold_draw_evades_a_geometric_mate() {
    // The white rook alternates between checking and attacking the blocked pawn.
    // Black's rook moves also attack a piece, so neither player loses under R1.
    let pieces = [
        (sq(0, 0), BLACK, PieceKind::King),
        (sq(1, 8), BLACK, PieceKind::Rook),
        (sq(3, 9), BLACK, PieceKind::Rook),
        (sq(2, 9), BLACK, PieceKind::Pawn),
        (sq(0, 5), WHITE, PieceKind::Rook),
        (sq(2, 1), WHITE, PieceKind::GoldGeneral),
        (sq(1, 11), WHITE, PieceKind::Pawn),
        (sq(1, 1), WHITE, PieceKind::Pawn),
        (sq(1, 0), WHITE, PieceKind::Pawn),
        (sq(7, 9), WHITE, PieceKind::Pawn),
        (sq(7, 10), WHITE, PieceKind::Pawn),
        (sq(11, 0), WHITE, PieceKind::King),
    ];
    for alternative in [false, true] {
        let mut pieces = pieces.to_vec();
        if alternative {
            pieces.push((sq(4, 0), WHITE, PieceKind::Lion));
        }
        let mut game = Game::from_position(rules(E2), position(WHITE, &pieces));
        for text in [
            "12g10g", "11d11j", "10g12g", "11j11d", "12g10g", "11d11j", "10g12g", "11j11d",
            "12g10g", "9c9b",
        ] {
            assert_eq!(play(&mut game, text), GameStatus::Ongoing, "{text}");
        }
        let mut drawing = game.clone();
        assert_eq!(play(&mut drawing, "10g12g"), GameStatus::Ongoing);
        assert_eq!(
            play(&mut drawing, "9b9c"),
            GameStatus::Finished(draw(DrawReason::Repetition))
        );
        if alternative {
            // From 10l the lion attacks every square the black king can reach.
            let mut mated = game.clone();
            assert_eq!(
                play(&mut mated, "8l10l"),
                GameStatus::Finished(win(WHITE, WinReason::Mate))
            );
            assert_ne!(proved(&game, 3, win(WHITE, WinReason::Mate))[0], "10g12g");
            assert_ne!(
                solver_mate(&game, 3, win(WHITE, WinReason::Mate))[0],
                "10g12g"
            );
        } else {
            let fresh = Game::from_position(game.rules(), game.position().clone());
            assert_eq!(proved(&fresh, 1, win(WHITE, WinReason::Mate)), ["10g12g"]);
            assert_eq!(
                solver_mate(&fresh, 3, win(WHITE, WinReason::Mate)),
                ["10g12g"]
            );
            disproved(&game, 3);
            let mut ledger = work(&RUNNING);
            let result = verify(
                &mut super::super::ReuseTable::default(),
                request(&game, Claim::Proof, 3, false, Some(mv(&game, "10g12g"))),
                &mut ledger,
                &mut EmptyAdvice,
            );
            let stats = ledger.stats;
            assert_eq!(
                result,
                Verification::Rejected(Failure {
                    reason: MateReason::ApproxImmediateDraw,
                    key: key(&drawing),
                })
            );
            assert_eq!(stats.contradictions(), 0);
        }
    }
}

#[test]
fn article_31_r1_and_r3_second_occurrence_does_not_end_a_winning_branch() {
    let sfen = "11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1";
    for rules in [CAPTURE_END, "L0,P0,R3,E1,E2"] {
        let mut game = game(sfen, rules);
        for text in ["1a2a", "1c2c", "2a1a"] {
            assert_eq!(play(&mut game, text), GameStatus::Ongoing);
        }
        let mut repeated = game.clone();
        assert_eq!(play(&mut repeated, "2c1c"), GameStatus::Ongoing);
        assert_eq!(
            *repeated.repetition_key_history().last().unwrap(),
            repeated.repetition_key_history()[0]
        );
        proved(&game, 3, win(BLACK, WinReason::RoyalCapture));
        let (result, stats) = verified(&game, Claim::Disproof, 3, false);
        assert!(matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::NoWitness,
                ..
            })
        ));
        assert_eq!(stats.contradictions(), 0);
        solver_unknown(
            &game,
            3,
            VerificationStatus::Incomplete,
            MateReason::NoWitness,
        );
    }
}

#[test]
fn article_31_r2_history_can_remove_the_only_proving_check() {
    let sfen = "11k/9KI1/11R/12/12/12/12/12/12/12/12/12 w - 1";
    let mut repeated = game(sfen, "L0,P0,R2,E1,E2");
    for text in ["1a2a", "1c2c", "2a1a"] {
        assert_eq!(play(&mut repeated, text), GameStatus::Ongoing);
    }
    let fresh = Game::from_position(repeated.rules(), repeated.position().clone());
    proved(&fresh, 3, win(BLACK, WinReason::RoyalCapture));
    solver_mate(&fresh, 3, win(BLACK, WinReason::RoyalCapture));
    let checking = mv(&fresh, "2c1c");
    assert!(!repeated.legal_moves().contains(&checking));
    disproved(&repeated, 3);
    let (result, stats) = verified(&repeated, Claim::Proof, 5, false);
    assert!(
        matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::NoWitness,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(stats.contradictions(), 0);
}

#[test]
fn article_31_r1_r2_r3_defenders_escape_depends_on_the_history() {
    let sfen = "10R1/9K1k/11B/12/12/12/12/12/12/12/12/12 b - 1";
    for (rules, legal) in [
        ("L0,P0,R1,E1,E2", true),
        ("L0,P0,R2,E1,E2", false),
        ("L0,P0,R3,E1,E2", true),
    ] {
        let mut with_history = game(sfen, rules);
        for text in ["2a2c", "1b1a"] {
            assert_eq!(play(&mut with_history, text), GameStatus::Ongoing);
        }
        if legal {
            assert_eq!(reference(&with_history, 3), Reference::Unknown);
            let (result, stats) = verified(&with_history, Claim::Disproof, 3, false);
            assert!(matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::NoWitness,
                    ..
                })
            ));
            assert_eq!(stats.contradictions(), 0);
            solver_unknown(
                &with_history,
                3,
                VerificationStatus::Incomplete,
                MateReason::MaxPly,
            );
        } else {
            proved(&with_history, 3, win(BLACK, WinReason::RoyalCapture));
            solver_mate(&with_history, 3, win(BLACK, WinReason::RoyalCapture));
            let (result, stats) = verified(&with_history, Claim::Disproof, 3, false);
            assert!(matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::NoWitness,
                    ..
                })
            ));
            assert_eq!(stats.contradictions(), 0);
        }
        let mut fresh = Game::from_position(with_history.rules(), with_history.position().clone());
        assert_eq!(play(&mut fresh, "2c2a"), GameStatus::Ongoing);
        assert_eq!(play(&mut with_history, "2c2a"), GameStatus::Ongoing);
        let escape = mv(&fresh, "1a1b");
        assert!(fresh.legal_moves().contains(&escape));
        assert_eq!(with_history.legal_moves().contains(&escape), legal);
        assert_eq!(with_history.position(), fresh.position());
        assert_eq!(fresh.play(escape), Ok(GameStatus::Ongoing));
        assert!(!fresh.can_capture_last_royal());
    }
}

#[test]
fn article_23_3_and_31_r2_every_defender_reply_can_be_forbidden() {
    let mut pieces = vec![
        (sq(0, 0), BLACK, PieceKind::GoBetween),
        (sq(11, 11), BLACK, PieceKind::King),
        (sq(10, 10), BLACK, PieceKind::Pawn),
        (sq(10, 11), BLACK, PieceKind::Pawn),
        (sq(11, 10), BLACK, PieceKind::Pawn),
        (sq(9, 9), WHITE, PieceKind::Lion),
        (sq(5, 5), WHITE, PieceKind::King),
    ];
    pieces.extend((2..=11).map(|rank| (sq(0, rank), BLACK, PieceKind::Pawn)));
    let rules = rules("L0,P0,R2,E1,E2");
    let mut game = Game::from_position(rules, position(WHITE, &pieces));
    assert_eq!(play(&mut game, "3c4c"), GameStatus::Ongoing);
    assert_eq!(play(&mut game, "12l12k"), GameStatus::Ongoing);
    let mut with_history = game.clone();
    assert_eq!(
        play(&mut with_history, "4c3c"),
        GameStatus::Finished(win(WHITE, WinReason::Stalemate))
    );
    proved(&game, 1, win(WHITE, WinReason::Stalemate));
    assert_eq!(
        solver_mate(&game, 2, win(WHITE, WinReason::Stalemate)),
        ["4c3c"]
    );
    let (result, stats) = verified(&game, Claim::Disproof, 1, false);
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxRepetition,
            key: key(&with_history),
        })
    );
    assert_eq!(stats.contradictions(), 0);
    let mut fresh = Game::from_position(rules, game.position().clone());
    assert_eq!(play(&mut fresh, "4c3c"), GameStatus::Ongoing);
    assert_eq!(fresh.legal_moves(), [mv(&fresh, "12k12l")]);
}

#[test]
fn article_24_1_d_and_31_r1_only_r1_includes_promotion_rights_in_identity() {
    // The dead lance's deferred right expires on Black's next turn. The
    // checking rook moves only within Black's home ranks, so it cannot promote.
    let sfen = "L11/12/12/12/12/12/12/12/12/11R/9KI1/11k w - 1 12a";
    let cycle = ["1l2l", "1j2j", "2l1l", "2j1j"];
    for repetition in [RepetitionRule::R1, RepetitionRule::R2, RepetitionRule::R3] {
        let setup = game(sfen, "L0,P2,R1,E1,E2");
        let mut game = Game::from_position(
            Rules {
                repetition,
                ..setup.rules()
            },
            setup.position().clone(),
        );
        for text in &cycle[..3] {
            assert_eq!(play(&mut game, text), GameStatus::Ongoing);
        }
        let check = mv(&game, cycle[3]);
        let mut reunited = game.position().clone();
        reunited.make_move_unchecked(check, game.rules().moves);
        assert_eq!(reunited.zobrist(), setup.position().zobrist());
        assert_ne!(reunited.rights_zobrist(), setup.position().rights_zobrist());
        assert_eq!(
            repetition_key(repetition, &reunited) == game.repetition_key_history()[0],
            repetition != RepetitionRule::R1
        );
        let check_is_legal = repetition != RepetitionRule::R2;
        assert_eq!(game.legal_moves().contains(&check), check_is_legal);
        if check_is_legal {
            assert_eq!(
                proved(&game, 3, win(BLACK, WinReason::RoyalCapture))[0],
                cycle[3]
            );
            if repetition == RepetitionRule::R1 {
                assert_eq!(
                    solver_mate(&game, 3, win(BLACK, WinReason::RoyalCapture))[0],
                    cycle[3]
                );
            } else {
                solver_unknown(
                    &game,
                    3,
                    VerificationStatus::Incomplete,
                    MateReason::NoWitness,
                );
            }
        } else {
            assert_repetition_blocks_proof(&game);
        }
        if repetition == RepetitionRule::R3 {
            assert_eq!(game.play(check), Ok(GameStatus::Ongoing));
            for text in cycle.into_iter().chain(cycle[..3].iter().copied()) {
                assert_eq!(play(&mut game, text), GameStatus::Ongoing);
            }
            assert!(!game.legal_moves().contains(&check));
            assert_repetition_blocks_proof(&game);
        }
    }
}

fn assert_repetition_blocks_proof(game: &Game) {
    disproved(game, 3);
    let (result, stats) = verified(game, Claim::Proof, 3, false);
    assert!(
        matches!(
            result,
            Verification::Incomplete(Failure {
                reason: MateReason::NoWitness,
                ..
            })
        ),
        "{result:?}"
    );
    assert_eq!(stats.contradictions(), 0);
}

#[test]
fn a_direct_royal_capture_at_the_ply_limit_still_contradicts_a_disproof() {
    let game = game("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1", CAPTURE_END);
    let mut terminal = game.clone();
    assert_eq!(
        play(&mut terminal, "1b1a"),
        GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
    );
    let (result, stats) = verified(&game, Claim::Disproof, 1, true);
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::Contradiction,
            key: key(&terminal)
        })
    );
    assert!(stats.contradictions() >= 1);
}

#[test]
fn a_last_budgeted_terminal_visit_is_kept_but_the_next_child_is_not_started() {
    let game = game("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1", CAPTURE_END);
    let mut ledger = work(&RUNNING);
    ledger.limit = 1;
    let capture = mv(&game, "1b1a");
    assert_eq!(
        verify(
            &mut super::super::ReuseTable::default(),
            request(&game, Claim::Proof, 1, false, None),
            &mut ledger,
            &mut EmptyAdvice,
        ),
        Verification::Passed(Verified {
            disproof_line: vec![],
            height: 1,
            root_move: Some(capture),
            upper_bound_line: vec![capture]
        })
    );
    assert_eq!(ledger.stats.verifier_positions(), 1);
    let game = self::game(BOUNDARY, CAPTURE_END);
    let mut ledger = work(&RUNNING);
    ledger.limit = 1;
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(&game, Claim::Proof, 5, false, None),
        &mut ledger,
        &mut EmptyAdvice,
    );
    assert!(matches!(
        result,
        Verification::Incomplete(Failure {
            reason: MateReason::NodeBudget,
            ..
        })
    ));
    assert_eq!(ledger.stats.verifier_positions(), 1);
}

#[test]
fn a_poll_stop_does_not_start_another_candidate_and_progress_uses_shared_visits() {
    use crate::search::clock::test_support::ManualClock;

    let game = game("11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1", CAPTURE_END);
    for boundary in [4_096, 65_536] {
        let stop = AtomicBool::new(false);
        let clock = ManualClock::new(Duration::from_millis(3));
        let mut depths = Vec::new();
        let mut progress = Vec::new();
        let mut poll = |ply| {
            depths.push(ply);
            clock.set(Duration::from_millis(5));
            stop.store(true, Ordering::Relaxed);
        };
        let mut notify = |snapshot| progress.push(snapshot);
        let mut ledger = work(&stop);
        ledger.limit = boundary + 1;
        ledger.stats.visits = boundary - 1;
        ledger.stats.expanded_nodes = 11;
        ledger.clock = &clock;
        ledger.on_poll = Some(&mut poll);
        ledger.on_progress = Some(&mut notify);
        let mut solver = MateSolver::with_entry_count(2).unwrap();
        solver.table.advance();
        let mut adviser = Dfpn::new(&mut solver.table, BLACK, game.rules().moves);
        let result = verify(
            &mut super::super::ReuseTable::default(),
            request(&game, Claim::Proof, 1, false, None),
            &mut ledger,
            &mut adviser,
        );
        assert!(
            matches!(
                result,
                Verification::Incomplete(Failure {
                    reason: MateReason::Stopped,
                    ..
                })
            ),
            "visit {boundary}: {result:?}"
        );
        assert_eq!(ledger.stats.verifier_positions(), 0, "visit {boundary}");
        assert_eq!(
            ledger.stats.verify_duration(),
            Duration::from_millis(2),
            "visit {boundary}"
        );
        assert_eq!(depths, [1], "visit {boundary}");
        let notification = (boundary == 65_536).then_some(MateProgress {
            visits: boundary,
            expanded_nodes: 11,
            elapsed: Duration::from_millis(5),
            stage: None,
        });
        assert_eq!(progress, notification.as_slice(), "visit {boundary}");
        stop.store(false, Ordering::Relaxed);
        let result = solver
            .solve(&game, MateGoal::Any, 2, NonZeroU32::MIN, &stop, &clock)
            .unwrap();
        assert_eq!(
            result.verified_status(),
            MateStatus::Mate,
            "visit {boundary}"
        );
    }
}

#[test]
fn a_contradicted_claim_stays_counted_when_unadvised_checks_remain_ongoing() {
    struct Table(Move);
    impl Advice for Table {
        fn lookup(&mut self, _: &mut Position, mv: Move, _: u32) -> Option<(Claim, u32)> {
            let claim = if mv == self.0 {
                Claim::Proof
            } else {
                Claim::Disproof
            };
            Some((claim, 0))
        }

        fn research(
            &mut self,
            _: Research<'_>,
            _: &mut Work<'_, '_, '_>,
        ) -> Option<(Claim, Option<Move>, bool)> {
            panic!("all successors have a table entry");
        }
    }
    let game = game(BOUNDARY, CAPTURE_END);
    let mut table = Table(mv(&game, "3b2a"));
    let mut ledger = work(&RUNNING);
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(&game, Claim::Proof, 3, false, None),
        &mut ledger,
        &mut table,
    );
    assert_eq!(
        result,
        Verification::Incomplete(Failure {
            reason: MateReason::NoWitness,
            key: key(&game)
        })
    );
    assert_eq!(ledger.stats.contradictions(), 1);
}

#[test]
fn an_incomplete_advised_check_does_not_prevent_a_later_proof() {
    struct Table(Move);
    impl Advice for Table {
        fn lookup(&mut self, _: &mut Position, mv: Move, _: u32) -> Option<(Claim, u32)> {
            let claim = if mv == self.0 {
                Claim::Proof
            } else {
                Claim::Disproof
            };
            Some((claim, 0))
        }

        fn research(
            &mut self,
            _: Research<'_>,
            _: &mut Work<'_, '_, '_>,
        ) -> Option<(Claim, Option<Move>, bool)> {
            panic!("all successors have a table entry");
        }
    }
    let game = game(BOUNDARY, E2);
    let incomplete = mv(&game, "3b2a");
    let mut after = game.clone();
    assert_eq!(after.play(incomplete), Ok(GameStatus::Ongoing));
    let mut table = Table(incomplete);
    let mut ledger = work(&RUNNING);
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(&game, Claim::Proof, 1, false, None),
        &mut ledger,
        &mut table,
    );
    assert!(
        matches!(result, Verification::Passed(Verified { upper_bound_line, .. })
            if upper_bound_line == [mv(&game, "2c1c")])
    );
    assert_eq!(ledger.stats.verifier_positions(), 2);
    assert_eq!(ledger.stats.contradictions(), 0);
}

#[test]
fn a_universal_node_still_rejects_after_an_incomplete_child() {
    // The go-between checks first but leaves White's pawn on the board. The
    // bishop's later check takes that pawn, so White loses immediately under E3.
    let game = game(
        "K11/12/12/12/12/12/12/7B4/12/9p1I/12/11k b - 1",
        "L0,P0,R1,E1,E3",
    );
    let generator = MoveGenerator::new(game.rules().moves);
    let checks: Vec<_> = game
        .legal_moves()
        .into_iter()
        .filter(|&mv| game.position().gives_check(&generator, mv))
        .collect();
    assert_eq!(checks, [mv(&game, "1j1k"), mv(&game, "5h3j")]);
    let mut incomplete = game.clone();
    assert_eq!(play(&mut incomplete, "1j1k"), GameStatus::Ongoing);
    let mut terminal = game.clone();
    assert_eq!(
        play(&mut terminal, "5h3j"),
        GameStatus::Finished(win(BLACK, WinReason::BareKing))
    );
    let mut ledger = work(&RUNNING);
    ledger.limit = 1;
    assert_eq!(
        verify(
            &mut super::super::ReuseTable::default(),
            request(&game, Claim::Disproof, 1, true, None),
            &mut ledger,
            &mut EmptyAdvice,
        ),
        Verification::Incomplete(Failure {
            reason: MateReason::NodeBudget,
            key: key(&game)
        })
    );
    let mut ledger = work(&RUNNING);
    ledger.limit = 2;
    let result = verify(
        &mut super::super::ReuseTable::default(),
        request(&game, Claim::Disproof, 1, true, None),
        &mut ledger,
        &mut EmptyAdvice,
    );
    assert_eq!(
        result,
        Verification::Rejected(Failure {
            reason: MateReason::ApproxImmediateWin,
            key: key(&terminal),
        })
    );
    assert_eq!(ledger.stats.verifier_positions(), 2);
    assert_eq!(ledger.stats.contradictions(), 0);
}

const CHECK_CYCLE: &str = "11k/12/12/10R1/12/12/12/12/12/12/12/K11 b - 1";

#[test]
fn article_31_r1_a_checking_cycle_closes_a_disproof_before_fourfold_repetition() {
    let game = game(CHECK_CYCLE, CAPTURE_END);
    let mut returned = game.clone();
    for text in ["2d1d", "1a2a", "1d2d", "2a1a"] {
        assert_eq!(play(&mut returned, text), GameStatus::Ongoing);
    }
    assert_eq!(returned.position(), game.position());
    assert_eq!(reference(&game, 13), Reference::Disproved);
    let result = solve(&game, 5);
    assert_eq!(result.verified_status(), MateStatus::NoMate, "{result:?}");
}

#[test]
fn article_31_r1_mate_solver_agrees_with_all_decisive_reference_results() {
    const CHOICE: &str = "12/11k/12/10R1/12/12/12/12/12/12/12/K11 b - 1";
    const TWO_RETURNS: &str = "11k/12/10R1/12/12/12/12/12/12/12/12/K11 b - 1";

    // Leaving the king on file 1 loses to the rook, but leaving the file
    // lets White return to the root when Black checks again.
    let choice = game(CHOICE, CAPTURE_END);
    let mut loses = choice.clone();
    for text in ["2d1d", "1b1a"] {
        assert_eq!(play(&mut loses, text), GameStatus::Ongoing);
    }
    assert_eq!(
        play(&mut loses, "1d1a"),
        GameStatus::Finished(win(BLACK, WinReason::RoyalCapture))
    );
    let mut returns = choice.clone();
    for text in ["2d1d", "1b2a", "1d2d", "2a1b"] {
        assert_eq!(play(&mut returns, text), GameStatus::Ongoing);
    }
    assert_eq!(returns.position(), choice.position());

    let two_returns = game(TWO_RETURNS, CAPTURE_END);
    for replies in [["1a2a", "2a1a"], ["1a2b", "2b1a"]] {
        let mut returns = two_returns.clone();
        for text in ["2c1c", replies[0], "1c2c", replies[1]] {
            assert_eq!(play(&mut returns, text), GameStatus::Ongoing);
        }
        assert_eq!(returns.position(), two_returns.position());
    }

    let cases = [
        (
            "checking cycle",
            CHECK_CYCLE,
            CAPTURE_END,
            13,
            Some(MateStatus::NoMate),
        ),
        ("depth-limited cycle", CHECK_CYCLE, CAPTURE_END, 4, None),
        (
            "losing reply or return",
            CHOICE,
            CAPTURE_END,
            13,
            Some(MateStatus::NoMate),
        ),
        (
            "two ways to return",
            TWO_RETURNS,
            CAPTURE_END,
            13,
            Some(MateStatus::NoMate),
        ),
        (
            "checking cycle with a separate mate",
            "10k1/12/12/7N3R/6B5/12/12/12/12/12/12/K11 b - 1",
            CAPTURE_END,
            3,
            Some(MateStatus::Mate),
        ),
        (
            "a second royal prevents a mate",
            "11k/9KI1/10R1/12/12/12/12/3e8/12/12/12/12 b - 1",
            CAPTURE_END,
            3,
            Some(MateStatus::NoMate),
        ),
        (
            "a lion mates despite promotion to prince",
            "K9R1/12/12/12/12/12/12/11e/12/11k/12/8N3 b - 1",
            CAPTURE_END,
            3,
            Some(MateStatus::Mate),
        ),
    ];
    let mut matched = 0;
    for (name, sfen, rules, cap, expected) in cases {
        let game = game(sfen, rules);
        let reference = match reference(&game, cap) {
            Reference::Proved(_) => Some(MateStatus::Mate),
            Reference::Disproved => Some(MateStatus::NoMate),
            Reference::Unknown => None,
        };
        assert_eq!(reference, expected, "{name}: unexpected reference result");
        let Some(expected) = reference else {
            continue;
        };
        let result = solve(&game, cap);
        assert_eq!(result.verified_status(), expected, "{name}: {result:?}");
        matched += 1;
    }
    assert_eq!(matched, 6, "only decisive reference cases count as matches");
}

mod core;
mod corpus;
