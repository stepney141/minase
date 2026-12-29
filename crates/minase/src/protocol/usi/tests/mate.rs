use std::sync::mpsc;

use super::*;

const RULES: &str = "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none";
const DISTANT_KINGS: &str = "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1";
const DISCLOSURE: &str =
    "info string mate search considers checks and captures of the last royal only";
const MATE_STATS: &str = "info string mate-stats ";
const DEEP_POSITION: &str = "12/12/9k2/12/12/12/6R5/12/12/12/12/K11 b - 1";

fn script(protocol: &mut UsiProtocol, input: &str) -> String {
    let mut output = Vec::new();
    protocol.run(&mut Cursor::new(input), &mut output).unwrap();
    String::from_utf8(output).unwrap()
}

fn configured() -> UsiProtocol {
    let mut protocol = test_protocol();
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "{RULES}\nsetoption name USI_Hash value 1\nsetoption name EvalFile value {TEST_NETWORK}\n"
            )
        ),
        ""
    );
    protocol
}

fn ready() -> UsiProtocol {
    let mut protocol = configured();
    assert_eq!(run(&mut protocol, "isready\n"), ready_response());
    protocol
}

fn start_mate(protocol: &mut UsiProtocol, line: &str, output: &mut Vec<u8>) -> MateRequest {
    let action = protocol.handle_idle_line(line, output).unwrap();
    assert!(
        output.is_empty(),
        "{line}: {}",
        String::from_utf8_lossy(output)
    );
    let IdleAction::StartMate(request) = action else {
        panic!("expected a mate request for {line}");
    };
    request
}

fn mate_request(protocol: &mut UsiProtocol) -> MateRequest {
    let request = start_mate(protocol, "go mate infinite", &mut Vec::new());
    protocol.abandon_mate_search(request.search_id);
    request
}

struct MateLineReplay {
    game: Game,
    seen: Vec<Position>,
}

impl MateLineReplay {
    fn new(request: &MateRequest) -> Self {
        let rules = Rules {
            moves: request.rules.moves,
            exhaustion: request.rules.exhaustion,
            royal_capture_only: request.rules.royal_capture_only,
            repetition: minase_core::RepetitionRule::FourfoldDraw,
        };
        Self {
            game: Game::from_position(rules, request.position.clone()),
            seen: vec![request.position.clone()],
        }
    }

    fn play(&mut self, text: &str) -> Move {
        let mv = usi::parse(self.game.position(), text)
            .unwrap_or_else(|error| panic!("{text}: {error}"));
        let played = self.game.play(mv);
        assert!(played.is_ok(), "{text}: {played:?}");
        let position = self.game.position();
        // Article 34.2 forbids a winning line from revisiting any complete position.
        assert!(
            !self.seen.contains(position),
            "{text} repeats a position after {} plies",
            self.seen.len()
        );
        self.seen.push(position.clone());
        mv
    }
}

fn replay_mate_line(request: &MateRequest, checkmate: &str) -> (usize, WinReason) {
    let moves = checkmate
        .strip_prefix("checkmate ")
        .unwrap_or_else(|| panic!("expected a checkmate line: {checkmate}"));
    let mut moves = moves.split_whitespace().peekable();
    assert!(moves.peek().is_some(), "{checkmate}");
    let mut replay = MateLineReplay::new(request);
    let attacker = request.position.side_to_move();
    let defender = attacker.opposite();
    let generator = MoveGenerator::new(request.rules.moves);
    let mut length = 0;
    let mut non_check = None;
    for text in moves {
        let attacking_move = replay.game.position().side_to_move() == attacker;
        replay.play(text);
        let position = replay.game.position();
        if attacking_move {
            let royals = position.royal_pieces(defender);
            let allowed = royals.is_empty()
                || match request.rules.check {
                    crate::search::mate::MateCheck::AllRoyals => position.is_in_check(&generator),
                    crate::search::mate::MateCheck::AnyRoyal => {
                        let mut probe = position.clone();
                        probe.make_null_move();
                        let mut captures = Vec::new();
                        generator.generate_moves(&probe, &mut captures);
                        captures.into_iter().any(|mv| {
                            probe
                                .captured_squares(mv)
                                .into_iter()
                                .flatten()
                                .any(|square| royals.contains(square))
                        })
                    }
                };
            if !allowed {
                non_check.get_or_insert(text);
            }
        }
        length += 1;
    }
    assert_eq!(non_check, None, "non-checking attack in {checkmate}");
    let GameStatus::Finished(GameResult::Win { winner, reason }) = replay.game.status() else {
        panic!(
            "mate line did not end in a win: {checkmate}; {:?}",
            replay.game.status()
        );
    };
    assert_eq!(winner, attacker, "{checkmate}");
    (length, reason)
}

fn assert_mate_reply<'a>(output: &'a str, expected: &str) -> &'a str {
    assert!(!output.contains("bestmove "), "{output}");
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with("checkmate "))
            .count(),
        1,
        "{output}"
    );
    assert_eq!(
        output
            .lines()
            .filter(|line| line.starts_with(MATE_STATS))
            .count(),
        1,
        "{output}"
    );
    let mut lines = output.lines().rev();
    assert_eq!(lines.next(), Some(expected), "{output}");
    lines.next().unwrap().strip_prefix(MATE_STATS).unwrap()
}

#[test]
fn examine_options_are_case_insensitive_and_invalid_updates_leave_them_unchanged() {
    use crate::search::mate::MateGoal;

    let mut protocol = test_protocol();
    let options = run(&mut protocol, "usi");
    assert!(options.lines().any(|line| line
        == "option name MateGoal type combo default any var any var shortest var examine"));
    assert!(
        options
            .lines()
            .any(|line| line == "option name MateCookExtraPlies type spin default 0 min 0 max 255")
    );
    assert_eq!(protocol.mate_search_goal(), MateGoal::Any);
    let mut output = Vec::new();
    for (input, expected) in [
        ("sHoRtEsT", MateGoal::Shortest),
        ("EXAMINE", MateGoal::Examine { extra_plies: 0 }),
    ] {
        protocol.set_mate_goal(Some(input), &mut output).unwrap();
        assert_eq!(protocol.mate_search_goal(), expected);
    }
    for value in ["0", "255"] {
        protocol
            .set_mate_cook_extra_plies(Some(value), &mut output)
            .unwrap();
        assert_eq!(
            protocol.mate_search_goal(),
            MateGoal::Examine {
                extra_plies: value.parse().unwrap()
            }
        );
    }
    assert!(output.is_empty());
    for (value, expected) in [
        (None, "MateGoal requires a value"),
        (Some("invalid"), "invalid MateGoal value 'invalid'"),
    ] {
        output.clear();
        protocol.set_mate_goal(value, &mut output).unwrap();
        assert!(String::from_utf8_lossy(&output).contains(expected));
        assert_eq!(
            protocol.mate_search_goal(),
            MateGoal::Examine { extra_plies: 255 }
        );
    }
    for (value, expected) in [
        (None, "MateCookExtraPlies requires a value"),
        (
            Some("256"),
            "MateCookExtraPlies must be an integer from 0 to 255",
        ),
        (
            Some("-1"),
            "MateCookExtraPlies must be an integer from 0 to 255",
        ),
        (
            Some(""),
            "MateCookExtraPlies must be an integer from 0 to 255",
        ),
        (
            Some("２"),
            "MateCookExtraPlies must be an integer from 0 to 255",
        ),
        (
            Some("18446744073709551616"),
            "MateCookExtraPlies must be an integer from 0 to 255",
        ),
    ] {
        output.clear();
        protocol
            .set_mate_cook_extra_plies(value, &mut output)
            .unwrap();
        assert!(String::from_utf8_lossy(&output).contains(expected));
        assert_eq!(
            protocol.mate_search_goal(),
            MateGoal::Examine { extra_plies: 255 }
        );
    }
    for (input, expected) in [("any", MateGoal::Any), ("shortest", MateGoal::Shortest)] {
        output.clear();
        protocol.set_mate_goal(Some(input), &mut output).unwrap();
        assert!(output.is_empty());
        assert_eq!(protocol.mate_search_goal(), expected);
    }
}

#[test]
fn examination_formats_all_eight_note_kinds_and_only_applicable_fields() {
    use super::super::mate::write_examination;
    use crate::search::mate::*;

    let rules = Rules::LISHOGI.moves;
    let root = minase_core::notation::sfen::parse_extended_sfen(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        rules,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let main = usi::parse(&root, "1b1a+").unwrap();
    let alternative = usi::parse(&root, "1b2b").unwrap();
    let mut child = root.clone();
    child.make_move_unchecked(alternative, rules);
    let reply = usi::parse(&child, "1a2a").unwrap();
    let moves = vec![reply];
    let notes = [
        MateNoteKind::Variation {
            merge: MateMerge::Unknown,
            moves: vec![],
        },
        MateNoteKind::FinalReplyVariation {
            merge: MateMerge::Earliest(2),
            escaping: true,
            moves: moves.clone(),
        },
        MateNoteKind::Cook {
            moves: moves.clone(),
        },
        MateNoteKind::NonLimiting {
            merge: 2,
            explored: false,
            moves: moves.clone(),
        },
        MateNoteKind::SameLengthAttack {
            moves: moves.clone(),
        },
        MateNoteKind::FinalMoveCook,
        MateNoteKind::LongerCook { plies: 1, moves },
        MateNoteKind::Undecided {
            scope: MateQueryScope::SameLength,
            reason: MateUndecidedReason::ApproxRepetition,
        },
    ]
    .into_iter()
    .map(|kind| MateNote::for_usi_test(0, alternative, kind))
    .collect();
    let report = MateExaminationReport::for_usi_test(
        MateSelection::Provisional(MateExaminationReason::Undecided),
        MateExaminedRange::Partial {
            from: 1,
            reason: MateExaminationReason::Search(MateReason::NodeBudget),
        },
        false,
        MateLonger::Skipped(MateExaminationReason::Search(MateReason::MaxPly)),
        notes,
        [2, 3, 4],
    );
    let result = MateResult::for_usi_mate_test(
        vec![main],
        MateShortest::Exact(1),
        MateMainLine::Restored,
        MateExamination::Examined(report),
    );
    let mut out = Vec::new();
    write_examination(&mut out, &root, rules, &result, false, SearchEnd::Report).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        concat!(
            "info string mate-note kind=variation ply=0 move=1b2b merge=unknown explored=false\n",
            "info string mate-note kind=final_reply_variation ply=0 move=1b2b merge=2 explored=true escaping=true moves 1a2a\n",
            "info string mate-note kind=cook ply=0 move=1b2b merge=none explored=true moves 1a2a\n",
            "info string mate-note kind=non_limiting ply=0 move=1b2b merge=2 explored=false moves 1a2a\n",
            "info string mate-note kind=same_length_attack ply=0 move=1b2b merge=unknown explored=false moves 1a2a\n",
            "info string mate-note kind=final_move_cook ply=0 move=1b2b\n",
            "info string mate-note kind=longer_cook ply=0 move=1b2b plies=1 moves 1a2a\n",
            "info string mate-note kind=undecided ply=0 move=1b2b scope=same_length reason=approx_repetition\n",
            "info string mate-notes status=partial selection=provisional selection_reason=undecided examined_from=1 examined_reason=node_budget branches=partial longer=skipped longer_from=1 longer_reason=max_ply variation=1 final_reply_variation=1 cook=1 non_limiting=1 same_length_attack=1 final_move_cook=1 longer_cook=1 undecided=1 not_same_length=2 shorter_variation=3 final_unescaping=4\n",
        )
    );
}

#[test]
fn examination_summary_requires_all_coverage_and_reports_why_it_never_started() {
    use super::super::mate::write_examination;
    use crate::search::mate::*;

    let rules = Rules::LISHOGI.moves;
    let root = minase_core::notation::sfen::parse_extended_sfen(
        "11k/11R/12/12/12/12/12/12/12/12/12/K11 b - 1",
        rules,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let main = usi::parse(&root, "1b1a").unwrap();
    let write = |examination, main_line| {
        let result = MateResult::for_usi_mate_test(
            vec![main],
            MateShortest::Exact(1),
            main_line,
            examination,
        );
        let mut out = Vec::new();
        write_examination(&mut out, &root, rules, &result, false, SearchEnd::Report).unwrap();
        String::from_utf8(out).unwrap()
    };
    assert_eq!(
        write(
            MateExamination::NotStarted(MateReason::Stopped),
            MateMainLine::UpperBound(MateReason::Stopped)
        ),
        "info string mate-notes status=not_started reason=stopped\n"
    );
    let selected = MateSelection::Selected;
    let complete = MateExaminedRange::Complete;
    for (selection, examined, branches, longer, expected) in [
        (selected, complete, true, MateLonger::Complete, "complete"),
        (selected, complete, true, MateLonger::Off, "complete"),
        (
            selected,
            complete,
            true,
            MateLonger::Skipped(MateExaminationReason::Search(MateReason::MaxPly)),
            "partial",
        ),
        (
            selected,
            MateExaminedRange::Partial {
                from: 1,
                reason: MateExaminationReason::Search(MateReason::NodeBudget),
            },
            true,
            MateLonger::Complete,
            "partial",
        ),
        (selected, complete, false, MateLonger::Complete, "partial"),
        (
            MateSelection::Provisional(MateExaminationReason::GraphLimit),
            complete,
            true,
            MateLonger::Complete,
            "partial",
        ),
        (
            selected,
            complete,
            true,
            MateLonger::Partial {
                from: 0,
                reason: MateExaminationReason::Undecided,
            },
            "partial",
        ),
    ] {
        let report = MateExaminationReport::for_usi_test(
            selection,
            examined,
            branches,
            longer,
            vec![],
            [0; 3],
        );
        let text = write(MateExamination::Examined(report), MateMainLine::Restored);
        let (selection, reason) = match selection {
            MateSelection::Selected => ("selection=selected", "selection_reason=none"),
            MateSelection::Provisional(MateExaminationReason::GraphLimit) => {
                ("selection=provisional", "selection_reason=graph_limit")
            }
            other => panic!("unexpected selection fixture: {other:?}"),
        };
        assert_eq!(
            text.split_whitespace().skip(4).take(2).collect::<Vec<_>>(),
            [selection, reason],
            "{text}"
        );
        if matches!(longer, MateLonger::Skipped(_)) {
            assert!(
                text.contains(" longer=skipped longer_from=1 longer_reason=max_ply "),
                "{text}"
            );
        }
        assert_eq!(
            text.split_whitespace().nth(3),
            Some(format!("status={expected}").as_str()),
            "{text}"
        );
    }
}

#[test]
fn examination_options_survive_goal_changes_through_public_commands() {
    use crate::search::mate::MateGoal;

    let mut protocol = test_protocol();
    for (goal, n, expected) in [
        ("any", 7, MateGoal::Any),
        ("shortest", 91, MateGoal::Shortest),
    ] {
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name MateGoal value {goal}")
            ),
            ""
        );
        assert_eq!(
            run(
                &mut protocol,
                &format!("setoption name MateCookExtraPlies value {n}")
            ),
            ""
        );
        assert_eq!(protocol.mate_search_goal(), expected);
        assert_eq!(
            run(&mut protocol, "setoption name MateGoal value examine"),
            ""
        );
        assert_eq!(
            protocol.mate_search_goal(),
            MateGoal::Examine { extra_plies: n }
        );
    }
}

#[test]
fn examination_result_orders_lines_and_formats_timed_out_branch_positions() {
    use super::super::mate::write_result;
    use crate::search::mate::*;

    let rules = Rules::LISHOGI.moves;
    let root = minase_core::notation::sfen::parse_extended_sfen(
        "11k/12/12/12/11R/12/12/12/12/12/12/K11 b - 1",
        rules,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let mut position = root.clone();
    let mut main = Vec::new();
    for text in ["1e1d", "1a2a", "1d1a"] {
        let mv = usi::parse(&position, text).unwrap();
        position.make_move_unchecked(mv, rules);
        main.push(mv);
    }
    let mut branch = root.clone();
    for &mv in &main[..2] {
        branch.make_move_unchecked(mv, rules);
    }
    let notes = ["1d1c", "1d1c+"]
        .map(|text| {
            MateNote::for_usi_test(
                2,
                usi::parse(&branch, text).unwrap(),
                MateNoteKind::Undecided {
                    scope: MateQueryScope::Longer,
                    reason: MateUndecidedReason::NoWitness,
                },
            )
        })
        .to_vec();
    let stop = MateExaminationReason::Search(MateReason::Stopped);
    let report = MateExaminationReport::for_usi_test(
        MateSelection::Provisional(stop),
        MateExaminedRange::Complete,
        false,
        MateLonger::Partial {
            from: 2,
            reason: stop,
        },
        notes,
        [2, 0, 0],
    );
    let result = MateResult::for_usi_mate_test(
        main,
        MateShortest::Exact(3),
        MateMainLine::Restored,
        MateExamination::Examined(report),
    );
    let mut out = Vec::new();
    write_result(
        &mut out,
        &root,
        Rules::LISHOGI.into(),
        &result,
        MateGoal::Examine { extra_plies: 2 },
        true,
        SearchEnd::Natural,
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 6, "{text}");
    assert!(lines[0].starts_with("info string mate-stats verified=mate "));
    assert_eq!(
        lines[1],
        "info string mate-shortest status=exact plies=3 line=restored"
    );
    assert_eq!(
        lines[2],
        "info string mate-note kind=undecided ply=2 move=1d1c scope=longer reason=no_witness"
    );
    assert_eq!(
        lines[3],
        "info string mate-note kind=undecided ply=2 move=1d1c+ scope=longer reason=no_witness"
    );
    assert!(lines[4].starts_with("info string mate-notes status=partial selection=provisional selection_reason=timeout examined_from=0 examined_reason=none branches=partial longer=partial longer_from=2 longer_reason=timeout "));
    assert_eq!(lines[5], "checkmate 1e1d 1a2a 1d1a");
}

#[test]
fn examination_stage_names_and_measurements_follow_usi() {
    use super::super::mate::write_stage;
    use crate::search::mate::MateStage;

    let mut out = Vec::new();
    for stage in [MateStage::Examined, MateStage::Selected] {
        write_stage(&mut out, stage, 5, 42, std::time::Duration::from_micros(27)).unwrap();
    }
    assert_eq!(
        String::from_utf8(out).unwrap(),
        concat!(
            "info string mate-stage name=examined plies=5 visits=42 time_us=27\n",
            "info string mate-stage name=selected plies=5 visits=42 time_us=27\n",
        )
    );
}

#[test]
fn go_mate_rejects_in_rule_lifecycle_synchronization_syntax_and_preparation_order() {
    let mut protocol = test_protocol();
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: required option RuleSet is not set\n"
    );
    assert_eq!(run(&mut protocol, RULES), "");
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: go requires an active game\n"
    );
    assert_eq!(run(&mut protocol, "position startpos"), "");
    assert_eq!(
        error_lines(&run(&mut protocol, "position nonsense")).len(),
        1
    );
    assert_eq!(
        run(&mut protocol, "go mate"),
        "info string error: go requires a synchronized position\n"
    );
    assert_eq!(
        run(&mut protocol, "position startpos\ngo mate"),
        "info string error: go mate requires a positive integer or infinite\n"
    );
    assert_eq!(
        run(&mut protocol, "go mate 10"),
        "info string error: go requires isready\n"
    );
}

#[test]
fn go_mate_requires_adjacent_positive_limits_without_other_go_arguments() {
    let mut protocol = rules_only_protocol();
    assert_eq!(run(&mut protocol, "position startpos"), "");
    let mut reject = |arguments: &str, expected: &str| {
        assert_eq!(
            run(&mut protocol, &format!("go {arguments}")),
            format!("info string error: {expected}\n"),
            "{arguments}"
        );
    };
    for arguments in [
        "mate",
        "mate nodes 10",
        "mate mate",
        "mate nodes 10 infinite",
        "mate 0",
        "mate -1",
        "mate 18446744073709551616",
        "mate １２",
        "mate infinity",
    ] {
        reject(arguments, "go mate requires a positive integer or infinite");
    }
    for arguments in [
        "nodes mate",
        "mate infinite nodes",
        "mate infinite nodes 0",
        "mate infinite nodes -1",
        "mate infinite nodes 18446744073709551616",
        "mate infinite nodes infinite",
    ] {
        reject(arguments, "go nodes must be a positive integer");
    }
    for (arguments, repeated) in [
        ("mate infinite mate 10", "mate"),
        ("mate infinite nodes 1 nodes 2", "nodes"),
    ] {
        reject(arguments, &format!("go {repeated} must be specified once"));
    }
    for (arguments, token) in [
        ("movetime mate", "movetime"),
        ("infinite mate 10", "infinite"),
        ("mate 10 infinite", "infinite"),
        ("depth 1 mate 10", "depth"),
        ("mate 10 movetime 1", "movetime"),
        ("btime 1 mate infinite", "btime"),
        ("mate infinite wtime 1", "wtime"),
        ("mate infinite binc 1", "binc"),
        ("mate infinite winc 1", "winc"),
        ("mate infinite byoyomi 1", "byoyomi"),
        ("mate infinite ponder", "ponder"),
        ("unknown mate infinite", "unknown"),
    ] {
        reject(arguments, &format!("unsupported go argument '{token}'"));
    }
}

#[cfg(feature = "native")]
fn request_only_protocol(rules: &str) -> UsiProtocol {
    // The ready MCTS fixture uses a uniform evaluator instead of loading a network.
    let mut protocol =
        UsiProtocol::with_searcher(Searcher::Mcts(search::mcts::Engine::ready_for_test()));
    let output = run(
        &mut protocol,
        &format!("setoption name RuleSet value {rules}\nisready"),
    );
    assert_eq!(output.lines().last(), Some("readyok"), "{output}");
    protocol
}

#[test]
fn mate_check_parser_preserves_the_last_valid_option() {
    use crate::search::mate::MateCheck;
    let mut protocol = UsiProtocol::new();
    let mut out = Vec::new();
    assert_eq!(protocol.mate_check, MateCheck::AllRoyals);
    for (input, check) in [
        ("AnY_RoYaL", MateCheck::AnyRoyal),
        ("ALL_ROYALS", MateCheck::AllRoyals),
    ] {
        protocol.set_mate_check(Some(input), &mut out).unwrap();
        assert!(out.is_empty());
        assert_eq!(protocol.mate_check, check);
        for (invalid, message) in [
            (None, "MateCheck requires a value"),
            (Some("invalid"), "invalid MateCheck value 'invalid'"),
        ] {
            out.clear();
            protocol.set_mate_check(invalid, &mut out).unwrap();
            assert!(String::from_utf8_lossy(&out).contains(message));
            assert_eq!(protocol.mate_check, check);
        }
        out.clear();
    }
    assert!(run(&mut protocol, "usi").lines().any(|line| {
        line == "option name MateCheck type combo default all_royals var all_royals var any_royal"
    }));
}

#[test]
fn mate_check_nomate_scope_is_written_from_request_rules() {
    use crate::search::mate::{MateCheck, MateGoal, MateResult, MateRules};
    let base = MateRules::from(Rules::JCSA);
    let position = parse_extended_sfen(DISTANT_KINGS, base.moves)
        .unwrap()
        .restore_position()
        .unwrap();
    let result = MateResult::for_usi_nomate_test();
    for (check, scope) in [
        (MateCheck::AllRoyals, DISCLOSURE),
        (
            MateCheck::AnyRoyal,
            "info string mate search considers checks against any royal and captures of the last royal only",
        ),
    ] {
        let mut out = Vec::new();
        super::super::mate::write_result(
            &mut out,
            &position,
            MateRules { check, ..base },
            &result,
            MateGoal::Any,
            false,
            SearchEnd::Natural,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(text.lines().next(), Some(scope));
        assert_eq!(text.lines().last(), Some("checkmate nomate"));
    }
}

#[cfg(feature = "native")]
#[test]
fn mate_check_setoption_snapshots_the_condition_for_go_mate() {
    use crate::search::mate::{MateCheck, MateResult};
    let mut protocol = request_only_protocol(
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
    );
    assert_eq!(
        run(&mut protocol, &format!("position sfen {DISTANT_KINGS}")),
        ""
    );
    assert_eq!(
        run(&mut protocol, "setoption name MateCheck value any_royal"),
        ""
    );
    let mut out = Vec::new();
    let request = start_mate(&mut protocol, "go mate infinite", &mut out);
    assert_eq!(request.rules.check, MateCheck::AnyRoyal);
    protocol
        .set_mate_check(Some("all_royals"), &mut out)
        .unwrap();
    protocol
        .handle_mate_finished(
            request.search_id,
            Ok(MateResult::for_usi_nomate_test()),
            false,
            &mut out,
        )
        .unwrap();
    assert!(
        String::from_utf8(out)
            .unwrap()
            .starts_with("info string mate search considers checks against any royal ")
    );
}

#[test]
fn article_35_2_usi_replay_accepts_an_any_royal_checking_line() {
    use crate::search::mate::{MateCheck, MateGoal, MateRules};
    let rules = MateRules {
        check: MateCheck::AnyRoyal,
        ..Rules::LISHOGI.into()
    };
    let position = parse_extended_sfen(
        "12/12/12/12/12/12/6p5/12/12/2O9/pp8pp/+ep7Opk b - 1",
        rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    let request = MateRequest {
        position,
        rules,
        goal: MateGoal::Any,
        hash_size_mib: 1,
        movetime: None,
        nodes: None,
        max_ply: std::num::NonZeroU32::new(5).unwrap(),
        search_id: 1,
    };
    assert_eq!(
        replay_mate_line(&request, "checkmate 10j12j 6g6h 3l1l 6h6i 12j12l"),
        (5, WinReason::RoyalCapture)
    );
}

#[cfg(feature = "native")]
#[test]
fn article_34_1_mate_diagram_is_the_current_position_with_both_temporary_rights() {
    let mut protocol = request_only_protocol(
        "lion-counter:unconditional-non-lion+promotion:one-move-recovery+repetition:fourfold-draw+exhaustion:none",
    );
    // A rook captures a lion in the promotion zone without promoting (articles 15 and 30).
    assert_eq!(
        run(
            &mut protocol,
            "position sfen 11k/12/12/6n5/6R5/12/12/12/12/12/12/K11 b - 1 moves 6e6d",
        ),
        ""
    );
    let request = mate_request(&mut protocol);
    let expected = parse_extended_sfen(
        "11k/12/12/6R5/12/12/12/12/12/12/12/K11 w 6d 2 6d",
        request.rules.moves,
    )
    .unwrap()
    .restore_position()
    .unwrap();
    assert_eq!(request.position, expected);
}

#[cfg(feature = "native")]
#[test]
fn article_34_2_and_6_mate_input_is_independent_of_prior_moves_and_repetition_rule() {
    let mut protocol = request_only_protocol(
        "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
    );
    assert_eq!(
        run(
            &mut protocol,
            "position sfen 10k1/12/12/12/12/12/12/12/12/12/12/K11 w - 4",
        ),
        ""
    );
    let baseline = mate_request(&mut protocol);

    for repetition in [
        "repetition:fourfold-draw",
        "repetition:forbid-any",
        "repetition:forbid-fourth",
    ] {
        let mut protocol = request_only_protocol(&format!(
            "lion-counter:protected+promotion:standard+{repetition}+exhaustion:none"
        ));
        for moves in ["12l11l 1a2a 11l12l", "12l12k 1a2a 12k12l"] {
            assert_eq!(
                run(
                    &mut protocol,
                    &format!("position sfen {DISTANT_KINGS} moves {moves}"),
                ),
                "",
                "{repetition}, {moves}"
            );
            let request = mate_request(&mut protocol);
            assert_eq!(
                (&request.position, request.rules),
                (&baseline.position, baseline.rules),
                "{repetition}, {moves}"
            );
        }
    }
}

#[cfg(feature = "native")]
#[test]
fn article_31_forbid_any_ordinary_go_after_mate_request_retains_the_game_history() {
    let mut protocol = request_only_protocol(
        "lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:none",
    );
    assert_eq!(
        run(
            &mut protocol,
            &format!("position sfen {DISTANT_KINGS} moves 12l11l 1a2a 11l12l"),
        ),
        ""
    );
    let game = protocol.engine().unwrap().game();
    let history = game.repetition_key_history().to_vec();
    assert_eq!(history.len(), 4); // Start, plus each of the three played moves.
    let diagram = mate_request(&mut protocol);

    inspect_go(&mut protocol, "go depth 1", |request| {
        assert_eq!(request.snapshot.position(), &diagram.position);
        assert_eq!(
            request.snapshot.repetition(),
            search::SearchRepetition::ForbidAny
        );
        assert_eq!(request.snapshot.history_keys(), history);
        // White would restore the game's initial position, so repetition:forbid-any prohibits the move.
        let return_move = usi::parse(request.snapshot.position(), "2a1a").unwrap();
        assert!(!request.snapshot.root_moves().contains(&return_move));
    });
}

#[test]
fn accepting_go_mate_releases_the_normal_tt_and_keeps_histories() {
    use crate::search::history_test_support::{history_samples, seed_histories};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let searcher = protocol.searcher.as_mut().unwrap();
    assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 1);
    let before = seed_histories(searcher.histories_mut_for_test());

    assert!(matches!(
        protocol
            .handle_idle_line("go mate infinite nodes 100", &mut Vec::new())
            .unwrap(),
        IdleAction::StartMate(_)
    ));

    let searcher = protocol.searcher.as_ref().unwrap();
    assert!(searcher.transposition_table().is_none());
    assert!(!searcher.is_prepared());
    assert_eq!(history_samples(searcher.histories_for_test()), before);
}

#[test]
fn rejected_go_mate_leaves_the_normal_tt_allocated() {
    for (prepared, invalid_position, command, error) in [
        (
            true,
            false,
            "go mate",
            "info string error: go mate requires a positive integer or infinite\n",
        ),
        (
            false,
            false,
            "go mate infinite nodes 100",
            "info string error: go requires isready\n",
        ),
        (
            true,
            true,
            "go mate infinite nodes 100",
            "info string error: go requires a synchronized position\n",
        ),
    ] {
        let mut protocol = if prepared { ready() } else { configured() };
        assert_eq!(
            run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
            ""
        );
        if invalid_position {
            assert_eq!(
                error_lines(&run(&mut protocol, "position nonsense")).len(),
                1
            );
        }
        assert_eq!(run(&mut protocol, command), error);
        assert_eq!(
            protocol
                .searcher
                .as_ref()
                .unwrap()
                .transposition_table()
                .unwrap_or_else(|| panic!("{command} released the table despite: {error}"))
                .capacity_mib(),
            1
        );
    }
}

#[test]
fn tt_reports_unallocated_after_go_mate() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    assert_eq!(
        run(&mut protocol, "tt"),
        "info string error: tt requires an allocated transposition table\n"
    );
}

#[test]
fn after_go_mate_searches_resume_without_another_isready() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mate = "go mate infinite nodes 100";
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");
    assert_eq!(run(&mut protocol, "setoption name Threads value 2"), "");
    assert_mate_reply(&run(&mut protocol, mate), "checkmate 7g7d");

    let output = run(&mut protocol, "go depth 1");
    assert_eq!(output.lines().last(), Some("bestmove 7g7d"), "{output}");
    assert!(error_lines(&output).is_empty(), "{output}");
    let searcher = protocol.searcher.as_ref().unwrap();
    assert_eq!(searcher.transposition_table().unwrap().capacity_mib(), 1);
    assert!(searcher.is_prepared());
}

#[test]
fn evalfile_reselection_requires_another_isready_even_with_the_same_path() {
    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    let input = format!("setoption name EvalFile value {TEST_NETWORK}\ngo mate 10\n");
    assert_eq!(
        run(&mut protocol, &input),
        "info string error: go requires isready\n"
    );
    assert_eq!(run(&mut protocol, "isready"), ready_response());
    let output = run(&mut protocol, "go mate infinite nodes 100");
    assert!(
        assert_mate_reply(&output, "checkmate 7g7d")
            .starts_with("verified=mate core=mate verification=passed reason=none ")
    );
}

#[test]
fn go_mate_accepts_maximum_time_and_visit_limits_without_truncating() {
    let mut protocol = ready();
    assert_eq!(run(&mut protocol, "position startpos"), "");
    let request = start_mate(
        &mut protocol,
        "go nodes 18446744073709551615 mate 18446744073709551615",
        &mut Vec::new(),
    );
    assert_eq!(request.movetime, Some(Duration::from_millis(u64::MAX)));
    assert_eq!(request.nodes.map(std::num::NonZeroU64::get), Some(u64::MAX));
    protocol.abandon_mate_search(request.search_id);
}

#[test]
fn article_21_1_go_mate_rejects_a_game_ended_by_royal_capture() {
    assert_eq!(
        run(
            &mut rules_only_protocol(),
            &format!("position sfen {ROYAL_SFEN} moves 7g7d\ngo mate 10")
        ),
        "info string error: go requires an active game\n"
    );
}

#[cfg(feature = "native")]
#[test]
fn mcts_mate_checks_both_handshake_and_current_evaluator_settings() {
    let mut protocol =
        UsiProtocol::with_searcher(Searcher::Mcts(search::mcts::Engine::ready_for_test()));
    let input = format!(
        "{RULES}\nsetoption name USI_Hash value 1\nposition sfen {ROYAL_SFEN}\ngo mate 10\n"
    );
    let not_ready = "info string error: MCTS requires isready before go\n";
    assert_eq!(run(&mut protocol, &input), not_ready);
    assert!(run(&mut protocol, "isready\n").ends_with("readyok\n"));
    let scale = search::mcts::test_support::SCALE;
    let output = run(
        &mut protocol,
        &format!("setoption name NnCpPerLogit value {scale}\ngo mate infinite nodes 100"),
    );
    assert_mate_reply(&output, "checkmate 7g7d");
    let output = run(
        &mut protocol,
        &format!(
            "setoption name NnCpPerLogit value {}\ngo mate infinite nodes 100",
            scale * 2.0
        ),
    );
    assert_eq!(output, not_ready);
    assert!(run(&mut protocol, "isready\n").ends_with("readyok\n"));
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 100"),
        "checkmate 7g7d",
    );
    assert_eq!(
        run(
            &mut protocol,
            "setoption name NnModel value another.onnx\ngo mate infinite"
        ),
        not_ready
    );
}

#[test]
fn article_8_1_verified_nomate_discloses_the_check_only_scope() {
    let output = run(
        &mut ready(),
        &format!("position sfen {DISTANT_KINGS}\ngo mate infinite nodes 100"),
    );
    assert!(output.starts_with(&format!("{DISCLOSURE}\n")), "{output}");
    assert!(
        assert_mate_reply(&output, "checkmate nomate")
            .starts_with("verified=nomate core=nomate verification=passed reason=none ")
    );
}

#[test]
fn articles_21_3_and_32_royal_capture_only_rule_switch_changes_the_verified_sequence() {
    let sfen = "11k/9KI1/10R1/12/12/12/12/12/12/12/12/12 b - 1";
    let mut protocol = configured();
    for (rules, expected) in [
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard+royal-capture-only",
            WinReason::RoyalCapture,
        ),
        (
            "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none",
            WinReason::Mate,
        ),
    ] {
        assert_eq!(
            run(
                &mut protocol,
                &format!(
                    "setoption name RuleSet value {rules}\nisready\nusinewgame\nposition sfen {sfen}"
                ),
            ),
            ready_response()
        );
        let request = mate_request(&mut protocol);
        let output = run(&mut protocol, "go mate infinite nodes 1000");
        let checkmate = output.lines().last().unwrap_or_default();
        assert!(
            assert_mate_reply(&output, checkmate)
                .starts_with("verified=mate core=mate verification=passed reason=none "),
            "{output}"
        );
        assert_eq!(replay_mate_line(&request, checkmate).1, expected, "{rules}");
    }
}

#[test]
fn articles_12_4_and_21_5_mate_reports_the_lions_two_royal_captures() {
    let output = run(
        &mut ready(),
        "position sfen 11k/11+e/11N/12/12/12/12/12/12/12/12/K11 b - 1\ngo mate infinite nodes 200",
    );
    assert_mate_reply(&output, "checkmate 1c1b1a");
}

#[test]
fn article_22_1_omitted_immediate_win_rejects_a_disproof() {
    let output = run(
        &mut ready(),
        "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard\nusinewgame\nposition sfen K11/12/12/12/12/12/12/7B4/12/9p2/12/11k b - 1\ngo mate infinite nodes 1000",
    );
    assert!(
        assert_mate_reply(&output, "checkmate timeout").starts_with(
            "verified=unknown core=nomate verification=rejected reason=approx_immediate_win "
        ),
        "{output}"
    );
}

#[test]
fn a_missing_witness_reports_incomplete_and_timeout() {
    use minase_core::MoveRules;

    use crate::search::mate::{
        MateCoreStatus, MateGoal, MateReason, MateResult, VerificationStatus,
    };

    let move_rules = MoveRules::standard();
    let position = parse_extended_sfen(ROYAL_SFEN, move_rules)
        .unwrap()
        .restore_position()
        .unwrap();
    let candidate = usi::parse(&position, "7g7d").unwrap();
    let result = MateResult::for_usi_unverified_test(
        MateCoreStatus::Mate(candidate),
        VerificationStatus::Incomplete,
        MateReason::NoWitness,
    );
    let mut output = Vec::new();
    super::super::mate::write_result(
        &mut output,
        &position,
        Rules::JCSA.into(),
        &result,
        MateGoal::Any,
        false,
        SearchEnd::Natural,
    )
    .unwrap();

    let output = std::str::from_utf8(&output).unwrap();
    assert!(
        assert_mate_reply(output, "checkmate timeout")
            .starts_with("verified=unknown core=mate verification=incomplete reason=no_witness "),
        "{output}"
    );
}

#[test]
fn unsupported_root_reports_only_the_error_key() {
    let mut protocol = ready();
    for (sfen, error) in [
        (
            "12/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
            "error=invalid_defender_royals",
        ),
        (
            "KP10/PP10/12/12/12/12/12/12/12/12/12/11k b - 1",
            "error=no_legal_moves",
        ),
    ] {
        let output = run(
            &mut protocol,
            &format!("position sfen {sfen}\ngo mate infinite nodes 100"),
        );
        assert_eq!(
            assert_mate_reply(&output, "checkmate timeout"),
            error,
            "{output}"
        );
    }
}

#[test]
fn finite_eof_reports_stable_stats_for_a_budget_that_cannot_verify_mate() {
    use crate::search::mate::{MateGoal, MateSolver, ZeroClock};
    use std::{num::NonZeroU32, sync::atomic::AtomicBool};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let root = mate_request(&mut protocol);
    let expected = MateSolver::new(1)
        .unwrap()
        .solve(
            &root.position,
            root.rules,
            MateGoal::Any,
            1,
            NonZeroU32::new(8192).unwrap(),
            &AtomicBool::new(false),
            &ZeroClock,
        )
        .unwrap();
    let expected = expected.stats();
    let stable = ["go mate infinite nodes 1", "go nodes 1 mate infinite"].map(|command| {
        let output = run(
            &mut protocol,
            &format!("position sfen {ROYAL_SFEN}\n{command}"),
        );
        let stats = assert_mate_reply(&output, "checkmate timeout");
        let (deterministic, timings) = stats.split_once(" core_us=").unwrap();
        let fields: Vec<_> = deterministic
            .split_whitespace()
            .map(|field| field.split_once('=').unwrap())
            .collect();
        assert_eq!(
            fields.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
            [
                "verified",
                "core",
                "verification",
                "reason",
                "visits",
                "nodes",
                "research_nodes",
                "verifier_positions",
                "store_failures",
                "researches",
                "contradictions",
                "reuses",
            ]
        );
        let actual: Vec<u64> = fields[4..]
            .iter()
            .map(|(key, value)| {
                value
                    .parse()
                    .unwrap_or_else(|error| panic!("{key}={value}: {error}"))
            })
            .collect();
        assert_eq!(
            actual,
            [
                expected.visits(),
                expected.expanded_nodes(),
                expected.research_nodes(),
                expected.verifier_positions(),
                expected.store_failures(),
                expected.researches(),
                expected.contradictions(),
                expected.reuses(),
            ],
            "{command}: {output}"
        );
        let mut timings = timings.split_whitespace();
        assert!(timings.next().unwrap().parse::<u128>().is_ok());
        for key in ["verify_us=", "research_us=", "total_us="] {
            assert!(
                timings
                    .next()
                    .unwrap()
                    .strip_prefix(key)
                    .unwrap()
                    .parse::<u128>()
                    .is_ok()
            );
        }
        assert_eq!(timings.next(), None);
        assert!(deterministic.ends_with(" reuses=0"), "{output}");
        assert!(
            deterministic.starts_with(
                "verified=unknown core=mate verification=incomplete reason=node_budget visits=1 "
            ),
            "{output}"
        );
        deterministic.to_owned()
    });
    assert_eq!(stable[0], stable[1]);
}

#[test]
fn stop_and_completion_race_still_reports_exactly_one_checkmate() {
    for drive in [run, script] {
        let output = drive(
            &mut ready(),
            &format!("position sfen {ROYAL_SFEN}\ngo mate infinite\nstop\nstop\n"),
        );
        let (reply, reason) = if output.ends_with("checkmate timeout\n") {
            ("checkmate timeout", " reason=stopped ")
        } else {
            ("checkmate 7g7d", " reason=none ")
        };
        assert!(
            assert_mate_reply(&output, reply).contains(reason),
            "{output}"
        );
    }
}

#[test]
fn mate_completion_after_stop_reports_the_actual_outcome() {
    use std::sync::atomic::AtomicBool;

    use crate::search::mate::{MateGoal, MateSolver, ZeroClock};

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mut solver = MateSolver::new(1).unwrap();
    for (budget, flag, timed_out, expected, checkmate) in [
        (
            100,
            false,
            false,
            "verified=mate core=mate verification=passed reason=none ",
            "checkmate 7g7d",
        ),
        (
            100,
            false,
            true,
            "verified=unknown core=mate verification=incomplete reason=timeout ",
            "checkmate timeout",
        ),
        (
            1,
            false,
            false,
            "verified=unknown core=mate verification=incomplete reason=node_budget ",
            "checkmate timeout",
        ),
        (
            1,
            false,
            true,
            "verified=unknown core=mate verification=incomplete reason=node_budget ",
            "checkmate timeout",
        ),
        (
            100,
            true,
            true,
            "verified=unknown core=unknown verification=not_started reason=stopped ",
            "checkmate timeout",
        ),
    ] {
        let mut output = Vec::new();
        let IdleAction::StartMate(request) = protocol
            .handle_idle_line(&format!("go mate 10 nodes {budget}"), &mut output)
            .unwrap()
        else {
            panic!("prepared game should accept the request");
        };
        let result = solver
            .solve(
                &request.position,
                request.rules,
                MateGoal::Any,
                budget,
                request.max_ply,
                &AtomicBool::new(flag),
                &ZeroClock,
            )
            .unwrap();
        assert_eq!(
            protocol
                .handle_searching_line("stop".to_owned(), &mut output)
                .unwrap(),
            SearchAction::Stop
        );
        protocol
            .handle_mate_finished(request.search_id, Ok(result), timed_out, &mut output)
            .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        assert!(
            assert_mate_reply(output, checkmate).starts_with(expected),
            "{output}"
        );
    }
}

#[test]
fn shortest_completion_keeps_accepted_mate_and_nomate_after_the_deadline() {
    use crate::search::mate::{MateSolver, ZeroClock};
    use std::sync::atomic::AtomicBool;

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, "setoption name MateGoal value shortest"),
        ""
    );
    let mut solver = MateSolver::new(1).unwrap();
    for (sfen, expected) in [
        (ROYAL_SFEN, "checkmate 7g7d"),
        (DISTANT_KINGS, "checkmate nomate"),
    ] {
        assert_eq!(run(&mut protocol, &format!("position sfen {sfen}")), "");
        let mut output = Vec::new();
        let IdleAction::StartMate(request) = protocol
            .handle_idle_line("go mate 10 nodes 100", &mut output)
            .unwrap()
        else {
            panic!("prepared game should accept the request");
        };
        let result = solver
            .solve(
                &request.position,
                request.rules,
                request.goal,
                100,
                request.max_ply,
                &AtomicBool::new(false),
                &ZeroClock,
            )
            .unwrap();
        protocol
            .handle_mate_finished(request.search_id, Ok(result), true, &mut output)
            .unwrap();
        let output = std::str::from_utf8(&output).unwrap();
        let lines: Vec<_> = output.lines().collect();
        match lines.as_slice() {
            [disclosure, stats, reply] if *disclosure == DISCLOSURE => {
                assert!(stats.starts_with("info string mate-stats verified=nomate core=nomate verification=passed reason=none "));
                assert_eq!(*reply, expected);
            }
            [stats, shortest, reply] => {
                assert!(stats.starts_with("info string mate-stats verified=mate core=mate verification=passed reason=none "));
                assert_eq!(
                    *shortest,
                    "info string mate-shortest status=exact plies=1 line=restored"
                );
                assert_eq!(*reply, expected);
            }
            _ => panic!("{output}"),
        }
    }
}

#[test]
fn eof_during_unbounded_mate_reclaims_the_search_and_drains_deferred_isready() {
    for drive in [run, script] {
        let output = drive(
            &mut ready(),
            &format!("position sfen {DEEP_POSITION}\ngo mate infinite\nisready\n"),
        );
        assert!(output.ends_with(&ready_response()), "{output}");
    }
}

#[test]
fn channel_reports_natural_infinite_mate_without_stop_or_disconnect() {
    let mut protocol = ready();
    let (input, commands) = mpsc::channel();
    let (sender, lines) = mpsc::channel();
    let driver = std::thread::spawn(move || {
        protocol.run_channel(
            &commands,
            &mut LineWriter {
                sender,
                bytes: Vec::new(),
            },
        )
    });
    input
        .send(Ok(format!("position sfen {ROYAL_SFEN}")))
        .unwrap();
    input.send(Ok("go mate infinite".to_owned())).unwrap();
    let stats = receive(&lines, Duration::from_secs(5)).unwrap();
    let reply = receive(&lines, Duration::from_secs(5)).unwrap();
    assert_mate_reply(&(stats + &reply), "checkmate 7g7d");
    input.send(Ok("quit".to_owned())).unwrap();
    driver.join().unwrap().unwrap();
    assert!(lines.try_recv().is_err());
}

#[test]
fn channel_shortest_reports_all_accepted_stages_with_an_exact_visit_budget() {
    let output = run(
        &mut ready(),
        &format!(
            "setoption name MateGoal value shortest\nposition sfen {ROYAL_SFEN}\ngo mate infinite nodes 2\n"
        ),
    );
    let lines: Vec<_> = output.lines().collect();
    let [exists, shortest, main_line, stats, conclusion, checkmate] = lines.as_slice() else {
        panic!("{output}");
    };
    for (line, name) in [
        (exists, "exists"),
        (shortest, "shortest"),
        (main_line, "main_line"),
    ] {
        let time = line
            .strip_prefix(&format!(
                "info string mate-stage name={name} plies=1 visits=2 time_us="
            ))
            .unwrap();
        assert!(time.parse::<u128>().is_ok(), "{line}");
    }
    assert!(stats.starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none visits=2 "
    ));
    assert_eq!(
        *conclusion,
        "info string mate-shortest status=exact plies=1 line=restored"
    );
    assert_eq!(*checkmate, "checkmate 7g7d");
}

#[test]
fn shortest_reports_multi_ply_mate_and_preserves_the_line_at_the_visit_limit() {
    const DETOUR: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/12 b - 1";
    let mut protocol = ready();
    assert_eq!(
        run(
            &mut protocol,
            &format!("setoption name MateGoal value shortest\nposition sfen {DETOUR}\n"),
        ),
        ""
    );
    let diagram = mate_request(&mut protocol);
    let output = run(&mut protocol, "go mate infinite nodes 8192");
    let mut lines = output.lines();
    let exists = lines.next().unwrap();
    let exists = exists
        .strip_prefix("info string mate-stage name=exists plies=")
        .unwrap();
    let (bound, stats) = exists.split_once(" visits=").unwrap();
    let bound = bound.parse::<usize>().unwrap();
    let (visits, _) = stats.split_once(" time_us=").unwrap();
    let budget = visits.parse::<u64>().unwrap();
    assert!(bound >= 3);
    assert!(output.contains("info string mate-stage name=shortest plies=3 "));
    assert!(output.contains("info string mate-stage name=main_line plies=3 "));
    assert!(output.contains("info string mate-shortest status=exact plies=3 line=restored\n"));
    let checkmate = output.lines().last().unwrap();
    assert_eq!(replay_mate_line(&diagram, checkmate).0, 3);

    let output = run(&mut protocol, &format!("go mate infinite nodes {budget}"));
    let mut lines = output.lines();
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("info string mate-stage name=exists ")
    );
    assert!(lines.next().unwrap().starts_with(
        "info string mate-stats verified=mate core=mate verification=passed reason=none "
    ));
    let shortest = lines.next().unwrap();
    assert_eq!(
        shortest,
        format!(
            "info string mate-shortest status=upper_bound plies={bound} line=upper_bound reason=node_budget"
        )
    );
    let checkmate = lines.next().unwrap();
    assert_eq!(replay_mate_line(&diagram, checkmate).0, bound);
    assert_eq!(lines.next(), None);
}

const STOP_AFTER_EXISTS_POSITION: &str = "9B2/8l2l/12/10k1/6Q5/12/12/12/12/12/12/K11 b - 1";
const STOP_AFTER_EXISTS_RULES: &str = "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:none+royal-capture-only";

#[test]
fn shortest_stopped_at_first_accepted_mate_returns_that_proof() {
    use crate::search::mate::{MateSolver, MateStage, ZeroClock};
    use std::sync::atomic::{AtomicBool, Ordering};

    let mut protocol = ready();
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "{STOP_AFTER_EXISTS_RULES}\nusinewgame\nsetoption name MateGoal value shortest\nposition sfen {STOP_AFTER_EXISTS_POSITION}"
            ),
        ),
        ""
    );
    let mut output = Vec::new();
    let request = start_mate(&mut protocol, "go mate infinite", &mut output);
    let stop = AtomicBool::new(false);
    let mut bound = None;
    let result = MateSolver::new(request.hash_size_mib)
        .unwrap()
        .solve_with_callbacks(
            &request.position,
            request.rules,
            request.goal,
            u64::MAX,
            request.max_ply,
            &stop,
            &ZeroClock,
            Some(&mut |progress| {
                if let Some((MateStage::Exists, plies)) = progress.stage() {
                    bound = Some(plies);
                    stop.store(true, Ordering::Relaxed);
                }
            }),
            None,
        )
        .unwrap();
    let bound = bound.expect("the solver should accept a mate before stopping");
    assert_eq!(
        protocol
            .handle_searching_line("stop".into(), &mut output)
            .unwrap(),
        SearchAction::Stop
    );
    protocol
        .handle_mate_finished(request.search_id, Ok(result), false, &mut output)
        .unwrap();
    let output = std::str::from_utf8(&output).unwrap();
    let lines: Vec<_> = output.lines().collect();
    let [stats, conclusion, checkmate] = lines.as_slice() else {
        panic!("expected mate stats, conclusion, and reply: {output}");
    };
    assert!(
        stats.starts_with("info string mate-stats verified=mate "),
        "{stats}"
    );
    assert_eq!(
        *conclusion,
        format!(
            "info string mate-shortest status=upper_bound plies={bound} line=upper_bound reason=stopped"
        )
    );
    assert_eq!(replay_mate_line(&request, checkmate).0, bound as usize);
}

#[test]
fn channel_shortest_stop_preserves_the_mate_already_accepted() {
    struct StopAfterExists {
        input: Option<mpsc::Sender<io::Result<String>>>,
        bytes: Vec<u8>,
    }

    impl Write for StopAfterExists {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.bytes.write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            if self.input.is_some() {
                for line in self.bytes.split(|&byte| byte == b'\n') {
                    if line.starts_with(b"info string mate-stage name=exists ") {
                        self.input
                            .take()
                            .unwrap()
                            .send(Ok("stop".to_owned()))
                            .unwrap();
                        break;
                    }
                    if line.starts_with(b"checkmate ") {
                        // If the stage notification was lost, leave the session
                        // so that the assertions can report the missing line.
                        self.input.take();
                        break;
                    }
                }
            }
            Ok(())
        }
    }

    // The proof is found quickly, but tightening it must rule out other checks
    // by the free king and bishop. Send stop only once existence is reported.
    let mut protocol = ready();
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "{STOP_AFTER_EXISTS_RULES}\nusinewgame\nsetoption name MateGoal value shortest\nposition sfen {STOP_AFTER_EXISTS_POSITION}"
            ),
        ),
        ""
    );
    let diagram = mate_request(&mut protocol);
    let (send, receive) = mpsc::channel();
    send.send(Ok("go mate infinite".to_owned())).unwrap();
    let mut writer = StopAfterExists {
        input: Some(send),
        bytes: Vec::new(),
    };
    protocol.run_channel(&receive, &mut writer).unwrap();
    let output = String::from_utf8(writer.bytes).unwrap();
    let mut lines = output
        .lines()
        .filter(|line| !line.starts_with("info time "));
    let mut line = lines.next().unwrap_or_default();
    assert!(
        line.starts_with("info string mate-stage name=exists "),
        "{output}"
    );
    let mut accepted = ("", 0);
    let mut invalid_transition = None;
    while let Some(fields) = line.strip_prefix("info string mate-stage name=") {
        let (name, fields) = fields.split_once(" plies=").unwrap();
        let (plies, _) = fields.split_once(" visits=").unwrap();
        let plies = plies.parse::<usize>().unwrap();
        let valid = match (accepted.0, name) {
            ("", "exists") => plies > 0,
            ("exists" | "upper", "upper") => (1..accepted.1).contains(&plies),
            ("exists" | "upper", "shortest") | ("shortest", "main_line") => plies == accepted.1,
            _ => false,
        };
        if !valid {
            invalid_transition.get_or_insert((accepted, (name, plies)));
        }
        accepted = (name, plies);
        line = lines.next().unwrap_or_default();
    }
    assert_eq!(invalid_transition, None, "{output}");
    assert!(
        line.starts_with(
            "info string mate-stats verified=mate core=mate verification=passed reason=none "
        ),
        "{output}"
    );
    let conclusion = lines.next().unwrap_or_default();
    let (stage, length) = accepted;
    let expected = match stage {
        "main_line" => format!("status=exact plies={length} line=restored"),
        "shortest" => format!("status=exact plies={length} line=upper_bound reason=stopped"),
        "exists" | "upper" => {
            format!("status=upper_bound plies={length} line=upper_bound reason=stopped")
        }
        _ => unreachable!("validated stage sequence: {output}"),
    };
    assert_eq!(
        conclusion,
        format!("info string mate-shortest {expected}"),
        "{output}"
    );
    assert_eq!(
        replay_mate_line(&diagram, lines.next().unwrap_or_default()).0,
        length
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn channel_cancellation_discards_mate_and_processes_deferred_commands() {
    for (suffix, expected) in [
        (
            "gameover\ngo mate infinite",
            "info string error: go requires an active game\n",
        ),
        ("quit\nusi", ""),
    ] {
        let output = run(
            &mut ready(),
            &format!(
                "position sfen {ROYAL_SFEN}\ngo mate infinite\nponderhit\ngo mate infinite\n{suffix}"
            ),
        );
        assert_eq!(
            output,
            format!(
                "info string error: ponderhit requires an active ponder search\ninfo string error: go is already running\n{expected}"
            )
        );
    }
}

#[test]
fn channel_discards_an_unfinished_mate_with_no_limit_on_input_disconnect() {
    let mut protocol = ready();
    let output = run(
        &mut protocol,
        &format!("position sfen {DEEP_POSITION}\ngo mate infinite"),
    );
    assert!(
        !output.contains("checkmate ") && !output.contains(MATE_STATS),
        "{output}"
    );
    assert_mate_reply(
        &run(&mut protocol, "go mate infinite nodes 1"),
        "checkmate timeout",
    );
}

#[test]
fn mate_table_creation_failure_has_only_the_allocation_error_key() {
    use crate::search::mate::MateSolverError;

    let mut protocol = ready();
    assert_eq!(
        run(&mut protocol, &format!("position sfen {ROYAL_SFEN}")),
        ""
    );
    let mut output = Vec::new();
    let IdleAction::StartMate(request) = protocol
        .handle_idle_line("go mate infinite", &mut output)
        .unwrap()
    else {
        panic!("prepared game should accept the request");
    };
    assert_eq!(request.max_ply.get(), crate::search::mate::MAX_PLY);
    protocol
        .handle_mate_finished(
            request.search_id,
            Err(MateSearchError::Table(MateSolverError::SizeOverflow)),
            false,
            &mut output,
        )
        .unwrap();
    assert_eq!(
        assert_mate_reply(std::str::from_utf8(&output).unwrap(), "checkmate timeout"),
        "error=tt_alloc_failed",
    );
}
