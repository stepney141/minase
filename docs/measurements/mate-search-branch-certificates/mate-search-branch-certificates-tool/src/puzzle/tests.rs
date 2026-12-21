use super::*;

#[test]
fn article_31_a_return_to_the_initial_position_keeps_the_first_exit_ply() {
    let sfen = "10R1/9K1k/9B2/12/12/12/12/12/12/p11/12/12 b";
    // R2a-2b, K1b-1a, R2b-2a, K1a-1b restores all pieces and the
    // same turn. This is only the second occurrence, so R1 does not
    // end the game. R2a-1a is a mate and is also the root alternative.
    let root = parse_position(sfen).unwrap();
    let alternate = usi::parse(&root, "2a1a").unwrap();
    let puzzle = Puzzle::from_usi(&format!("{sfen}\n2a2b 1b1a 2b2a 1a1b 2a1a")).unwrap();
    let branch = puzzle.branch(&puzzle.board, 1, alternate, true).unwrap();
    assert_eq!((branch.exit)(&Key::from_position(&root)), Some(0));
}
