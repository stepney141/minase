use super::*;
use crate::chu::{Chu, Key};
use crate::puzzle::{encode_move, parse_position};
use minase_core::notation::usi;
use minase_core::{Color, DrawReason, Game, GameResult, GameStatus, Move};

use Role::{Attack, Defend};

#[derive(Clone, Copy)]
enum Edge { To(u8), Grace(u8), Safe, Win }
use Edge::{Grace, Safe, To, Win};

struct Graph(&'static [(Role, &'static [(u8, Edge)])]);

impl Board for Graph {
    type Cursor = u8;
    type Key = u8;
    type Move = u8;

    fn role(&self, key: &u8) -> Role { self.0[usize::from(*key)].0 }
    fn key(&self, cursor: &u8) -> u8 { *cursor & 127 }
    fn resume(&self, key: &u8, grace: Option<&u8>) -> u8 { grace.copied().unwrap_or(*key) }
    fn has_grace(&self, cursor: &u8) -> bool { *cursor >= 128 }
    fn attacks(&self, cursor: &u8) -> Vec<u8> { self.replies(cursor) }
    fn replies(&self, cursor: &u8) -> Vec<u8> { self.0[usize::from(self.key(cursor))].1.iter().map(|&(mv, _)| mv).collect() }
    fn can_capture_last_royal(&self, _: &u8) -> bool { false }
    fn move_bytes(&self, mv: u8) -> [u8; 4] { [mv, 0, 0, 0] }

    fn visit<T, C>(
        &self, at: &mut u8, mv: u8, ctx: &mut C,
        _: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut u8, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        let (_, edge) = self.0[usize::from(self.key(at))].1.iter().find(|&&(legal, _)| legal == mv).ok_or(Stop::IllegalMove)?;
        match *edge {
            To(mut key) => ongoing(&mut key, ctx).map(Outcome::Ongoing),
            Grace(key) => ongoing(&mut (key | 128), ctx).map(Outcome::Ongoing),
            Safe => Ok(Outcome::SafeTerminal),
            Win => Ok(Outcome::AttackerWin),
        }
    }
}

#[test]
fn a_continuing_zero_horizon_needs_no_reply() {
    let graph = Graph(&[(Defend, &[(1, Win)])]);
    let mut stream = [1].into_iter();
    let result = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 7, 0, &mut Visits::new(10), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!(result.replies, 0);
    assert_eq!(result.vertices, 0);
    assert_eq!(stream.next(), Some(1));
}

#[test]
fn a_win_on_the_last_move_is_adjudicated_before_accepting_zero_remaining() {
    let graph = Graph(&[(Attack, &[(2, Win)])]);
    let result = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 1, 7, 1, &mut Visits::new(10), 0, |_, _| Ok(None));
    assert!(matches!(result, Err(Rejection::AttackerWin { ply: 8 })));
    let result = verify::<_, Rejection>(&graph, Outcome::AttackerWin, 1, 7, 0, &mut Visits::new(10), 0, |_, _| Ok(None));
    assert!(matches!(result, Err(Rejection::AttackerWin { ply: 7 })));
}

#[test]
fn an_already_checked_equal_or_smaller_horizon_consumes_no_second_reply() {
    let graph = Graph(&[
        (Attack, &[(9, To(1)), (2, To(3))]),
        (Defend, &[(1, To(2))]), (Attack, &[(3, To(3))]), (Defend, &[(4, Safe)]),
    ]);
    // 2 checks D3 with three plies left; 9 joins D3 with one left. The
    // checker must visit 2 first even though the referee enumerated 9 first.
    let mut stream = [4, 1].into_iter();
    let result = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 1, 4, &mut Visits::new(20), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!((result.vertices, result.replies), (4, 2));
    assert_eq!(stream.next(), None);
}

#[test]
fn the_same_horizon_after_a_join_consumes_no_second_reply() {
    let graph = Graph(&[(Attack, &[(2, To(1)), (9, To(1))]), (Defend, &[(4, Safe)])]);
    let mut stream = [4].into_iter();
    let result = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 1, 2, &mut Visits::new(20), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!((result.vertices, result.replies), (2, 1));
}

#[test]
fn a_stronger_horizon_after_a_join_needs_its_own_reply() {
    let graph = Graph(&[
        (Attack, &[(2, To(1)), (9, To(3))]),
        (Defend, &[(1, To(2))]), (Attack, &[(3, To(3))]), (Defend, &[(4, Safe)]),
    ]);
    let mut stream = [1, 4, 4].into_iter();
    let result = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 1, 4, &mut Visits::new(20), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!((result.vertices, result.replies), (5, 3));
    assert_eq!(stream.next(), None);
}

#[test]
fn revisiting_an_active_position_at_a_smaller_bound_still_consumes_a_reply() {
    let graph = Graph(&[(Defend, &[(1, To(1))]), (Attack, &[(2, To(0))])]);
    let mut stream = [1, 1].into_iter();
    let verified = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 1, 3,
        &mut Visits::new(20), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!((verified.vertices, verified.replies), (3, 2));
    assert_eq!(stream.next(), None);
}

#[test]
fn grace_neither_uses_nor_seeds_the_completed_position_memo() {
    let graph = Graph(&[
        (Attack, &[(2, Grace(1)), (3, To(1)), (4, Grace(1))]),
        (Defend, &[(5, Safe)]),
    ]);
    // All three arrivals have the same key. The first grace cannot cover
    // the ordinary arrival, and the ordinary arrival cannot cover the last grace.
    let mut stream = [5, 5, 5].into_iter();
    let verified = verify::<_, Rejection>(&graph, Outcome::Ongoing(graph.state(&0)), 0, 1, 2,
        &mut Visits::new(20), 0, |_, _| Ok(stream.next())).unwrap();
    assert_eq!((verified.vertices, verified.replies), (4, 3));
    assert_eq!(stream.next(), None);
}

// Keep the real referee while restricting the attacking alternatives in
// this test to the reversible checks and R11a-12a. That keeps the first
// avenue explored long enough for R1 to matter if the history were carried.
struct RepetitionLine {
    board: Chu,
    checks: [Move; 3],
}

impl Board for RepetitionLine {
    type Cursor = Game;
    type Key = Key;
    type Move = Move;

    fn role(&self, key: &Key) -> Role { self.board.role(key) }
    fn key(&self, cursor: &Game) -> Key { self.board.key(cursor) }
    fn resume(&self, key: &Key, grace: Option<&Game>) -> Game { self.board.resume(key, grace) }
    fn attacks(&self, cursor: &Game) -> Vec<Move> {
        self.board.attacks(cursor).into_iter().filter(|mv| self.checks.contains(mv)).collect()
    }
    fn replies(&self, cursor: &Game) -> Vec<Move> { self.board.replies(cursor) }
    fn can_capture_last_royal(&self, cursor: &Game) -> bool { self.board.can_capture_last_royal(cursor) }
    fn move_bytes(&self, mv: Move) -> [u8; 4] { encode_move(mv) }

    fn visit<T, C>(
        &self, cursor: &mut Game, mv: Move, context: &mut C,
        charge: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut Game, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        self.board.visit(cursor, mv, context, charge, ongoing)
    }
}

#[test]
fn article_31_a_loop_cannot_draw_when_history_is_discarded_at_each_edge() {
    let initial = Chu::initial_game(parse_position(
        "kR10/2K9/2B9/12/12/12/12/12/12/11p/12/12 w",
    ).unwrap());
    let mut retained = initial.clone();
    let mut cycle = Vec::new();
    for (index, text) in ["12a12b", "11a11b", "12b12a", "11b11a"].into_iter().cycle().take(12).enumerate() {
        let mv = usi::parse(retained.position(), text).unwrap();
        if index < 4 { cycle.push(mv); }
        if index == 11 {
            assert_eq!(retained.play(mv), Ok(GameStatus::Finished(GameResult::Draw { reason: DrawReason::Repetition })));
        } else {
            assert_eq!(retained.play(mv), Ok(GameStatus::Ongoing));
        }
    }

    let mate = usi::parse(initial.position(), "11a12a").unwrap();
    let board = RepetitionLine { board: Chu::new(Color::Black), checks: [cycle[1], cycle[3], mate] };
    let mut replies = [cycle[0], cycle[2]].into_iter().cycle().take(7);
    // In the history-free traversal the third cycle does not draw. At
    // relative ply 14 the last iteration's R11a-12a mates. Carrying a
    // fresh history through the loop instead draws at relative ply 12
    // and reaches the winning alternative earlier, at relative ply 10.
    let result = verify::<_, Rejection>(&board, Outcome::Ongoing(board.state(&initial)), mate, 1, 14,
        &mut Visits::new(100), 0, |_, _| Ok(replies.next()));
    assert!(matches!(result, Err(Rejection::AttackerWin { ply: 15 })), "{result:?}");
}

#[test]
fn articles_21_and_31_a_repetition_defence_cannot_hide_a_history_free_mate() {
    let board = Chu::new(Color::Black);
    let mut game = Chu::initial_game(parse_position("10R1/9K1k/9B2/12/12/12/12/12/12/p11/12/12 b").unwrap());
    // Four reversible plies repeat, both sides make an attacking move each
    // turn, and R1 first adjudicates the fourth occurrence on ply 12.
    for text in ["2a2b", "1b1a", "2b2a", "1a1b"].into_iter().cycle().take(11) {
        let mv = usi::parse(game.position(), text).unwrap();
        assert_eq!(game.play(mv), Ok(GameStatus::Ongoing));
    }
    let reply = usi::parse(game.position(), "1a1b").unwrap();
    let state = board.state(&game);
    assert_eq!(game.play(reply), Ok(GameStatus::Finished(GameResult::Draw { reason: DrawReason::Repetition })));
    // Without the repetition, R2a-1a mates after this same reply.
    let mut stream = [reply].into_iter();
    let result = verify::<_, Rejection>(&board, Outcome::Ongoing(state), reply, 11, 2, &mut Visits::new(100), 0, |_, _| Ok(stream.next()));
    assert!(matches!(result, Err(Rejection::AttackerWin { ply: 13 })));
}
