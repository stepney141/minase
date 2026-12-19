//! Reconstruct both sides' opportunities on the last move of a limited search.
use minase_core::{
    Color, Game, GameResult, GameStatus, Move, Rules, notation::usi, rules::parse_rule_set,
};
use serde_json::{Value, json};
use std::{fs, io};

fn read(path: String) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn color(side: Color) -> &'static str {
    if side == Color::Black {
        "black"
    } else {
        "white"
    }
}

fn loses(status: GameStatus, mover: Color) -> bool {
    matches!(status,GameStatus::Finished(GameResult::Win{winner,..}) if winner!=mover)
}

use minase_core::MoveGenerator;
include!("survives.rs");

fn alternatives(game: &Game, played: Move) -> Value {
    let mut actual = game.clone();
    let defender = game.position().side_to_move();
    let mut wins = Vec::new();
    let mut record = |answer: String, end| {
        if let GameStatus::Finished(GameResult::Win { winner, reason }) = end {
            if winner != defender {
                wins.push((answer, format!("{reason:?}")));
            }
        }
    };
    let status = actual.play(played).unwrap();
    if status == GameStatus::Ongoing {
        for r in actual.legal_moves() {
            record(
                usi::text_generated(actual.position(), r),
                actual.clone().play(r).unwrap(),
            );
        }
    } else {
        record(String::new(), status);
    }
    assert!(!wins.is_empty());

    let generator = MoveGenerator::new(game.rules().moves);
    let mut visited = 0;
    let mut avoiding = [Vec::new(), Vec::new(), Vec::new()];
    for m in game.legal_moves() {
        let mut child = game.clone();
        child.play(m).unwrap();
        for (i, count) in [1, 3, 5].into_iter().enumerate() {
            if !survives(&child, defender, count, &mut visited, &generator) {
                break;
            }
            assert_ne!(m, played);
            avoiding[i].push(usi::text_generated(game.position(), m));
        }
    }
    json!({"wins":wins,"avoiding":avoiding,"visited":visited})
}

fn classify(game: &mut Game, selected: Move) -> Value {
    let who = game.position().side_to_move();
    let legal = game.legal_moves();
    assert!(legal.contains(&selected));
    let mut wins = 0;
    let mut avoids = 0;
    let mut choice = None;
    for m in legal.iter().copied() {
        let (status, undo) = game.play_with_undo(m).unwrap();
        let (last, previous) = game.repetition_key_history().split_last().unwrap();
        let visits = 1 + previous.iter().filter(|k| *k == last).count();
        let win = loses(status, who.opposite());
        let mut lost = loses(status, who);
        if status == GameStatus::Ongoing {
            for answer in game.legal_moves() {
                let (end, u) = game.play_with_undo(answer).unwrap();
                game.unplay(u);
                if loses(end, who) {
                    lost = true;
                    break;
                }
            }
        }
        wins += usize::from(win);
        avoids += usize::from(!lost);
        if m == selected {
            choice = Some((visits, win, lost));
        }
        game.unplay(undo);
    }
    let (visits, win, lost) = choice.unwrap();
    let mut facts = json!({"legal":legal.len(),"wins":wins,"avoids":avoids,"visits":visits,
        "win":win,"lost":lost,"first":selected==legal[0]});
    if lost && avoids > 0 {
        let extra = alternatives(game, selected);
        assert_eq!(extra["avoiding"][0].as_array().unwrap().len(), avoids);
        facts["defense"] = extra;
    }
    facts
}

fn inspect(folder: &str, rules: Rules, pair: usize, index: usize) {
    let data = read(format!("{folder}/pairs/{pair:020}.json"));
    assert_eq!(data["pair_number"], pair);
    let item = &data["games"][index - 1];
    let mut game = Game::new(rules);
    let opening = data["opening"]["moves"].as_array().unwrap();
    for text in opening {
        let m = usi::parse(game.position(), text.as_str().unwrap()).unwrap();
        assert_eq!(game.play(m).unwrap(), GameStatus::Ongoing);
    }
    let mut status = GameStatus::Ongoing;
    let mut examined = 0;
    for (k, row) in item["turns"].as_array().unwrap().iter().enumerate() {
        assert_eq!(status, GameStatus::Ongoing);
        assert_eq!(row["side"], color(game.position().side_to_move()));
        let played = row["response"]["usi"].as_str().unwrap();
        let mv = usi::parse(game.position(), played).unwrap();
        if row["evaluation"].is_null() || row["stop_reason"] == "depth" {
            let facts = classify(&mut game, mv);
            println!(
                "{}",
                json!({"folder":folder,"pair":pair,"game":index,"valid":!data["category"].is_null(),
                "ply":k+opening.len()+1,"move":played,"side":row["side"],"facts":facts,
                "score":row["evaluation"]["score"],"outcome":item["termination"]})
            );
            examined += 1;
        }
        status = game.play(mv).unwrap();
    }
    assert!(examined > 0);
    let ending = &item["termination"];
    match status {
        GameStatus::Ongoing => {
            assert_eq!(ending["kind"], "cutoff");
            assert_eq!(
                opening.len() + item["turns"].as_array().unwrap().len(),
                4096
            );
        }
        GameStatus::Finished(GameResult::Draw { reason }) => {
            assert_eq!(ending["kind"], "adjudicated_draw");
            assert_eq!(ending["reason"], format!("{reason:?}"));
        }
        GameStatus::Finished(GameResult::Win { winner, reason }) => {
            assert_eq!(ending["kind"], "adjudicated_win");
            assert_eq!(ending["winner"], color(winner));
            assert_eq!(ending["reason"], format!("{reason:?}"));
        }
    }
}

fn main() {
    let run: Value = serde_json::from_reader(io::stdin().lock()).unwrap();
    for (folder, summary) in run["matches"].as_object().unwrap() {
        let cfg = read(format!("{folder}/manifest.json"));
        let codes = cfg["canonical_rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",");
        let rules = Rules::from_codes(&parse_rule_set(&codes).unwrap()).unwrap();
        for row in summary["boundary_games"].as_array().unwrap() {
            let [p, i]: [usize; 2] = serde_json::from_value(row.clone()).unwrap();
            assert!((1..=2).contains(&i));
            inspect(folder, rules, p, i);
        }
    }
}
