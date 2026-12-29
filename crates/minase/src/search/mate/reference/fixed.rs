use std::cmp::Reverse;

use super::super::examination::{BestLine, NoteKind, branch_witness, select_main};
use super::super::{
    MateCheck::*, MateRules, attack_candidates, examine, finish_score, notes_for_line,
};

fn candidates(line: &super::Line, check: super::super::MateCheck) -> Vec<super::Move> {
    let mut line = line.clone();
    line.condition = check;
    attack_candidates(&line)
}
use super::{BOUNDARY, Black, CAPTURE_END, WITHOUT_EXHAUSTION, White, game, mv};

const FIVE: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1";

#[test]
fn article_35_2_one_distant_royal_and_article_35_4_partial_capture() {
    // 1d hits 1a but not the prince at 12b. After taking 1a, the rook
    // checks the prince only when it is on the same rank at 12a.
    for (sfen, text, all, any) in [
        (
            "11k/+e11/12/10R1/12/12/12/12/12/12/12/K11 b - 1",
            "2d1d",
            false,
            true,
        ),
        (
            "11k/+e11/12/11R/12/12/12/12/12/12/12/K11 b - 1",
            "1d1a",
            false,
            false,
        ),
        (
            "+e10k/12/12/11R/12/12/12/12/12/12/12/K11 b - 1",
            "1d1a",
            true,
            true,
        ),
    ] {
        let root = game(sfen, CAPTURE_END);
        let candidate = mv(&root, text);
        assert_eq!(
            candidates(&root, AllRoyals).contains(&candidate),
            all,
            "{text} in {sfen}"
        );
        assert_eq!(
            candidates(&root, AnyRoyal).contains(&candidate),
            any,
            "{text} in {sfen}"
        );
    }
}

#[test]
fn article_35_2_existing_attack_can_be_preserved_or_blocked() {
    // The rook's attack along file 1 persists after 2c3c but 2c1c
    // blocks it. From 1c the gold cannot attack the king two ranks away.
    let root = game(
        "11k/+e11/10G1/11R/12/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let any = candidates(&root, AnyRoyal);
    assert!(any.contains(&mv(&root, "2c3c")));
    assert!(!any.contains(&mv(&root, "2c1c")));
}

#[test]
fn article_35_2_prince_created_by_the_defender_counts_as_a_royal() {
    // White's elephant promotes on entering rank i. The rook can then
    // attack the new prince down file 1, but not the king at 12l.
    let mut line = game(
        "12/12/12/10R1/12/12/12/11e/12/12/12/k5K5 w - 1",
        CAPTURE_END,
    );
    line.play(mv(&line, "1h1i+")).unwrap();
    let check = mv(&line, "2d1d");
    assert!(!candidates(&line, AllRoyals).contains(&check));
    assert!(candidates(&line, AnyRoyal).contains(&check));
}

#[test]
fn article_35_2_igui_and_intermediate_capture_uncover_the_rook() {
    // Taking the pawn at 1e opens the rook's file to 1a, even when the
    // lion either stays on 2f or finishes on 2d. A jump leaves the pawn.
    let root = game(
        "+e10k/12/12/12/11p/10N1/12/11R/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let any = candidates(&root, AnyRoyal);
    assert!(any.contains(&mv(&root, "2f1e2f")));
    assert!(any.contains(&mv(&root, "2f1e2d")));
    assert!(!any.contains(&mv(&root, "2f2d")));
}

#[test]
fn article_35_1_single_royal_has_the_same_candidate_sets() {
    // Against 1a only, the rook's move to file 1 threatens all the remaining royals.
    let root = game(BOUNDARY, CAPTURE_END);
    let all = candidates(&root, AllRoyals);
    assert!(all.contains(&mv(&root, "2c1c")));
    assert_eq!(candidates(&root, AnyRoyal), all);
}

#[test]
fn article_32_royal_capture_only_all_final_replies_are_edges_when_capture_is_required() {
    // After 2c1c, 1b is covered by the rook, 2a by the two black pieces
    // on rank b, and 2b by the king. royal-capture-only requires taking the king anyway.
    let root = game(BOUNDARY, CAPTURE_END);
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    assert_eq!(result.plies, 3);
    let check = mv(&root, "2c1c");
    let replies: Vec<_> = result
        .lines
        .iter()
        .filter(|path| path.moves[0] == check)
        .map(|path| path.moves[1])
        .collect();
    let expected = ["1a1b", "1a2b", "1a2a"].map(|text| mv(&root, text));
    assert!(replies.iter().all(|reply| expected.contains(reply)));
    assert!(expected.iter().all(|reply| replies.contains(reply)));
    let main = [check, mv(&root, "1a1b"), mv(&root, "1c1b")];
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    assert_eq!(notes.ignored_final_replies, 0);
    assert!(notes.entries.iter().any(|note| note.ply == 1
        && note.mv == mv(&root, "1a2a")
        && note.kind
            == NoteKind::PenultimateVariation {
                merge: None,
                escapes: false
            }));
}

#[test]
fn article_8_4_final_non_escapes_are_counted_but_not_edges() {
    // After 2d1c the queen can take 1b and 2b. Only 2a escapes, and
    // then 3d3a mates, so the other two responses are only counted.
    let root = game(FIVE, WITHOUT_EXHAUSTION);
    let main = ["2d1c", "1a2a", "3d3a"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    assert_eq!(result.plies, 3);
    let replies: Vec<_> = result
        .lines
        .iter()
        .filter(|path| path.moves[0] == main[0])
        .map(|path| path.moves[1])
        .collect();
    assert!(!replies.is_empty());
    assert!(replies.iter().all(|&reply| reply == main[1]));
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    assert_eq!(notes.ignored_final_replies, 2);
    assert_eq!(notes.short_variations, 0);
}

#[test]
fn article_22_7_defender_move_can_be_the_last_edge() {
    // 3j2k checks with the bishop. The immobile pawns are irrelevant to
    // exhaustion and 1l1k uses up the king's grace move without taking it.
    let root = game(
        "K11/12/12/12/12/12/12/12/12/9B2/10pL/10pk b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
    );
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    assert_eq!(result.plies, 2);
    let win = ["3j2k", "1l1k"].map(|text| mv(&root, text));
    assert!(result.lines.iter().any(|path| path.moves == win));
}

#[test]
fn article_21_extended_cook_needs_two_extra_plies() {
    // 2d1d leaves 2a and 2b safe, so a second check is needed; against
    // 1a2a, 1d2c supplies that check and enables mate on ply 5.
    let root = game(FIVE, WITHOUT_EXHAUSTION);
    let main = ["2d1c", "1a2a", "3d3a"].map(|text| mv(&root, text));
    let branch = mv(&root, "2d1d");
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    for (extra, expected) in [
        (0, None),
        (1, None),
        (2, Some(NoteKind::LongCook { plies: 4 })),
    ] {
        let notes = notes_for_line(
            root.position(),
            root.game.rules().into(),
            &result,
            &main,
            extra,
        )
        .unwrap();
        assert_eq!(
            notes
                .entries
                .iter()
                .find(|note| note.ply == 0 && note.mv == branch)
                .map(|note| note.kind),
            expected
        );
    }
}

#[test]
fn article_21_nonroot_long_cook_respects_the_remaining_extension() {
    // After 1a2a, the queen's seven checks and 3d2d leave escapes;
    // 3d3a is the only finish. At the root only 2d1c forces mate
    // in three, out of eight checks (including 2d1e). Thus there
    // are seven failures at the root and eight on the last turn.
    let root = game(FIVE, WITHOUT_EXHAUSTION);
    let main = ["2d1c", "1a2a", "3d3a"].map(|text| mv(&root, text));
    let branch = mv(&root, "1c2c");
    let rules = root.game.rules().into();
    let result = examine(root.position(), rules, 3, 0).unwrap();
    for (extra, expected) in [(1, None), (2, Some(NoteKind::LongCook { plies: 2 }))] {
        let notes = notes_for_line(root.position(), rules, &result, &main, extra).unwrap();
        assert_eq!(notes.not_same_length, 15);
        assert_eq!(
            notes
                .entries
                .iter()
                .find(|note| note.ply == 2 && note.mv == branch)
                .map(|note| note.kind),
            expected
        );
    }
}

#[test]
fn article_32_royal_capture_only_final_replies_include_short_terminal_wins_and_non_escapes() {
    // After 2i1j, 3k3l makes the pawn immobile: exhaustion:immediate-bare-king ends the game
    // immediately. 1l1k, 1l2k, and 3k3l+ (Article 19) leave
    // the queen a royal capture.
    // Only 1l2l escapes that capture; 3i3k then takes the pawn and
    // also gives check diagonally with the dragon king, winning by exhaustion:immediate-bare-king.
    let root = game(
        "K11/12/12/12/12/12/12/12/9+RQ1/12/9p2/11k b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:immediate-bare-king+royal-capture-only",
    );
    let main = ["2i1j", "1l2l", "3i3k"].map(|text| mv(&root, text));
    let rules = root.game.rules().into();
    let result = examine(root.position(), rules, 3, 0).unwrap();
    let replies: Vec<_> = result
        .lines
        .iter()
        .filter(|path| path.moves[0] == main[0])
        .map(|path| path.moves[1])
        .collect();
    assert_eq!(replies, [main[1]]);
    let notes = notes_for_line(root.position(), rules, &result, &main, 0).unwrap();
    assert_eq!(
        (notes.short_variations, notes.ignored_final_replies),
        (1, 3)
    );
}

#[test]
fn article_35_3_single_royal_check_does_not_change_defender_exposure_or_ending() {
    // Each white royal is boxed in by its own immobile pawns. The
    // kirin checks the prince from 12j, keeping the other kirin's
    // threat to the king. The unboxed pawn can advance on both
    // defender turns. Neither threat takes both royals, and taking
    // the king on ply 3 does not end the game before the prince falls.
    let root = game(
        "12/12/12/12/12/12/6p5/12/12/2O9/pp8pp/+ep7Opk b - 1",
        CAPTURE_END,
    );
    let rules = root.game.rules().into();
    assert!(examine(root.position(), rules, 5, 0).is_none());
    let result = examine(
        root.position(),
        MateRules {
            check: AnyRoyal,
            ..rules
        },
        5,
        0,
    )
    .unwrap();
    let main = ["10j12j", "6g6h", "3l1l", "6h6i", "12j12l"].map(|text| mv(&root, text));
    assert_eq!(result.plies, 5);
    assert!(result.lines.iter().any(|path| path.moves == main));
}

#[test]
fn article_24_1_intermediate_capture_can_be_recovered_or_leave_a_difference() {
    // Both lion routes check from 1c. With the king on 1b, the
    // alternative can take the surviving pawn at 2c en route to 1b.
    // With the king on 2a, the lion must jump there directly: it
    // cannot take the pawn at 2c first and still land at 2a.
    let root = game("11k/12/10p1/9N2/12/12/12/12/12/12/12/12 b - 1", CAPTURE_END);
    let capture = mv(&root, "3d2c1c");
    let skip = mv(&root, "3d1c");
    let rules = root.game.rules().into();
    let result = examine(root.position(), rules, 3, 0).unwrap();
    assert_eq!(result.plies, 3);
    for (reply, finish, kind) in [
        ("1a1b", "1c1b", NoteKind::NonUnique { merge: 3 }),
        ("1a2a", "1c2a", NoteKind::Cook),
    ] {
        let main = [capture, mv(&root, reply), mv(&root, finish)];
        let notes = notes_for_line(root.position(), rules, &result, &main, 0).unwrap();
        assert_eq!(
            notes
                .entries
                .iter()
                .find(|note| note.ply == 0 && note.mv == skip)
                .unwrap()
                .kind,
            kind
        );
    }
}

#[test]
fn article_21_1_tied_lion_finishes_choose_the_first_generated_capture() {
    // A lone lion is the entire terminal board, regardless of where
    // it lands; all four values are identical. Its ordinary one-step
    // capture is generated before the two-stage captures and igui.
    let root = game("12/12/10Nk/12/12/12/12/12/12/12/12/12 b - 1", CAPTURE_END);
    let result = examine(root.position(), root.game.rules().into(), 1, 0).unwrap();
    assert_eq!(result.lines[result.principal].moves, [mv(&root, "2c1c")]);
}

#[test]
fn finishing_values_use_base_kind_and_the_attackers_color() {
    // The two black promoted pieces are worth 45 (elephant) and 7
    // (pawn), not 42 (king) and 16 (gold). White's deferred pawn is 2.
    let line = game(
        "+E1+P9/12/12/12/12/12/12/12/12/2p9/12/12 w - 1 10j",
        "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none",
    );
    assert_eq!(
        finish_score(line.position(), White),
        (3, 30, Reverse(2), 52)
    );
}

#[test]
fn finishing_rectangle_includes_both_ends_on_each_board_edge() {
    // Two kings at opposite corners of each 3-by-2 or 2-by-3 rectangle.
    for board in [
        "K11/2k9/12/12/12/12/12/12/12/12/12/12",
        "9K2/11k/12/12/12/12/12/12/12/12/12/12",
        "12/12/12/12/12/12/12/12/12/K11/12/1k10",
        "12/12/12/12/12/12/12/12/12/10K1/12/11k",
    ] {
        let line = game(&format!("{board} b - 1"), WITHOUT_EXHAUSTION);
        assert_eq!(
            finish_score(line.position(), Black),
            (2, 6, Reverse(42), 42),
            "{board}"
        );
    }
}

#[test]
fn article_32_royal_capture_only_defender_variations_can_merge_on_the_final_move() {
    // 4b2b exposes all adjacent replies to capture. The eagle takes either
    // diagonal with igui and returns to 2b; taking it on 2b instead leaves
    // only the bishop to recapture, so that reply cannot merge.
    let root = game(
        "10k1/8+D3/12/8B3/12/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let check = mv(&root, "4b2b");
    let reply = mv(&root, "2a1a");
    let mut after = root.clone();
    after.play(check).unwrap();
    after.play(reply).unwrap();
    let main = [check, reply, mv(&after, "2b1a2b")];
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    let kind = |text| {
        notes
            .entries
            .iter()
            .find(|note| note.ply == 1 && note.mv == mv(&root, text))
            .unwrap()
            .kind
    };
    assert_eq!(
        kind("2a3a"),
        NoteKind::PenultimateVariation {
            merge: Some(3),
            escapes: false
        }
    );
    assert_eq!(
        kind("2a2b"),
        NoteKind::PenultimateVariation {
            merge: None,
            escapes: false
        }
    );
}

#[test]
fn article_24_1_two_different_jitto_replies_merge_immediately() {
    // Far from the king, either white lion can spend its turn as a
    // stationary jitto. Neither changes the board or stops 1c1a.
    let root = game(
        "11k/9KI1/10R1/12/12/12/12/12/12/12/12/n2n8 b - 1",
        CAPTURE_END,
    );
    let check = mv(&root, "2c1c");
    let mut after = root.clone();
    after.play(check).unwrap();
    let reply = mv(&after, "12l11l12l");
    let other = mv(&after, "9l8l9l");
    let main = [check, reply, mv(&after, "1c1a")];
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    let variation = notes
        .entries
        .iter()
        .find(|note| note.ply == 1 && note.mv == other)
        .unwrap();
    assert_eq!(
        variation.kind,
        NoteKind::PenultimateVariation {
            merge: Some(2),
            escapes: false
        }
    );
}

#[test]
fn article_24_1_promotion_branch_merges_if_the_checking_piece_is_taken() {
    // Both forms of the horse check on 1b. If the king takes it, 3b1b
    // leaves exactly the same board. Other replies can leave the horse on
    // the board, but one merging route suffices to make the move non-unique.
    let root = game(
        "11k/9R2/12/12/8H1R1/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let main = ["4e1b", "1a1b", "3b1b"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    let promoted = mv(&root, "4e1b+");
    assert!(result.lines.iter().any(|path| {
        path.moves[0] == promoted
            && path.moves[1] == mv(&root, "1a2a")
            && path.positions[3]
                != result
                    .lines
                    .iter()
                    .find(|path| path.moves == main)
                    .unwrap()
                    .positions[3]
    }));
    assert_eq!(
        notes
            .entries
            .iter()
            .find(|note| note.ply == 0 && note.mv == promoted)
            .unwrap()
            .kind,
        NoteKind::NonUnique { merge: 2 }
    );
}

#[test]
fn article_24_1_promotion_branch_does_not_merge_if_the_piece_remains() {
    // The same diagram, but on this principal line the king flees to 2a
    // and the rook captures it. No route can unpromote the horse, and
    // this terminal board still contains the unpromoted horse.
    let root = game(
        "11k/9R2/12/12/8H1R1/12/12/12/12/12/12/K11 b - 1",
        CAPTURE_END,
    );
    let main = ["4e1b", "1a2a", "2e2a"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    assert_eq!(
        notes
            .entries
            .iter()
            .find(|note| note.ply == 0 && note.mv == mv(&root, "4e1b+"))
            .unwrap()
            .kind,
        NoteKind::Cook
    );
}

#[test]
fn article_8_4_non_escapes_before_the_final_reply_are_short() {
    // Under royal-capture-only the same escape to 2a lasts four further plies after
    // 2d1c; 1b and 2b can be captured right away and are short variations.
    let root = game(FIVE, CAPTURE_END);
    let result = examine(root.position(), root.game.rules().into(), 5, 0).unwrap();
    assert_eq!(result.plies, 5);
    let check = mv(&root, "2d1c");
    let main = result
        .lines
        .iter()
        .find(|path| path.moves[0] == check)
        .unwrap();
    assert_eq!(main.moves[1], mv(&root, "1a2a"));
    assert!(
        result
            .lines
            .iter()
            .filter(|path| path.moves[0] == check)
            .all(|path| path.moves[1] == main.moves[1])
    );
    let notes = notes_for_line(
        root.position(),
        root.game.rules().into(),
        &result,
        &main.moves,
        0,
    )
    .unwrap();
    assert_eq!(notes.short_variations, 2);
}

#[test]
fn article_32_immediate_bare_king_reply_losing_one_ply_early_is_not_an_edge() {
    // Moving 4k4l makes White bare (the pawn is immobile), so exhaustion:immediate-bare-king awards
    // Black the win on White's move. 1a2a instead survives one more ply.
    let root = game(
        "K10k/12/12/9RQ1/12/12/12/12/12/12/8p3/12 b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:immediate-bare-king",
    );
    let main = ["2d1c", "1a2a", "3d3a"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    assert_eq!(result.plies, 3);
    let short = mv(&root, "4k4l");
    assert!(
        !result
            .lines
            .iter()
            .any(|path| path.moves[0] == main[0] && path.moves[1] == short)
    );
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    assert_eq!(notes.short_variations, 1);
}

#[test]
fn article_24_1_merge_uses_complete_positions_and_includes_the_first_child() {
    // A tiny hand-assembled path set tests the merge decision, not the
    // move generator. Only the second step of the branch is identical
    // to the main line if its earlier node differs by either right.
    let codes = "lion-counter:protected+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none";
    let board = "11k/11P/12/12/12/12/12/12/12/12/12/K11";
    let root = game(&format!("{board} b - 1"), codes);
    let child = |suffix| {
        game(&format!("{board} w {suffix}"), codes)
            .position()
            .clone()
    };
    let a = mv(&root, "12l11l");
    let b = mv(&root, "12l12k");
    let c = mv(&root, "1a2a");
    let d = mv(&root, "1a2b");
    let end = game("12/12/12/12/12/12/12/12/12/12/12/K11 b - 1", codes);
    let path = |moves: Vec<_>, state| BestLine {
        moves,
        positions: vec![
            root.position().clone(),
            child(state),
            end.position().clone(),
        ],
    };
    let main = path(vec![a, c], "- 1");
    for (state, expected, witness) in [
        ("- 1", Some(1), vec![b, c]),
        ("- 1 1b", Some(2), vec![b, d]),
        ("1b 1", Some(2), vec![b, d]),
    ] {
        assert_eq!(
            branch_witness(&[path(vec![b, d], state)], &main, 0, b, Black),
            (expected, witness)
        );
    }
}

#[test]
fn article_32_royal_capture_only_equal_length_does_not_make_a_detour_optimal() {
    // royal-capture-only: 2d1d permits a real escape to 2a, but if White cooperates
    // with 1a1b and 1b2b, Black can capture on ply 5, the diagram's
    // mate length. That sequence must not pass the optimal-edge test.
    let root = game(FIVE, CAPTURE_END);
    let result = examine(root.position(), root.game.rules().into(), 5, 0).unwrap();
    assert_eq!(result.plies, 5);
    let mut after = root.clone();
    let detour = mv(&after, "2d1d");
    for text in ["2d1d", "1a1b", "1d1c", "1b2b", "1c2b"] {
        after.play_checking_move(Black, mv(&after, text)).unwrap();
    }
    after.assert_win(Black);
    assert!(!result.lines.iter().any(|path| path.moves[0] == detour));
}

#[test]
fn article_32_royal_capture_only_cooperative_short_reply_does_not_turn_a_cook_into_a_merge() {
    // Neither first check can force a capture in three: R4a lets the
    // king go to 1b, and Q1d lets it go to 2a. The other checking piece
    // can then move, covering all replies. 2a is the only escape from
    // Q1d: Black's king covers 2b. The exposed 1b response and the rook
    // detour would rejoin the main line at ply 3, but are not optimal.
    let root = game("11k/12/9K2/12/8R3/9Q2/12/12/12/12/12/12 b - 1", CAPTURE_END);
    let rules = root.game.rules().into();
    let main = ["4e4a", "1a1b", "3f1d", "1b1c", "1d1c"].map(|text| mv(&root, text));
    let detour = ["3f1d", "1a1b", "4e4a", "1b1c", "1d1c"].map(|text| mv(&root, text));
    let mut main_replay = root.clone();
    let mut detour_replay = root.clone();
    for (i, (a, b)) in main.into_iter().zip(detour).enumerate() {
        main_replay.play_checking_move(Black, a).unwrap();
        detour_replay.play_checking_move(Black, b).unwrap();
        if i >= 2 {
            assert_eq!(main_replay.position(), detour_replay.position());
        }
    }
    main_replay.assert_win(Black);
    detour_replay.assert_win(Black);

    // An optimal reply to Q1d goes to 2a, which cannot reach 1c in
    // one move. To end with Q1c and R4a after Q1d, Black must put the
    // rook on 4a at ply 3, then take the king on 1c: reversing those
    // moves would require White's king to travel from 2a to 4a in one.
    let result = examine(root.position(), rules, 5, 0).unwrap();
    assert_eq!(result.plies, 5);
    assert!(!result.lines.iter().any(|path| path.moves == detour));
    let notes = notes_for_line(root.position(), rules, &result, &main, 0).unwrap();
    assert_eq!(
        notes
            .entries
            .iter()
            .find(|note| note.ply == 0 && note.mv == detour[0])
            .unwrap()
            .kind,
        NoteKind::Cook
    );
}

#[test]
fn article_24_1_branch_witness_follows_main_after_merge() {
    // A hand-assembled graph merges after the defender captures either
    // version of a checking piece. From that shared node a later defender
    // variation can lead to a different finish; the note follows the
    // main path anyway, even if the variation was enumerated first.
    let root = game("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1", WITHOUT_EXHAUSTION);
    let [a, b, c, d, e, f, g] =
        ["4e1b", "4e1b+", "1a1b", "3d1d", "1b2a", "1b2b", "1d2d"].map(|text| mv(&root, text));
    let pos = |board| finish(board).positions.pop().unwrap();
    let initial = root.position();
    let shared = pos("12/11k/12/9R2/12/12/12/12/12/12/12/K11");
    let end = pos("12/12/12/10R1/12/12/12/12/12/12/12/K11");
    let path = |moves, first, reply, end: &minase_core::Position| BestLine {
        moves,
        positions: vec![
            initial.clone(),
            pos(first),
            shared.clone(),
            shared.clone(),
            pos(reply),
            end.clone(),
        ],
    };
    let main = path(
        vec![a, c, d, e, g],
        "11k/11H/12/9R2/12/12/12/12/12/12/12/K11",
        "10k1/12/12/11R/12/12/12/12/12/12/12/K11",
        &end,
    );
    let alternate = path(
        vec![b, c, d, f, g],
        "11k/11+H/12/9R2/12/12/12/12/12/12/12/K11",
        "12/10k1/12/11R/12/12/12/12/12/12/12/K11",
        &shared,
    );
    assert_eq!(
        branch_witness(&[alternate], &main, 0, b, Black),
        (Some(2), vec![b, c, d, e, g])
    );
}

#[test]
fn article_24_1_kirin_routes_can_only_merge_at_the_finish() {
    // The king is boxed in by its own pawns, which have no moves.
    // After either kirin check (from 1j or 3l), only 12j12k is
    // available. Both kirin jumps finish on 1l with the same board.
    let root = game(
        "12/12/12/12/12/12/12/12/12/p8O2/10pp/10pk b - 1",
        CAPTURE_END,
    );
    let main = ["3j1j", "12j12k", "1j1l"].map(|text| mv(&root, text));
    let alt = ["3j3l", "12j12k", "3l1l"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 3, 0).unwrap();
    assert_eq!(result.plies, 3);
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    let cook = notes
        .entries
        .iter()
        .find(|note| note.ply == 0 && note.mv == alt[0])
        .unwrap();
    assert_eq!(cook.kind, NoteKind::NonUnique { merge: 3 });
    assert_eq!(cook.continuation, alt);
}

#[test]
fn article_24_1_queen_routes_merge_before_a_later_defender_variation() {
    // After either queen check, White can go to 1b and the queen can
    // reach 3b with the same board. 1a and 1c both escape capture there;
    // the witness returns to the main line and follows 1a.
    let root = game("11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1", WITHOUT_EXHAUSTION);
    let main = ["3d3a", "1a1b", "3a3b", "1b1a", "5d1d"].map(|text| mv(&root, text));
    let result = examine(root.position(), root.game.rules().into(), 5, 0).unwrap();
    assert_eq!(result.plies, 5);
    let notes =
        notes_for_line(root.position(), root.game.rules().into(), &result, &main, 0).unwrap();
    let cook = notes
        .entries
        .iter()
        .find(|note| note.ply == 0 && note.mv == mv(&root, "3d3c"))
        .unwrap();
    assert_eq!(cook.kind, NoteKind::NonUnique { merge: 3 });
    assert_eq!(
        cook.continuation,
        ["3d3c", "1a1b", "3c3b", "1b1a", "5d1d"].map(|text| mv(&root, text))
    );
    let variation = notes
        .entries
        .iter()
        .find(|note| note.ply == 3 && note.mv == mv(&root, "1b1c"))
        .unwrap();
    assert_eq!(
        variation.kind,
        NoteKind::PenultimateVariation {
            merge: None,
            escapes: true
        }
    );
}

#[test]
fn article_24_1_selection_compares_finishes_beyond_a_merge_and_split() {
    // Both queen routes arrive at 3b with the king on 1b. From there
    // 1a and 1c both escape, but 5d1d mates in either case. The 1c
    // finish is 3 by 3 versus 3 by 4 for 1a, with three pieces in
    // both. The earlier-generated queen destination is 3c, not 3a
    // (lower dense rank on the same file).
    let root = game("11k/12/12/7R1Q2/12/12/12/12/12/12/12/12 b - 1", WITHOUT_EXHAUSTION);
    let result = examine(root.position(), root.game.rules().into(), 5, 0).unwrap();
    let expected = ["3d3c", "1a1b", "3c3b", "1b1c", "5d1d"].map(|text| mv(&root, text));
    let four = [
        expected,
        ["3d3c", "1a1b", "3c3b", "1b1a", "5d1d"].map(|text| mv(&root, text)),
        ["3d3a", "1a1b", "3a3b", "1b1c", "5d1d"].map(|text| mv(&root, text)),
        ["3d3a", "1a1b", "3a3b", "1b1a", "5d1d"].map(|text| mv(&root, text)),
    ];
    let paths: Vec<_> = result
        .lines
        .into_iter()
        .filter(|path| four.iter().any(|moves| path.moves == *moves))
        .collect();
    assert_eq!(paths.len(), 4);
    assert!(
        paths
            .iter()
            .all(|path| path.positions[3] == paths[0].positions[3])
    );
    assert_eq!(paths[select_main(&paths, Black)].moves, expected);
}

#[test]
fn article_22_escape_exactly_one_ply_shorter_is_not_an_edge() {
    // After 3h3j, 1l1k takes the lance and escapes royal capture.
    // 3j4k then takes White's last active piece and wins by
    // exhaustion. Instead 4k2k interposes: after 3j2k, either king
    // capture leaves White bare and one Black extra piece on ply 4.
    // The other 14 replies are exposed: the king steps to 2k, or
    // the side mover goes to 3k, 1k (either promotion choice on
    // capture, Article 18), 5k–12k, 4j, or 4l.
    let root = game(
        "K11/12/12/12/12/12/12/9Q2/12/12/8m2L/10pk b - 1",
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
    );
    let rules = root.game.rules().into();
    let check = mv(&root, "3h3j");
    let short = mv(&root, "1l1k");
    let block = mv(&root, "4k2k");
    let result = examine(root.position(), rules, 4, 0).unwrap();
    assert_eq!(result.plies, 4);
    let main = result
        .lines
        .iter()
        .find(|path| path.moves[..2] == [check, block])
        .unwrap();
    assert!(
        !result
            .lines
            .iter()
            .any(|path| path.moves[..2] == [check, short])
    );
    let notes = notes_for_line(root.position(), rules, &result, &main.moves, 0).unwrap();
    assert_eq!(notes.short_variations, 15);
}

#[test]
fn article_22_7_early_defender_variation_can_merge_before_a_defender_finish() {
    // The two ways to interpose on 2k both last until White's exhaustion
    // grace move. The bishop takes either version of the pawn on ply 3,
    // erasing the promotion difference before the last reply.
    let root = game(
        "12/12/12/12/12/12/12/12/10B1/10pK/11L/10pk b - 1",
        "lion-counter:protected+promotion:zone-with-entry-delay+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
    );
    let check = mv(&root, "2i3j");
    let block = mv(&root, "2j2k");
    let promoted = mv(&root, "2j2k+");
    let result = examine(root.position(), root.game.rules().into(), 4, 0).unwrap();
    assert_eq!(result.plies, 4);
    let main = result
        .lines
        .iter()
        .find(|path| path.moves[..2] == [check, block])
        .unwrap();
    let notes = notes_for_line(
        root.position(),
        root.game.rules().into(),
        &result,
        &main.moves,
        0,
    )
    .unwrap();
    let variation = notes
        .entries
        .iter()
        .find(|note| note.ply == 1 && note.mv == promoted)
        .unwrap();
    assert_eq!(variation.kind, NoteKind::Variation { merge: Some(3) });
}

#[test]
fn article_24_1_earliest_merge_can_be_in_a_later_enumerated_route() {
    // Abstract paths isolate the selection across routes. The first
    // alternative does not share a board until ply 3; the second
    // arrives at P_2, then the witness follows the principal last move.
    let root = game("11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1", WITHOUT_EXHAUSTION);
    let [a, b, c, d, e, f, g] = [
        "12l11l", "12l12k", "1a2a", "1a2b", "11l10l", "12k11k", "12k11l",
    ]
    .map(|text| mv(&root, text));
    let state = |board| finish(board).positions.pop().unwrap();
    let p = root.position().clone();
    let q = state("10k1/12/12/12/12/12/12/12/12/12/12/1K10");
    let r = state("12/10k1/12/12/12/12/12/12/12/12/12/2K9");
    let s = state("12/12/12/12/12/12/12/12/12/12/K11/12");
    let main = BestLine {
        moves: vec![a, c, e],
        positions: vec![p.clone(), p.clone(), q.clone(), s.clone()],
    };
    let late = BestLine {
        moves: vec![b, d, f],
        positions: vec![p.clone(), r.clone(), r.clone(), s],
    };
    let early = BestLine {
        moves: vec![b, c, g],
        positions: vec![p, r.clone(), q, r],
    };
    assert_eq!(
        branch_witness(&[late, early], &main, 0, b, Black),
        (Some(2), vec![b, c, e])
    );
}

fn finish(board: &str) -> BestLine {
    let line = game(&format!("{board} b - 1"), WITHOUT_EXHAUSTION);
    BestLine {
        moves: Vec::new(),
        positions: vec![line.position().clone()],
    }
}

#[test]
fn principal_line_selection_uses_all_four_priorities_then_generation_order() {
    // Hold every other criterion fixed: lance = pawn + go-between;
    // shifting a king changes just the area; upgrading one nonroyal
    // changes just its owner's value. Identical scores preserve input order.
    for (first, second, selected) in [
        ("KPI8k", "KL9k", 1),
        ("K10k", "K9k1", 1),
        ("KP9k", "KL9k", 1),
        ("Kp9k", "Kl9k", 0),
        ("KP9k", "K1P8k", 0),
    ] {
        let path = |rank| finish(&format!("{rank}/12/12/12/12/12/12/12/12/12/12/12"));
        assert_eq!(
            select_main(&[path(first), path(second)], Black),
            selected,
            "{first} versus {second}"
        );
    }
}

#[test]
fn principal_examination_reports_final_cooks_on_the_selected_line() {
    // Both 2c1c and 4d1d close file 1; 1b and 2a/2b have no safe
    // response. The alternative to the selected finish is a final cook.
    let root = game("11k/9G2/10R1/8R3/12/12/12/12/12/12/12/12 b - 1", WITHOUT_EXHAUSTION);
    let result = examine(root.position(), root.game.rules().into(), 1, 0).unwrap();
    let alternatives = [mv(&root, "2c1c"), mv(&root, "4d1d")];
    let principal = result.lines[result.principal].moves[0];
    assert!(
        alternatives
            .iter()
            .filter(|&&mv| mv != principal)
            .all(|&mv| {
                result
                    .notes
                    .entries
                    .iter()
                    .any(|note| note.ply == 0 && note.mv == mv && note.kind == NoteKind::FinalCook)
            })
    );
}
