use std::collections::HashMap;
use std::error::Error;
use std::path::Path;

use minase_core::{
    BOARD_SQUARE_COUNT, Color, GameResult, GameStatus, Move, PieceCode, PieceKind, Position,
    PositionBuilder, Square,
};

use minase_core::notation::{sfen, usi};

use crate::certificate::{CsvMove, Problem};
use crate::chu::{AUDIT_ATTACKER, Chu, Key, RULES};
use crate::graph::{Board, Branch, Ply, Role, State};

type InputResult<T, E = Box<dyn Error>> = Result<T, E>;

pub struct Puzzle {
    pub board: Chu,
    positions: Vec<State<Chu>>,
    line: Vec<Move>,
    line_positions: HashMap<Key, Ply>,
}

impl Puzzle {
    pub fn read(file: &Path) -> InputResult<Self> {
        let text = std::fs::read_to_string(file)?;
        let mut tokens = text.split_whitespace();
        let mut builder = PositionBuilder::new(AUDIT_ATTACKER);
        for number in 0..144 {
            let token = tokens
                .next()
                .ok_or("puzzle board has fewer than 144 squares")?;
            if let Some(piece) = parse_piece(token)? {
                builder.put(puzzle_square(number).expect("board index"), piece)?;
            }
        }
        let expected: usize = tokens
            .next()
            .ok_or("puzzle must specify its move count")?
            .parse()?;
        if expected == 0 {
            return Err("the principal line is empty".into());
        }
        let line = tokens.map(line_move).collect::<Result<Vec<_>, _>>()?;
        if line.len() != expected {
            return Err(
                format!("puzzle contains {} moves, expected {expected}", line.len()).into(),
            );
        }
        Self::replay(builder.finish()?, line.into_iter(), |_, mv| Ok(mv))
    }

    pub fn line(&self) -> impl Iterator<Item = InputResult<(usize, Move, String)>> + '_ {
        self.positions
            .iter()
            .zip(&self.line)
            .enumerate()
            .map(|(index, (state, &mv))| {
                let position = state.key.position();
                let lion = position.lion_capture_square();
                // Compare positions, not the move counter from an external SFEN.
                let setup = sfen::SetupPosition::new(position, lion, 1)?;
                Ok((index + 1, mv, sfen::to_extended_sfen(&setup)))
            })
    }

    pub fn from_usi(text: &str) -> InputResult<Self> {
        let (sfen, moves) = text.split_once('\n').ok_or("expected SFEN and USI moves")?;
        let initial = parse_position(sfen)?;
        Self::replay(
            initial,
            moves.split_whitespace().collect::<Vec<_>>().into_iter(),
            |position, token| Ok(usi::parse(position, token)?),
        )
    }

    pub fn from_csv(initial: Position, line: &[CsvMove]) -> InputResult<Self> {
        Self::replay(initial, line.iter().map(|mv| mv.0), |_, mv| Ok(mv))
    }

    pub fn problem(&self) -> InputResult<Problem> {
        let initial = self.positions.first().ok_or("the principal line is empty")?.key.position();
        let lion = initial.lion_capture_square();
        let setup = sfen::SetupPosition::new(initial, lion, 1)?;
        Ok(Problem {
            rules: "JCSA".to_owned(),
            sfen: sfen::to_extended_sfen(&setup),
            upper_bound: self.line.len() as Ply,
            line: self.line.iter().copied().map(CsvMove).collect(),
        })
    }

    fn replay<T>(
        initial: Position,
        tokens: impl ExactSizeIterator<Item = T>,
        parse: impl Fn(&Position, T) -> InputResult<Move>,
    ) -> InputResult<Self> {
        let len = tokens.len();
        if len == 0 {
            return Err("the principal line is empty".into());
        }
        let attacker = initial.side_to_move();
        let board = Chu::new(attacker);
        let mut line = Vec::with_capacity(len);
        let mut positions = Vec::with_capacity(len);
        let mut line_positions = HashMap::with_capacity(len);
        let mut state: State<Chu> = State {
            key: Key::from_position(&initial),
            grace: None,
        };
        let mut actual = Chu::initial_game(initial);
        for (index, token) in tokens.enumerate() {
            let ply = index + 1;
            let mv =
                parse(actual.position(), token).map_err(|err| format!("line move {ply}: {err}"))?;
            if state.grace.is_none() {
                // Record the first eligible occurrence, even when the line returns here later.
                line_positions
                    .entry(state.key.clone())
                    .or_insert(index as Ply);
            }
            let mut fresh = board.resume(&state.key, state.grace.as_deref());
            if board.role(&state.key) == Role::Attack && !board.attacks(&fresh).contains(&mv) {
                return Err(format!("line move {ply} is not a legal check").into());
            }
            let status = fresh
                .play(mv)
                .map_err(|err| format!("history-free line move {ply}: {err}"))?;
            let actual_status = actual
                .play(mv)
                .map_err(|err| format!("line move {ply}: {err}"))?;
            if status != actual_status || fresh.position() != actual.position() {
                return Err(format!(
                    "line with and without repetition history disagrees at ply {ply}"
                )
                .into());
            }
            positions.push(state);
            line.push(mv);
            if ply == len {
                if !matches!(
                    status,
                    GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker
                ) {
                    return Err("the last line move does not win for the attacker".into());
                }
                break;
            }
            if status != GameStatus::Ongoing {
                return Err(format!("line ends prematurely at ply {ply}: {status:?}").into());
            }
            state = board.state(&fresh);
        }
        Ok(Self {
            board,
            positions,
            line,
            line_positions,
        })
    }

    pub fn deadline(&self) -> Ply {
        self.line.len() as Ply - 1
    }

    pub fn departures(&self, board: &Chu) -> Vec<(Ply, Move)> {
        let mut branches = Vec::new();
        for (index, state) in self
            .positions
            .iter()
            .take(self.deadline() as usize)
            .enumerate()
        {
            if board.role(&state.key) == Role::Attack {
                let game = board.resume(&state.key, state.grace.as_deref());
                let mut checks = board.attacks(&game);
                checks.sort_unstable_by_key(|&mv| encode_move(mv));
                branches.extend(
                    checks
                        .into_iter()
                        .filter(|&mv| mv != self.line[index])
                        .map(|mv| (index as Ply + 1, mv)),
                );
            }
        }
        branches
    }

    pub fn line_replies(&self) -> impl Iterator<Item = (Move, Move)> + '_ {
        self.line
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[check, reply]| (check, reply))
    }

    pub fn audit_prefix(&self) -> HashMap<([PieceCode; BOARD_SQUARE_COUNT], Color), Ply> {
        let mut prefix = HashMap::with_capacity(self.positions.len());
        for (ply, state) in self.positions.iter().enumerate() {
            prefix
                .entry(state.key.audit_identity())
                .or_insert(ply as Ply);
        }
        prefix
    }

    pub fn branch(
        &self,
        board: &Chu,
        ply: Ply,
        departure: Move,
        timed_exits: bool,
    ) -> InputResult<Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>> {
        let deadline = self.deadline();
        if !(1..=deadline).contains(&ply) {
            return Err(format!("departure ply {ply} is outside 1..={deadline}").into());
        }
        let index = (ply - 1) as usize;
        let (Some(before), Some(&on_line)) = (self.positions.get(index), self.line.get(index)) else {
            return Err(format!("missing line position at ply {ply}").into());
        };
        if board.role(&before.key) != Role::Attack || on_line == departure {
            return Err(
                format!("ply {ply} does not specify a departure from the attacking line").into(),
            );
        }
        let game = board.resume(&before.key, before.grace.as_deref());
        if !board.attacks(&game).contains(&departure) {
            return Err(format!("departure at ply {ply} is not a legal check").into());
        }
        Ok(Branch {
            before,
            departure,
            ply,
            exit: move |key: &Key| {
                self.line_positions
                    .get(key)
                    .copied()
                    .filter(|&q| timed_exits || q < ply)
            },
        })
    }
}

#[cfg(test)]
mod tests;

pub fn parse_position(text: &str) -> InputResult<Position> {
    Ok(if text.split_whitespace().count() == 2 {
        sfen::parse_sfen(text)?
    } else {
        sfen::parse_extended_sfen(text, RULES.moves)?.restore_position()?
    })
}

fn parse_piece(token: &str) -> Result<Option<PieceCode>, Box<dyn Error>> {
    use PieceKind::*;
    if token == "aki" {
        return Ok(None);
    }
    let (side, name) = match token.strip_prefix('_') {
        Some(name) => (Color::White, name),
        None => (Color::Black, token),
    };
    let base = match name {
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
        _ => return Err(format!("unknown puzzle piece: {token}").into()),
    };
    let piece = PieceCode::new(side, base).expect("base puzzle piece");
    if name.ends_with('2') {
        Ok(Some(piece.promote().expect("promoted puzzle piece")))
    } else {
        Ok(Some(piece))
    }
}

fn line_move(text: &str) -> Result<Move, Box<dyn Error>> {
    let (digits, promote) = match text.strip_suffix('+') {
        Some(digits) => (digits, true),
        None => (text, false),
    };
    let bytes = digits.as_bytes();
    if bytes.len() != 8 || !bytes.iter().all(u8::is_ascii_digit) {
        return Err(format!("invalid puzzle move: {text}").into());
    }
    let at = |offset: usize| {
        let number = |i: usize| 10 * (bytes[i] - b'0') + bytes[i + 1] - b'0';
        let (file, rank) = (number(offset), number(offset + 2));
        if (1..=12).contains(&file) && (1..=12).contains(&rank) {
            Square::new(12 - file, 12 - rank)
        } else {
            None
        }
    };
    Ok(Move {
        from: at(0).ok_or_else(|| format!("invalid origin in puzzle move: {text}"))?,
        to: at(4).ok_or_else(|| format!("invalid destination in puzzle move: {text}"))?,
        mid: None,
        promote,
    })
}

fn puzzle_square(number: u8) -> Option<Square> {
    (number < 144).then(|| Square::new(11 - number / 12, 11 - number % 12).expect("puzzle index"))
}

pub fn encode_move(mv: Move) -> [u8; 4] {
    let num = |square: Square| (11 - square.file()) * 12 + 11 - square.rank();
    [
        num(mv.from),
        num(mv.to),
        mv.mid.map_or(144, num),
        u8::from(mv.promote),
    ]
}

pub fn format_move(mv: Move) -> String {
    let [from, to, mid, promote] = encode_move(mv);
    format!("{from},{to},{mid},{promote}")
}

pub fn csv_move(text: &str) -> Result<Move, Box<dyn Error>> {
    let mut fields = text.split(',');
    let mut field = || -> Result<u8, Box<dyn Error>> {
        Ok(fields
            .next()
            .ok_or("move must have four comma-separated fields")?
            .parse::<u8>()?)
    };
    let encoded = [field()?, field()?, field()?, field()?];
    if fields.next().is_some() {
        return Err("move must have four comma-separated fields".into());
    }
    decode_move(encoded)
}

pub fn decode_move([from, to, mid, promote]: [u8; 4]) -> InputResult<Move> {
    let from = puzzle_square(from).ok_or("move origin must be in 0..144")?;
    let to = puzzle_square(to).ok_or("move destination must be in 0..144")?;
    let mid = match mid {
        144 => None,
        square => Some(puzzle_square(square).ok_or("intermediate square must be in 0..=144")?),
    };
    let promote = match promote {
        0 => false,
        1 => true,
        _ => return Err("promotion must be 0 or 1".into()),
    };
    Ok(Move {
        from,
        to,
        mid,
        promote,
    })
}
