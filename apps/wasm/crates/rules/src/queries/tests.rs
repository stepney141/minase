use std::collections::HashSet;

use minase_core::rules::{RuleGroup, RuleSetParseError};

use super::{
    DestinationError, GameResult, PositionPreviewError, PositionResponse, canonicalize_rules,
    destination_squares,
};

fn position_preview<'a>(
    base: &str,
    moves: &'a str,
    rules: &str,
) -> Result<PositionResponse, PositionPreviewError<'a>> {
    super::position_preview(base, moves.split_ascii_whitespace(), rules)
}

const INITIAL_BOARD: &str = concat!(
    "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/",
    "12/3I4I3/PPPPPPPPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL",
);

#[test]
fn finds_both_lions_destinations_in_the_initial_position() {
    for (origin, expected) in [
        ("7j", ["9k", "8h", "7h", "6h", "5h"]),
        ("6c", ["4b", "8e", "7e", "6e", "5e"]),
    ] {
        let squares = destination_squares(INITIAL_BOARD, origin).expect("valid position");
        let squares: HashSet<_> = squares.iter().map(String::as_str).collect();
        assert_eq!(squares, HashSet::from(expected), "{origin}");
    }
}

#[test]
fn finds_rook_destinations_with_blockers_and_no_kings() {
    // The rook at 6f is blocked by enemies at 6d and 4f and allies at 6h and 9f.
    let board = "12/12/12/6p5/12/3P2R1p3/12/6P5/12/12/12/12";
    let squares = destination_squares(board, "6f").expect("valid kingless position");
    let squares: HashSet<_> = squares.iter().map(String::as_str).collect();
    assert_eq!(
        squares,
        HashSet::from(["6e", "6d", "6g", "5f", "4f", "7f", "8f"])
    );
}

#[test]
fn horned_falcon_can_jump_over_an_ally_but_dragon_horse_cannot() {
    let promoted_board = "12/12/12/12/6P5/6+H5/12/12/12/12/12/12";
    let squares = destination_squares(promoted_board, "6f").expect("valid promoted position");
    let squares: HashSet<_> = squares.iter().map(String::as_str).collect();
    assert!(squares.contains("6d"));
    assert!(!squares.contains("6e"));

    let unpromoted_board = "12/12/12/12/6P5/6H5/12/12/12/12/12/12";
    let squares = destination_squares(unpromoted_board, "6f").expect("valid unpromoted position");
    let squares: HashSet<_> = squares.iter().map(String::as_str).collect();
    assert!(!squares.contains("6d"));
}

#[test]
fn empty_square_has_no_destinations() {
    let squares = destination_squares(INITIAL_BOARD, "7h").expect("valid empty square");
    assert_eq!(squares, Vec::<String>::new());
}

#[test]
fn rejects_invalid_destination_boards() {
    let extra_field = format!("{INITIAL_BOARD} w");
    for board in ["", "12/12", "12/12 12", &extra_field] {
        assert!(
            matches!(
                destination_squares(board, "7j"),
                Err(DestinationError::InvalidBoard(_))
            ),
            "{board:?}"
        );
    }
}

#[test]
fn rejects_invalid_destination_squares() {
    for square in ["13a", "0a", "7m", ""] {
        assert!(
            matches!(
                destination_squares(INITIAL_BOARD, square),
                Err(DestinationError::InvalidSquare)
            ),
            "{square:?}"
        );
    }
}

const JCSA_RULES: &str =
    "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
const LISHOGI_RULES: &str = concat!(
    "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+",
    "lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
);
const HACHU_RULES: &str = concat!(
    "lion-counter:unconditional-non-lion+per-step-protection+promotion:standard+",
    "deferred-pawn-last-rank-only+forced-last-rank-promotion+repetition:forbid-any+",
    "exhaustion:none+royal-capture-only",
);
const NO_EXHAUSTION_RULES: &str = concat!(
    "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+",
    "lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:none+royal-capture-only",
);
const RECOVERY_RULES: &str =
    "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none";
const WHITE_KING_BASE: &str = "11k/12/12/12/12/12/12/12/12/12/12/K10G w - 41";

#[test]
fn article_33_5_to_7_expands_presets_to_their_complete_specifications() {
    for (input, expected) in [
        ("JCSA", JCSA_RULES),
        ("lishogi", LISHOGI_RULES),
        ("hachu", HACHU_RULES),
        ("LiShOgI", LISHOGI_RULES),
    ] {
        assert_eq!(canonicalize_rules(input).expect("valid preset"), expected);
    }
}

#[test]
fn article_33_4_canonicalizes_preset_differences_and_full_specifications() {
    for (input, expected) in [
        ("lishogi+exhaustion:none", NO_EXHAUSTION_RULES),
        (
            "lishogi+no-royal-capture-only",
            concat!(
                "lion-counter:unconditional-non-lion+kirin-promotion-recapture+promotion:standard+",
                "lance-last-rank-rescue+repetition:fourfold-draw+exhaustion:immediate-bare-king",
            ),
        ),
        (
            "exhaustion:standard+promotion:standard+repetition:fourfold-draw+lion-counter:protected",
            JCSA_RULES,
        ),
    ] {
        assert_eq!(
            canonicalize_rules(input).expect("valid rule expression"),
            expected
        );
    }
}

#[test]
fn article_33_4_rejects_unrecognized_options_and_missing_groups() {
    for input in ["", "not-a-rule"] {
        assert!(matches!(
            canonicalize_rules(input),
            Err(RuleSetParseError::UnknownOption { .. }),
        ));
    }
    assert_eq!(
        canonicalize_rules("lion-counter:protected+promotion:standard+repetition:fourfold-draw"),
        Err(RuleSetParseError::Missing(RuleGroup::Exhaustion)),
    );
}

#[test]
fn previews_two_pawn_moves_from_the_initial_position() {
    let base = format!("{INITIAL_BOARD} b - 1");
    let first = concat!(
        "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/",
        "12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w",
    );
    let second = concat!(
        "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppp1ppppp/3i2p1i3/12/",
        "12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL b",
    );
    let preview = position_preview(&base, "7i7h 6d6e", JCSA_RULES).expect("legal opening");
    assert_eq!(preview.sfen, format!("{second} - 3 -"));
    assert_eq!(preview.boards, [first, second]);
    assert_eq!(preview.canonical_moves, ["7i7h", "6d6e"]);
}

#[test]
fn normalizes_non_promotion_two_stage_and_jitto_notation() {
    let pawn = "11k/12/12/12/6P5/12/12/4+H7/12/12/12/K11 b - 1";
    let falcon = "11k/12/12/12/12/6+H5/12/12/12/12/12/K11 b - 1";
    for (base, input, expected) in [
        (pawn, "6e6d=", "6e6d"),
        (falcon, "6f6e6d", "6f6d"),
        (falcon, "6f6g6f", "6f6e6f"),
    ] {
        let preview = position_preview(base, input, NO_EXHAUSTION_RULES).expect("legal move");
        assert_eq!(preview.canonical_moves, [expected]);
    }
}

#[test]
fn previews_white_moving_first_and_increments_the_move_number() {
    let preview =
        position_preview(WHITE_KING_BASE, "1a2a", NO_EXHAUSTION_RULES).expect("legal king move");
    let board = "10k1/12/12/12/12/12/12/12/12/12/12/K10G b";
    assert_eq!(preview.sfen, format!("{board} - 42 -"));
    assert_eq!(preview.boards, [board]);
}

#[test]
fn writes_a_promoted_piece_in_the_replayed_board() {
    let base = "11k/12/12/12/6P5/12/12/4+H7/12/12/12/K11 b - 1";
    let rules =
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";
    let preview = position_preview(base, "6e6d+", rules).expect("pawn promotes");
    assert_eq!(
        preview.boards,
        ["11k/12/12/6+P5/12/12/12/4+H7/12/12/12/K11 w"]
    );
}

#[test]
fn records_a_non_lion_capturing_a_lion_in_the_third_sfen_field() {
    let base = "11k/12/12/12/6N5/6r5/5n6/5R6/12/12/12/K11 b - 1";
    assert_eq!(
        position_preview(base, "7h7g", NO_EXHAUSTION_RULES)
            .expect("rook takes a lion")
            .sfen,
        "11k/12/12/12/6N5/6r5/5R6/12/12/12/12/K11 w 7g 2 -",
    );
}

#[test]
fn restores_the_lion_capture_field_before_checking_the_recapture() {
    let board = "11k/12/12/12/6N5/6r5/5R6/12/12/12/12/K11";
    // With unconditional-non-lion, White's rook cannot take the remaining lion
    // immediately after Black's rook captured White's lion at 7g.
    let recapture = "6f6e";
    let error = position_preview(&format!("{board} w 7g 2"), recapture, NO_EXHAUSTION_RULES)
        .expect_err("the previous capture protects the remaining lion");
    assert!(matches!(error, PositionPreviewError::IllegalMove(..)));
    assert!(error.to_string().contains(recapture));
    assert_eq!(
        position_preview(&format!("{board} w - 2"), recapture, NO_EXHAUSTION_RULES)
            .expect("legal without the preceding capture")
            .sfen,
        "11k/12/12/12/6r5/12/5R6/12/12/12/12/K11 b 6e 3 -",
    );
}

#[test]
fn records_deferred_promotion_when_a_pawn_enters_the_zone_with_one_move_recovery() {
    let base = "11k/12/12/6P5/12/12/12/12/12/12/12/K11 b - 1";
    assert_eq!(
        position_preview(base, "6d6c", RECOVERY_RULES)
            .expect("pawn declines promotion")
            .sfen,
        "11k/12/6P5/12/12/12/12/12/12/12/12/K11 w - 2 6c",
    );
}

#[test]
fn previews_opening_moves_under_all_three_presets() {
    let base = format!("{INITIAL_BOARD} b - 1");
    let expected = concat!(
        "lfcsgekgscfl/a1b1txot1b1a/mvrhdqndhrvm/pppppppppppp/3i4i3/12/",
        "12/3I1P2I3/PPPPP1PPPPPP/MVRHDNQDHRVM/A1B1TOXT1B1A/LFCSGKEGSCFL w - 2 -",
    );
    for rules in [LISHOGI_RULES, JCSA_RULES, HACHU_RULES] {
        assert_eq!(
            position_preview(&base, "7i7h", rules)
                .expect("valid preset rules")
                .sfen,
            expected,
            "{rules}",
        );
    }
}

#[test]
fn adjudicates_a_bare_king_only_under_the_selected_exhaustion_rule() {
    assert!(matches!(
        position_preview(WHITE_KING_BASE, "1a2a", LISHOGI_RULES),
        Err(PositionPreviewError::GameEnded(
            "1a2a",
            GameResult::Win {
                reason: minase_core::WinReason::BareKing,
                ..
            },
        )),
    ));
    assert!(position_preview(WHITE_KING_BASE, "1a2a", NO_EXHAUSTION_RULES).is_ok());
}

#[test]
fn rejects_invalid_preview_rules_and_bases() {
    assert!(matches!(
        position_preview(WHITE_KING_BASE, "", "not-a-rule"),
        Err(PositionPreviewError::InvalidRuleSet(
            RuleSetParseError::UnknownOption { .. }
        )),
    ));
    assert!(matches!(
        position_preview(
            WHITE_KING_BASE,
            "",
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw",
        ),
        Err(PositionPreviewError::InvalidRuleSet(
            RuleSetParseError::Missing(RuleGroup::Exhaustion)
        )),
    ));
    assert!(matches!(
        position_preview("11k/12 b - 1", "", JCSA_RULES),
        Err(PositionPreviewError::InvalidBase(_)),
    ));
}

#[test]
fn identifies_unreadable_and_illegal_moves_in_preview_errors() {
    let base = format!("{INITIAL_BOARD} b - 1");
    let unreadable = "not-a-move";
    let error =
        position_preview(&base, unreadable, LISHOGI_RULES).expect_err("not in USI notation");
    assert!(matches!(error, PositionPreviewError::InvalidMove(..)));
    assert!(error.to_string().contains(unreadable));

    let illegal = "7c7d";
    let error = position_preview(&base, "7i7h 7c7d", LISHOGI_RULES)
        .expect_err("the dragon king cannot land on its own pawn");
    assert!(matches!(error, PositionPreviewError::IllegalMove(..)));
    assert!(error.to_string().contains(illegal));
}

#[test]
fn rejects_game_end_even_on_the_last_move_and_before_reading_the_next_move() {
    let base = "R10k/12/12/12/12/12/12/12/12/12/12/K11 b - 1";
    for moves in ["12a1a", "12a1a not-a-move"] {
        assert!(matches!(
            position_preview(base, moves, NO_EXHAUSTION_RULES),
            Err(PositionPreviewError::GameEnded(
                "12a1a",
                GameResult::Win {
                    reason: minase_core::WinReason::RoyalCapture,
                    ..
                },
            )),
        ));
    }
}

#[test]
fn checks_the_move_number_limit_before_replaying_moves() {
    let base = "11k/12/12/12/12/12/12/12/12/12/12/K10G w -";
    assert_eq!(
        position_preview(&format!("{base} 9998"), "1a2a", NO_EXHAUSTION_RULES)
            .expect("9999 is allowed")
            .sfen,
        "10k1/12/12/12/12/12/12/12/12/12/12/K10G b - 9999 -",
    );
    for moves in ["1a2a", "not-a-move"] {
        assert!(matches!(
            position_preview(&format!("{base} 9999"), moves, NO_EXHAUSTION_RULES),
            Err(PositionPreviewError::MoveNumberOverflow),
        ));
    }
}

#[test]
fn writes_a_five_field_sfen_without_replaying_any_moves() {
    let preview = position_preview(WHITE_KING_BASE, "", LISHOGI_RULES).expect("valid base");
    assert_eq!(preview.sfen, format!("{WHITE_KING_BASE} -"));
    assert_eq!(preview.boards, Vec::<String>::new());
    assert!(preview.canonical_moves.is_empty());
    let with_metadata = "11k/12/6P5/12/12/12/5R6/12/12/12/12/K11 w 7g 9999 6c";
    assert_eq!(
        position_preview(with_metadata, "", RECOVERY_RULES)
            .expect("valid base")
            .sfen,
        with_metadata,
    );
}
