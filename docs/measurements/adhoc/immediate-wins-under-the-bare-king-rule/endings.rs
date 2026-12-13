//! Enumerate one-ply alternatives with the referee, retaining the played history.
use minase_core::{
    Color, Game, GameResult, GameStatus, Rules, notation::usi, rules::parse_rule_set, to_sfen,
};
use serde_json::{Value, json};
use std::{env, fs, io::BufReader, path::Path};

fn read(path: &Path) -> Value {
    serde_json::from_reader(BufReader::new(fs::File::open(path).unwrap())).unwrap()
}

fn name(side: Color) -> &'static str {
    match side {
        Color::Black => "black",
        Color::White => "white",
    }
}

fn termination(status: GameStatus) -> Value {
    match status {
        GameStatus::Finished(GameResult::Win { winner, reason }) => {
            json!({"kind":"adjudicated_win","winner":name(winner),"reason":format!("{reason:?}")})
        }
        GameStatus::Finished(GameResult::Draw { reason }) => {
            json!({"kind":"adjudicated_draw","reason":format!("{reason:?}")})
        }
        GameStatus::Ongoing => Value::Null,
    }
}

fn replay(rules: Rules, opening: &[Value], game: &Value) -> Value {
    let mut current = Game::new(rules);
    for text in opening {
        let mv = usi::parse(current.position(), text.as_str().unwrap()).unwrap();
        assert_eq!(current.play(mv).unwrap(), GameStatus::Ongoing);
    }

    let turns = game["turns"].as_array().unwrap();
    let cutoff = game["termination"]["kind"] == "cutoff";
    if cutoff {
        assert_eq!(turns.len() + opening.len(), 4096);
    }
    let mut alternatives = 0_u64;
    let mut incidents = Vec::new();
    let mut wins = 0;
    let mut draws = 0;
    let mut offered_royal = 0;
    let mut stretch = 0;
    let mut boards = std::collections::HashSet::new();
    let mut longest = (0, 0, 0, 0);

    for (index, t) in turns.iter().enumerate() {
        let player = current.position().side_to_move();
        assert_eq!(t["side"], name(player));
        let text = t["response"]["usi"].as_str().unwrap();
        let played = usi::parse(current.position(), text).unwrap();
        let mut actual = current.clone();
        let status = actual.play(played).unwrap();
        let finished = status != GameStatus::Ongoing;
        assert_eq!(finished, !cutoff && index + 1 == turns.len());
        if finished {
            assert_eq!(termination(status), game["termination"]);
        }
        let won =
            matches!(status, GameStatus::Finished(GameResult::Win {winner,..}) if winner==player);
        let lost =
            matches!(status, GameStatus::Finished(GameResult::Win {winner,..}) if winner!=player);
        let exposed = !finished && actual.can_capture_last_royal();
        if exposed {
            offered_royal += 1;
        }
        let mut win = None;
        let mut draw = None;
        let mut safe = None;
        let mut royal_win = won && game["termination"]["reason"] == "RoyalCapture";
        let moves = current.legal_moves();
        assert!(moves.contains(&played));
        for mv in moves {
            if mv == played {
                continue;
            }
            alternatives += 1;
            let mut next = current.clone();
            let result = next.play(mv).unwrap();
            let usi = || usi::text_generated(current.position(), mv);
            match result {
                GameStatus::Finished(GameResult::Win { winner, reason }) if winner == player => {
                    if reason == minase_core::WinReason::RoyalCapture {
                        royal_win = true;
                    }
                    if win.is_none() {
                        win = Some((usi(), format!("{reason:?}")));
                    }
                }
                GameStatus::Finished(GameResult::Draw { reason }) if draw.is_none() => {
                    draw = Some((usi(), format!("{reason:?}")));
                }
                GameStatus::Ongoing
                    if (exposed || lost) && safe.is_none() && !next.can_capture_last_royal() =>
                {
                    safe = Some(usi());
                }
                _ => {}
            }
        }
        assert_eq!(royal_win, current.can_capture_last_royal());
        if win.is_some() || won {
            wins += 1;
        }
        if draw.is_some() || matches!(status, GameStatus::Finished(GameResult::Draw { .. })) {
            draws += 1;
        }
        if !won && (win.is_some() || draw.is_some() || lost || exposed) {
            incidents.push(json!({
                "ply":index+1+opening.len(),"hand":index+1,"side":name(player),
                "move":text,"evaluation":t["evaluation"], "stop":t["stop_reason"],
                "win":win, "draw":draw,"royal_win":royal_win,"exposed":exposed,
                "lost_now":lost, "avoids_royal_capture":safe,
                "position":to_sfen(current.position()),
            }));
        }
        if cutoff {
            let count = current.position().occupied().popcount();
            if played.promote || actual.position().occupied().popcount() != count {
                stretch = 0;
                boards.clear();
            } else {
                stretch += 1;
                boards.insert(to_sfen(actual.position()));
                if stretch > longest.0 {
                    longest = (
                        stretch,
                        opening.len() + index + 2 - stretch,
                        boards.len(),
                        count,
                    );
                }
            }
        }
        current = actual;
    }
    json!({
        "plies":turns.len()+opening.len(),"turns":turns.len(),"alternatives":alternatives,
        "winning_positions":wins,"drawing_positions":draws,"exposed":offered_royal,
        "cutoff_gap":cutoff.then_some(longest), "cutoff_position":cutoff.then(|| to_sfen(current.position())),
        "candidate":game["candidate_color"],"outcome":game["termination"],"incidents":incidents,
    })
}

fn main() {
    for arg in env::args().skip(1) {
        let (run, interval) = arg.split_once('=').unwrap();
        let (first, last) = interval.split_once('-').unwrap();
        let (first, last) = (
            first.parse::<usize>().unwrap(),
            last.parse::<usize>().unwrap(),
        );
        assert!(first > 0 && last >= first);
        let dir = Path::new("data/matches").join(run);
        let manifest = read(&dir.join("manifest.json"));
        let codes = manifest["canonical_rules"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_str().unwrap())
            .collect::<Vec<_>>()
            .join(",");
        assert_eq!(codes, "L1,L2,P0,P3,R1,E1,E3");
        let rules = Rules::from_codes(&parse_rule_set(&codes).unwrap()).unwrap();
        for number in first..=last {
            let pair = read(&dir.join(format!("pairs/{number:020}.json")));
            assert_eq!(pair["pair_number"], number);
            let opening = pair["opening"]["moves"].as_array().unwrap();
            let games = pair["games"].as_array().unwrap();
            assert_eq!(games.len(), 2);
            for (i, game) in games.iter().enumerate() {
                let mut row = replay(rules, opening, game);
                row["run"] = json!(run);
                row["number"] = json!(number);
                row["game"] = json!(i + 1);
                println!("{row}");
            }
        }
    }
}
