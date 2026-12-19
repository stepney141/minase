//! Check the stored decisions with the game referee, including the complete opening.
use minase_core::{
    Game, GameStatus, Rules,
    notation::{
        sfen::{SetupPosition, parse_extended_sfen, to_extended_sfen},
        usi,
    },
    rules::parse_rule_set,
};
use std::io::{self, BufRead};

fn main() {
    let rules = Rules::from_codes(&parse_rule_set("L1,L2,P0,P3,R1,E1,E3").unwrap()).unwrap();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut moves: Vec<_> = line.split_ascii_whitespace().collect();
        let reply = moves.pop().unwrap();
        let selected = moves.pop().unwrap();
        let mut game = Game::new(rules);
        for name in &moves {
            let mv = usi::parse(game.position(), name).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let pos = game.position();
        assert!(!pos.lion_capturer_promoted_to_lion());
        let setup = SetupPosition::new(
            pos.clone(),
            pos.lion_capture_square(),
            1 + moves.len() as u32,
        )
        .unwrap();
        let sfen = to_extended_sfen(&setup);
        assert_eq!(
            &parse_extended_sfen(&sfen, rules.moves)
                .unwrap()
                .restore_position()
                .unwrap(),
            pos
        );

        let mv = usi::parse(pos, selected).unwrap();
        let classified = game.repetition_root_moves();
        assert!(!classified.winning().contains(&mv) && !classified.losing().contains(&mv));
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        let (key, history) = game.repetition_key_history().split_last().unwrap();
        let count = 1 + history.iter().filter(|k| *k == key).count();
        let earlier = history.iter().rposition(|k| k == key).unwrap();
        let period = history.len() - earlier;
        let expected = history[earlier + 1];
        let mv = usi::parse(game.position(), reply).unwrap();
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        let same = *game.repetition_key_history().last().unwrap() == expected;
        println!(
            "{}",
            serde_json::json!({"count":count,"period":period,"same":same,"sfen":sfen})
        );
    }
}
