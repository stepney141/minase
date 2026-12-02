//! history表の対局内持ち越しとUSIライフサイクルの検査。
//! 理由は`docs/adr/carry-histories-and-correction-histories-within-a-game.md`にある。

use super::*;
use crate::search::history_decay_for_test;
use std::sync::atomic::Ordering as AtomicOrdering;

const CORRECTION_INDEX: usize = 17;

fn setup() -> UsiProtocol {
    let mut protocol = test_protocol();
    let rules = canonical_rules_text(&rule_codes(&[RuleCode::R1]));
    assert_eq!(
        run(
            &mut protocol,
            &format!("setoption name RuleSet value {rules}\n")
        ),
        ""
    );
    run(
        &mut protocol,
        "setoption name USI_Hash value 1\nposition startpos\n",
    );
    protocol
}

fn seed(protocol: &mut UsiProtocol) {
    let histories = protocol.searcher.as_mut().unwrap().histories_mut_for_test();
    histories.correction.values()[CORRECTION_INDEX].store(321, AtomicOrdering::Relaxed);
    for (worker, history) in histories.continuation_correction.iter_mut().enumerate() {
        history.store(CORRECTION_INDEX, worker as i16 + 400);
    }
    for (worker, history) in histories.capture.iter_mut().enumerate() {
        history
            .values_mut()
            .fill(i16::try_from(worker).unwrap() + 100);
    }
    for (worker, history) in histories.workers.iter_mut().enumerate() {
        history[0][60][60] = 160 + worker as i32 * 16;
        history[1][10][11] = -7;
    }
}

fn assert_seed(protocol: &UsiProtocol, command: &str) {
    let histories = protocol.searcher.as_ref().unwrap().histories_for_test();
    assert_eq!(histories.workers.len(), 4, "{command}");
    assert_eq!(histories.capture.len(), 4, "{command}");
    assert_eq!(
        histories.correction.values()[CORRECTION_INDEX].load(AtomicOrdering::Relaxed),
        321,
        "{command}: position correction history"
    );
    for (worker, history) in histories.continuation_correction.iter().enumerate() {
        assert_eq!(
            i32::from(history.values()[CORRECTION_INDEX]),
            worker as i32 + 400,
            "{command}: continuation correction worker {worker}"
        );
    }
    for (worker, history) in histories.capture.iter().enumerate() {
        assert!(
            history
                .values()
                .iter()
                .all(|&value| i32::from(value) == worker as i32 + 100),
            "{command}: capture worker {worker}"
        );
    }
    for (worker, history) in protocol
        .searcher
        .as_ref()
        .unwrap()
        .histories_for_test()
        .workers
        .iter()
        .enumerate()
    {
        assert_eq!(
            history[0][60][60],
            160 + worker as i32 * 16,
            "{command}: quiet worker {worker}"
        );
        assert_eq!(history[1][10][11], -7, "{command}: quiet worker {worker}");
    }
}

#[test]
fn history_carry_usi_preserves_rejected_settings_and_unchanged_threads() {
    let mut protocol = setup();
    run(&mut protocol, "setoption name Threads value 4\n");
    seed(&mut protocol);
    for command in [
        "setoption name RuleSet value XX9",
        "setoption name RuleSet value L1,E1",
        "setoption name Threads value 0",
        "setoption name Threads value 257",
        "setoption name Threads value nope",
        "setoption name USI_Hash value 0",
    ] {
        let output = run(&mut protocol, command);
        assert!(output.contains("info string error:"), "{command}: {output}");
        assert_seed(&protocol, command);
    }
    for (command, response) in [
        ("setoption name Threads value 4", ""),
        ("setoption name DrawValueBlack value 0", ""),
        ("setoption name DrawValueWhite value 0", ""),
        ("position startpos", ""),
    ] {
        assert_eq!(run(&mut protocol, command), response, "{command}");
        assert_seed(&protocol, command);
    }
    assert_eq!(run(&mut protocol, "isready"), ready_response());
    assert_seed(&protocol, "isready");
}

#[test]
fn history_carry_usi_clears_new_games_accepted_settings_and_changed_threads() {
    for (command, workers) in [
        ("usinewgame", 4),
        ("setoption name RuleSet value L0,P0,R2,E0", 4),
        ("setoption name Threads value 2", 2),
        ("setoption name USI_Hash value 1", 4),
        ("setoption name USI_Hash value 2", 4),
        ("setoption name DrawValueBlack value -50", 4),
        ("setoption name DrawValueWhite value 50", 4),
    ] {
        let mut protocol = setup();
        run(&mut protocol, "setoption name Threads value 4\n");
        seed(&mut protocol);
        let output = run(&mut protocol, command);
        assert!(!output.contains("error"), "{command}: {output}");
        let histories = protocol.searcher.as_ref().unwrap().histories_for_test();
        let fresh = search::HistoryTables::new(std::num::NonZeroUsize::new(workers).unwrap());
        assert_eq!(histories.workers, fresh.workers, "{command}: quiet history");
        assert_eq!(histories.capture.len(), workers, "{command}");
        for (actual, initial) in histories.capture.iter().zip(&fresh.capture) {
            assert_eq!(
                actual.values(),
                initial.values(),
                "{command}: capture history"
            );
        }
        let actual = histories.correction.values();
        let initial = fresh.correction.values();
        assert_eq!(actual.len(), initial.len(), "{command}");
        assert!(
            actual
                .iter()
                .zip(initial)
                .all(|(a, b)| a.load(AtomicOrdering::Relaxed) == b.load(AtomicOrdering::Relaxed)),
            "{command}: position correction history"
        );
        assert_eq!(
            histories.continuation_correction.len(),
            workers,
            "{command}"
        );
        for (actual, initial) in histories
            .continuation_correction
            .iter()
            .zip(&fresh.continuation_correction)
        {
            assert_eq!(
                actual.values(),
                initial.values(),
                "{command}: continuation correction history"
            );
        }
    }
}

// 的中・不的中の両方で、実行中と結果保留中の回収経路を通す。
#[test]
fn history_carry_usi_returns_ponder_history_on_hit_and_miss() {
    // 返却値は開始時の履歴を1回だけ減衰させた商である。
    for held in [false, true] {
        for hit in [false, true] {
            let mut protocol = setup();
            run(&mut protocol, "setoption name Threads value 4\n");
            seed(&mut protocol);
            let mut output = Vec::new();
            let mut thread =
                start_test_search(&mut protocol, &["ponder", "depth", "3"], &mut output);
            if held {
                while matches!(protocol.active, Some(ActiveSearch::Running { .. })) {
                    protocol
                        .wait_search_event(&mut thread, &mut output)
                        .unwrap();
                }
                assert!(matches!(
                    protocol.active,
                    Some(ActiveSearch::AwaitingStop { .. })
                ));
            }
            if hit {
                protocol
                    .handle_threaded_searching_line(
                        &mut thread,
                        "ponderhit".to_owned(),
                        &mut output,
                    )
                    .unwrap();
                while protocol.has_active_search() {
                    protocol
                        .wait_search_event(&mut thread, &mut output)
                        .unwrap();
                }
            } else {
                protocol.discard_threaded(&mut thread).unwrap();
            }
            assert!(protocol.active.is_none());
            let histories = protocol.searcher.as_ref().unwrap().histories_for_test();
            assert_eq!(histories.workers.len(), 4);
            for (worker, history) in histories.workers.iter().enumerate() {
                let numerator = (160 + worker as i32 * 16) * history_decay_for_test();
                let residual = numerator - history[0][60][60] * 100;
                assert!((0..100).contains(&residual), "held={held}, hit={hit}");
            }
        }
    }
}
