use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use minase_core::{
    DrawReason, ExhaustionRule, Game, GameResult, GameStatus, GameUndo, Move, MoveRules, Position,
    RepetitionRule, Rules, WinReason,
};

use super::packed::PackedPosition;
use super::tt::search_key;

/// Rules used by a chu shogi mate search.
///
/// A mate search does not use a game repetition rule. If either side recreates the
/// starting position or another position already seen on the current line, the move
/// remains legal but ends the line as a failure for the attacker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MateRules {
    /// Rules for move generation and position updates.
    pub moves: MoveRules,
    /// Rule for piece exhaustion and bare-king adjudication.
    pub exhaustion: ExhaustionRule,
    /// Disables checkmate adjudication when true, requiring actual capture for a royal-piece win.
    pub royal_capture_only: bool,
    /// Determines which capture threats qualify an attacking move as a candidate.
    /// It does not change defensive move legality, immediate capture of all defending
    /// royals as an attacking candidate, or any adjudication (including recurrence).
    pub check: super::MateCheck,
}

impl From<Rules> for MateRules {
    /// Keeps the game's move, exhaustion, and checkmate settings, selects
    /// [`AllRoyals`](super::MateCheck::AllRoyals), and discards its repetition rule.
    /// A recurrence at or after the search's starting position ends the line as the attacker's
    /// failure regardless of that rule.
    fn from(rules: Rules) -> Self {
        Self {
            moves: rules.moves,
            exhaustion: rules.exhaustion,
            royal_capture_only: rules.royal_capture_only,
            check: super::MateCheck::AllRoyals,
        }
    }
}

// Search keys are already mixed Zobrist values.
#[derive(Default)]
pub(super) struct IdentityHasher(u64);

impl Hasher for IdentityHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, _: &[u8]) {
        unreachable!("search keys hash through write_u64");
    }

    fn write_u64(&mut self, value: u64) {
        self.0 = value;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lookup {
    New,
    Recurrence(u32),
    Collision,
}

#[derive(Default)]
struct SeenPositions {
    plies: HashMap<u64, u32, BuildHasherDefault<IdentityHasher>>,
    positions: Vec<PackedPosition>,
}

impl SeenPositions {
    fn contains_ply(&self, ply: u32) -> bool {
        (ply as usize) < self.positions.len()
    }

    fn lookup(&self, key: u64, position: &Position) -> Lookup {
        let Some(&ply) = self.plies.get(&key) else {
            return Lookup::New;
        };
        // chu-shogi.md 第34条第2項、第24条第1項a〜d。
        if self.positions[ply as usize].matches(position) {
            Lookup::Recurrence(ply)
        } else {
            Lookup::Collision
        }
    }

    fn push(&mut self, position: &Position) {
        let packed = PackedPosition::new(position);
        let ply = u32::try_from(self.positions.len()).expect("the ply must fit in u32");
        self.plies.insert(packed.key, ply);
        self.positions.push(packed);
    }

    fn pop(&mut self) {
        let packed = self.positions.pop().expect("the tip is registered");
        self.plies.remove(&packed.key);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Status {
    Ongoing,
    Finished(GameResult),
    Recurrence { ply: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum PlayError {
    Illegal,
    KeyCollision,
}

pub(super) struct Undo(GameUndo);

pub(super) struct MateReferee {
    inner: Game,
    rules: MateRules,
    seen: SeenPositions,
    status: Status,
}

impl MateReferee {
    pub(super) fn new(position: &Position, rules: MateRules) -> Self {
        // chu-shogi.md 第34条第1項、第6項: start at the diagram and use repetition:fourfold-draw so the
        // inner game does not prohibit returning moves.
        let inner_rules = Rules {
            moves: rules.moves,
            exhaustion: rules.exhaustion,
            royal_capture_only: rules.royal_capture_only,
            repetition: RepetitionRule::FourfoldDraw,
        };
        Self {
            inner: Game::from_position(inner_rules, position.clone()),
            rules,
            seen: SeenPositions::default(),
            status: Status::Ongoing,
        }
    }

    pub(super) fn ply(&self) -> u32 {
        self.inner.ply_count()
    }

    pub(super) fn position(&self) -> &Position {
        self.inner.position()
    }

    pub(super) fn legal_moves(&self) -> Vec<Move> {
        if self.status == Status::Ongoing {
            self.inner.legal_moves()
        } else {
            Vec::new()
        }
    }

    pub(super) fn rules(&self) -> MateRules {
        self.rules
    }

    pub(super) fn status(&self) -> Status {
        self.status
    }

    pub(super) fn path_keys(&self) -> &[u64] {
        // The inner game starts at the diagram and uses repetition:fourfold-draw, whose key is search_key
        // (zobrist ^ rights_zobrist).
        self.inner.repetition_key_history()
    }

    // For callers checking hypothetical replies. The inner mate adjudication does not
    // use this (chu-shogi.md 第34条第5項). A collision alone is not a recurrence.
    pub(super) fn recurs(&self, position: &Position) -> Option<u32> {
        self.recurs_with_key(search_key(position), position)
    }

    fn recurs_with_key(&self, key: u64, position: &Position) -> Option<u32> {
        if let Lookup::Recurrence(ply) = self.seen.lookup(key, position) {
            return Some(ply);
        }
        (self.path_keys().last() == Some(&key) && self.position() == position).then(|| self.ply())
    }

    pub(super) fn play(&mut self, mv: Move) -> Result<(Status, Undo), PlayError> {
        if self.status != Status::Ongoing {
            return Err(PlayError::Illegal);
        }
        // Pack a position when it first acquires a child, not when it is entered.
        // Retain it across siblings, but roll back a new registration on a failed play.
        let register_tip = !self.seen.contains_ply(self.ply());
        if register_tip {
            self.seen.push(self.inner.position());
        }
        let (inner_status, undo) = match self.inner.play_with_undo(mv) {
            Ok(played) => played,
            Err(_) => {
                if register_tip {
                    self.seen.pop();
                }
                return Err(PlayError::Illegal);
            }
        };
        // Play stops at the second occurrence of a key, by recurrence or collision.
        // Even a hypothetical mate reply can only bring the count to three, short of repetition:fourfold-draw's four
        // (chu-shogi.md 第34条第2項、第5項).
        let status = match inner_status {
            GameStatus::Ongoing => Status::Ongoing,
            GameStatus::Finished(
                GameResult::Win {
                    reason: WinReason::Repetition,
                    ..
                }
                | GameResult::Draw {
                    reason: DrawReason::Repetition,
                },
            ) => unreachable!(
                "mate-search lines stop before the inner referee's fourfold repetition"
            ),
            GameStatus::Finished(result) => Status::Finished(result),
        };
        // chu-shogi.md 第34条第2項〜第4項。再出現は合法で、王駒の捕獲以外の裁定に優先する。
        self.status = if matches!(
            status,
            Status::Finished(GameResult::Win {
                reason: WinReason::RoyalCapture,
                ..
            })
        ) {
            status
        } else {
            let key = self.path_keys()[self.ply() as usize];
            match self.seen.lookup(key, self.position()) {
                Lookup::New => status,
                Lookup::Recurrence(ply) => Status::Recurrence { ply },
                Lookup::Collision => {
                    self.inner.unplay(undo);
                    if register_tip {
                        self.seen.pop();
                    }
                    return Err(PlayError::KeyCollision);
                }
            }
        };
        Ok((self.status, Undo(undo)))
    }

    // Restore the current position even when the replay abandons its remaining moves.
    pub(super) fn with_undos<T>(
        &mut self,
        capacity: usize,
        replay: impl FnOnce(&mut Self, &mut Vec<Undo>) -> T,
    ) -> T {
        let mut undos = Vec::with_capacity(capacity);
        let result = replay(self, &mut undos);
        for undo in undos.into_iter().rev() {
            self.unplay(undo);
        }
        result
    }

    pub(super) fn unplay(&mut self, undo: Undo) {
        let left = self.ply();
        self.inner.unplay(undo.0);
        if self.seen.contains_ply(left) {
            self.seen.pop();
        }
        // A successful move always starts from an ongoing position.
        self.status = Status::Ongoing;
    }
}

#[cfg(test)]
pub(super) mod test_support;
#[cfg(test)]
mod tests;
