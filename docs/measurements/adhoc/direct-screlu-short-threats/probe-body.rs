// The opponent is now on move. Prove there is a move winning immediately
// or against every response within three plies. Ask separately for 10h12j in the control.
mod mate_in_three;
use mate_in_three::{Verdict, mate_in_three};

fn forced(g: &Game, count: &mut u64) -> Option<(String, u8)> {
    if g.status() != GameStatus::Ongoing {
        return None;
    }
    let side = g.position().side_to_move();
    let mut three = None;
    for mv in g.legal_moves() {
        let after = child(g, mv, count);
        let text = || usi::text_generated(g.position(), mv);
        if won(after.status(), side) {
            return Some((text(), 1));
        }
        if three.is_none()
            && after.status() == GameStatus::Ongoing
            && wins_after_reply(&after, side, count)
        {
            three = Some((text(), 3));
        }
    }
    three
}

fn escapes(g: &Game, mv: Move, count: &mut u64) -> Vec<String> {
    let side = g.position().side_to_move();
    let mut ok = Vec::new();
    for candidate in g.legal_moves() {
        if candidate == mv {
            continue;
        }
        let after = child(g, candidate, count);
        let safe = match after.status() {
            GameStatus::Ongoing => forced(&after, count).is_none(),
            GameStatus::Finished(GameResult::Draw { .. }) => true,
            other => won(other, side),
        };
        if safe {
            ok.push(usi::text_generated(g.position(), candidate));
        }
    }
    ok
}

fn control(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap();
    let moves = text
        .trim()
        .strip_prefix("position startpos moves ")
        .unwrap();
    assert_eq!(moves.split_whitespace().count(), 596);
    let mut g = Game::new(Rules::LISHOGI);
    for m in moves.split_whitespace() {
        let mv = usi::parse(g.position(), m).unwrap();
        assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let mut count = 0;
    for m in ["7a7f", "7a7j", "6a4c", "6b8d"] {
        let mv = usi::parse(g.position(), m).unwrap();
        let after = child(&g, mv, &mut count);
        let result = forced(&after, &mut count);
        let screen = mate_in_three(&after).unwrap();
        assert_eq!(screen == Verdict::Win, m != "6b8d");
        if m != "6b8d" {
            let lion = usi::parse(after.position(), "10h12j").unwrap();
            let checked = child(&after, lion, &mut count);
            assert!(wins_after_reply(&checked, Color::White, &mut count));
            assert_eq!(result.as_ref().unwrap().1, 3);
        }
        println!(
            "{}",
            json!({"move":m,"response":result,"escape":escapes(&g,mv,&mut count),"nodes":count})
        );
    }
}

fn replay(games: &Value, opening: &[Value], rules: Rules, pair: usize, game: usize) {
    let mut g = Game::new(rules);
    for m in opening {
        let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
        assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let record = &games[game - 1];
    let outcome = &record["termination"];
    let turns = record["turns"].as_array().unwrap();
    let mut count = 0;
    let mut absent = 0;
    let mut bounded = 0;
    let mut seen = 0;
    let mut events = Vec::new();
    for (j, t) in turns.iter().enumerate() {
        let side = g.position().side_to_move();
        assert_eq!(color(side), t["side"]);
        let mv = usi::parse(g.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
        let evaluation = &t["evaluation"];
        if outcome["kind"] == "adjudicated_win" && t["side"] != outcome["winner"] {
            seen += 1;
            if evaluation.is_null() {
                absent += 1;
            } else if evaluation["bound"] != "exact" {
                bounded += 1;
            } else {
                assert_eq!(evaluation["perspective"], t["side"]);
                let s = &evaluation["score"];
                let positive = match s["kind"].as_str().unwrap() {
                    "cp" => s["value"].as_i64().unwrap() > 0,
                    "mate_in" => true,
                    "mated_in" => false,
                    _ => panic!("unexpected score {s}"),
                };
                if positive {
                    let after = child(&g, mv, &mut count);
                    let threat = forced(&after, &mut count);
                    let escape = threat.as_ref().map(|_| escapes(&g, mv, &mut count));
                    events.push(json!({"ply":opening.len()+j+1,"score":s,"depth":evaluation["depth"],
                                      "left":turns.len()-j-1,"move":t["response"]["usi"],"forced":threat,
                                      "escape":escape}));
                }
            }
        }
        let status = g.play(mv).unwrap();
        assert_eq!(status == GameStatus::Ongoing, j + 1 < turns.len());
        match status {
            GameStatus::Finished(GameResult::Win { winner, reason }) => {
                assert_eq!(outcome["kind"], "adjudicated_win");
                assert_eq!(outcome["winner"], color(winner));
                assert_eq!(outcome["reason"], format!("{reason:?}"));
            }
            GameStatus::Finished(GameResult::Draw { reason }) => {
                assert_eq!(outcome["kind"], "adjudicated_draw");
                assert_eq!(outcome["reason"], format!("{reason:?}"));
            }
            GameStatus::Ongoing => {}
        }
    }
    println!(
        "{}",
        json!({"pair":pair,"game":game,"candidate":record["candidate_color"],"result":outcome,
                       "plies":turns.len()+opening.len(),"seen":seen,"missing":absent,"bounded":bounded,
                       "events":events,"nodes":count})
    );
}
fn measure<const FULL: bool>(
    games: &Value,
    opening: &[Value],
    rules: Rules,
    pair: usize,
    game: usize,
) {
    let mut g = Game::new(rules);
    for m in opening {
        let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
        assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let record = &games[game - 1];
    let turns = record["turns"].as_array().unwrap();
    let mut sides = [Vec::new(), Vec::new()];
    let mut clocks = [0u64; 2];
    let mut eligible = [0u64; 2];
    let mut events = Vec::new();
    let mut two = [0; 2];
    let mut count = 0;
    for (j, t) in turns.iter().enumerate() {
        let side = g.position().side_to_move();
        assert_eq!(color(side), t["side"]);
        let k = usize::from(t["side"] != record["candidate_color"]);
        let mv = usi::parse(g.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
        let e = &t["evaluation"];
        let score = &e["score"];
        clocks[k] += t["think_time_ns"].as_u64().unwrap();
        let positive = e["bound"] == "exact"
            && match score["kind"].as_str().unwrap() {
                "cp" => score["value"].as_i64().unwrap() > 0,
                "mate_in" => true,
                "mated_in" => false,
                _ => panic!("unexpected score {score}"),
            };
        if (positive || FULL && e["bound"] == "exact") && j + 1 < turns.len() {
            assert_eq!(e["perspective"], t["side"]);
            let start = std::time::Instant::now();
            let next = child(&g, mv, &mut count);
            let prepared = start.elapsed().as_nanos();
            let start = std::time::Instant::now();
            let result = mate_in_three(&next).unwrap();
            let elapsed = start.elapsed().as_nanos();
            sides[k].push([prepared, elapsed]);
            eligible[k] += t["think_time_ns"].as_u64().unwrap();
            match result {
                Verdict::TwoRoyals => two[k] += 1,
                Verdict::Win => {
                    let close = positive
                        || score["kind"] == "cp" && score["value"].as_i64().unwrap() >= -1000;
                    let reply = close.then(|| forced(&next, &mut count).unwrap());
                    let options = close.then(|| escapes(&g, mv, &mut count));
                    let attack = next.position().royal_pieces(side).iter().any(|sq| {
                        !next
                            .position()
                            .attackers_to_by(side.opposite(), sq, next.position().occupied())
                            .is_empty()
                    });
                    events.push(json!({"left":turns.len()-j-1,"depth":e["depth"],"ply":opening.len()+j+1,"score":score,"role":k,"forced":reply,
                                  "escape":options,"attacked":attack,"move":t["response"]["usi"]}));
                }
                Verdict::NoWin => {}
            }
            g = next;
        } else {
            let status = g.play(mv).unwrap();
            assert_eq!(status == GameStatus::Ongoing, j + 1 < turns.len());
        }
    }
    println!(
        "{}",
        json!({"pair":pair,"game":game,"candidate":record["candidate_color"],
        "result":record["termination"],"events":events,"two":two,"clocks":clocks,
        "eligible":eligible,"durations":sides})
    );
}

fn winning(games: &Value, opening: &[Value], rules: Rules, pair: usize, game: usize) {
    use std::collections::BTreeMap;
    let mut g = Game::new(rules);
    for m in opening {
        let mv = usi::parse(g.position(), m.as_str().unwrap()).unwrap();
        assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let record = &games[game - 1];
    let turns = record["turns"].as_array().unwrap();
    let ended = &record["termination"];
    let mut events = Vec::new();
    let mut attempts = [0u64; 2];
    let mut opportunities = [0u64; 2];
    let mut played = [0u64; 2];
    let mut stats = [BTreeMap::<String, u64>::new(), BTreeMap::new()];
    for (j, t) in turns.iter().enumerate() {
        let side = g.position().side_to_move();
        let k = usize::from(t["side"] != record["candidate_color"]);
        assert_eq!(color(side), t["side"]);
        let mv = usi::parse(g.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
        let mut choices = BTreeMap::<String, Vec<String>>::new();
        let legal = g.legal_moves();
        assert!(legal.contains(&mv));
        let mut chosen = None;
        for action in legal {
            let status = child(&g, action, &mut attempts[k]).status();
            if let GameStatus::Finished(GameResult::Win { winner, reason }) = status {
                if winner == side {
                    let code = format!("{reason:?}");
                    if action == mv {
                        chosen = Some(code.clone());
                    }
                    choices
                        .entry(code)
                        .or_default()
                        .push(usi::text_generated(g.position(), action));
                }
            }
        }
        if !choices.is_empty() {
            opportunities[k] += 1;
            for reason in choices.keys() {
                *stats[k].entry(reason.clone()).or_default() += 1;
            }
        }
        let status = g.play(mv).unwrap();
        assert_eq!(
            status == GameStatus::Ongoing,
            j + 1 < turns.len() || ended["kind"] == "cutoff"
        );
        assert_eq!(won(status, side), chosen.is_some());
        if let GameStatus::Finished(GameResult::Win { winner, reason }) = status {
            assert_eq!(ended["kind"], "adjudicated_win");
            assert_eq!(ended["winner"], color(winner));
            assert_eq!(ended["reason"], format!("{reason:?}"));
        }
        if chosen.is_some() {
            played[k] += 1;
        } else if !choices.is_empty() {
            events.push(json!({"ply":opening.len()+j+1,"left":turns.len()-j-1,
                "actor":color(side),"role":k,"move":t["response"]["usi"],"choices":choices,
                "eval":t["evaluation"]}));
        }
    }
    println!(
        "{}",
        json!({"pair":pair,"game":game,"candidate":record["candidate_color"],
        "result":ended,"attempts":attempts,"turns":turns.len(),"offers":opportunities,
        "played":played,"reasons":stats,"events":events})
    );
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args[1] == "control" {
        assert_eq!(args.len(), 3);
        control(Path::new(&args[2]));
        return;
    }
    assert_eq!(args.len(), 3);
    let path = Path::new(&args[2]);
    let examine = match args[1].as_str() {
        "exact" => replay,
        "screen" => measure::<false>,
        "all" => measure::<true>,
        "wins" | "excluded" => winning,
        _ => panic!("unexpected task"),
    };
    let spec = read(&path.join("manifest.json"));
    let rules = match spec["rules_source"].as_str().unwrap() {
        "JCSA" => Rules::JCSA,
        "lishogi" => Rules::LISHOGI,
        _ => panic!("unexpected rules"),
    };
    assert_eq!(spec["mode"]["kind"], "elo");
    for pair in 1..=200 {
        let row = read(&path.join("pairs").join(format!("{pair:020}.json")));
        assert_eq!(row["pair_number"], pair);
        let games = &row["games"];
        assert_eq!(games.as_array().unwrap().len(), 2);
        assert_eq!(games[0]["candidate_color"], "black");
        assert_eq!(games[1]["candidate_color"], "white");
        if row["category"].is_null() {
            assert!(
                games
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|t| t["termination"]["kind"] == "cutoff")
            );
            if args[1] != "excluded" {
                continue;
            }
        } else if args[1] == "excluded" {
            continue;
        }
        for game in 1..=2 {
            examine(
                games,
                row["opening"]["moves"].as_array().unwrap(),
                rules,
                pair,
                game,
            );
        }
    }
}
