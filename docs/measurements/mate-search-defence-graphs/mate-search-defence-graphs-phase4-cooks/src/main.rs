use std::collections::HashSet;
use std::env;
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::mem::size_of;
use std::time::Instant;

use minase::search::mate::MateCookScope;
use minase_core::notation::{sfen::parse_extended_sfen, usi};
use minase_core::{Color, Game, GameUndo, Move, Rules};

#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn cook_turn(ply: usize, len: usize, attacker_to_move: bool, scope: MateCookScope) -> bool {
    attacker_to_move
        && (ply + 1 != len || len == 1 || scope.extra_plies != 0 || scope.count_final_move)
}

fn clone_turns(root: &Game, moves: &[Move], attacker: Color, scope: MateCookScope) {
    let mut game = root.clone();
    let mut turns = Vec::new();
    for (ply, &mv) in moves.iter().enumerate() {
        if cook_turn(
            ply,
            moves.len(),
            game.position().side_to_move() == attacker,
            scope,
        ) {
            turns.push((ply, game.clone(), mv));
        }
        game.play(mv).expect("the line was already validated");
    }
    for (ply, turn, mv) in turns.into_iter().rev() {
        black_box((ply, &turn, mv));
    }
    black_box(&game);
}

fn rewind_turns(root: &Game, moves: &[Move], attacker: Color, scope: MateCookScope) {
    let mut game = root.clone();
    let mut undos = Vec::with_capacity(moves.len());
    for &mv in moves {
        let (_, undo) = game
            .play_with_undo(mv)
            .expect("the line was already validated");
        undos.push(undo);
    }
    for ((ply, &mv), undo) in moves.iter().enumerate().zip(undos).rev() {
        game.unplay(undo);
        if cook_turn(
            ply,
            moves.len(),
            game.position().side_to_move() == attacker,
            scope,
        ) {
            black_box((ply, &game, mv));
        }
    }
    black_box(&game);
}

fn history_bytes(keys: &[u64], scope: MateCookScope) -> (usize, usize) {
    let plies = keys.len() - 1;
    let mut distinct = HashSet::new();
    let mut snapshots = 0;
    let mut live = 0;
    for (ply, &key) in keys.iter().enumerate() {
        distinct.insert(key);
        // Initialized payload only: one u64 per ply (including the root), and one
        // R1 map entry per distinct key (u64, occurrence count, first ply, padding).
        // Excludes spare capacity, HashMap metadata, Game fields and allocator overhead.
        live = (ply + 1) * size_of::<u64>()
            + distinct.len() * (size_of::<u64>() + size_of::<(u8, u32)>());
        if ply < plies && cook_turn(ply, plies, ply % 2 == 0, scope) {
            snapshots += live;
        }
    }
    (live + snapshots, live + plies * size_of::<GameUndo>())
}

fn vm_hwm_kib() -> Result<usize, Box<dyn Error>> {
    let status = fs::read_to_string("/proc/self/status")?;
    let value = status
        .lines()
        .find_map(|line| line.strip_prefix("VmHWM:"))
        .ok_or("no VmHWM in /proc/self/status")?;
    Ok(value
        .trim()
        .strip_suffix(" kB")
        .ok_or("invalid VmHWM unit")?
        .trim()
        .parse()?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let [mode, sfen, line, length]: [String; 4] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "usage: mate-cook-turns-bench clone|rewind SFEN 'USI_MOVE ...' LENGTH")?;
    let method = match mode.as_str() {
        "clone" => clone_turns,
        "rewind" => rewind_turns,
        _ => return Err("method must be clone or rewind".into()),
    };
    let length: usize = length.parse()?;
    let mut tokens = line.split_whitespace();
    if length == 0 || length > tokens.clone().count() {
        return Err("length must be positive and no longer than the input line".into());
    }

    let rules = Rules::JCSA;
    let position = parse_extended_sfen(&sfen, rules.moves)?.restore_position()?;
    let root = Game::from_position(rules, position);
    let attacker = root.position().side_to_move();
    let scope = MateCookScope::default();
    let (moves, bytes) = {
        let mut game = root.clone();
        let mut moves = Vec::with_capacity(length);
        for text in tokens.by_ref().take(length) {
            let mv = usi::parse(game.position(), text)?;
            game.play(mv)?;
            moves.push(mv);
        }
        let (clones, rewind) = history_bytes(game.repetition_key_history(), scope);
        (moves, if mode == "clone" { clones } else { rewind })
    };
    let start = Instant::now();
    method(&root, &moves, attacker, scope);
    let elapsed = start.elapsed().as_nanos();
    println!("{mode},{length},{elapsed},{bytes},{}", vm_hwm_kib()?);
    Ok(())
}
