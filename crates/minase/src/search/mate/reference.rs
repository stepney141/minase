use std::num::NonZeroU32;

use minase_core::{Color, Game, GameError, GameResult, Move, MoveGenerator, WinReason};

use super::{MateSolveError, validate_root};
use crate::search::alphabeta::royal::captures_last_royal;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Reference {
    Proved(Vec<Move>),
    Disproved,
    Unknown,
}

// Counts the root and every replayed child, including moves examined and found not to give check.
pub(super) fn search(game: &Game, max_ply: NonZeroU32) -> Result<(Reference, u64), MateSolveError> {
    validate_root(game, max_ply)?;
    let generator = MoveGenerator::new(game.rules().moves);
    let mut visits = 1;
    let result = visit(
        game,
        &generator,
        game.position().side_to_move(),
        max_ply.get(),
        &mut visits,
    );
    Ok((result, visits))
}

fn visit(
    game: &Game,
    generator: &MoveGenerator,
    attacker: Color,
    remaining: u32,
    visits: &mut u64,
) -> Reference {
    match game.result() {
        Some(GameResult::Win { winner, .. }) if winner == attacker => {
            return Reference::Proved(Vec::new());
        }
        Some(_) => return Reference::Disproved,
        None => {}
    }
    if remaining == 0 {
        return Reference::Unknown;
    }

    let attacking = game.position().side_to_move() == attacker;
    let mut first_reply = Vec::new();
    let mut unknown = false;
    let mut moves = game.legal_moves();
    if !attacking && moves.is_empty() {
        // An ongoing defender node without a move is still a win under Article 23.
        return Reference::Proved(Vec::new());
    }
    if attacking
        && let Some(index) = moves
            .iter()
            .position(|&mv| captures_last_royal(game.position(), mv))
    {
        moves.swap(0, index);
    }
    for (index, mv) in moves.into_iter().enumerate() {
        let mut child = game.clone();
        *visits += 1;
        child
            .play(mv)
            .expect("the referee must accept its own legal move");
        if attacking && !is_attack_candidate(&child, attacker, generator) {
            continue;
        }
        match visit(&child, generator, attacker, remaining - 1, visits) {
            Reference::Proved(mut line) if attacking || index == 0 => {
                line.insert(0, mv);
                if attacking {
                    return Reference::Proved(line);
                }
                first_reply = line;
            }
            Reference::Proved(_) => {}
            Reference::Disproved if !attacking => return Reference::Disproved,
            Reference::Disproved => {}
            Reference::Unknown => unknown = true,
        }
    }

    if unknown {
        Reference::Unknown
    } else if attacking {
        Reference::Disproved
    } else {
        Reference::Proved(first_reply)
    }
}

fn is_attack_candidate(child: &Game, attacker: Color, generator: &MoveGenerator) -> bool {
    matches!(
        child.result(),
        Some(GameResult::Win { winner, reason: WinReason::RoyalCapture }) if winner == attacker
    ) || child.position().is_in_check(generator)
}

fn legal_child(game: &Game, mv: Move) -> Game {
    let mut child = game.clone();
    child
        .play(mv)
        .expect("the referee must accept its own legal move");
    child
}

// Unlike `search`, a position still ongoing at the bound is a disproof of this
// bounded proposition, not an unknown result.
pub(super) fn mates_within(game: &Game, attacker: Color, limit: u32) -> bool {
    let generator = MoveGenerator::new(game.rules().moves);
    bounded_mate(game, attacker, limit, &generator)
}

fn bounded_mate(game: &Game, attacker: Color, limit: u32, generator: &MoveGenerator) -> bool {
    if let Some(result) = game.result() {
        return matches!(result, GameResult::Win { winner, .. } if winner == attacker);
    }
    if limit == 0 {
        return false;
    }

    let mut children = game
        .legal_moves()
        .into_iter()
        .map(|mv| legal_child(game, mv));
    if game.position().side_to_move() == attacker {
        children.any(|child| {
            is_attack_candidate(&child, attacker, generator)
                && bounded_mate(&child, attacker, limit - 1, generator)
        })
    } else {
        children.all(|child| bounded_mate(&child, attacker, limit - 1, generator))
    }
}

pub(super) fn shortest_mate_plies(game: &Game, attacker: Color, max_ply: u32) -> Option<u32> {
    (0..=max_ply).find(|&limit| mates_within(game, attacker, limit))
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum LineError {
    RejectedMove(GameError),
    NonCheckingAttack(Move),
    NotAnAttackerWin(Option<GameResult>),
}

pub(super) fn play_line_move(
    game: &mut Game,
    attacker: Color,
    mv: Move,
    generator: &MoveGenerator,
) -> Result<(), LineError> {
    let attacking = game.position().side_to_move() == attacker;
    game.play(mv).map_err(LineError::RejectedMove)?;
    if attacking && !is_attack_candidate(game, attacker, generator) {
        return Err(LineError::NonCheckingAttack(mv));
    }
    Ok(())
}

pub(super) fn line_remaining_plies(
    game: &Game,
    attacker: Color,
    line: &[Move],
    max_ply: u32,
) -> Result<Vec<Option<u32>>, LineError> {
    let generator = MoveGenerator::new(game.rules().moves);
    let mut current = game.clone();
    let mut remaining = max_ply;
    let mut plies = Vec::with_capacity(line.len() + 1);
    for &mv in line {
        plies.push(shortest_mate_plies(&current, attacker, remaining));
        play_line_move(&mut current, attacker, mv, &generator)?;
        remaining = remaining.saturating_sub(1);
    }
    plies.push(shortest_mate_plies(&current, attacker, remaining));
    Ok(plies)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CookBranch {
    pub(super) ply: u32,
    pub(super) mv: Move,
    pub(super) plies: u32,
}

pub(super) fn cooks(
    game: &Game,
    main_line: &[Move],
    extra_plies: u32,
    count_final_move: bool,
) -> Result<Vec<CookBranch>, LineError> {
    let attacker = game.position().side_to_move();
    let generator = MoveGenerator::new(game.rules().moves);
    let n_shortest = u32::try_from(main_line.len()).expect("main line length must fit in u32");
    let limit = n_shortest
        .checked_add(extra_plies)
        .expect("cook ply limit must fit in u32");
    let count_final_move = count_final_move || n_shortest == 1;
    let mut current = game.clone();
    let mut branches = Vec::new();

    for (ply, &main_move) in (0..n_shortest).zip(main_line) {
        if current.position().side_to_move() == attacker {
            for mv in current
                .legal_moves()
                .into_iter()
                .filter(|&mv| mv != main_move)
            {
                let after = legal_child(&current, mv);
                if !is_attack_candidate(&after, attacker, &generator) {
                    continue;
                }
                let remaining = match after.result() {
                    Some(GameResult::Win { winner, .. })
                        if winner == attacker && count_final_move =>
                    {
                        Some(0)
                    }
                    Some(_) => None,
                    None => shortest_mate_plies(&after, attacker, limit - ply - 1),
                };
                if let Some(remaining) = remaining {
                    branches.push(CookBranch {
                        ply,
                        mv,
                        plies: ply + 1 + remaining,
                    });
                }
            }
        }
        play_line_move(&mut current, attacker, main_move, &generator)?;
    }

    let result = current.result();
    if !matches!(result, Some(GameResult::Win { winner, .. }) if winner == attacker) {
        return Err(LineError::NotAnAttackerWin(result));
    }
    Ok(branches)
}

mod tests {
    use minase_core::Color::{Black, White};
    use minase_core::notation::{sfen::parse_extended_sfen, usi};
    use minase_core::rules::parse_rule_set;
    use minase_core::{
        Game, GameError, GameResult, GameStatus, IllegalMoveCause, Move, Rules, WinReason,
    };

    use super::{
        CookBranch, LineError, cooks, line_remaining_plies, mates_within, shortest_mate_plies,
    };

    const BOUNDARY: &str = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
    const NONCHECKING_MATE: &str = "11k/9R2/9K2/12/12/12/12/12/12/12/12/12 b - 1";
    const E2: &str = "L0,P0,R1,E2";
    const CAPTURE_END: &str = "L0,P0,R1,E1,E2";

    fn game(sfen: &str, codes: &str) -> Game {
        let rules = Rules::from_codes(&parse_rule_set(codes).unwrap()).unwrap();
        let position = parse_extended_sfen(sfen, rules.moves)
            .unwrap()
            .restore_position()
            .unwrap();
        Game::from_position(rules, position)
    }

    fn mv(game: &Game, text: &str) -> Move {
        usi::parse(game.position(), text).unwrap()
    }

    #[test]
    fn article_21_adjudication_takes_precedence_over_zero_bound() {
        let mut won = game(BOUNDARY, E2);
        let mut drawn = won.clone();
        let finishing_move = mv(&won, "2c1c");
        assert_eq!(
            won.play(finishing_move),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Black,
                reason: WinReason::Mate,
            }))
        );
        assert!(mates_within(&won, Black, 0));
        assert_eq!(shortest_mate_plies(&won, Black, 0), Some(0));
        assert!(!mates_within(&won, White, 0));
        assert!(!mates_within(&won, White, 2));

        drawn.agree_draw().unwrap();
        assert!(!mates_within(&drawn, Black, 0));
        assert!(!mates_within(&drawn, Black, 2));
    }

    #[test]
    fn ongoing_game_is_not_mated_at_bound_zero() {
        let root = game(BOUNDARY, E2);
        assert!(!mates_within(&root, Black, 0));
        assert_eq!(shortest_mate_plies(&root, Black, 0), None);
    }

    #[test]
    fn article_32_e1_counts_until_actual_royal_capture() {
        let mate_end = game(BOUNDARY, E2);
        assert!(mates_within(&mate_end, Black, 1));
        assert_eq!(shortest_mate_plies(&mate_end, Black, 3), Some(1));

        let capture_end = game(BOUNDARY, CAPTURE_END);
        assert!(!mates_within(&capture_end, Black, 1));
        assert!(!mates_within(&capture_end, Black, 2));
        assert!(mates_within(&capture_end, Black, 3));
        assert_eq!(shortest_mate_plies(&capture_end, Black, 3), Some(3));
    }

    #[test]
    fn article_21_5_lion_captures_both_royals_in_one_ply() {
        let root = game(
            "11k/11+e/10N1/12/12/12/12/12/12/12/12/K11 b - 1",
            CAPTURE_END,
        );
        assert_eq!(shortest_mate_plies(&root, Black, 2), Some(1));
    }

    #[test]
    fn article_8_7_check_against_two_existing_royals_can_mate_in_one_ply() {
        let sfen = "K11/12/12/12/12/12/12/12/8N3/9N2/9p2/9p+ek b - 1";
        let mate_end = game(sfen, E2);
        assert!(mates_within(&mate_end, Black, 1));
        assert_eq!(shortest_mate_plies(&mate_end, Black, 1), Some(1));
        assert_eq!(
            line_remaining_plies(&mate_end, Black, &[mv(&mate_end, "4i2k")], 1).unwrap(),
            [Some(1), Some(0)]
        );

        let capture_end = game(sfen, CAPTURE_END);
        assert!(!mates_within(&capture_end, Black, 2));
        assert_eq!(shortest_mate_plies(&capture_end, Black, 3), Some(3));
    }

    #[test]
    fn articles_8_7_and_20_2_promotion_does_not_escape_dual_capture_mate() {
        // 4l2j checks, and the lion can still take both royals after 1h1i+.
        let sfen = "K9R1/12/12/12/12/12/12/11e/12/11k/12/8N3 b - 1";
        let mate_end = game(sfen, E2);
        assert_eq!(shortest_mate_plies(&mate_end, Black, 1), Some(1));

        let capture_end = game(sfen, CAPTURE_END);
        assert!(!mates_within(&capture_end, Black, 2));
        assert!(mates_within(&capture_end, Black, 3));
        assert_eq!(shortest_mate_plies(&capture_end, Black, 3), Some(3));
    }

    #[test]
    fn articles_8_1_and_8_7_separate_attacks_on_two_royals_are_not_check() {
        let root = game(
            "11k/+e11/12/1R9R/12/12/12/12/12/12/12/6K5 b - 1",
            CAPTURE_END,
        );
        let separate_attack = mv(&root, "11d12d");
        let mut after = root.clone();
        assert_eq!(after.play(separate_attack), Ok(GameStatus::Ongoing));
        assert_eq!(
            line_remaining_plies(&root, Black, &[separate_attack], 2),
            Err(LineError::NonCheckingAttack(separate_attack))
        );
        assert!(!mates_within(&root, Black, 1));
        assert!(!mates_within(&root, Black, 2));
    }

    #[test]
    fn articles_8_7_and_23_separate_attacks_do_not_make_stalemate_a_candidate() {
        // The rooks can attack the two boxed-in royals, but not take both
        // in one move.
        let root = game("9R1R/12/12/12/12/12/12/12/12/12/pp8pp/+ep8pk b - 1", E2);
        let mut after = root.clone();
        assert_eq!(
            after.play(mv(&root, "3a12a")),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Black,
                reason: WinReason::Stalemate,
            }))
        );
        assert!(!mates_within(&root, Black, 1));
        assert_eq!(shortest_mate_plies(&root, Black, 2), None);
    }

    #[test]
    fn article_21_3_nonchecking_mate_is_not_a_candidate() {
        // 3b2b covers every escape without attacking the king on 1a.
        let root = game(NONCHECKING_MATE, E2);
        let mut after = root.clone();
        assert_eq!(
            after.play(mv(&root, "3b2b")),
            Ok(GameStatus::Finished(GameResult::Win {
                winner: Black,
                reason: WinReason::Mate,
            }))
        );
        assert!(!mates_within(&root, Black, 1));
        assert_eq!(shortest_mate_plies(&root, Black, 3), None);
    }

    #[test]
    fn article_22_1_defenders_move_can_end_mate_in_two_plies() {
        let root = game(
            "K11/12/12/12/12/12/12/12/12/9B2/10pL/10pk b - 1",
            "L0,P0,R1,E0,E1",
        );
        let line = [mv(&root, "3j2k"), mv(&root, "1l1k")];
        assert!(!mates_within(&root, Black, 1));
        assert!(mates_within(&root, Black, 2));
        assert_eq!(shortest_mate_plies(&root, Black, 3), Some(2));
        assert_eq!(
            line_remaining_plies(&root, Black, &line, 3).unwrap(),
            [Some(2), Some(1), Some(0)]
        );
        assert_eq!(
            line_remaining_plies(&root, Black, &line, 1).unwrap(),
            [None, None, Some(0)]
        );
    }

    #[test]
    fn defenders_turn_retains_original_attacker() {
        let mut after = game(BOUNDARY, CAPTURE_END);
        let check = mv(&after, "2c1c");
        assert_eq!(after.play(check), Ok(GameStatus::Ongoing));
        assert!(!mates_within(&after, Black, 1));
        assert!(mates_within(&after, Black, 2));
        assert_eq!(shortest_mate_plies(&after, Black, 3), Some(2));
    }

    #[test]
    fn article_23_1_ongoing_defender_without_legal_moves_vacuously_satisfies_positive_bound() {
        // The king on 1a is surrounded by friendly pieces. The pawns on 1b and
        // 2b cannot advance, and the pawn on 2a is on its last rank.
        let root = game("10PK/10PP/12/12/12/12/12/12/12/12/12/k11 b - 1", E2);
        assert!(!mates_within(&root, White, 0));
        assert!(mates_within(&root, White, 1));
        assert!(!mates_within(&root, Black, 1));
    }

    #[test]
    fn line_remaining_plies_rejects_illegal_move() {
        let root = game(BOUNDARY, E2);
        let illegal = mv(&root, "2c1b");
        assert_eq!(
            line_remaining_plies(&root, Black, &[illegal], 1),
            Err(LineError::RejectedMove(GameError::IllegalMove {
                mv: illegal,
                cause: IllegalMoveCause::Movement,
            }))
        );
    }

    #[test]
    fn articles_8_1_and_21_3_line_remaining_plies_rejects_nonchecking_mate() {
        let root = game(NONCHECKING_MATE, E2);
        let nonchecking = mv(&root, "3b2b");
        assert_eq!(
            line_remaining_plies(&root, Black, &[nonchecking], 1),
            Err(LineError::NonCheckingAttack(nonchecking))
        );
    }

    #[test]
    fn cooks_rejects_line_ending_before_adjudication() {
        let root = game(BOUNDARY, CAPTURE_END);
        assert_eq!(
            cooks(&root, &[mv(&root, "2c1c")], 0, false),
            Err(LineError::NotAnAttackerWin(None))
        );
    }

    #[test]
    fn one_ply_mate_always_counts_alternative_finish() {
        let root = game("11k/9G2/10R1/8R3/12/12/12/12/12/12/12/12 b - 1", E2);
        let main_line = [mv(&root, "2c1c")];
        let branch = CookBranch {
            ply: 0,
            mv: mv(&root, "4d1d"),
            plies: 1,
        };
        for count_final_move in [false, true] {
            assert!(
                cooks(&root, &main_line, 0, count_final_move)
                    .unwrap()
                    .contains(&branch)
            );
        }
    }

    #[test]
    fn same_length_cook_before_final_move_needs_no_extension() {
        // Either rook move uncovers the queen's check along 4d–1a; the rook
        // and queen can finish in one more attacking move against any reply.
        let root = game("11k/10R1/12/8Q3/12/12/12/12/12/12/12/12 b - 1", E2);
        let main_line = ["2b2c", "1a1b", "4d1d"].map(|text| mv(&root, text));
        assert!(
            cooks(&root, &main_line, 0, false)
                .unwrap()
                .contains(&CookBranch {
                    ply: 0,
                    mv: mv(&root, "2b3b"),
                    plies: 3,
                })
        );
    }

    #[test]
    fn alternative_finish_in_three_ply_mate_is_optional() {
        // Only 3a2a forces mate within three plies; White can escape to 1b.
        // Against 1a2b, either promoted attacker can capture the king.
        let root = game("9+P1k/12/10+G1/12/12/12/12/12/12/12/12/12 b - 1", E2);
        let main_line = ["3a2a", "1a2b", "2a2b"].map(|text| mv(&root, text));
        assert!(cooks(&root, &main_line, 0, false).unwrap().is_empty());
        assert_eq!(
            cooks(&root, &main_line, 0, true).unwrap(),
            [CookBranch {
                ply: 2,
                mv: mv(&root, "2c2b"),
                plies: 3,
            }]
        );
    }

    #[test]
    fn five_ply_cook_of_three_ply_mate_needs_two_extra_plies() {
        // 2d1c leaves only 1a2a as an escape and 3d3a then mates.
        // 2d1d lets the king escape to 2a or 2b and needs a further check
        // (1d2c against 1a2a, for example) before the last attacking move.
        let root = game("11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1", E2);
        let main_line = ["2d1c", "1a2a", "3d3a"].map(|text| mv(&root, text));
        assert_eq!(
            line_remaining_plies(&root, Black, &main_line, 3).unwrap(),
            [Some(3), Some(2), Some(1), Some(0)]
        );
        assert!(cooks(&root, &main_line, 0, false).unwrap().is_empty());
        assert!(cooks(&root, &main_line, 1, false).unwrap().is_empty());

        // On the last attacking turn, 1c2c lets the king escape back to 1a,
        // where 3d1d mates. This is not an alternative immediate finish.
        for count_final_move in [false, true] {
            let branches = cooks(&root, &main_line, 2, count_final_move).unwrap();
            assert!(branches.contains(&CookBranch {
                ply: 0,
                mv: mv(&root, "2d1d"),
                plies: 5,
            }));
            assert!(branches.contains(&CookBranch {
                ply: 2,
                mv: mv(&root, "1c2c"),
                plies: 5,
            }));
        }
    }
}
