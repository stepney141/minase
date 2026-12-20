use std::collections::{HashMap, HashSet, VecDeque};
use std::error::Error;
use std::io::{self, BufRead, Read};

use minase_core::movegen::CheckContext;
use minase_core::{BOARD_SQUARE_COUNT, Color, Move, MoveGenerator, PieceCode, Position, to_sfen};
use serde_json::{Value, json};

use crate::chu::{AUDIT_ATTACKER, Chu, Key};
use crate::graph::{
    Board, Branch, Landing, Outcome, Ply, Role, Stage, State, Stop, Visits, travel,
};
use crate::generation_check::{self, Candidate};
use crate::pn;
use crate::puzzle::{decode_move, encode_move, format_move};
use crate::retro::Options;
use crate::verify::{Claim, Verifier};

type Result<T, E = Box<dyn Error>> = std::result::Result<T, E>;
pub(crate) type AuditKey = ([PieceCode; BOARD_SQUARE_COUNT], Color);
pub(crate) type BranchId = (Ply, [u8; 4]);

pub(crate) struct Record {
    vertices: usize,
    horizon: Option<u32>,
    replies: Vec<Move>,
}

// The audit file is a sequence of headers and BFS-ordered replies, not a move book.
// Decode only the requested records; the solver never receives the decoded replies.
pub(crate) fn read_records(
    mut input: impl BufRead,
    wanted: &HashSet<BranchId>,
) -> Result<HashMap<BranchId, Record>> {
    let mut records = HashMap::new();
    while !input.fill_buf()?.is_empty() {
        if word(&mut input)? != 0x50394d43 {
            return Err("unknown audit record magic".into());
        }
        let ply = word(&mut input)?.into();
        let horizon = word(&mut input)?;
        let vertices = word(&mut input)? as usize;
        if word(&mut input)? != 0 || word(&mut input)? != 1 {
            return Err(format!("unexpected audit record header at ply {ply}").into());
        }
        let departure = word(&mut input)?.to_le_bytes();
        decode_move(departure)?;
        let count = word(&mut input)?;
        let id = (ply, departure);
        if wanted.contains(&id) {
            if count as usize > vertices {
                return Err(format!("invalid audit record for {id:?}").into());
            }
            let horizon = (horizon != u32::MAX).then_some(horizon);
            let replies = (0..count)
                .map(|_| decode_move(word(&mut input)?.to_le_bytes()))
                .collect::<Result<Vec<_>>>()?;
            if records
                .insert(
                    id,
                    Record {
                        vertices,
                        horizon,
                        replies,
                    },
                )
                .is_some()
            {
                return Err(format!("duplicate audit record for {id:?}").into());
            }
        } else {
            let mut data = input.by_ref().take(4 * u64::from(count));
            io::copy(&mut data, &mut io::sink())?;
            if data.limit() != 0 {
                return Err("truncated audit record".into());
            }
        }
    }
    if records.len() != wanted.len() {
        return Err("missing requested audit records".into());
    }
    Ok(records)
}

impl Record {
    pub(crate) fn trace(
        self,
        branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
        prefix: &HashMap<AuditKey, Ply>,
    ) -> Result<Trace> {
        let generator = MoveGenerator::standard();
        let mut start = branch.before.key.position();
        start.make_move_unchecked(branch.departure, generator.rules());
        let entrance = identity(&start);
        let mut seen = HashSet::new();
        let push =
            |position: &Position, remaining, seen: &mut HashSet<_>, queue: &mut VecDeque<_>| {
                let key = identity(position);
                if !prefix.get(&key).is_some_and(|&q| q < branch.ply) && seen.insert(key) {
                    queue.push_back((position.clone(), remaining));
                }
            };
        let mut queue = VecDeque::new();
        push(&start, self.horizon, &mut seen, &mut queue);
        let mut reference = HashMap::with_capacity(self.replies.len());
        let mut replies = self.replies.into_iter();
        let mut moves = Vec::new();
        let mut scratch = Vec::new();
        // Reconstruct the audit's wire order, including its board-only key and its
        // history-free position transitions. This is not our referee or verifier.
        while let Some((mut position, remaining)) = queue.pop_front() {
            if seen.len() > self.vertices {
                return Err("audit traversal exceeds the recorded vertex count".into());
            }
            if position.side_to_move() != AUDIT_ATTACKER {
                let reply = replies.next().ok_or("audit ended before the last reply")?;
                if !generator.is_legal_move(&position, reply, &mut scratch, &mut moves) {
                    return Err("illegal reply in audit traversal".into());
                }
                reference.insert(
                    identity(&position),
                    Reference {
                        reply,
                        order: reference.len(),
                        selected: false,
                        other: None,
                    },
                );
                if remaining != Some(0) {
                    position.make_move_unchecked(reply, generator.rules());
                    push(&position, remaining.map(|n| n - 1), &mut seen, &mut queue);
                }
            } else if remaining != Some(0) {
                moves.clear();
                generator.generate_moves(&position, &mut moves);
                let mut checks = CheckContext::default();
                moves.retain(|&mv| checks.gives_check(&position, &generator, mv));
                moves.sort_unstable_by_key(|&mv| encode_move(mv));
                for &mv in &moves {
                    let undo = position.make_move_unchecked(mv, generator.rules());
                    push(&position, remaining.map(|n| n - 1), &mut seen, &mut queue);
                    position.unmake_move(undo);
                }
            }
        }
        if replies.next().is_some() || seen.len() != self.vertices {
            return Err(format!(
                "audit vertex/reply counts differ at ply {}: {} != {} vertices",
                branch.ply,
                seen.len(),
                self.vertices,
            )
            .into());
        }
        Ok(Trace {
            reference,
            entrance,
            vertices: self.vertices,
            horizon: self.horizon,
            matched: 0,
            different: 0,
            out_of_witness: 0,
            first_difference: None,
        })
    }
}

struct Reference {
    reply: Move,
    order: usize,
    selected: bool,
    other: Option<(Ply, Move)>,
}

pub(crate) struct Trace {
    reference: HashMap<AuditKey, Reference>,
    entrance: AuditKey,
    vertices: usize,
    horizon: Option<u32>,
    matched: u64,
    different: u64,
    out_of_witness: u64,
    first_difference: Option<(Key, Ply, Move, Move)>,
}

impl Trace {
    pub(crate) fn observe(&mut self, parent: &Key, reply_ply: Ply, choice: Move) {
        match self.reference.get_mut(&parent.audit_identity()) {
            Some(recorded) => {
                if choice == recorded.reply {
                    self.matched += 1;
                    recorded.selected = true;
                } else {
                    self.different += 1;
                    recorded.other.get_or_insert((reply_ply, choice));
                    self.first_difference
                        .get_or_insert_with(|| (parent.clone(), reply_ply, choice, recorded.reply));
                }
            }
            None => self.out_of_witness += 1,
        }
    }

    pub(crate) fn replay(
        &self,
        board: &Chu,
        branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
        capacity: usize,
        limit: u64,
    ) -> Value {
        let deadline = self.horizon.map(|h| branch.ply + Ply::from(h));
        let checked = Verifier::default().check(
            board,
            &Branch {
                before: branch.before,
                departure: branch.departure,
                ply: branch.ply,
                exit: |key: &Key| (branch.exit)(key).filter(|&q| q < branch.ply),
            },
            |key| {
                self.reference
                    .get(&key.audit_identity())
                    .map(|entry| entry.reply)
            },
            deadline.map_or(Claim::Closed, Claim::Through),
            capacity,
            &mut Visits::new(limit),
        );
        json!({
            "deadline_ply": deadline,
            "result": checked.result.err().map(|reason| format!("{reason:?}")),
            "vertices": checked.stats.vertices,
            "deepest_ply": checked.stats.deepest_ply,
            "deadline_leaves": checked.stats.deadline_leaves,
        })
    }

    pub(crate) fn force(
        &self,
        board: &Chu,
        branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
        options: Options,
        capacity: usize,
        limit: u64,
    ) -> Option<Value> {
        // A finite certificate does not specify replies beyond its horizon.
        if self.horizon.is_some() {
            return None;
        }
        let prefix_exit = |key: &Key| (branch.exit)(key).filter(|&q| q < branch.ply);
        let mut visits = Visits::new(limit);
        let generated = pn::generate(
            board,
            &Branch {
                before: branch.before,
                departure: branch.departure,
                ply: branch.ply,
                exit: |key: &Key| {
                    prefix_exit(key).map(|earliest| pn::Exit {
                        earliest,
                        early_loses: false,
                    })
                },
            },
            |_, _, _| {},
            pn::Guide {
                hints: None,
                reply_candidates: None,
                only_reply: |key: &Key| {
                    let entry = self
                        .reference
                        .get(&key.audit_identity())
                        .ok_or(Stop::RefereeState)?;
                    Ok(Some(entry.reply))
                },
            },
            options,
            capacity,
            &mut visits,
        );
        let checked = (generated.end == crate::retro::SearchEnd::Closed).then(|| {
            generation_check::check(
                &mut Verifier::default(),
                board,
                &Branch {
                    before: branch.before,
                    departure: branch.departure,
                    ply: branch.ply,
                    exit: prefix_exit,
                },
                |key| generated.replies.get(key).copied(),
                Claim::Closed,
                capacity,
                &mut visits,
                Candidate { reply_bytes: generated.reply_resource_bytes(), ..Candidate::default() },
            )
        });
        Some(json!({
            "generation": format!("{:?}", generated.end),
            "checked": checked.is_some(),
            "rejection": checked.as_ref().and_then(|check| check.result.err()).map(|reason| format!("{reason:?}")),
            "vertices": generated.stats.vertices,
            "verification_vertices": checked.map(|check| check.stats.vertices),
            "search_visits": visits.search,
            "propagation_visits": visits.propagation,
            "verification_visits": visits.check,
        }))
    }

    pub(crate) fn report(&self) -> Value {
        let missed = self
            .reference
            .iter()
            .filter(|(_, entry)| !entry.selected && entry.other.is_some())
            .min_by_key(|(_, entry)| entry.order)
            .map(|(key, entry)| {
                let (ply, other) = entry.other.expect("an alternative was opened");
                json!({
                    "reply_ply": ply,
                    "sfen": audit_sfen(key),
                    "selected": format_move(other),
                    "unopened_reference": format_move(entry.reply),
                })
            });
        json!({
            "reference_vertices": self.vertices,
            "reference_horizon_after_departure": self.horizon,
            "reference_replies": self.reference.len(),
            "distinct_reference_reply_positions_visited": self.reference.values().filter(|entry| entry.selected || entry.other.is_some()).count(),
            "distinct_reference_replies_opened": self.reference.values().filter(|entry| entry.selected).count(),
            "first_unopened_reference_reply": missed,
            "matched_choices": self.matched,
            "different_choices": self.different,
            "choices_outside_reference": self.out_of_witness,
            "entrance_reference_reply": self.reference.get(&self.entrance).map(|entry| format_move(entry.reply)),
            "first_observed_difference": self.first_difference.as_ref().map(|(key, ply, selected, reference)| json!({
                "reply_ply": ply,
                "sfen": to_sfen(&key.position()),
                "selected": format_move(*selected),
                "reference": format_move(*reference),
            })),
        })
    }
}

// Every certificate without shared exits must include this prefix. Stop as
// soon as a defence has two moves not ruled out by the referee or royal capture.
pub(crate) fn mandatory_prefix(
    board: &Chu,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    deadline: Ply,
    capacity: usize,
    limit: u64,
) -> Value {
    let mut visits = Visits::new(limit);
    let mut forced = 0;
    let mut choices = 0;
    let result = (|| -> Result<(), Stop> {
        let mut before = board.resume(&branch.before.key, branch.before.grace.as_deref());
        let mut queue = VecDeque::new();
        let mut seen = HashSet::new();
        let mut receive =
            |landing: Landing<Chu>, ply, queue: &mut VecDeque<_>| -> Result<(), Stop> {
                if let Landing::Ongoing(state) = landing
                    && ply < deadline
                    && !(state.grace.is_none()
                        && (branch.exit)(&state.key).is_some_and(|q| q <= ply))
                {
                    if state.grace.is_none() {
                        if seen.contains(&state.key) {
                            return Ok(());
                        }
                        seen.try_reserve(1).map_err(|_| Stop::Allocation)?;
                        seen.insert(state.key.clone());
                    }
                    if forced == capacity {
                        return Err(Stop::VertexLimit);
                    }
                    queue.try_reserve(1).map_err(|_| Stop::Allocation)?;
                    queue.push_back((state, ply));
                    forced += 1;
                }
                Ok(())
            };
        receive(
            travel(
                board,
                &mut before,
                branch.departure,
                &mut visits,
                Stage::Search,
            )?,
            branch.ply,
            &mut queue,
        )?;
        while let Some((state, ply)) = queue.pop_front() {
            let mut cursor = board.resume(&state.key, state.grace.as_deref());
            if board.role(&state.key) == Role::Attack {
                for mv in board.attacks(&cursor) {
                    receive(
                        travel(board, &mut cursor, mv, &mut visits, Stage::Search)?,
                        ply + 1,
                        &mut queue,
                    )?;
                }
            } else {
                let mut only = None;
                for mv in board.replies(&cursor) {
                    visits.charge(Stage::Search)?;
                    let reply = board.visit(
                        &mut cursor,
                        mv,
                        &mut visits,
                        |visits| visits.charge(Stage::Search),
                        |child, visits| {
                            let state: State<Chu> = board.state(child);
                            let exits = state.grace.is_none()
                                && (branch.exit)(&state.key).is_some_and(|q| q <= ply + 1);
                            if !exits
                                && ply + 2 <= deadline
                                && let Some(capture) = board.royal_capture(child)
                                && matches!(
                                    travel(board, child, capture, visits, Stage::Search)?,
                                    Landing::AttackerWin
                                )
                            {
                                return Ok(None);
                            }
                            Ok(Some(state))
                        },
                    )?;
                    let candidate = match reply {
                        Outcome::AttackerWin | Outcome::Ongoing(None) => continue,
                        Outcome::SafeTerminal => Landing::SafeTerminal,
                        Outcome::Ongoing(Some(state)) => Landing::Ongoing(state),
                    };
                    if only.is_some() {
                        choices += 1;
                        only = None;
                        break;
                    }
                    only = Some(candidate);
                }
                if let Some(reply) = only {
                    receive(reply, ply + 1, &mut queue)?;
                }
            }
        }
        Ok(())
    })();
    json!({
        "vertices": forced,
        "multiple_unrefuted_replies": choices,
        "deadline_ply": deadline,
        "stopped": result.err().map(Stop::code),
    })
}

fn audit_sfen((pieces, side): &AuditKey) -> String {
    let mut builder = minase_core::PositionBuilder::new(*side);
    for (square, &piece) in minase_core::Square::all().zip(pieces) {
        if !piece.is_empty() {
            builder.put(square, piece).expect("audit board piece");
        }
    }
    to_sfen(&builder.finish().expect("audit board"))
}

fn identity(position: &Position) -> AuditKey {
    Key::from_position(position).audit_identity()
}

fn word(input: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}
