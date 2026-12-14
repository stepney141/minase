//! Pass only the extra feature absent from the two-field board description.
use minase_core::{Game, GameStatus, Rules, notation::usi};
use std::io::{self, BufRead};

fn main() {
    for line in io::stdin().lock().lines() {
        let mut game = Game::new(Rules::LISHOGI);
        for text in line.unwrap().split_whitespace() {
            let mv = usi::parse(game.position(), text).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        match game.position().lion_capture_square() {
            Some(square) => println!("{} {}", square.file(), square.rank()),
            None => println!("-"),
        }
    }
}
