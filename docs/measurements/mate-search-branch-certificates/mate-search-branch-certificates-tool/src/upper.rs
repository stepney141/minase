//! 上界の書き出し側との契約: `upper.cert` の先頭は識別子 `MSBCUPPR`、版1、
//! 主張する根の高さ（攻め・受けを合わせた着手数）、後続する攻め方の着手数。
//! フィールドの幅・着手の4バイト表記は `certificate` を参照する。
//!
//! 実際の履歴を持つ `Game` で深さ優先に再生する。攻め方は王手（残る
//! 王駒すべてを取る手を含む）を1手消費し、受け方は全合法手を4バイトの
//! 辞書順で調べる。各着手の直後、合流を調べる前に終局を裁定し、攻め方の
//! 勝ちだけを高さ0の葉にする。局面の高さは1＋子の高さの最大値。
//!
//! 盤上の全駒、手番、先獅子、成り権の保留が同じときだけ合流する。ハッシュは
//! 検索用。途中の局面への再訪は閉路として棄却し、全応手を調べ終えた局面だけ
//! 高さを再利用する。再利用では着手列を消費しない。駒枯れの猶予途中の局面は
//! 一切合流させない。目録の展開局面数は、根と合流しない猶予局面を含め、
//! 実際に展開した継続局面だけを数える（終局と再利用を除く）。
//!
//! 検査済みの高さは戦略の辺を進むたびに厳密に減り、途中の局面への戻りも
//! 許さない。したがって戦略に従う対局で同じ局面は再訪されず、同一局面の
//! 4回目を要するR1の反復（第31条、第21条第3項）は起こらない。合流先で
//! 最初の経路の裁定を使っても、その裁定が反復履歴の違いで変わることはない。

use std::collections::HashMap;
use std::fmt;
use std::io::Read;
use std::rc::Rc;

use minase_core::{Color, Game, GameError, GameResult, GameStatus, GameUndo, Move, Position};

use crate::certificate::{CsvMove, FormatError, Moves, UpperHeader};
use crate::chu::{Chu, Key};
use crate::graph::{Board, Ply};
use crate::puzzle::encode_move;

#[derive(Debug)]
pub enum Error {
    Format(FormatError),
    MissingAttack { ply: Ply },
    NotCheck { ply: Ply },
    Move { ply: Ply, cause: GameError },
    NoDefence { ply: Ply },
    NonWinningTerminal { ply: Ply, result: GameResult },
    Cycle { ply: Ply },
    Height { computed: Ply, header: Ply, manifest: Ply },
    NotLongest { ply: Ply },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(error) => error.fmt(f),
            Self::MissingAttack { ply } => write!(f, "missing attack in upper strategy at ply {ply}"),
            Self::NotCheck { ply } => write!(f, "upper strategy attack at ply {ply} is not a legal check"),
            Self::Move { ply, cause } => write!(f, "invalid upper strategy move at ply {ply}: {cause}"),
            Self::NoDefence { ply } => write!(f, "ongoing position at ply {ply} has no legal defence"),
            Self::NonWinningTerminal { ply, result } => write!(f, "upper strategy does not win at ply {ply}: {result:?}"),
            Self::Cycle { ply } => write!(f, "upper strategy revisits an active position at ply {ply}"),
            Self::Height { computed, header, manifest } => write!(f, "upper height is {computed}, header claims {header}, manifest claims {manifest}"),
            Self::NotLongest { ply } => write!(f, "the declared line is not a longest branch of the verified strategy at ply {ply}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Format(error) => Some(error),
            Self::Move { cause, .. } => Some(cause),
            _ => None,
        }
    }
}

impl From<FormatError> for Error {
    fn from(error: FormatError) -> Self { Self::Format(error) }
}

#[derive(Clone, Copy)]
struct Step {
    height: Ply,
    attack: Option<Move>,
    occurrence: u64,
}

enum Memo {
    Active,
    Finished(Step),
}

enum Edges {
    Attack(Option<Move>),
    Defend(std::vec::IntoIter<Move>),
}

impl Edges {
    fn next(&mut self) -> Option<Move> {
        match self {
            Self::Attack(mv) => mv.take(),
            Self::Defend(moves) => moves.next(),
        }
    }
}

struct Frame {
    key: Option<Rc<Key>>,
    incoming: Option<(Move, GameUndo)>,
    edges: Edges,
    step: Step,
}

#[derive(Default)]
struct Strategy {
    positions: HashMap<Rc<Key>, Memo>,
    // A grace position is not a memo entry. To check a longest line, record
    // the result of the particular incoming edge, not the position reached.
    grace_edges: HashMap<(u64, Move), Step>,
    vertices: u64,
}

#[derive(Clone, Copy)]
pub struct Verified {
    pub height: Ply,
    pub vertices: u64,
}

pub fn check<R: Read>(
    initial: &Position,
    line: &[CsvMove],
    claimed: Ply,
    header: UpperHeader,
    mut moves: Moves<R>,
) -> Result<Verified, Error> {
    let (root, strategy) = inspect(initial, || moves.take())?;
    moves.finish()?;
    if root.height != header.height || root.height != claimed {
        return Err(Error::Height { computed: root.height, header: header.height, manifest: claimed });
    }
    strategy.check_line(initial, line, root)?;
    Ok(Verified { height: root.height, vertices: strategy.vertices })
}

fn inspect(
    initial: &Position,
    mut next_attack: impl FnMut() -> Result<Option<Move>, FormatError>,
) -> Result<(Step, Strategy), Error> {
    let attacker = initial.side_to_move();
    let chu = Chu::new(attacker);
    let mut game = Chu::initial_game(initial.clone());
    let mut strategy = Strategy::default();
    let mut stack = vec![strategy.frame(&game, &chu, attacker, Some(chu.key(&game)), None, 1, &mut next_attack)?];
    loop {
        let ply = stack.len() as Ply;
        let Some(parent) = stack.last_mut() else {
            return Err(Error::NotLongest { ply: 0 });
        };
        if let Some(mv) = parent.edges.next() {
            let (status, undo) = game.play_with_undo(mv).map_err(|cause| Error::Move { ply, cause })?;
            match status {
                GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker => {
                    parent.step.height = parent.step.height.max(1);
                    game.unplay(undo);
                }
                GameStatus::Finished(result) => return Err(Error::NonWinningTerminal { ply, result }),
                GameStatus::Ongoing => {
                    let key = (!chu.has_grace(&game)).then(|| chu.key(&game));
                    match key.as_ref().and_then(|key| strategy.positions.get(key)) {
                        Some(Memo::Active) => return Err(Error::Cycle { ply }),
                        Some(Memo::Finished(found)) => {
                            parent.step.height = parent.step.height.max(1 + found.height);
                            game.unplay(undo);
                        }
                        None => stack.push(strategy.frame(&game, &chu, attacker, key, Some((mv, undo)), ply + 1, &mut next_attack)?),
                    }
                }
            }
        } else if let Some(done) = stack.pop() {
            let grace = done.key.is_none();
            if let Some(key) = done.key {
                strategy.positions.insert(key, Memo::Finished(done.step));
            }
            if let (Some((mv, undo)), Some(parent)) = (done.incoming, stack.last_mut()) {
                if grace {
                    strategy.grace_edges.insert((parent.step.occurrence, mv), done.step);
                }
                parent.step.height = parent.step.height.max(1 + done.step.height);
                game.unplay(undo);
            } else {
                return Ok((done.step, strategy));
            }
        }
    }
}

impl Strategy {
    fn frame(
        &mut self,
        game: &Game,
        chu: &Chu,
        attacker: Color,
        key: Option<Key>,
        incoming: Option<(Move, GameUndo)>,
        ply: Ply,
        next_attack: &mut impl FnMut() -> Result<Option<Move>, FormatError>,
    ) -> Result<Frame, Error> {
        let (edges, attack) = if game.position().side_to_move() == attacker {
            let mv = next_attack()?.ok_or(Error::MissingAttack { ply })?;
            if !chu.attacks(game).contains(&mv) { return Err(Error::NotCheck { ply }); }
            (Edges::Attack(Some(mv)), Some(mv))
        } else {
            let mut moves = game.legal_moves();
            if moves.is_empty() { return Err(Error::NoDefence { ply }); }
            moves.sort_unstable_by_key(|&mv| encode_move(mv));
            (Edges::Defend(moves.into_iter()), None)
        };
        let key = key.map(|key| {
            let key = Rc::new(key);
            self.positions.insert(Rc::clone(&key), Memo::Active);
            key
        });
        self.vertices += 1;
        Ok(Frame { key, incoming, edges, step: Step { height: 0, attack, occurrence: self.vertices } })
    }

    fn check_line(&self, initial: &Position, line: &[CsvMove], mut current: Step) -> Result<(), Error> {
        let height = current.height;
        if line.len() as Ply != height { return Err(Error::NotLongest { ply: 0 }); }
        let attacker = initial.side_to_move();
        let mut game = Chu::initial_game(initial.clone());
        for (index, &CsvMove(mv)) in line.iter().enumerate() {
            let ply = index as Ply + 1;
            if current.height != height - ply + 1 || current.attack.is_some_and(|attack| attack != mv) {
                return Err(Error::NotLongest { ply });
            }
            let status = game.play(mv).map_err(|cause| Error::Move { ply, cause })?;
            match status {
                GameStatus::Finished(GameResult::Win { winner, .. }) if winner == attacker && ply == height => return Ok(()),
                GameStatus::Finished(_) => return Err(Error::NotLongest { ply }),
                GameStatus::Ongoing => {
                    current = if game.piece_exhaustion_grace_pending() {
                        self.grace_edges.get(&(current.occurrence, mv)).copied()
                    } else {
                        match self.positions.get(&Key::from_position(game.position())) {
                            Some(Memo::Finished(step)) => Some(*step),
                            _ => None,
                        }
                    }.ok_or(Error::NotLongest { ply })?;
                    if current.height != height - ply { return Err(Error::NotLongest { ply }); }
                }
            }
        }
        Err(Error::NotLongest { ply: height })
    }
}

#[cfg(test)]
mod tests;
