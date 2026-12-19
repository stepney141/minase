//! Classify the opportunities for a verified checking win seen in ordinary game records.
use minase::search::mate::{MateGoal, MateSolver, MateStatus, VerificationStatus, ZeroClock};
use minase_core::{Color, Game, GameResult, GameStatus, Rules, notation::usi};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap, env, fs::File, io::BufReader, num::NonZeroU32, path::Path,
    sync::atomic::AtomicBool,
};

fn read(path: &Path) -> Value {
    serde_json::from_reader(BufReader::new(File::open(path).unwrap())).unwrap()
}

fn color(c: Color) -> &'static str {
    if c == Color::Black { "black" } else { "white" }
}

fn replay(solver: &mut MateSolver, opening: &[Value], record: &Value, budget: u64) -> Value {
    let stop = AtomicBool::new(false);
    let mut game = Game::new(Rules::LISHOGI);
    for t in opening {
        let m = usi::parse(game.position(), t.as_str().unwrap()).unwrap();
        assert_eq!(game.play(m).unwrap(), GameStatus::Ongoing);
    }
    let end = &record["termination"];
    let turns = record["turns"].as_array().unwrap();
    let mut visits = 0;
    let mut checked = 0;
    let mut disproved = 0;
    let mut unknown = BTreeMap::<String, u64>::new();
    let mut found = Vec::new();
    for (i, t) in turns.iter().enumerate() {
        let side = game.position().side_to_move();
        assert_eq!(color(side), t["side"]);
        if t["side"] != end["winner"] {
            let answer = solver
                .solve(
                    &game,
                    MateGoal::Any,
                    budget,
                    NonZeroU32::new(256).unwrap(),
                    &stop,
                    &ZeroClock,
                )
                .unwrap();
            let v = answer.stats().visits();
            assert!(v <= budget);
            checked += 1;
            visits += v;
            match answer.verified_status() {
                MateStatus::Unknown => {
                    *unknown
                        .entry(format!("{:?}", answer.reason().unwrap()))
                        .or_default() += 1;
                }
                MateStatus::NoMate => {
                    assert_eq!(answer.verification_status(), VerificationStatus::Passed);
                    disproved += 1;
                }
                MateStatus::Mate => {
                    assert_eq!(answer.verification_status(), VerificationStatus::Passed);
                    let mut follow = game.clone();
                    let mut line = Vec::new();
                    for &m in answer.moves() {
                        line.push(usi::text_generated(follow.position(), m));
                        follow.play(m).unwrap();
                    }
                    assert!(
                        matches!(follow.status(),GameStatus::Finished(GameResult::Win{winner,..}) if side==winner)
                    );
                    found.push(json!({"hand":i+1,"visits":v,"line":line,"side":t["side"],
                                      "actual":t["response"]["usi"],"score":t["evaluation"]}));
                }
            }
        }
        let mv = usi::parse(game.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
        let status = game.play(mv).unwrap();
        assert_eq!(status == GameStatus::Ongoing, i + 1 < turns.len());
        match status {
            GameStatus::Ongoing => {}
            GameStatus::Finished(GameResult::Win { winner, reason }) => {
                assert_eq!(end["winner"], color(winner));
                assert_eq!(end["reason"], format!("{reason:?}"));
            }
            GameStatus::Finished(GameResult::Draw { reason }) => {
                assert_eq!(end["kind"], "adjudicated_draw");
                assert_eq!(end["reason"], format!("{reason:?}"));
            }
        }
    }
    json!({"turns":turns.len(),"tested":checked,"visits":visits,"no_mate":disproved,
           "unknown":unknown,"found":found,"candidate":record["candidate_color"],"result":end})
}

fn main() {
    let mut args = env::args().skip(1);
    let budget = args.next().unwrap().parse::<u64>().unwrap();
    let mut solver = MateSolver::new(4).unwrap();
    for spec in args {
        let (name, indices) = spec.split_once('=').unwrap();
        let (first, last) = indices.split_once('-').unwrap();
        let dir = Path::new("data/matches").join(name);
        let manifest = read(&dir.join("manifest.json"));
        assert_eq!(
            manifest["canonical_rules"],
            json!(["L1", "L2", "P0", "P3", "R1", "E1", "E3"])
        );
        for k in first.parse::<usize>().unwrap()..=last.parse::<usize>().unwrap() {
            let data = read(&dir.join(format!("pairs/{k:020}.json")));
            assert_eq!(k, data["pair_number"]);
            if data["category"].is_null() {
                continue;
            }
            let games = data["games"].as_array().unwrap();
            assert_eq!(games.len(), 2);
            for (j, g) in games.iter().enumerate() {
                let mut r = replay(
                    &mut solver,
                    data["opening"]["moves"].as_array().unwrap(),
                    g,
                    budget,
                );
                r["run"] = json!(name);
                r["pair"] = json!(k);
                r["game"] = json!(j + 1);
                println!("{r}");
            }
        }
    }
}
