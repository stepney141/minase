//! 局面の不変条件の検査の試験。

use crate::position::{Position, PositionError};
use crate::rules::MoveRules;

#[test]
fn validate_rejects_corrupted_zobrist_values() {
    // Position::validateの契約に従い、両Zobrist値と再計算値の不一致を拒否する。
    let position = Position::initial();
    let mut corrupted = position.clone();
    corrupted.zobrist ^= 1;
    assert_eq!(corrupted.validate(), Err(PositionError::ZobristMismatch));
    let mut corrupted = position;
    corrupted.rights_zobrist ^= 1;
    assert_eq!(
        corrupted.validate(),
        Err(PositionError::RightsZobristMismatch)
    );
}

#[cfg(feature = "invariants")]
mod invariants {
    use super::*;
    use crate::{Move, MoveGenerator, PieceCode, Square};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    fn assert_diagnostic(
        position: &Position,
        panic: Box<dyn std::any::Any + Send>,
        operation: &str,
        mv: Option<Move>,
        reason: PositionError,
    ) {
        let message = panic.downcast_ref::<String>().unwrap();
        // 欄名で特定し、値を丸ごと照合する。盤面の段以外は行順に依存しない。
        let field = |label: &str| {
            message
                .lines()
                .find_map(|line| line.strip_prefix(label))
                .unwrap_or_else(|| panic!("{operation}: missing field {label:?}"))
        };
        let (actual_operation, actual_reason) = field("position invariant failed after ")
            .split_once(": ")
            .unwrap();
        assert_eq!(actual_operation, operation);
        assert_eq!(actual_reason, reason.to_string());
        assert_eq!(field("move: "), format!("{mv:?}"));
        assert_eq!(
            field("side to move: "),
            format!("{:?}", position.side_to_move())
        );
        for (label, incremental, recomputed) in [
            (
                "zobrist: ",
                position.zobrist(),
                position.recompute_zobrist(),
            ),
            (
                "rights zobrist: ",
                position.rights_zobrist(),
                position.recompute_rights_zobrist(),
            ),
        ] {
            let keys = field(label);
            for (name, expected) in [("incremental", incremental), ("recomputed", recomputed)] {
                let value = keys
                    .split(", ")
                    .filter_map(|entry| entry.split_once('='))
                    .find_map(|(key, value)| (key == name).then_some(value))
                    .unwrap_or_else(|| panic!("{operation}: missing {label}{name}"));
                assert_eq!(
                    u64::from_str_radix(value.strip_prefix("0x").unwrap(), 16),
                    Ok(expected),
                    "{operation}: {label}{name}"
                );
            }
        }

        let mut rows = message
            .lines()
            .skip_while(|line| !line.starts_with("board raw codes "))
            .skip(1)
            .take_while(|line| line.starts_with('['));
        for rank in 0..12 {
            let row = rows
                .next()
                .unwrap_or_else(|| panic!("{operation}: missing rank {rank}"));
            let mut cells = row
                .strip_prefix('[')
                .unwrap()
                .strip_suffix(']')
                .unwrap()
                .split(',');
            for file in 0..12 {
                let square = Square::new(file, rank).unwrap();
                let cell = cells
                    .next()
                    .unwrap_or_else(|| panic!("{operation}: missing {square:?}"));
                let raw = cell
                    .trim()
                    .strip_prefix("PieceCode(")
                    .unwrap()
                    .strip_suffix(')')
                    .unwrap();
                let code = position.piece_at(square).unwrap_or(PieceCode::EMPTY);
                assert_eq!(
                    raw.parse::<usize>(),
                    Ok(code.table_index()),
                    "{operation}: {square:?}"
                );
            }
            assert_eq!(
                cells.next(),
                None,
                "{operation}: extra cells in rank {rank}"
            );
        }
        assert_eq!(rows.next(), None, "{operation}: extra board rows");
    }

    /// [`Position::assert_invariants`]の契約に従い、着手と取消しの各操作がキー破損を診断する。
    #[test]
    fn move_and_unmake_invariants_report_corrupted_keys() {
        let generator = MoveGenerator::standard();
        let mut moves = Vec::new();
        generator.generate_moves(&Position::initial(), &mut moves);
        let mv = moves[0];
        type CorruptingOperation = Box<dyn Fn(&mut Position)>;
        let cases: [(&str, CorruptingOperation, Option<Move>, PositionError); 6] = [
            (
                "make move",
                Box::new(move |position| {
                    position.zobrist ^= 1;
                    position.make_move_unchecked(mv, MoveRules::standard());
                }),
                Some(mv),
                PositionError::ZobristMismatch,
            ),
            (
                "make move",
                Box::new(move |position| {
                    position.rights_zobrist ^= 1;
                    position.make_move_unchecked(mv, MoveRules::standard());
                }),
                Some(mv),
                PositionError::RightsZobristMismatch,
            ),
            (
                "make null move",
                Box::new(|position| {
                    position.zobrist ^= 1;
                    position.make_null_move();
                }),
                None,
                PositionError::ZobristMismatch,
            ),
            (
                "make null move",
                Box::new(|position| {
                    position.rights_zobrist ^= 1;
                    position.make_null_move();
                }),
                None,
                PositionError::RightsZobristMismatch,
            ),
            (
                "unmake move",
                Box::new(move |position| {
                    let mut undo = position.make_move_unchecked(mv, MoveRules::standard());
                    undo.previous_zobrist ^= 1;
                    position.unmake_move(undo);
                }),
                Some(mv),
                PositionError::ZobristMismatch,
            ),
            (
                "unmake null move",
                Box::new(|position| {
                    let undo = position.make_null_move();
                    position.zobrist ^= 1;
                    position.unmake_null_move(undo);
                }),
                None,
                PositionError::ZobristMismatch,
            ),
        ];
        for (operation, apply, mv, reason) in cases {
            let mut position = Position::initial();
            let panic = catch_unwind(AssertUnwindSafe(|| apply(&mut position))).expect_err(
                &format!("{operation}, move={mv:?}, reason={reason:?}: corrupted key must panic"),
            );
            assert_diagnostic(&position, panic, operation, mv, reason);
        }
    }
}
