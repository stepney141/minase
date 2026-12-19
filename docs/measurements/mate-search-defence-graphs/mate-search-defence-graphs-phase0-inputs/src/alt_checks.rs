use std::fs::File;
use std::io::{BufWriter, Write};
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use minase::search::mate::{MAX_PLY, MateGoal, MateShortest, MateSolver, MateStatus, ZeroClock};
use minase_core::notation::usi;
use minase_core::{Color, Game, GameResult, GameStatus, Move, Rules};

use crate::{Result, alternative_checks, parse_start_position, play_line_move};

#[derive(Clone, Copy)]
enum Finding {
    Mate(u32),
    NoMate,
    Unresolved,
    Unstarted,
}

struct Search {
    solver: Option<MateSolver>,
    hash_mib: usize,
    remaining: u64,
    stop: AtomicBool,
}

impl Search {
    fn alternative(&mut self, game: &mut Game, mv: Move, attacker: Color) -> Result<Finding> {
        if self.remaining == 0 {
            return Ok(Finding::Unstarted);
        }
        let (status, undo) = game.play_with_undo(mv)?;
        let finding = match status {
            GameStatus::Finished(result) => terminal(result, attacker, 1),
            GameStatus::Ongoing => self.replies(game, attacker)?,
        };
        game.unplay(undo);
        Ok(finding)
    }

    fn replies(&mut self, game: &mut Game, attacker: Color) -> Result<Finding> {
        // The public solver takes the side to move as the attacker. Split the AND node over
        // every legal defensive reply and pass the original game history into each query.
        let mut longest = 0;
        let mut unresolved = false;
        for reply in game.legal_moves() {
            let (status, undo) = game.play_with_undo(reply)?;
            let finding = match status {
                GameStatus::Finished(result) => terminal(result, attacker, 2),
                GameStatus::Ongoing if self.remaining == 0 => Finding::Unresolved,
                GameStatus::Ongoing => self.shortest(game)?,
            };
            game.unplay(undo);
            match finding {
                Finding::Mate(plies) => longest = longest.max(plies),
                Finding::NoMate => return Ok(Finding::NoMate),
                Finding::Unresolved => unresolved = true,
                Finding::Unstarted => unreachable!("the branch already started"),
            }
        }
        if unresolved {
            Ok(Finding::Unresolved)
        } else {
            Ok(Finding::Mate(longest))
        }
    }

    fn shortest(&mut self, game: &Game) -> Result<Finding> {
        let solver = match &mut self.solver {
            Some(solver) => solver,
            empty => empty.insert(MateSolver::new(self.hash_mib)?),
        };
        // max_ply is the solver's depth guard, not a public bounded-disproof query.
        let answer = solver.solve(
            game,
            MateGoal::Shortest,
            self.remaining,
            NonZeroU32::new(MAX_PLY).expect("positive solver limit"),
            &self.stop,
            &ZeroClock,
        )?;
        self.remaining = self
            .remaining
            .checked_sub(answer.stats().visits())
            .ok_or("solver exceeded the visit budget")?;
        Ok(match (answer.verified_status(), answer.shortest()) {
            (MateStatus::Mate, MateShortest::Exact(plies)) => Finding::Mate(2 + plies),
            (MateStatus::NoMate, _) => Finding::NoMate,
            _ => Finding::Unresolved,
        })
    }
}

fn terminal(result: GameResult, attacker: Color, plies: u32) -> Finding {
    if matches!(result, GameResult::Win { winner, .. } if winner == attacker) {
        Finding::Mate(plies)
    } else {
        Finding::NoMate
    }
}

pub fn run(sfen: &str, line: &str, budget: u64, hash_mib: usize, output: &Path) -> Result<()> {
    let mut game = Game::from_position(Rules::JCSA, parse_start_position(sfen)?);
    let attacker = game.position().side_to_move();
    let words = line.split_whitespace();
    let upper = u32::try_from(words.clone().count())?;
    if !(1..=MAX_PLY).contains(&upper) {
        return Err(format!("expected 1 to {MAX_PLY} plies, got {upper}").into());
    }
    let mut replays = Vec::with_capacity(upper as usize);
    for word in words {
        let mv = usi::parse(game.position(), word)
            .map_err(|e| format!("ply {} ({word}): {e}", game.ply_count() + 1))?;
        let undo = play_line_move(&mut game, mv, attacker, upper)?;
        replays.push((mv, undo));
    }

    let mut search = Search {
        solver: None,
        hash_mib,
        remaining: budget,
        stop: AtomicBool::new(false),
    };
    let mut csv = BufWriter::new(File::create(output)?);
    writeln!(csv, "ply,move_usi,finding,mate_plies,visits")?;
    let [
        mut within,
        mut beyond,
        mut no_mate,
        mut unresolved,
        mut unstarted,
    ] = [0; 5];
    for (main_move, undo) in replays.into_iter().rev() {
        let ply = game.ply_count();
        game.unplay(undo);
        if ply == upper || game.position().side_to_move() != attacker {
            continue;
        }
        for mv in alternative_checks(&game, main_move) {
            let usi = usi::text_generated(game.position(), mv);
            let before = search.remaining;
            let finding = search
                .alternative(&mut game, mv, attacker)
                .map_err(|e| format!("ply {ply}, alternate {usi}: {e}"))?;
            let visits = before - search.remaining;
            // mate_plies starts at ply (the alternate check), so the deadline is inclusive.
            let (label, count) = match finding {
                Finding::Mate(n) if n > upper - (ply - 1) => ("beyond_upper", &mut beyond),
                Finding::Mate(_) => ("within_upper", &mut within),
                Finding::NoMate => ("no_mate", &mut no_mate),
                Finding::Unresolved => ("unresolved", &mut unresolved),
                Finding::Unstarted => ("unstarted", &mut unstarted),
            };
            *count += 1;
            if let Finding::Mate(plies) = finding {
                writeln!(csv, "{ply},{usi},{label},{plies},{visits}")?;
            } else {
                writeln!(csv, "{ply},{usi},{label},,{visits}")?;
            }
        }
    }
    csv.flush()?;
    println!(
        "upper={upper} within_upper={within} beyond_upper={beyond} no_mate={no_mate} unresolved={unresolved} unstarted={unstarted} visits={}/{}",
        budget - search.remaining,
        budget
    );
    Ok(())
}
