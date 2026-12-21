use minase_core::notation::usi;

use super::*;
use crate::puzzle::parse_position;

const THREE: &str = "11k/12/12/9RQ1/12/12/12/12/12/12/12/K11 b - 1";

fn move_in(game: &Game, text: &str) -> Move { usi::parse(game.position(), text).unwrap() }

fn reply_order(game: &Game) -> Vec<Move> {
    let mut replies = game.legal_moves();
    replies.sort_unstable_by_key(|&mv| encode_move(mv));
    replies
}

fn three_ply_strategy() -> (Position, Vec<Move>, Vec<CsvMove>) {
    // R-3a checks the corner king. Only K-1b escapes the check; Q-2b then
    // attacks every neighbour of K1b. Taking Q leaves the protected rook
    // as the extra piece, which wins by Article 22. At 2a and 2b the king
    // instead leaves itself liable to immediate royal capture (Articles 8/21).
    let initial = parse_position(THREE).unwrap();
    let mut game = Chu::initial_game(initial.clone());
    let root = move_in(&game, "3d3a");
    assert_eq!(game.play(root), Ok(GameStatus::Ongoing));
    let longest = move_in(&game, "1a1b");
    let left_on_rank = move_in(&game, "1a2a");
    let mut attacks = vec![root];
    let mut line = Vec::new();
    for reply in reply_order(&game) {
        let (status, undo) = game.play_with_undo(reply).unwrap();
        assert_eq!(status, GameStatus::Ongoing);
        let answer = if reply == left_on_rank { "3a2a" } else { "2d2b" };
        let attack = move_in(&game, answer);
        attacks.push(attack);
        if reply == longest { line.extend([root, reply, attack].map(CsvMove)); }
        game.unplay(undo);
    }
    assert_eq!(attacks.len(), 4);
    (initial, attacks, line)
}

fn move_in_at(sfen: &str, text: &str) -> Move {
    move_in(&Chu::initial_game(parse_position(sfen).unwrap()), text)
}

#[test]
fn article_8_non_check_attack_is_rejected() {
    let initial = parse_position(THREE).unwrap();
    let quiet = move_in_at(THREE, "12l11l");
    assert!(matches!(inspect(&initial, || Ok(Some(quiet))), Err(Error::NotCheck { ply: 1 })));
}

#[test]
fn article_8_defender_can_ignore_check_and_each_continuation_still_needs_an_attack() {
    let (initial, attacks, _) = three_ply_strategy();
    let mut truncated = attacks[..3].iter().copied();
    assert!(matches!(inspect(&initial, || Ok(truncated.next())), Err(Error::MissingAttack { ply: 3 })));
}

#[test]
fn checked_strategy_rejects_a_different_attack_on_its_declared_longest_line() {
    let (initial, attacks, mut line) = three_ply_strategy();
    let mut attacks = attacks.into_iter();
    let (root, checked) = inspect(&initial, || Ok(attacks.next())).unwrap();
    assert_eq!(root.height, 3);
    checked.check_line(&initial, &line, root).unwrap();
    line[0] = CsvMove(move_in_at(THREE, "2d2a"));
    assert!(matches!(checked.check_line(&initial, &line, root), Err(Error::NotLongest { ply: 1 })));
}

#[test]
fn article_31_r1_a_second_visit_to_an_active_strategy_position_is_rejected() {
    let initial = parse_position("11k/12/12/7R1Q2/12/12/12/12/12/12/12/K11 b - 1").unwrap();
    let mut game = Chu::initial_game(initial.clone());
    let board = Chu::new(Color::Black);
    let mut attacks = Vec::new();
    // R5a checks K1a along rank a. K2b escapes and R5b then checks along
    // rank b. K1a escapes, and R5a returns to the first checked position.
    for (attack, escape) in [("5d5a", "1a2b"), ("5a5b", "2b1a")] {
        let attack = move_in(&game, attack);
        attacks.push(attack);
        assert_eq!(game.play(attack), Ok(GameStatus::Ongoing));
        let escape = move_in(&game, escape);
        for reply in reply_order(&game).into_iter().take_while(|&reply| reply != escape) {
            let (status, undo) = game.play_with_undo(reply).unwrap();
            if status == GameStatus::Ongoing {
                attacks.push(board.royal_capture(&game).expect("a reply before the chosen escape leaves the royal exposed"));
            }
            game.unplay(undo);
        }
        assert_eq!(game.play(escape), Ok(GameStatus::Ongoing));
    }
    attacks.push(move_in(&game, "5b5a"));
    let mut attacks = attacks.into_iter();
    let result = inspect(&initial, || Ok(attacks.next()));
    assert!(matches!(result, Err(Error::Cycle { ply: 5 })), "{:?}", result.err());
}

#[test]
fn actual_height_cannot_be_replaced_by_shorter_matching_claims() {
    let (initial, attacks, line) = three_ply_strategy();
    let mut bytes = Vec::new();
    UpperHeader::write(&mut bytes, 2, &attacks).unwrap();
    let (header, attacks) = UpperHeader::read(bytes.as_slice(), bytes.len() as u64).unwrap();
    assert!(matches!(check(&initial, &line, 2, header, attacks),
        Err(Error::Height { computed: 3, header: 2, manifest: 2 })));
}

#[test]
fn article_22_a_defence_that_ends_early_is_not_a_longest_line() {
    let initial = parse_position("11k/12/9QR1/12/12/12/12/12/12/12/12/K11 b - 1").unwrap();
    let mut game = Chu::initial_game(initial.clone());
    let opening = move_in(&game, "2c2a");
    assert_eq!(game.play(opening), Ok(GameStatus::Ongoing));
    let takes_rook = move_in(&game, "1a2a");
    let ignore_check = move_in(&game, "1a2b");
    let mut attacks = vec![opening];
    let mut last = None;
    for reply in reply_order(&game) {
        let (result, undo) = game.play_with_undo(reply).unwrap();
        if reply == takes_rook {
            assert!(matches!(result, GameStatus::Finished(GameResult::Win { winner: Color::Black, .. })));
        } else {
            let answer = if reply == ignore_check { "2a2b" } else { "3c2b" };
            let mv = move_in(&game, answer);
            attacks.push(mv);
            last = Some(mv);
        }
        game.unplay(undo);
    }
    let mut attacks = attacks.into_iter();
    let (root, proof) = inspect(&initial, || Ok(attacks.next())).unwrap();
    assert_eq!(root.height, 3);
    let line = [opening, takes_rook, last.unwrap()].map(CsvMove);
    assert!(matches!(proof.check_line(&initial, &line, root), Err(Error::NotLongest { ply: 2 })));
}
