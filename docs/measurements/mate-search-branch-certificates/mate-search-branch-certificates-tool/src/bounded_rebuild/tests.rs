use super::*;
use crate::bounded_check;
use crate::chu::Chu;
use crate::puzzle::parse_position;
use minase_core::notation::usi;
use minase_core::Color;

const CHECKED: &str = "11k/12/11R/12/12/12/12/12/12/p11/12/K11 w";

#[test]
fn articles_8_and_21_missing_illegal_and_losing_hints_still_yield_a_checkable_reply() {
    let board = Chu::new(Color::Black);
    let game = Chu::initial_game(parse_position(CHECKED).unwrap());
    let ignores_check = usi::parse(game.position(), "12j12k").unwrap();
    let illegal = usi::parse(game.position(), "1a1c").unwrap();
    let departed = usi::parse(game.position(), "2c1c").unwrap();
    let escapes = [usi::parse(game.position(), "1a2a").unwrap(), usi::parse(game.position(), "1a2b").unwrap()];
    // The pawn can be advanced, but it leaves K1a for immediate capture.
    // A king move to 2a or 2b takes it off the rook's file and White can
    // escape or take the rook if it moves to give another check.
    for hint in [None, Some(illegal), Some(ignores_check)] {
        let moves = rebuild(&board, Outcome::Ongoing(board.state(&game)), 2, |_| hint,
            &mut Visits::new(512), &mut Memory::new(None, 0)).unwrap().expect("one reply escapes");
        assert_eq!(moves.len(), 1);
        assert!(escapes.contains(&moves[0]), "selected {:?} for {hint:?}", moves[0]);
        let mut moves = moves.into_iter();
        let checked = bounded_check::verify::<_, crate::verify::Rejection>(
            &board, Outcome::Ongoing(board.state(&game)), departed, 1, 2,
            &mut Visits::new(512), 0, |_, _| Ok(moves.next()),
        ).unwrap();
        assert_eq!(checked.replies, 1);
        assert_eq!(moves.next(), None);
    }
}

#[test]
fn a_rebuild_with_no_visits_left_cannot_publish_a_reply() {
    let board = Chu::new(Color::Black);
    let game = Chu::initial_game(parse_position(CHECKED).unwrap());
    let attempted = rebuild(&board, Outcome::Ongoing(board.state(&game)), 2, |_| None,
        &mut Visits::new(0), &mut Memory::new(None, 0));
    assert_eq!(attempted, Err(Stop::VisitLimit));
}

#[test]
fn a_rebuild_only_grows_its_first_table_when_that_allocation_fits() {
    let board = Chu::new(Color::Black);
    let game = Chu::initial_game(parse_position(CHECKED).unwrap());
    let move_bytes = board.replies(&game).capacity() * size_of::<minase_core::Move>();
    // The first hash table has four buckets, one control byte per bucket
    // and a 16-byte control group. The separate bounds array is next.
    let first_table = 4 * (size_of::<(crate::chu::Key, usize)>() + 1) + 16;
    for (budget, peak) in [(move_bytes + first_table - 1, move_bytes),
        (move_bytes + first_table, move_bytes + first_table)] {
        let mut memory = Memory::new(Some(budget), 0);
        let mut visits = Visits::new(512);
        let attempted = rebuild(&board, Outcome::Ongoing(board.state(&game)), 2, |_| None,
            &mut visits, &mut memory);
        assert_eq!(attempted, Err(Stop::MemoryBudget));
        assert_eq!(visits.search, 0);
        assert_eq!(memory.peak, peak, "budget {budget}");
    }
}
