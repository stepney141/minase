use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::num::NonZeroU32;
use std::path::Path;

use minase_core::notation::usi;
use minase_core::{
    Color, Game, Move, MoveGenerator, PieceCode, PieceKind, Position, PositionBuilder, Rules,
    Square, to_sfen,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::{Result, alternative_checks, parse_start_position, play_line_move};

const UPPER: u32 = 3257;
const LOWER_DEADLINE: u32 = UPPER - 1;
const ID: &str = "matenro";

fn checked_input(dir: &Path, manifest: &str, name: &str) -> Result<String> {
    let mut entries = manifest.lines().filter_map(|line| {
        let (digest, file) = line.split_once(' ')?;
        (file.trim_start_matches([' ', '*']) == name).then_some(digest)
    });
    let expected = entries
        .next()
        .ok_or_else(|| format!("SHA256SUMS: missing {name}"))?;
    if entries.next().is_some() {
        return Err(format!("SHA256SUMS: duplicate {name}").into());
    }
    let bytes = fs::read(dir.join(name))?;
    let actual = format!("{:x}", Sha256::digest(&bytes));
    if actual != expected {
        return Err(format!("{name}: SHA-256 mismatch: expected {expected}, got {actual}").into());
    }
    println!("SHA-256 OK {name} {actual}");
    Ok(String::from_utf8(bytes)?)
}

fn audit_square(index: u8) -> Square {
    Square::new(11 - index / 12, 11 - index % 12).expect("board index below 144")
}

fn audit_index(square: Square) -> u8 {
    (11 - square.file()) * 12 + 11 - square.rank()
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct MoveCode([u8; 4]);

impl MoveCode {
    fn parse(text: &str) -> Result<Self> {
        let mut fields = text.split(',');
        let mut code = [0; 4];
        for value in &mut code {
            *value = fields.next().ok_or("missing audit move field")?.parse()?;
        }
        let [from, to, mid, promotion] = code;
        if fields.next().is_some() || from >= 144 || to >= 144 || mid > 144 || promotion > 1 {
            return Err(format!("invalid audit move: {text:?}").into());
        }
        Ok(Self(code))
    }
}

impl From<Move> for MoveCode {
    fn from(mv: Move) -> Self {
        Self([
            audit_index(mv.from),
            audit_index(mv.to),
            mv.mid.map_or(144, audit_index),
            u8::from(mv.promote),
        ])
    }
}

impl fmt::Display for MoveCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [from, to, mid, promotion] = self.0;
        write!(f, "{from},{to},{mid},{promotion}")
    }
}

fn puzzle(input: &str) -> Result<(Position, Vec<Move>)> {
    let mut tokens = input.split_whitespace();
    let mut board = PositionBuilder::new(Color::Black);
    for index in 0..144 {
        let token = tokens.next().ok_or("incomplete puzzle.txt diagram")?;
        let (side, label) = match token.strip_prefix('_') {
            Some(label) => (Color::White, label),
            None => (Color::Black, token),
        };
        use PieceKind::*;
        let kind = match label {
            "aki" => continue,
            "gyoku" => King,
            "shishi" => Lion,
            "hon_ou" => FreeKing,
            "zou" => DrunkElephant,
            "zou2" | "chuunin" => GoBetween,
            "kin" | "kimbisha2" => GoldGeneral,
            "gin" | "tate2" => SilverGeneral,
            "dou" => CopperGeneral,
            "hyou" | "choro2" => FerociousLeopard,
            "hakku2" => Lance,
            "kirin" => Kirin,
            "houou" | "hon_ou2" => Phoenix,
            "tora" | "shika2" => BlindTiger,
            "kaku" | "mma2" => Bishop,
            "kujira2" => ReverseChariot,
            "mma" | "taka2" => DragonHorse,
            "hisha" | "ryuu2" => Rook,
            "tate" | "ushi2" => VerticalMover,
            "yoko" | "ino2" => SideMover,
            "hyoko" | "tokin2" => Pawn,
            _ => {
                return Err(
                    format!("unknown puzzle.txt piece at square {index}: {token:?}").into(),
                );
            }
        };
        let piece =
            PieceCode::new(side, kind).ok_or_else(|| format!("invalid piece: {token:?}"))?;
        let piece = if label.ends_with('2') {
            piece
                .promote()
                .ok_or_else(|| format!("piece cannot promote: {token:?}"))?
        } else {
            piece
        };
        board.put(audit_square(index), piece)?;
    }
    let declared = tokens
        .next()
        .ok_or("missing puzzle.txt line length")?
        .parse::<u32>()?;
    let line = tokens.map(puzzle_move).collect::<Result<Vec<_>>>()?;
    if declared != UPPER || line.len() != UPPER as usize {
        return Err(format!(
            "puzzle.txt: expected {UPPER} plies, declared {declared}, read {}",
            line.len()
        )
        .into());
    }
    Ok((board.finish()?, line))
}

fn puzzle_move(token: &str) -> Result<Move> {
    let (coords, promote) = match token.strip_suffix('+') {
        Some(coords) => (coords, true),
        None => (token, false),
    };
    if coords.len() != 8 || !coords.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid puzzle.txt move: {token:?}").into());
    }
    let square = |text: &str| -> Result<Square> {
        let file = text[..2].parse::<u8>()?;
        let rank = text[2..].parse::<u8>()?;
        if !(1..=12).contains(&file) || !(1..=12).contains(&rank) {
            return Err(format!("invalid puzzle.txt square in {token:?}").into());
        }
        Ok(audit_square(12 * (file - 1) + rank - 1))
    };
    Ok(Move {
        from: square(&coords[..4])?,
        to: square(&coords[4..])?,
        mid: None,
        promote,
    })
}

type Branch = (u32, MoveCode);

fn lower_bounds(text: &str) -> Result<BTreeMap<Branch, Option<NonZeroU32>>> {
    let mut lines = text.lines();
    if lines.next() != Some("ply,move,excluded_including_first,states,defenses") {
        return Err("unexpected lower.csv header".into());
    }
    let mut bounds = BTreeMap::new();
    for (idx, row) in lines.enumerate() {
        let parse_row = || -> Result<_> {
            let (ply, rest) = row.split_once(",\"").ok_or("missing quoted move")?;
            let (code, rest) = rest.split_once("\",").ok_or("missing end of quoted move")?;
            let (excluded, _) = rest.split_once(',').ok_or("missing excluded ply count")?;
            let ply = ply.parse::<u32>()?;
            if !(1..=UPPER).contains(&ply) || ply % 2 == 0 {
                return Err(format!("not an attacking ply: {ply}").into());
            }
            let excluded = if excluded == "inf" {
                None
            } else {
                Some(excluded.parse()?)
            };
            Ok(((ply, MoveCode::parse(code)?), excluded))
        };
        let (branch, excluded) =
            parse_row().map_err(|e| format!("lower.csv line {}: {e}", idx + 2))?;
        if bounds.insert(branch, excluded).is_some() {
            return Err(format!("lower.csv: duplicate ply {} move {}", branch.0, branch.1).into());
        }
    }
    Ok(bounds)
}

pub fn inputs(audit: &Path, output: &Path) -> Result<()> {
    let manifest = fs::read_to_string(audit.join("SHA256SUMS"))?;
    let puzzle_text = checked_input(audit, &manifest, "puzzle.txt")?;
    let lower_text = checked_input(audit, &manifest, "lower.csv")?;
    let (position, line) = puzzle(&puzzle_text)?;
    let bounds = lower_bounds(&lower_text)?;
    let mut game = Game::from_position(Rules::JCSA, position);
    let mut generated = BTreeSet::new();
    let mut unresolved = Vec::new();
    let mut final_checks = 0;
    for main_move in line {
        let ply = game.ply_count() + 1;
        if game.position().side_to_move() == Color::Black {
            for mv in alternative_checks(&game, main_move) {
                let code = MoveCode::from(mv);
                generated.insert((ply, code));
                if ply == UPPER {
                    final_checks += 1;
                } else {
                    let required = LOWER_DEADLINE - (ply - 1);
                    if let Some(Some(d)) = bounds.get(&(ply, code))
                        && d.get() < required
                    {
                        unresolved.push((
                            ply,
                            code,
                            usi::text_generated(game.position(), mv),
                            d,
                            required,
                        ));
                    }
                }
            }
        }
        play_line_move(&mut game, main_move, Color::Black, UPPER)?;
    }
    let mut generated_only = 0;
    let mut audit_only = 0;
    for &(ply, code) in &generated {
        if !bounds.contains_key(&(ply, code)) {
            println!("replay_only ply={ply} code={code}");
            generated_only += 1;
        }
    }
    for &(ply, code) in bounds.keys() {
        if !generated.contains(&(ply, code)) {
            println!("lower_csv_only ply={ply} code={code}");
            audit_only += 1;
        }
    }
    let total = generated.len();
    let before_final = total - final_checks;
    let unresolved_count = bounds
        .iter()
        .filter(|((ply, _), d)| d.is_some_and(|d| d.get() < LOWER_DEADLINE - (*ply - 1)))
        .count();
    println!(
        "checks={total} (expected 4688) final={final_checks} (expected 10) before_final={before_final} (expected 4678) lower_rows={} replay_only={generated_only} lower_csv_only={audit_only} unresolved={unresolved_count} (expected 94)",
        bounds.len()
    );
    if (total, final_checks, before_final, unresolved_count) != (4688, 10, 4678, 94)
        || generated_only != 0
        || audit_only != 0
    {
        return Err("Matenro audit input mismatch; no unresolved CSV was written".into());
    }
    unresolved.sort_unstable_by_key(|row| (row.0, row.1));
    let mut csv = BufWriter::new(File::create(output)?);
    writeln!(
        csv,
        "ply,move_usi,move,excluded_including_first,required_including_first"
    )?;
    for (ply, code, usi, excluded, required) in unresolved {
        writeln!(csv, "{ply},{usi},\"{code}\",{excluded},{required}")?;
    }
    csv.flush()?;
    Ok(())
}

#[derive(Deserialize)]
struct Root {
    id: String,
    sfen: String,
}

#[derive(Deserialize)]
struct Measurement {
    cond: String,
    records: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    id: String,
    rules: String,
    moves: Vec<String>,
    replay_verified: bool,
    shortest: Shortest,
}

#[derive(Deserialize)]
struct Shortest {
    plies: u32,
}

pub fn compare_lines(audit: &Path, root: &Path, record: &Path) -> Result<()> {
    let manifest = fs::read_to_string(audit.join("SHA256SUMS"))?;
    let (position, intended_line) = puzzle(&checked_input(audit, &manifest, "puzzle.txt")?)?;
    let root: Root = serde_json::from_slice(&fs::read(root)?)?;
    let measurement: Measurement = serde_json::from_slice(&fs::read(record)?)?;
    let [record] = measurement.records.as_slice() else {
        return Err("expected one condition MS record".into());
    };
    if measurement.cond != "cond-ms"
        || root.id != "tumechu16"
        || record.id != ID
        || record.rules != "JCSA"
        || !record.replay_verified
        || record.shortest.plies != UPPER
        || record.moves.len() != UPPER as usize
    {
        return Err(
            "expected a replay-verified 3257-ply condition MS Matenro record under JCSA".into(),
        );
    }
    let mut intended = Game::from_position(Rules::JCSA, position);
    let mut previous = Game::from_position(Rules::JCSA, parse_start_position(&root.sfen)?);
    let mut same_moves_so_far = true;
    let (mut move_diffs, mut position_diffs, mut state_diffs) = (0, 0, 0);
    let (mut intended_total, mut previous_total, mut raw_common, mut same_input) = (0, 0, 0, 0);
    for (mv, word) in intended_line.into_iter().zip(&record.moves) {
        let ply = intended.ply_count() + 1;
        let old_mv = usi::parse(previous.position(), word)
            .map_err(|e| format!("condition MS, ply {ply} ({word}): {e}"))?;
        let same_state =
            compare_states(&intended, &previous, &mut position_diffs, &mut state_diffs);
        if ply < UPPER && intended.position().side_to_move() == Color::Black {
            let a = check_set(&intended, mv);
            let b = check_set(&previous, old_mv);
            intended_total += a.len();
            previous_total += b.len();
            for (code, &check) in &a {
                match b.get(code) {
                    Some(_) if same_state && same_moves_so_far => {
                        raw_common += 1;
                        same_input += 1;
                    }
                    Some(&other_check) => {
                        raw_common += 1;
                        let usi = usi::text_generated(intended.position(), check);
                        let other_usi = usi::text_generated(previous.position(), other_check);
                        println!(
                            "different_input ply={ply} code={code} intended={usi} previous={other_usi}"
                        );
                    }
                    None => {
                        let usi = usi::text_generated(intended.position(), check);
                        println!("intended_only ply={ply} code={code} move={usi}");
                    }
                }
            }
            for (code, &check) in &b {
                if !a.contains_key(code) {
                    let usi = usi::text_generated(previous.position(), check);
                    println!("previous_only ply={ply} code={code} move={usi}");
                }
            }
        }
        if mv != old_mv {
            same_moves_so_far = false;
            move_diffs += 1;
            let intended_move = usi::text(
                intended.position(),
                mv,
                &MoveGenerator::new(Rules::JCSA.moves),
            )?;
            println!("move_diff ply={ply} intended={intended_move} previous={word}");
        }
        play_line_move(&mut intended, mv, Color::Black, UPPER)?;
        play_line_move(&mut previous, old_mv, Color::Black, UPPER)?;
    }
    compare_states(&intended, &previous, &mut position_diffs, &mut state_diffs);
    println!(
        "line_plies={UPPER} move_diffs={move_diffs} position_diffs={position_diffs} referee_state_diffs={state_diffs}"
    );
    println!(
        "before_final intended={intended_total} previous={previous_total} raw_common={raw_common} raw_intended_only={} raw_previous_only={} same_input={same_input} different_input={} distinct_inputs={}",
        intended_total - raw_common,
        previous_total - raw_common,
        raw_common - same_input,
        intended_total + previous_total - same_input
    );
    Ok(())
}

fn check_set(game: &Game, line_move: Move) -> BTreeMap<MoveCode, Move> {
    alternative_checks(game, line_move)
        .into_iter()
        .map(|mv| (MoveCode::from(mv), mv))
        .collect()
}

fn compare_states(a: &Game, b: &Game, position_diffs: &mut usize, state_diffs: &mut usize) -> bool {
    let same_position = a.position() == b.position();
    let same_state = a.same_state(b);
    let q = a.ply_count();
    if !same_state {
        *state_diffs += 1;
        println!(
            "referee_state_diff after_ply={q} position_equal={same_position} repetition_history_equal={} status_equal={}",
            a.repetition_key_history() == b.repetition_key_history(),
            a.status() == b.status()
        );
    }
    if !same_position {
        *position_diffs += 1;
        println!(
            "position_diff after_ply={q} intended={:?} previous={:?}",
            to_sfen(a.position()),
            to_sfen(b.position())
        );
    }
    same_state
}
