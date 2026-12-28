//! 第26〜27条の不合法な着手とその効果の試験。

use std::collections::HashSet;

use super::*;

// 王将2枚だけの非攻撃的4手周期(repetition:forbid-any・repetition:forbid-fourthの拒否フィクスチャ。exhaustion:none併用で駒枯れを外す)。
fn king_cycle_position() -> Position {
    position(
        Color::Black,
        &[
            (sq(3, 3), piece(Color::Black, PieceKind::King)),
            (sq(8, 8), piece(Color::White, PieceKind::King)),
        ],
    )
}

fn king_cycle() -> [Move; 4] {
    [
        step(sq(3, 3), sq(3, 4)),
        step(sq(8, 8), sq(8, 7)),
        step(sq(3, 4), sq(3, 3)),
        step(sq(8, 7), sq(8, 8)),
    ]
}

#[test]
fn article_26_12_no_moves_are_accepted_after_the_game_ends() {
    // 終局済みの対局への着手入力は理由によらず拒否され、
    // 記録済みの結果は変化しない。終局後の対局合法手は空である。
    let mut agreed = Game::new(Rules::JCSA);
    let legal = agreed.legal_moves()[0];
    agreed.agree_draw().unwrap();
    assert_eq!(agreed.play(legal), Err(GameError::GameAlreadyOver));
    assert_eq!(
        agreed.result(),
        Some(GameResult::Draw {
            reason: DrawReason::Agreement,
        })
    );
    assert!(agreed.legal_moves().is_empty());
    assert_eq!(agreed.ply_count(), 0);

    let mut captured = game(position(
        Color::Black,
        &[
            (sq(0, 0), piece(Color::Black, PieceKind::King)),
            (sq(5, 5), piece(Color::Black, PieceKind::Rook)),
            (sq(5, 8), piece(Color::White, PieceKind::King)),
        ],
    ));
    let result = GameResult::Win {
        winner: Color::Black,
        reason: WinReason::RoyalCapture,
    };
    assert_eq!(
        captured.play(step(sq(5, 5), sq(5, 8))),
        Ok(GameStatus::Finished(result))
    );
    assert_eq!(
        captured.play(step(sq(0, 0), sq(0, 1))),
        Err(GameError::GameAlreadyOver)
    );
    assert_eq!(
        captured.resign(Color::Black),
        Err(GameError::GameAlreadyOver)
    );
    assert_eq!(captured.result(), Some(result));
    assert_eq!(captured.agree_draw(), Err(GameError::GameAlreadyOver));
    assert_eq!(captured.result(), Some(result));
    assert!(captured.legal_moves().is_empty());
}

fn assert_rejection_is_pure(game: &mut Game, rejected: Move, cause: IllegalMoveCause) {
    let before = game.clone();
    let legal_before: HashSet<Move> = game.legal_moves().into_iter().collect();

    assert_eq!(
        game.play(rejected),
        Err(GameError::IllegalMove {
            mv: rejected,
            cause
        })
    );

    assert!(game.same_state(&before));
    assert_eq!(
        game.legal_moves().into_iter().collect::<HashSet<_>>(),
        legal_before
    );
}

#[test]
fn article_27_4_forbid_any_forbid_fourth_reject_before_acceptance() {
    // repetition:forbid-any・repetition:forbid-fourthは禁止対象の着手を受理前に不合法として
    // 拒否する。拒否後は別の着手で対局を継続できる。
    // repetition:forbid-anyは2回目の再現から直ちに禁止する。
    // repetition:forbid-fourthは2回目・3回目の再現を合法とし4回目の出現だけを禁止する。
    let cycle = king_cycle();
    let alternative = step(sq(8, 7), sq(9, 7));

    let mut forbid_any = game_with_codes(
        king_cycle_position(),
        &[RuleOption::RepetitionForbidAny, RuleOption::ExhaustionNone],
    );
    for mv in cycle.into_iter().take(3) {
        assert_eq!(forbid_any.play(mv), Ok(GameStatus::Ongoing));
    }
    let legal = forbid_any.legal_moves();
    assert!(legal.contains(&alternative), "27_4_r2");
    assert!(!legal.contains(&cycle[3]), "27_4_r2: {:?}", cycle[3]);
    assert_rejection_is_pure(&mut forbid_any, cycle[3], IllegalMoveCause::Repetition);
    assert_eq!(forbid_any.play(alternative), Ok(GameStatus::Ongoing));

    let mut forbid_fourth = game_with_codes(
        king_cycle_position(),
        &[
            RuleOption::RepetitionForbidFourth,
            RuleOption::ExhaustionNone,
        ],
    );
    for ply in 1..=11 {
        assert_eq!(
            forbid_fourth.play(cycle[(ply - 1) % cycle.len()]),
            Ok(GameStatus::Ongoing),
            "repetition:forbid-fourth ply {ply}"
        );
    }
    let legal = forbid_fourth.legal_moves();
    assert!(legal.contains(&alternative), "27_4_r3");
    assert!(!legal.contains(&cycle[3]), "27_4_r3: {:?}", cycle[3]);
    assert_rejection_is_pure(&mut forbid_fourth, cycle[3], IllegalMoveCause::Repetition);
    assert_eq!(forbid_fourth.play(alternative), Ok(GameStatus::Ongoing));
}

#[test]
fn article_27_1_rejected_moves_leave_the_game_state_unchanged() {
    // 不合法な着手の拒否は、猶予や反復の履歴を含む審判状態と合法手集合を変えない。

    // 相手の駒を動かす入力(第26条1号)。
    let mut opponent = Game::new(Rules::JCSA);
    assert_rejection_is_pure(
        &mut opponent,
        step(sq(0, 8), sq(0, 7)),
        IllegalMoveCause::Movement,
    );

    // 仲人は前後にしか動けないため、横の空升への入力は第26条2号に反する(第9条)。
    let mut movement = Game::new(Rules::JCSA);
    assert_rejection_is_pure(
        &mut movement,
        step(sq(3, 4), sq(4, 4)),
        IllegalMoveCause::Movement,
    );
    assert_eq!(
        movement.play(movement.legal_moves()[0]),
        Ok(GameStatus::Ongoing)
    );
}
