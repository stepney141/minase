//! Verify the mate on turn 546 and a defense against every checking attack on turn 548.
use minase::search::mate::{
    MAX_PLY, MateGoal, MateMainLine, MateShortest, MateSolver, MateStatus, ZeroClock,
};
use minase_core::{
    Color, Game, GameResult, GameStatus, MoveGenerator, Rules, WinReason, notation::usi,
};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    num::NonZeroU32,
    path::PathBuf,
    sync::atomic::AtomicBool,
};

// Each entry specifies a legal reply and the name of the next table, or "leaf".
type Replies = BTreeMap<String, BTreeMap<String, [String; 2]>>;

fn defend(
    game: &Game,
    label: &str,
    replies: &Replies,
    path: &mut Vec<String>,
    solver: &mut MateSolver,
) {
    assert_eq!(game.position().side_to_move(), Color::White);
    let generator = MoveGenerator::new(game.rules().moves);
    let table = &replies[label];
    let mut seen = BTreeSet::new();
    let depth = path.len();
    for mv in game.legal_moves() {
        let mut child = game.clone();
        child.play(mv).unwrap();
        // Match the attack set of search/mate/reference.rs.
        let capture = matches!(
            child.result(),
            Some(GameResult::Win {
                winner: Color::White,
                reason: WinReason::RoyalCapture
            })
        );
        if !(capture || child.position().is_in_check(&generator)) {
            continue;
        }
        let attack = usi::text_generated(game.position(), mv);
        assert!(seen.insert(attack.clone()));
        let [reply, next] = &table[&attack];
        path.push(attack);
        if child.result().is_none() {
            let mv = usi::parse(child.position(), reply).unwrap();
            child.play(mv).unwrap();
            path.push(reply.clone());
        }
        if let Some(end) = child.result() {
            assert_eq!(
                end,
                GameResult::Win {
                    winner: Color::Black,
                    reason: WinReason::Repetition
                }
            );
            println!("{}", json!({"path":path, "result":"repetition"}));
        } else if next == "leaf" {
            let limit = NonZeroU32::new(MAX_PLY - path.len() as u32).unwrap();
            let answer = solver
                .solve(
                    &child,
                    MateGoal::Any,
                    8_388_608,
                    limit,
                    &AtomicBool::new(false),
                    &ZeroClock,
                )
                .unwrap();
            assert_eq!(answer.verified_status(), MateStatus::NoMate, "{path:?}");
            println!(
                "{}",
                json!({"path":path,"result":"nomate","visits":answer.stats().visits()})
            );
        } else {
            assert!(path.len() < MAX_PLY as usize);
            defend(&child, next, replies, path, solver);
        }
        path.truncate(depth);
    }
    assert_eq!(table.keys().cloned().collect::<BTreeSet<_>>(), seen);
}

fn main() {
    let dir = PathBuf::from(env::args_os().nth(1).unwrap());
    let replies: Replies =
        serde_json::from_slice(&fs::read(dir.join("replies.json")).unwrap()).unwrap();
    let moves = fs::read_to_string(dir.join("moves.usi")).unwrap();
    let history: Vec<_> = moves.split_ascii_whitespace().collect();
    assert_eq!(history.len(), 12 + 547);
    assert_eq!(history[12 + 545..], ["8e6g", "8i8j"]);
    let mut game = Game::new(Rules::LISHOGI);
    for (ply, text) in history.iter().enumerate() {
        if ply == 12 + 545 {
            let result = MateSolver::new(256)
                .unwrap()
                .solve(
                    &game,
                    MateGoal::Shortest,
                    33_554_432,
                    NonZeroU32::new(MAX_PLY).unwrap(),
                    &AtomicBool::new(false),
                    &ZeroClock,
                )
                .unwrap();
            assert_eq!(result.verified_status(), MateStatus::Mate);
            assert_eq!(result.shortest(), MateShortest::Exact(27));
            assert_eq!(result.main_line(), MateMainLine::Restored);
            let mut node = game.clone();
            let mut line = Vec::new();
            for &mv in result.moves() {
                line.push(usi::text_generated(node.position(), mv));
                node.play(mv).unwrap();
            }
            println!(
                "{}",
                json!({"line":line,"result":"mate","visits":result.stats().visits()})
            );
        }
        let mv = usi::parse(game.position(), text).unwrap();
        assert_eq!(game.play(mv).unwrap(), GameStatus::Ongoing);
    }
    assert_eq!(game.legal_moves().len(), 96);
    let mut solver = MateSolver::new(4).unwrap();
    defend(&game, "548", &replies, &mut vec![], &mut solver);
}
