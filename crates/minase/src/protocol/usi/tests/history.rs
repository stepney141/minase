//! history表の対局内持ち越しとUSIライフサイクルの検査。
//! 理由は次のADRにある。
//! docs/adr/carry-histories-within-a-game-allocate-them-when-the-native-searcher-is-prepared-and-release-the-transposition-table-for-usi-mate-requests.md

use super::*;
use crate::search::alphabeta::tests::history_decay_for_test;
use crate::search::history_test_support::{
    TT_SENTINEL, assert_initial_history_samples, history_samples, seed_histories, seed_tt,
    tt_sample,
};

pub(super) fn setup(threads: usize) -> UsiProtocol {
    let mut protocol = rules_only_protocol();
    assert_eq!(
        run(
            &mut protocol,
            &format!(
                "setoption name Threads value {threads}\nsetoption name USI_Hash value 1\nsetoption name EvalFile value {TEST_NETWORK}\n"
            ),
        ),
        ""
    );
    assert_eq!(run(&mut protocol, "isready\n"), ready_response());
    assert_eq!(run(&mut protocol, "position startpos\n"), "");
    protocol
}

#[test]
fn repeated_isready_preserves_every_history_sentinel() {
    let mut protocol = setup(2);
    let before = seed_histories(protocol.searcher.as_mut().unwrap().histories_mut_for_test());
    assert_eq!(run(&mut protocol, "isready"), ready_response());
    assert_eq!(
        history_samples(protocol.searcher.as_ref().unwrap().histories_for_test()),
        before
    );
}

#[test]
fn unchanged_and_rejected_usi_threads_keep_history_and_tt() {
    let mut protocol = setup(2);
    let searcher = protocol.searcher.as_mut().unwrap();
    let before = seed_histories(searcher.histories_mut_for_test());
    seed_tt(searcher);
    for (command, response) in [
        ("setoption name Threads value 2", ""),
        (
            "setoption name Threads value 0",
            "info string error: Threads must be an integer from 1 to 256\n",
        ),
        (
            "setoption name RuleSet value XX9",
            "info string error: unknown rule option: \"XX9\"\n",
        ),
        (
            "setoption name USI_Hash value 0",
            "info string error: USI_Hash must be an integer from 1 to 65536\n",
        ),
        ("position startpos", ""),
    ] {
        assert_eq!(run(&mut protocol, command), response, "{command}");
        let searcher = protocol.searcher.as_ref().unwrap();
        assert_eq!(searcher.threads().get(), 2, "{command}");
        assert_eq!(
            history_samples(searcher.histories_for_test()),
            before,
            "{command}"
        );
        assert_eq!(tt_sample(searcher), Some(TT_SENTINEL), "{command}");
    }
}

#[test]
fn changed_usi_threads_rebuild_histories_but_keep_tt() {
    let mut protocol = setup(1);
    let searcher = protocol.searcher.as_mut().unwrap();
    seed_histories(searcher.histories_mut_for_test());
    seed_tt(searcher);
    assert_eq!(run(&mut protocol, "setoption name Threads value 2"), "");
    let searcher = protocol.searcher.as_ref().unwrap();
    assert_eq!(searcher.threads().get(), 2);
    assert_initial_history_samples(searcher.histories_for_test(), 2);
    assert_eq!(tt_sample(searcher), Some(TT_SENTINEL));
}

#[test]
fn new_games_and_accepted_rule_and_hash_options_clear_usi_histories() {
    let mut protocol = setup(1);
    for command in [
        "usinewgame",
        "setoption name RuleSet value lion-counter:protected+promotion:standard+repetition:forbid-any+exhaustion:standard",
        "setoption name USI_Hash value 1",
        "setoption name USI_Hash value 2",
    ] {
        seed_histories(protocol.searcher.as_mut().unwrap().histories_mut_for_test());
        assert_eq!(run(&mut protocol, command), "");
        assert_initial_history_samples(protocol.searcher.as_ref().unwrap().histories_for_test(), 1);
    }
}

// 的中・不的中の両方で、実行中と結果保留中の回収経路を通す。
#[test]
fn history_carry_usi_returns_ponder_history_on_hit_and_miss() {
    // 返却値は開始時の履歴を1回だけ減衰させた商である。
    for held in [false, true] {
        for hit in [false, true] {
            let mut protocol = setup(2);
            seed_histories(protocol.searcher.as_mut().unwrap().histories_mut_for_test());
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
            assert_eq!(histories.workers.len(), 2);
            for (worker, history) in histories.workers.iter().enumerate() {
                let numerator = (160 + worker as i32 * 16) * history_decay_for_test();
                let residual = numerator - history[0][60][60] * 100;
                assert!((0..100).contains(&residual), "held={held}, hit={hit}");
            }
        }
    }
}
