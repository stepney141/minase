//! Repeat the same proof search with different transposition table sizes.
use minase::search::mate::{MAX_PLY, MateGoal, MateSolver, ZeroClock};
use minase_core::{Game, GameStatus, Rules, notation::usi};
use serde_json::json;
use std::{env, fs, num::NonZeroU32, sync::atomic::AtomicBool};

fn main() {
    let mut args = env::args().skip(1);
    let moves = fs::read_to_string(args.next().unwrap()).unwrap();
    assert_eq!(moves.split_ascii_whitespace().count(), 559);
    let tail = "11k10l 8j9i 10l12l 9i8j 12l10l 8j9i 10l12l 9i8j 12l10l 8j9i 6g11g 9i9h";
    let mut game = Game::new(Rules::LISHOGI);
    for text in moves
        .split_ascii_whitespace()
        .chain(tail.split_ascii_whitespace())
    {
        let mv = usi::parse(game.position(), text).unwrap();
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
    }
    let limit = NonZeroU32::new(MAX_PLY - tail.split_ascii_whitespace().count() as u32).unwrap();
    for size in args {
        let mb = size.parse::<usize>().unwrap();
        let answer = MateSolver::new(mb)
            .unwrap()
            .solve(
                &game,
                MateGoal::Any,
                8_388_608,
                limit,
                &AtomicBool::new(false),
                &ZeroClock,
            )
            .unwrap();
        let s = answer.stats();
        println!(
            "{}",
            json!({
                "mb":mb, "core":format!("{:?}",answer.core_status()),
                "result":format!("{:?}",answer.verified_status()),
                "verification":format!("{:?}",answer.verification_status()),
                "reason":format!("{:?}",answer.reason()), "visits":s.visits(),
                "expanded":s.expanded_nodes(), "research":s.research_nodes(),
                "verify":s.verifier_positions(), "failed":s.store_failures(),
                "conflicts":s.contradictions()
            })
        );
    }
}
