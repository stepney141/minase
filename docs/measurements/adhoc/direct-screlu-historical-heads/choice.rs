//! Compare the moves of the four archived heads with the same historical search.
use minase::{
    eval::nnue::{self, Nnue},
    search::{self, HistoryTables, SearchLimits, SearchSnapshot, TranspositionTable},
};
use minase_core::{Game, GameStatus, Rules, notation::usi, rules::parse_rule_set};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, BufRead},
    num::NonZeroUsize,
};

fn main() {
    let args = env::args().collect::<Vec<_>>();
    let net = Nnue::decode(&fs::read(&args[1]).unwrap()).unwrap();
    let rules = Rules::from_codes(&parse_rule_set("L1,L3,P0,P5,P6,R2,E1,E2").unwrap()).unwrap();
    let threads = NonZeroUsize::MIN;
    let mut tt = TranspositionTable::new(256).unwrap();
    let mut histories = HistoryTables::new(threads);
    let limits = SearchLimits::new(None, Some(20_000), None, None).unwrap();
    for line in io::stdin().lock().lines() {
        let data: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let mut game = Game::new(rules);
        for m in data["moves"].as_array().unwrap() {
            let mv = usi::parse(game.position(), m.as_str().unwrap()).unwrap();
            assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
        }
        let pos = game.position();
        let legal = game.legal_moves();
        let mut texts = legal
            .iter()
            .map(|&mv| usi::text_generated(pos, mv))
            .collect::<Vec<_>>();
        texts.sort_unstable();
        assert_eq!(json!(texts), data["legal"], "index {}", data["index"]);
        let value = nnue::evaluate(&net, pos);
        let snapshot = SearchSnapshot::from_game(&game).unwrap();
        tt.clear();
        histories.clear();
        let result =
            search::search(&net, &snapshot, &limits, threads, &mut tt, &mut histories).unwrap();
        assert!(
            snapshot.root_moves().contains(&result.best_move) && legal.contains(&result.best_move)
        );
        assert!(result.nodes <= 20000);
        println!(
            "{}",
            json!({
                "index":data["index"],"best":usi::text_generated(pos,result.best_move),
                "nodes":result.nodes,"depth":result.depth,"value":value,"score":result.score
            })
        );
    }
}
