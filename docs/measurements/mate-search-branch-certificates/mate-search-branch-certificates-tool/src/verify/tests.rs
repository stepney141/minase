use super::*;
use crate::graph::Outcome;

use Role::{Attack, Defend};

#[derive(Clone, Copy)]
enum End {
    To(u8),
    Win,
    Safe,
}
use End::{Safe, To, Win};

struct Small(&'static [(Role, &'static [(u8, End)])]);

impl Board for Small {
    type Cursor = u8;
    type Key = u8;
    type Move = u8;

    fn role(&self, key: &u8) -> Role { self.0[usize::from(*key)].0 }
    fn key(&self, cursor: &u8) -> u8 { *cursor }
    fn resume(&self, key: &u8, _: Option<&u8>) -> u8 { *key }
    fn attacks(&self, cursor: &u8) -> Vec<u8> { self.replies(cursor) }
    fn replies(&self, cursor: &u8) -> Vec<u8> {
        self.0[usize::from(*cursor)].1.iter().map(|&(mv, _)| mv).collect()
    }
    fn can_capture_last_royal(&self, _: &u8) -> bool { false }
    fn move_bytes(&self, mv: u8) -> [u8; 4] { [mv, 0, 0, 0] }

    fn visit<T, C>(
        &self, cursor: &mut u8, mv: u8, context: &mut C,
        _: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut u8, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        let Some(&(_, end)) = self.0[usize::from(*cursor)].1.iter().find(|&&(m, _)| m == mv) else {
            return Err(Stop::IllegalMove);
        };
        match end {
            To(mut target) => ongoing(&mut target, context).map(Outcome::Ongoing),
            Win => Ok(Outcome::AttackerWin),
            Safe => Ok(Outcome::SafeTerminal),
        }
    }
}

fn walk(
    verifier: &Verifier<u8>,
    graph: &Small,
    ply: Ply,
    exit: impl Fn(&u8) -> Option<Ply>,
    claim: Claim,
    refs: &[u64],
    replies: impl FnMut(&u8) -> Option<u8>,
) -> Check<u8, Rejection> {
    walk_with_references(verifier, graph, ply, exit, claim, Some(refs), replies)
}

fn walk_with_references(
    verifier: &Verifier<u8>,
    graph: &Small,
    ply: Ply,
    exit: impl Fn(&u8) -> Option<Ply>,
    claim: Claim,
    refs: Option<&[u64]>,
    mut replies: impl FnMut(&u8) -> Option<u8>,
) -> Check<u8, Rejection> {
    verifier.walk(
        graph,
        &Branch { before: &graph.state(&0), departure: 0, ply, exit },
        WalkOptions { references: refs, record_references: true, ..WalkOptions::new(claim, 50) },
        &mut Visits::new(100),
        |key| Ok(replies(key)),
        |_, _, _| Ok(()),
    )
}

#[test]
fn deadline_includes_wins_on_it_but_not_after_it() {
    // The only continuation wins on ply 3. Reaching A2 on ply 2 is not a win.
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, To(2))]), (Attack, &[(2, Win)])]);
    let verifier = Verifier::new(Sharing::Exits);
    for (deadline, expected) in [(2, Ok(())), (3, Err(Rejection::AttackerWin { ply: 3 })), (4, Err(Rejection::AttackerWin { ply: 3 }))] {
        let result = walk(&verifier, &graph, 1, |_| None, Claim::Through(deadline), &[], |_| Some(1));
        assert_eq!(result.result.map(|_| ()), expected, "deadline {deadline}");
    }
}

#[test]
fn follows_unexpanded_defender_instead_of_claiming_escape() {
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    let result = walk(&Verifier::default(), &graph, 1, |_| None, Claim::Closed, &[], |_| None);
    assert!(matches!(result.result, Err(Rejection::MissingReply { ply: 1 })));
}

#[test]
fn consumes_unique_defender_replies_in_breadth_first_byte_order() {
    let graph = Small(&[
        (Attack, &[(0, To(1))]), (Defend, &[(1, To(2))]),
        (Attack, &[(9, To(3)), (2, To(4)), (8, To(4))]),
        (Defend, &[(3, Safe)]), (Defend, &[(4, Safe)]),
    ]);
    let mut replies = [1, 4, 3].into_iter();
    let result = walk(&Verifier::default(), &graph, 1, |_| None, Claim::Closed, &[], |_| replies.next());
    assert_eq!(result.result.map(|_| ()), Ok(()));
    assert_eq!(result.stats.replies, 3);
    assert_eq!(replies.next(), None);
}

#[test]
fn response_stream_is_breadth_first_across_unequal_subtree_depths() {
    let graph = Small(&[
        (Attack, &[(0, To(1))]),
        (Defend, &[(1, To(2))]),
        (Attack, &[(2, To(3)), (3, To(4))]),
        (Defend, &[(4, To(5))]),
        (Defend, &[(5, Safe)]),
        (Attack, &[(6, To(6))]),
        (Defend, &[(7, Safe)]),
    ]);
    // The reply at D4 precedes D6, even though D6 is a descendant of D3
    // and the check reaching D3 was processed first.
    let mut replies = [1, 4, 5, 7].into_iter();
    let result = walk(&Verifier::default(), &graph, 1, |_| None, Claim::Closed, &[], |_| replies.next());
    assert_eq!(result.result.map(|_| ()), Ok(()));
    assert_eq!(replies.next(), None);
}

#[test]
fn earlier_line_occurrence_is_an_exit_but_early_arrival_at_a_later_one_is_not() {
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    let verifier = Verifier::default();
    let past = walk(&verifier, &graph, 3, |_| Some(1), Claim::Closed, &[], |_| Some(1));
    assert_eq!(past.result.map(|_| ()), Ok(()));
    assert_eq!(past.stats.exit_targets.get(&1), Some(&(3, 1)));
    let future = walk(&verifier, &graph, 3, |_| Some(5), Claim::Closed, &[], |_| Some(1));
    assert!(matches!(future.result, Err(Rejection::AttackerWin { ply: 4 })));
}

// Install a witness with its three fields intact, so the decision at the
// destination can be tested without reusing the walk that created it.
fn evidence(verifier: &mut Verifier<u8>, number: u64, branch: Ply, earliest: Option<Ply>) {
    verifier.store(Rc::new(1), Some(Witness { number, branch, earliest }));
}

#[test]
fn cannot_combine_the_departure_and_arrival_of_two_witnesses() {
    let mut verifier = Verifier::new(Sharing::Exits);
    evidence(&mut verifier, 1, 1, Some(9));
    evidence(&mut verifier, 2, 7, Some(7));
    // The first witness was reached too soon; the second departed too late.
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    let checked = walk(&verifier, &graph, 5, |_| None, Claim::Closed, &[1, 2], |_| Some(1));
    assert!(matches!(checked.result, Err(Rejection::AttackerWin { ply: 6 })));
}

#[test]
fn unlisted_witness_does_not_hide_a_listed_one_or_make_an_exit() {
    let mut verifier = Verifier::new(Sharing::Exits);
    evidence(&mut verifier, 1, 1, None);
    evidence(&mut verifier, 2, 1, Some(3));
    evidence(&mut verifier, 3, 1, Some(3));
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    let checked = walk(&verifier, &graph, 3, |_| None, Claim::Closed, &[2, 3], |_| None);
    assert_eq!(checked.result.map(|_| ()), Ok(()));
    assert_eq!(checked.stats.references, vec![2]);
    assert_eq!(checked.stats.timed_shared_exits, 1);
    let unlisted = walk(&verifier, &graph, 3, |_| None, Claim::Closed, &[], |_| None);
    assert!(matches!(unlisted.result, Err(Rejection::MissingReply { ply: 3 })));
}

#[test]
fn bounded_slot_does_not_shift_the_next_graph_certificate_witness() {
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Safe)])]);
    let mut verifier = Verifier::new(Sharing::Exits);
    verifier.advance_without_witness().unwrap();
    let proof = walk(&verifier, &graph, 1, |_| None, Claim::Closed, &[], |_| Some(1)).result.unwrap();
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    let checked = walk(&verifier, &graph, 3, |_| None, Claim::Closed, &[2], |_| None);
    assert_eq!(checked.result.map(|_| ()), Ok(()));
    assert_eq!(checked.stats.references, vec![2]);
}

fn checked_line_exit(branch: Ply, target: Ply) -> Verifier<u8> {
    let first = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, To(2))]), (Attack, &[])]);
    let mut verifier = Verifier::new(Sharing::Exits);
    verifier.use_witness_rule(WitnessRule::Ply);
    let checked = walk(&verifier, &first, branch, |key| (*key == 2).then_some(target), Claim::Closed, &[], |_| Some(1));
    assert_eq!(checked.stats.exit_targets.get(&target), Some(&(branch + 1, 1)));
    let proof = checked.result.unwrap();
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    verifier
}

#[test]
fn line_reach_can_use_a_later_departure_with_only_an_earlier_line_exit() {
    // The proof of D1 comes from ply 9, but only depends on P3. The new
    // branch is at ply 5, so it can never reach P3 before its line ply.
    let mut verifier = checked_line_exit(9, 3);
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    let ordinary = walk(&verifier, &graph, 5, |_| None, Claim::Closed, &[1], |_| None);
    assert_eq!(ordinary.result.err(), Some(Rejection::MissingReply { ply: 5 }));
    verifier.use_witness_rule(WitnessRule::LineReach);
    let checked = walk(&verifier, &graph, 5, |_| None, Claim::Closed, &[1], |_| None);
    assert_eq!(checked.result.map(|_| ()), Ok(()));
    assert_eq!(checked.stats.references, [1]);
    assert_eq!(verifier.earliest_exit(&1, 5), Some(0));
}

#[test]
fn line_reach_adds_only_later_unconditional_witnesses_with_strictly_earlier_targets() {
    let graph = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, Win)])]);
    for (origin, target, branch, earliest) in [
        (9, 5, 5, None), (9, 6, 5, None),
        // Ordinary eligibility still applies to the timed proof at ply 4.
        (4, 5, 9, Some(4)), (4, 5, 4, Some(4)), (4, 5, 3, None),
    ] {
        let mut verifier = checked_line_exit(origin, target);
        verifier.use_witness_rule(WitnessRule::LineReach);
        let checked = walk(&verifier, &graph, branch, |_| None, Claim::Closed, &[1], |_| None);
        let result = match earliest {
            Some(_) => Ok(()),
            None => Err(Rejection::MissingReply { ply: branch }),
        };
        assert_eq!(checked.result.map(|_| ()), result, "origin {origin}, P{target}, branch {branch}");
        assert_eq!(verifier.earliest_exit(&1, branch), earliest);
    }
}

#[test]
fn line_reach_inherits_the_maximum_of_used_references_in_generation_and_replay() {
    let middle = Small(&[
        (Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]),
        (Defend, &[(3, To(4))]), (Attack, &[(4, To(1))]),
    ]);
    let target = Small(&[(Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]), (Defend, &[(3, Win)])]);
    // Certificate 2 reaches P5 only through certificate 1. In generation
    // its reference is discovered by taking the shared exit, not supplied.
    for refs in [None, Some(&[1][..])] {
        let mut verifier = checked_line_exit(9, 5);
        verifier.use_witness_rule(WitnessRule::OFFICIAL);
        let checked = walk_with_references(&verifier, &middle, 11, |_| None, Claim::Closed, refs, |_| Some(3));
        assert_eq!(checked.stats.references, [1]);
        assert!(checked.stats.exit_targets.is_empty(), "P5 occurs only in the dependency");
        assert_eq!(verifier.publish(checked.result.unwrap(), 0, |_| Ok(())).1, Ok(()));

        let too_soon = walk(&verifier, &target, 5, |_| None, Claim::Closed, &[2], |_| None);
        assert_eq!(too_soon.result.err(), Some(Rejection::MissingReply { ply: 5 }), "{refs:?}");
        let later = walk(&verifier, &target, 7, |_| None, Claim::Closed, &[2], |_| None);
        assert_eq!(later.result.map(|_| ()), Ok(()), "{refs:?}");
        assert_eq!(later.stats.references, [2]);
    }
}

#[test]
fn line_reach_preserves_an_ordinary_witness_with_a_timed_dependency() {
    let mut verifier = checked_line_exit(4, 5);
    let graph = Small(&[
        (Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]),
        (Defend, &[(3, To(4))]), (Attack, &[(4, To(1))]),
    ]);
    let proof = walk(&verifier, &graph, 11, |_| None, Claim::Closed, &[1], |_| Some(3));
    assert_eq!(proof.stats.references, [1]);
    assert_eq!(proof.stats.timed_shared_exits, 1);
    assert_eq!(verifier.publish(proof.result.unwrap(), 0, |_| Ok(())).1, Ok(()));
    verifier.use_witness_rule(WitnessRule::LineReach);

    // The proof's only line target is P5 through its share, but the
    // dependence on its earliest arrival prevents extending it to ply 7.
    assert_eq!(verifier.earliest_exit(&3, 7), None);
    // At ply 7 a four-edge detour reaches D3 at ply 11. Its arrival is
    // late enough, but a conditional witness from branch 11 cannot close it.
    let detour = Small(&[
        (Attack, &[(0, To(5))]), (Defend, &[]), (Attack, &[]), (Defend, &[]), (Attack, &[]),
        (Defend, &[(5, To(6))]), (Attack, &[(6, To(7))]),
        (Defend, &[(7, To(8))]), (Attack, &[(8, To(3))]),
    ]);
    let too_soon = walk(&verifier, &detour, 7, |_| None, Claim::Closed, &[2],
        |&key| matches!(key, 5 | 7).then_some(key));
    assert_eq!(too_soon.result.err(), Some(Rejection::MissingReply { ply: 11 }));
    assert_eq!(verifier.earliest_exit(&3, 11), Some(11));
    let at_original_ply = walk(&verifier, &graph, 11, |_| None, Claim::Closed, &[2], |_| None);
    assert_eq!(at_original_ply.result.map(|_| ()), Ok(()));
    assert_eq!(at_original_ply.stats.references, [2]);
}

#[test]
fn a_later_unconditional_witness_cannot_hide_a_conditional_reference() {
    // Certificate 1 uses timed P5. Certificate 2 could defend its D3
    // with no shared exit, but includes certificate 1 in its reference list.
    // Its witness has no actual arrival bound, so the transitive condition
    // must prevent reuse by an earlier branch even though all line targets < 7.
    let mut verifier = checked_line_exit(4, 5);
    let source = Small(&[(Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]), (Defend, &[(3, Safe)])]);
    let proof = walk(&verifier, &source, 11, |_| None, Claim::Closed, &[1], |_| Some(3));
    assert!(proof.stats.references.is_empty());
    assert_eq!(verifier.publish(proof.result.unwrap(), 0, |_| Ok(())).1, Ok(()));
    verifier.use_witness_rule(WitnessRule::OFFICIAL);

    let target = Small(&[(Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]), (Defend, &[(3, Win)])]);
    let earlier = walk(&verifier, &target, 7, |_| None, Claim::Closed, &[2], |_| None);
    assert_eq!(earlier.result.err(), Some(Rejection::MissingReply { ply: 7 }));
    let ordinary = walk(&verifier, &target, 11, |_| None, Claim::Closed, &[2], |_| None);
    assert_eq!(ordinary.result.map(|_| ()), Ok(()));
    assert_eq!(ordinary.stats.references, [2]);
}

#[test]
fn line_reach_keeps_witness_numbers_aligned_after_witnessless_certificates() {
    let mut verifier = Verifier::new(Sharing::Exits);
    // A finite proof and an unused certificate number (a bounded proof or
    // an excluded record) cannot supply witnesses, but still own their numbers.
    let timed = Small(&[(Attack, &[(0, Safe)])]);
    let proof = walk(&verifier, &timed, 1, |_| None, Claim::Through(6), &[], |_| None).result.unwrap();
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    verifier.advance_without_witness().unwrap();
    let to_five = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, To(3))]),
        (Defend, &[]), (Attack, &[])]);
    let to_three = Small(&[(Attack, &[(0, To(2))]), (Defend, &[]),
        (Defend, &[(1, To(3))]), (Attack, &[])]);
    for (branch, graph, max) in [(9, &to_five, 5), (11, &to_three, 3)] {
        let proof = walk(&verifier, graph, branch, |&key| (key == 3).then_some(max),
            Claim::Closed, &[], |_| Some(1)).result.unwrap();
        assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    }
    let rejected = walk(&verifier, &to_five, 4, |_| None, Claim::Closed, &[3], |_| None);
    assert_eq!(rejected.result.err(), Some(Rejection::MissingReply { ply: 4 }));
    let accepted = walk(&verifier, &to_three, 4, |_| None, Claim::Closed, &[4], |_| None);
    assert_eq!(accepted.result.map(|_| ()), Ok(()));
    assert_eq!(accepted.stats.references, [4]);
}

#[test]
fn exit_counts_deduplicate_witnesses_and_report_only_new_keys_as_additions() {
    // D1 has unconditional sources at ply 9 (P3) and 11 (P2). D3 has
    // only a timed source at ply 4 (P5). Count each key once per rule.
    let mut verifier = checked_line_exit(9, 3);
    let second = Small(&[(Attack, &[(0, To(3))]), (Defend, &[]), (Attack, &[]),
        (Defend, &[(3, To(2))])]);
    let proof = walk(&verifier, &second, 4, |key| (*key == 2).then_some(5), Claim::Closed, &[], |_| Some(3)).result.unwrap();
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    let first = Small(&[(Attack, &[(0, To(1))]), (Defend, &[(1, To(2))]), (Attack, &[])]);
    let proof = walk(&verifier, &first, 11, |key| (*key == 2).then_some(2), Claim::Closed, &[], |_| Some(1)).result.unwrap();
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    assert_eq!(verifier.exit_counts(&[1, 2, 3, 4, 8, 9, 11]),
        [[0, 0, 0], [0, 0, 0], [0, 1, 1], [1, 2, 1], [1, 2, 1], [2, 2, 0], [2, 2, 0]]);
}

#[test]
fn a_proof_that_uses_a_timed_witness_can_only_be_reused_at_its_arrival_or_later() {
    let mut verifier = Verifier::new(Sharing::Exits);
    evidence(&mut verifier, 1, 1, Some(5));
    verifier.number = 1;
    let first = Small(&[
        (Attack, &[(0, To(2))]), (Defend, &[]), (Defend, &[(2, To(1))]),
    ]);
    let checked = walk(&verifier, &first, 5, |_| None, Claim::Closed, &[1], |_| Some(2));
    assert_eq!(checked.stats.references, vec![1]);
    let proof = checked.result.expect("D2 uses witness 1");
    assert_eq!(verifier.publish(proof, 0, |_| Ok(())).1, Ok(()));
    assert_eq!(verifier.earliest_exit(&2, 5), Some(5));
    // A later certificate may return to earlier plies of the line, but cannot
    // move this proof's earliest arrival earlier. Inspect the witnessed exit.
    assert_eq!(verifier.exit(&2, 5, 4, true, Some(&[2])), None);
    assert_eq!(verifier.exit(&2, 5, 5, true, Some(&[2])), Some(2));
    assert_eq!(verifier.exit(&2, 5, 5, false, Some(&[2])), None);
}
