//! 根の合法手を反復規則repetition:fourfold-drawの終局裁定で分類する（chu-shogi.md第31条repetition:fourfold-draw）。

use std::collections::{HashMap, HashSet};

use super::{Game, GameResult, GameStatus, WinReason};
use crate::{Move, MoveGenerator, MoveRules, Position, RepetitionRule};

// 根拠: chu-shogi.md 第31条repetition:fourfold-draw。
/// Classification of root legal moves by immediate repetition-rule repetition:fourfold-draw adjudication outcomes.
pub struct RepetitionRootMoves {
    winning: Vec<Move>,
    losing: Vec<Move>,
}

impl RepetitionRootMoves {
    /// Returns moves that immediately win for the side to move under repetition rule repetition:fourfold-draw upon
    /// completion.
    pub fn winning(&self) -> &[Move] {
        &self.winning
    }

    /// Returns moves that immediately lose under repetition rule repetition:fourfold-draw, or allow the opponent a
    /// reply that immediately wins under repetition:fourfold-draw.
    pub fn losing(&self) -> &[Move] {
        &self.losing
    }
}

impl Game {
    // 根拠: chu-shogi.md 第31条repetition:fourfold-draw。
    // 履歴中に3回以上現れた探索局面キーを使って候補を絞り、該当キーがなければ写しへの着手の適用も省く。
    // 応手が候補になる場合は、その直前の根の着手も写しへ適用する。
    /// Classifies root legal moves into immediate repetition-winning and repetition-losing moves
    /// under repetition rule repetition:fourfold-draw.
    ///
    /// Evaluates repetition:fourfold-draw adjudications within two plies only while the game is ongoing under
    /// [`RepetitionRule::FourfoldDraw`]. Under other repetition rules or after the game has finished, both
    /// returned slices are empty. Outcomes are evaluated by replaying candidate moves on clones
    /// via [`Self::play`] without modifying `self`. Both slices preserve [`Self::legal_moves`]
    /// order and contain no duplicates.
    pub fn repetition_root_moves(&self) -> RepetitionRootMoves {
        let mut result = RepetitionRootMoves {
            winning: Vec::new(),
            losing: Vec::new(),
        };
        if self.rules().repetition != RepetitionRule::FourfoldDraw
            || self.status() != GameStatus::Ongoing
        {
            return result;
        }

        let mut occurrences = HashMap::<u64, usize>::new();
        for &key in self.repetition_key_history() {
            *occurrences.entry(key).or_insert(0) += 1;
        }
        let repeated: HashSet<_> = occurrences
            .into_iter()
            .filter_map(|(key, count)| (count >= 3).then_some(key))
            .collect();
        if repeated.is_empty() {
            return result;
        }

        let mover = self.position().side_to_move();
        let rules = self.rules().moves;
        let generator = MoveGenerator::new(rules);
        for mv in self.legal_moves() {
            let mut position = self.position().clone();
            position.make_move_unchecked(mv, rules);
            if !repeated.contains(&search_key(&position)) {
                // repetition:fourfold-drawの局面合法手は、対局が継続中なら対局の合法手とも一致する。
                // 根の手が候補でなくても、応手だけが4回目の出現を作る場合を調べる。
                let mut replies = Vec::new();
                generator.generate_moves(&position, &mut replies);
                if !replies.into_iter().any(|reply| {
                    returns_to_repeated_position(&mut position, reply, rules, &repeated)
                }) {
                    continue;
                }
            }

            let after_move = played(self, mv);
            match after_move.status() {
                GameStatus::Finished(GameResult::Win {
                    winner,
                    reason: WinReason::Repetition,
                }) => {
                    if winner == mover {
                        result.winning.push(mv);
                    } else {
                        result.losing.push(mv);
                    }
                }
                GameStatus::Finished(_) => {}
                GameStatus::Ongoing => {
                    for reply in after_move.legal_moves() {
                        if !returns_to_repeated_position(&mut position, reply, rules, &repeated) {
                            continue;
                        }
                        if played(&after_move, reply).status()
                            == GameStatus::Finished(GameResult::Win {
                                winner: mover.opposite(),
                                reason: WinReason::Repetition,
                            })
                        {
                            result.losing.push(mv);
                            break;
                        }
                    }
                }
            }
        }
        result
    }
}

/// 適用と取り消しで候補を絞る。裁定の条件はここでは判定しない。
fn returns_to_repeated_position(
    position: &mut Position,
    mv: Move,
    rules: MoveRules,
    repeated: &HashSet<u64>,
) -> bool {
    let undo = position.make_move_unchecked(mv, rules);
    let repeated = repeated.contains(&search_key(position));
    position.unmake_move(undo);
    repeated
}

/// 同一局面の条件に成り権保留状態を含める（chu-shogi.md第24条第1項d）。
fn search_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}

/// 合法手を対局の写しへ適用する。生成と受理が食い違えば内部の不整合である。
fn played(game: &Game, mv: Move) -> Game {
    let mut after_move = game.clone();
    after_move.play(mv).expect(
        "a generated legal move must be accepted by an ongoing repetition:fourfold-draw game",
    );
    after_move
}
