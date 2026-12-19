mod alt_checks;
mod matenro;

use std::error::Error;
use std::num::{NonZeroU64, NonZeroUsize};
use std::path::Path;

use minase_core::game::GameUndo;
use minase_core::movegen::CheckContext;
use minase_core::notation::sfen::parse_extended_sfen;
use minase_core::{
    Color, Game, GameResult, GameStatus, Move, MoveGenerator, Position, Rules, WinReason,
    parse_sfen,
};

const USAGE: &str = "\
Usage:\n\
  mate-search-defence-graphs-phase0-inputs inputs AUDIT_DIR UNRESOLVED_CSV\n\
  mate-search-defence-graphs-phase0-inputs compare-lines AUDIT_DIR MATENRO_JSON FINAL_COND_MS_JSON\n\
  mate-search-defence-graphs-phase0-inputs alt-checks SFEN 'USI_MOVES' VISIT_BUDGET HASH_MIB OUTPUT_CSV\n\
alt-checks requires a verified winning line under JCSA. The CSV mate_plies field counts\n\
the alternative check itself; unresolved and unstarted alternatives have no mate_plies.";

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;

fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command] if command == "--help" => println!("{USAGE}"),
        [command, audit, output] if command == "inputs" => {
            matenro::inputs(Path::new(audit), Path::new(output))?;
        }
        [command, audit, root, record] if command == "compare-lines" => {
            matenro::compare_lines(Path::new(audit), Path::new(root), Path::new(record))?;
        }
        [command, sfen, moves, budget, hash, output] if command == "alt-checks" => {
            let budget = budget
                .parse::<NonZeroU64>()
                .map_err(|e| format!("VISIT_BUDGET: {e}"))?;
            let hash = hash
                .parse::<NonZeroUsize>()
                .map_err(|e| format!("HASH_MIB: {e}"))?;
            alt_checks::run(sfen, moves, budget.get(), hash.get(), Path::new(output))?;
        }
        _ => return Err(USAGE.into()),
    }
    Ok(())
}

fn parse_start_position(sfen: &str) -> Result<Position> {
    match sfen.split_whitespace().count() {
        2 => Ok(parse_sfen(sfen)?),
        4 | 5 => Ok(parse_extended_sfen(sfen, Rules::JCSA.moves)?.restore_position()?),
        count => Err(format!("expected 2, 4 or 5 SFEN fields, got {count}").into()),
    }
}

fn is_check(
    position: &Position,
    generator: &MoveGenerator,
    context: &mut CheckContext,
    mv: Move,
) -> bool {
    let royals = position.royal_pieces(position.side_to_move().opposite());
    let captured = position.captured_squares(mv);
    // Match the predicate used by the mate verifier and check_cooks, including royal capture.
    (!royals.is_empty()
        && royals
            .into_iter()
            .all(|royal| captured.contains(&Some(royal))))
        || context.gives_check(position, generator, mv)
}

fn alternative_checks(game: &Game, main_move: Move) -> Vec<Move> {
    let position = game.position();
    let generator = MoveGenerator::new(game.rules().moves);
    let mut context = CheckContext::default();
    let mut moves = game.legal_moves();
    moves.retain(|&mv| mv != main_move && is_check(position, &generator, &mut context, mv));
    moves
}

fn play_line_move(game: &mut Game, mv: Move, attacker: Color, upper: u32) -> Result<GameUndo> {
    let ply = game.ply_count() + 1;
    let attacking = game.position().side_to_move() == attacker;
    let (status, undo) = game
        .play_with_undo(mv)
        .map_err(|e| format!("ply {ply}: {e}"))?;
    if attacking
        && !matches!(
            status,
            GameStatus::Finished(GameResult::Win {
                reason: WinReason::RoyalCapture,
                ..
            })
        )
        && !game
            .position()
            .is_in_check(&MoveGenerator::new(game.rules().moves))
    {
        return Err(format!("ply {ply}: line's attacking move is not a check: {mv:?}").into());
    }
    match status {
        GameStatus::Ongoing if ply < upper => Ok(undo),
        GameStatus::Finished(GameResult::Win { winner, .. })
            if ply == upper && winner == attacker =>
        {
            Ok(undo)
        }
        _ => Err(format!("ply {ply} of {upper}: unexpected line status {status:?}").into()),
    }
}
