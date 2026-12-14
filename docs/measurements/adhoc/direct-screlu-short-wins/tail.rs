//! Look for a win against every reply and for ways to avoid losing on the next move.
use minase_core::{Color, Game, GameResult, GameStatus, Move, Rules, notation::usi};
use serde_json::{Value, json};
use std::{env, fs::File, io::BufReader, path::Path};

fn read(path: &Path) -> Value {
    serde_json::from_reader(BufReader::new(File::open(path).unwrap())).unwrap()
}

fn color(side: Color) -> &'static str {
    match side {
        Color::Black => "black",
        Color::White => "white",
    }
}

fn won(status: GameStatus, side: Color) -> bool {
    matches!(status,GameStatus::Finished(GameResult::Win{winner,..}) if winner==side)
}

fn child(game: &Game, mv: Move, count: &mut u64) -> Game {
    *count += 1;
    let mut g = game.clone();
    g.play(mv).unwrap();
    g
}

fn win_next(game: &Game, side: Color, count: &mut u64) -> bool {
    assert_eq!(game.position().side_to_move(), side);
    assert_eq!(game.status(), GameStatus::Ongoing);
    game.legal_moves()
        .into_iter()
        .any(|m| won(child(game, m, count).status(), side))
}

// Our first move is already on the board. Every legal reply must lose by ply 3.
fn wins_after_reply(game: &Game, side: Color, count: &mut u64) -> bool {
    assert_eq!(game.status(), GameStatus::Ongoing);
    let replies = game.legal_moves();
    assert!(!replies.is_empty());
    for reply in replies {
        let g = child(game, reply, count);
        match g.status() {
            GameStatus::Ongoing if win_next(&g, side, count) => {}
            status if won(status, side) => {}
            _ => return false,
        }
    }
    true
}

// An alternative that escapes for one turn may still be losing later.
fn loses_by_reply(game: &Game, side: Color, count: &mut u64) -> bool {
    match game.status() {
        GameStatus::Ongoing => win_next(game, game.position().side_to_move(), count),
        GameStatus::Finished(GameResult::Win { winner, .. }) => winner != side,
        GameStatus::Finished(GameResult::Draw { .. }) => false,
    }
}

fn inspect(g: &Game, played: Move, final_turn: bool, hand: usize, count: &mut u64) -> Value {
    let side = g.position().side_to_move();
    let mut immediate = None;
    let mut short = None;
    let mut drawing = None;
    let mut delays = None;
    let mut chosen_wins = false;
    let mut chosen_loses = false;
    let legal = g.legal_moves();
    assert!(legal.contains(&played));
    let moves = legal.len();
    for m in legal {
        let next = child(g, m, count);
        let text = || usi::text_generated(g.position(), m);
        match next.status() {
            GameStatus::Finished(GameResult::Win { winner, reason }) if winner == side => {
                immediate.get_or_insert_with(|| json!([text(), format!("{reason:?}")]));
                chosen_wins |= m == played;
            }
            GameStatus::Finished(GameResult::Draw { reason }) => {
                drawing.get_or_insert_with(|| json!([text(), format!("{reason:?}")]));
            }
            GameStatus::Ongoing
                if (m == played || short.is_none()) && wins_after_reply(&next, side, count) =>
            {
                short.get_or_insert_with(text);
                chosen_wins |= m == played;
            }
            _ => {}
        }
        if final_turn {
            if m == played {
                chosen_loses = loses_by_reply(&next, side, count);
            } else if delays.is_none() && !loses_by_reply(&next, side, count) {
                delays = Some(text());
            }
        }
    }
    json!({"hand":hand,"side":color(side),"legal":moves,"win":immediate,"three":short,
           "draw":drawing,"final":final_turn,"escape":delays,"chosen_forces_win":chosen_wins,
           "chosen_loses_by_reply":chosen_loses})
}

fn replay(opening: &[Value], game: &Value, tail: usize) -> Value {
    let mut g = Game::new(Rules::LISHOGI);
    for t in opening {
        let mv = usi::parse(g.position(), t.as_str().unwrap()).unwrap();
        assert_eq!(g.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let turns = game["turns"].as_array().unwrap();
    let failure = &game["termination"];
    assert!(matches!(
        failure["kind"].as_str().unwrap(),
        "adjudicated_win" | "adjudicated_draw"
    ));
    let mut inspected = Vec::new();
    let mut count = 0u64;
    for (j, t) in turns.iter().enumerate() {
        assert_eq!(t["side"], color(g.position().side_to_move()));
        let m = usi::parse(g.position(), t["response"]["usi"].as_str().unwrap()).unwrap();
        if j + tail >= turns.len() && t["side"] != failure["winner"] {
            let final_turn = j + 2 >= turns.len();
            let result = inspect(&g, m, final_turn, j + 1, &mut count);
            if final_turn && !failure["winner"].is_null() {
                assert_eq!(result["chosen_loses_by_reply"], true);
            }
            inspected.push(result);
        }
        let status = g.play(m).unwrap();
        assert_eq!(status == GameStatus::Ongoing, j + 1 < turns.len());
        match status {
            GameStatus::Finished(GameResult::Win { winner, reason }) => {
                assert_eq!(failure["winner"], color(winner));
                assert_eq!(failure["reason"], format!("{reason:?}"));
            }
            GameStatus::Finished(GameResult::Draw { reason }) => {
                assert_eq!(failure["kind"], "adjudicated_draw");
                assert_eq!(failure["reason"], format!("{reason:?}"));
            }
            GameStatus::Ongoing => {}
        }
    }
    json!({"examined":inspected,"branches":count,"moves":turns.len(),"result":failure,
           "candidate":game["candidate_color"]})
}

fn main() {
    let mut args = env::args().skip(1);
    let tail: usize = args.next().unwrap().parse().unwrap();
    assert!(tail >= 2);
    for spec in args {
        let (name, n) = spec.split_once('=').unwrap();
        let dir = Path::new("data/matches").join(name);
        let manifest = read(&dir.join("manifest.json"));
        assert_eq!(
            manifest["canonical_rules"],
            json!(["L1", "L2", "P0", "P3", "R1", "E1", "E3"])
        );
        for pair in 1..=n.parse::<usize>().unwrap() {
            let p = read(&dir.join(format!("pairs/{pair:020}.json")));
            assert_eq!(p["pair_number"], pair);
            if p["category"].is_null() {
                continue;
            }
            let games = p["games"].as_array().unwrap();
            assert_eq!(games.len(), 2);
            for (j, g) in games.iter().enumerate() {
                let mut r = replay(p["opening"]["moves"].as_array().unwrap(), g, tail);
                r["run"] = json!(name);
                r["pair"] = json!(pair);
                r["game"] = json!(j + 1);
                println!("{r}");
            }
        }
    }
}
