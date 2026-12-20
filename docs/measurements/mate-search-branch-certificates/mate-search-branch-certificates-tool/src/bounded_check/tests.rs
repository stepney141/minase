use super::*;
use crate::chu::Chu;
use crate::puzzle::parse_position;
use minase_core::notation::usi;
use minase_core::{Color, DrawReason, GameResult, GameStatus};

use Role::{Attack, Defend};

#[derive(Clone, Copy)]
enum Edge { To(u8), Safe, Win }
use Edge::{Safe, To, Win};

struct Graph(&'static [(Role, &'static [(u8, Edge)])]);

impl Board for Graph {
    type Cursor = u8;
    type Key = u8;
    type Move = u8;

    fn role(&self, key: &u8) -> Role { self.0[usize::from(*key)].0 }
    fn key(&self, cursor: &u8) -> u8 { *cursor }
    fn resume(&self, key: &u8, _: Option<&u8>) -> u8 { *key }
    fn attacks(&self, cursor: &u8) -> Vec<u8> { self.replies(cursor) }
    fn replies(&self, cursor: &u8) -> Vec<u8> { self.0[usize::from(*cursor)].1.iter().map(|&(mv, _)| mv).collect() }
    fn can_capture_last_royal(&self, _: &u8) -> bool { false }
    fn move_bytes(&self, mv: u8) -> [u8; 4] { [mv, 0, 0, 0] }

    fn visit<T, C>(
        &self, at: &mut u8, mv: u8, ctx: &mut C,
        _: impl Fn(&mut C) -> Result<(), Stop>,
        ongoing: impl FnOnce(&mut u8, &mut C) -> Result<T, Stop>,
    ) -> Result<Outcome<T>, Stop> {
        let (_, edge) = self.0[usize::from(*at)].1.iter().find(|&&(legal, _)| legal == mv).ok_or(Stop::IllegalMove)?;
        match *edge {
            To(mut key) => ongoing(&mut key, ctx).map(Outcome::Ongoing),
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
