//! Replay each prefix including the played move under the engine's lishogi rules.
use minase_core::{Game, Rules, notation::usi, to_sfen};
use std::io::{self, BufRead};

fn main() {
    for line in io::stdin().lock().lines() {
        let input = line.unwrap();
        let mut game = Game::new(Rules::LISHOGI);
        let mut moves = input.split_whitespace().enumerate().peekable();
        while let Some((i, text)) = moves.next() {
            let mv = usi::parse(game.position(), text).unwrap();
            let last = moves.peek().is_none();
            let board = last.then(|| to_sfen(game.position()));
            let played = last.then(|| usi::text_generated(game.position(), mv));
            if let Err(e) = game.play(mv) {
                println!("error {} {e:?}", i + 1);
                break;
            }
            if last {
                println!("ok {} {}", played.unwrap(), board.unwrap());
            }
        }
    }
}
