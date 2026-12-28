//! 第31条repetition:fourfold-drawによる根の分類、ならびに第21条の終局との関係を検査する。

use super::*;
use crate::game::RepetitionRootMoves;
use crate::{RepetitionRule, repetition_key};

fn rook_cycle_position() -> Position {
    position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::Rook)),
            (sq(3, 9), piece(Color::White, PieceKind::Pawn)),
            (sq(8, 8), piece(Color::White, PieceKind::GoldGeneral)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    )
}

fn rook_cycle() -> [Move; 4] {
    [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ]
}

fn after_plies(mut game: Game, cycle: &[Move], plies: usize) -> Game {
    for (index, mv) in cycle.iter().cycle().take(plies).enumerate() {
        assert_eq!(game.play(*mv), Ok(GameStatus::Ongoing), "ply {}", index + 1);
    }
    game
}

fn direct_loss() -> (Game, Move) {
    let cycle = rook_cycle();
    let mut start = rook_cycle_position();
    start.make_move_unchecked(cycle[0], Rules::JCSA.moves);
    let rotated = [cycle[1], cycle[2], cycle[3], cycle[0]];
    (after_plies(game(start), &rotated, 11), cycle[0])
}

fn reply_loss() -> (Game, Move, Move) {
    let cycle = rook_cycle();
    (
        after_plies(game(rook_cycle_position()), &cycle, 10),
        cycle[2],
        cycle[3],
    )
}

fn detour_reply_loss() -> (Game, Move, Move) {
    let cycle = rook_cycle();
    // 2周目だけ白金を(7,8)へ動かす。通常の白金(8,7)の局面Dは1回だけ通る。
    let plies = [
        cycle[0],
        cycle[1],
        cycle[2],
        cycle[3],
        cycle[0],
        step(sq(8, 8), sq(7, 8)),
        cycle[2],
        step(sq(7, 8), sq(8, 8)),
        cycle[0],
        cycle[1],
    ];
    (
        after_plies(game(rook_cycle_position()), &plies, plies.len()),
        cycle[2],
        cycle[3],
    )
}

fn direct_win() -> (Game, Move) {
    let cycle = rook_cycle();
    (
        after_plies(game(rook_cycle_position()), &cycle, 11),
        cycle[3],
    )
}

fn drawn_cycles() -> [Game; 2] {
    let mutual = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::Rook)),
            (sq(8, 2), piece(Color::Black, PieceKind::Pawn)),
            (sq(3, 9), piece(Color::White, PieceKind::Pawn)),
            (sq(8, 8), piece(Color::White, PieceKind::Rook)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    let quiet = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::GoldGeneral)),
            (sq(8, 8), piece(Color::White, PieceKind::GoldGeneral)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    [mutual, quiet].map(|start| after_plies(game(start), &rook_cycle(), 11))
}

fn lion_passes(plies: usize) -> (Game, [Move; 2]) {
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::Lion)),
            (
                sq(5, 3),
                PieceCode::new_promoted(Color::Black, PieceKind::Lion).unwrap(),
            ),
            (sq(3, 5), piece(Color::White, PieceKind::Pawn)),
            (
                sq(8, 6),
                PieceCode::new_promoted(Color::White, PieceKind::Lion).unwrap(),
            ),
            (sq(8, 8), piece(Color::White, PieceKind::Lion)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    // 第3条第13項。空升を経由するじっとの正準形はmid: Noneである。
    // mid: Someでは経由升の捕獲を伴う居喰いとなり、可逆手ではなくなる。
    let cycle = [step(sq(3, 3), sq(3, 3)), step(sq(8, 8), sq(8, 8))];
    (after_plies(game(start), &cycle, plies), cycle)
}

fn royal_capture_or_reply_loss() -> (Game, Move) {
    let start = position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::Rook)),
            (sq(3, 10), piece(Color::White, PieceKind::King)),
            (sq(8, 8), piece(Color::White, PieceKind::GoldGeneral)),
        ],
    );
    (
        after_plies(game(start), &rook_cycle(), 10),
        step(sq(3, 4), sq(3, 10)),
    )
}

fn royal_capture_or_repetition_win() -> (Game, Move, Move) {
    let start = position(
        Color::Black,
        &[
            (sq(7, 6), piece(Color::Black, PieceKind::King)),
            (sq(3, 3), piece(Color::Black, PieceKind::Rook)),
            (sq(3, 9), piece(Color::White, PieceKind::Pawn)),
            (sq(8, 8), piece(Color::White, PieceKind::GoldGeneral)),
            (sq(11, 11), piece(Color::White, PieceKind::King)),
        ],
    );
    (
        after_plies(game(start), &rook_cycle(), 11),
        step(sq(8, 7), sq(7, 6)),
        rook_cycle()[3],
    )
}

fn before_mate_rescuing_check() -> (Game, Move, Move) {
    // 第21条第3項cの既存の試験と同じ局面。白飛は全手で攻撃し、最後の黒飛の
    // 戻りだけが非攻撃的になるため、反復勝ちで王駒の捕獲を免れる。
    let start = position(
        Color::White,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(1, 8), piece(Color::Black, PieceKind::Rook)),
            (sq(3, 9), piece(Color::Black, PieceKind::Rook)),
            (sq(2, 9), piece(Color::Black, PieceKind::Pawn)),
            (sq(0, 5), piece(Color::White, PieceKind::Rook)),
            (sq(2, 1), piece(Color::White, PieceKind::GoldGeneral)),
            (sq(1, 11), piece(Color::White, PieceKind::Pawn)),
            (sq(7, 10), piece(Color::White, PieceKind::Pawn)),
            (sq(11, 0), piece(Color::White, PieceKind::King)),
        ],
    );
    let w_out = step(sq(0, 5), sq(2, 5));
    let w_back = step(sq(2, 5), sq(0, 5));
    let z_out = step(sq(1, 8), sq(1, 2));
    let z_back = step(sq(1, 2), sq(1, 8));
    let plies = [
        w_out,
        z_out,
        w_back,
        z_back,
        w_out,
        z_out,
        w_back,
        z_back,
        w_out,
        step(sq(3, 9), sq(3, 10)),
    ];
    (
        after_plies(game(start), &plies, plies.len()),
        w_back,
        step(sq(3, 10), sq(3, 9)),
    )
}

// キーによる絞り込みを使わず、公開された合法手と終局結果だけで判定する。
fn exhaustive(game: &Game) -> (Vec<Move>, Vec<Move>) {
    let mut winning = Vec::new();
    let mut losing = Vec::new();
    if game.rules().repetition != RepetitionRule::FourfoldDraw
        || game.status() != GameStatus::Ongoing
    {
        return (winning, losing);
    }
    let mover = game.position().side_to_move();
    for mv in game.legal_moves() {
        let mut child = game.clone();
        match child.play(mv).unwrap() {
            GameStatus::Finished(GameResult::Win {
                winner,
                reason: WinReason::Repetition,
            }) if winner == mover => winning.push(mv),
            GameStatus::Finished(GameResult::Win {
                reason: WinReason::Repetition,
                ..
            }) => losing.push(mv),
            GameStatus::Finished(_) => {}
            GameStatus::Ongoing => {
                let mut has_losing_reply = false;
                for reply in child.legal_moves() {
                    let outcome = child.clone().play(reply).unwrap();
                    has_losing_reply |= outcome
                        == GameStatus::Finished(GameResult::Win {
                            winner: mover.opposite(),
                            reason: WinReason::Repetition,
                        });
                }
                if has_losing_reply {
                    losing.push(mv);
                }
            }
        }
    }
    (winning, losing)
}

fn occurrences_after(game: &Game, mv: Move) -> usize {
    let mut after = game.position().clone();
    after.make_move_unchecked(mv, game.rules().moves);
    let key = repetition_key(RepetitionRule::FourfoldDraw, &after);
    game.repetition_key_history()
        .iter()
        .filter(|&&old| old == key)
        .count()
        + 1
}

fn assert_unclassified(game: &Game, mv: Move) {
    assert!(game.legal_moves().contains(&mv));
    let classified = game.repetition_root_moves();
    assert!(!classified.winning().contains(&mv));
    assert!(!classified.losing().contains(&mv));
}

fn classify_preserving_game(game: &Game) -> RepetitionRootMoves {
    let before = game.clone();
    let classified = game.repetition_root_moves();
    assert_eq!(game.position(), before.position());
    assert_eq!(game.rules(), before.rules());
    assert_eq!(
        game.repetition_key_history(),
        before.repetition_key_history()
    );
    assert_eq!(
        game.consecutive_attacking_moves(),
        before.consecutive_attacking_moves()
    );
    assert_eq!(game.ply_count(), before.ply_count());
    assert_eq!(game.status(), before.status());
    assert_eq!(game.legal_moves(), before.legal_moves());
    classified
}

#[test]
fn article_31_fourfold_root_classification_follows_repetition_outcomes() {
    // 第31条repetition:fourfold-draw。直接の敗北、応手による敗北、双方攻撃と双方非攻撃の引き分けを区別する。
    let (direct, direct_move) = direct_loss();
    let (reply, reply_move, reply_response) = reply_loss();
    let (detour, detour_move, detour_response) = detour_reply_loss();
    let [mutual, quiet] = drawn_cycles();
    let cases = [
        (
            "31_fourfold_direct_loss",
            direct,
            direct_move,
            4,
            win(Color::White, WinReason::Repetition),
            None,
            true,
        ),
        (
            "31_fourfold_reply_loss",
            reply,
            reply_move,
            3,
            Ok(GameStatus::Ongoing),
            Some(reply_response),
            true,
        ),
        (
            "31_fourfold_detour_reply_loss",
            detour,
            detour_move,
            2,
            Ok(GameStatus::Ongoing),
            Some(detour_response),
            true,
        ),
        (
            "31_fourfold_mutual_attacks_draw",
            mutual,
            rook_cycle()[3],
            4,
            draw(DrawReason::Repetition),
            None,
            false,
        ),
        (
            "31_fourfold_no_attacks_draw",
            quiet,
            rook_cycle()[3],
            4,
            draw(DrawReason::Repetition),
            None,
            false,
        ),
    ];
    for (name, game, mv, occurrences, outcome, reply, losing) in cases {
        if name == "31_fourfold_direct_loss" {
            assert_eq!(
                game.position().side_to_move(),
                Color::Black,
                "{name}: {mv:?}"
            );
        }
        assert_eq!(occurrences_after(&game, mv), occurrences, "{name}: {mv:?}");
        let mut child = game.clone();
        assert_eq!(child.play(mv), outcome, "{name}: {mv:?}");
        if let Some(reply) = reply {
            assert_eq!(occurrences_after(&child, reply), 4, "{name}: {reply:?}");
            assert_eq!(
                child.play(reply),
                win(Color::White, WinReason::Repetition),
                "{name}: {reply:?}"
            );
        }
        let classified = game.repetition_root_moves();
        assert!(classified.winning().is_empty(), "{name}: {mv:?}");
        if losing {
            assert!(classified.losing().contains(&mv), "{name}: {mv:?}");
        } else {
            assert!(classified.losing().is_empty(), "{name}: {mv:?}");
        }
    }
    let (one_attacker, mv) = direct_win();
    assert_eq!(
        one_attacker.repetition_root_moves().winning(),
        &[mv],
        "31_fourfold_one_attacker: {mv:?}"
    );
}

#[test]
fn articles_31_fourfold_and_3_13_lion_passes_require_twelve_reversible_plies() {
    // 第31条repetition:fourfold-draw、第3条第13項。4回目でも可逆手6手なら続行し、12手目で初めて裁定する。
    let (early, cycle) = lion_passes(5);
    assert_eq!(occurrences_after(&early, cycle[1]), 4);
    assert_eq!(early.clone().play(cycle[1]), Ok(GameStatus::Ongoing));
    let classified = early.repetition_root_moves();
    assert!(classified.winning().is_empty());
    assert!(classified.losing().is_empty());

    let (before_reply, _) = lion_passes(10);
    assert_eq!(before_reply.clone().play(cycle[0]), Ok(GameStatus::Ongoing));
    assert!(
        before_reply
            .repetition_root_moves()
            .losing()
            .contains(&cycle[0])
    );
    let (late, _) = lion_passes(11);
    assert_eq!(occurrences_after(&late, cycle[1]), 7);
    assert_eq!(
        late.clone().play(cycle[1]),
        win(Color::White, WinReason::Repetition)
    );
    // 獅子と麒麟成獅子のどちらのじっとも同じ裁定を成立させる。
    let classified = late.repetition_root_moves();
    assert_eq!(classified.winning().len(), 2);
    assert!(classified.winning().contains(&cycle[1]));
    assert!(classified.winning().contains(&step(sq(8, 6), sq(8, 6))));
}

#[test]
fn article_31_fourfold_royal_capture_ends_before_any_reply_is_considered() {
    // 第31条repetition:fourfold-draw、第21条第1項。周回を続ければ応手で反復負けするが、王駒捕獲は終局する。
    // 捕獲後の応手が既出局面へ戻ることは、駒数が減るため不可能である。
    let (game, capture) = royal_capture_or_reply_loss();
    let cycle = rook_cycle();
    let mut continued = game.clone();
    assert_eq!(continued.play(cycle[2]), Ok(GameStatus::Ongoing));
    assert_eq!(
        continued.play(cycle[3]),
        win(Color::White, WinReason::Repetition)
    );
    assert!(game.repetition_root_moves().losing().contains(&cycle[2]));
    assert_unclassified(&game, capture);
    let mut finished = game.clone();
    assert_eq!(
        finished.play(capture),
        win(Color::Black, WinReason::RoyalCapture)
    );
    assert!(finished.legal_moves().is_empty());
    let classified = classify_preserving_game(&finished);
    assert!(classified.winning().is_empty());
    assert!(classified.losing().is_empty());
}

#[test]
fn article_31_fourfold_only_repetition_win_is_winning_when_royal_capture_also_exists() {
    // 第31条repetition:fourfold-draw、第21条第1項。勝てる手が2つあっても、反復以外の勝利は一覧へ混ぜない。
    let (game, capture, repetition) = royal_capture_or_repetition_win();
    assert_eq!(
        game.clone().play(capture),
        win(Color::White, WinReason::RoyalCapture)
    );
    assert_eq!(
        game.clone().play(repetition),
        win(Color::White, WinReason::Repetition)
    );
    let classified = game.repetition_root_moves();
    assert_eq!(classified.winning(), &[repetition]);
    assert!(!classified.losing().contains(&capture));
}

fn classified_states() -> Vec<Game> {
    let (mut rescued, check, _) = before_mate_rescuing_check();
    assert_eq!(rescued.play(check), Ok(GameStatus::Ongoing));
    let mut states = vec![
        direct_loss().0,
        reply_loss().0,
        detour_reply_loss().0,
        direct_win().0,
        lion_passes(5).0,
        lion_passes(10).0,
        lion_passes(11).0,
        royal_capture_or_reply_loss().0,
        royal_capture_or_repetition_win().0,
        rescued,
        game(rook_cycle_position()),
        after_plies(game(rook_cycle_position()), &rook_cycle(), 7),
    ];
    states.extend(drawn_cycles());
    for code in [
        RuleOption::RepetitionForbidAny,
        RuleOption::RepetitionForbidFourth,
    ] {
        let plies = if code == RuleOption::RepetitionForbidAny {
            3
        } else {
            11
        };
        states.push(after_plies(
            game_with_codes(rook_cycle_position(), &[code]),
            &rook_cycle(),
            plies,
        ));
    }
    let (mut finished, mv) = direct_win();
    assert_eq!(finished.play(mv), win(Color::White, WinReason::Repetition));
    states.push(finished);
    let (mut finished, capture) = royal_capture_or_reply_loss();
    assert_eq!(
        finished.play(capture),
        win(Color::Black, WinReason::RoyalCapture)
    );
    states.push(finished);
    states
}

#[test]
fn article_31_fourfold_key_filter_matches_exhaustive_classification_in_all_states() {
    // 第31条repetition:fourfold-draw。上記の全状態で総当たりと比較し、順序と重複の有無も検査する。
    let mut observed_win = false;
    let mut observed_loss = false;
    for (index, game) in classified_states().into_iter().enumerate() {
        let (winning, losing) = exhaustive(&game);
        observed_win |= !winning.is_empty();
        observed_loss |= !losing.is_empty();
        let classified = classify_preserving_game(&game);
        if game.rules().repetition == RepetitionRule::FourfoldDraw
            && matches!(game.ply_count(), 0 | 7)
        {
            let history = game.repetition_key_history();
            assert!(
                history
                    .iter()
                    .all(|key| history.iter().filter(|old| *old == key).count() < 3)
            );
            assert!(classified.winning().is_empty());
            assert!(classified.losing().is_empty());
        }
        assert_eq!(classified.winning(), winning, "winning, state {index}");
        assert_eq!(classified.losing(), losing, "losing, state {index}");
        for moves in [classified.winning(), classified.losing()] {
            for (offset, mv) in moves.iter().enumerate() {
                assert!(!moves[..offset].contains(mv), "duplicate in state {index}");
            }
        }
    }
    assert!(observed_win && observed_loss);
}
