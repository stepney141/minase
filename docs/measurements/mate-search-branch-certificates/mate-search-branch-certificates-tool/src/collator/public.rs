//! CP9 identifies a position by board and turn only. First reconstruct its
//! BFS stream under the published wire order; a second pass with the referee
//! may distinguish states the stream merged, or find a move it did not cover.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, BufRead, BufReader, Read};

use mate_search_branch_certificates_tool::certificate::{BranchId, digest_text};
use mate_search_branch_certificates_tool::chu::{Chu, Key};
use mate_search_branch_certificates_tool::dump::{BoardOnly, board_only};
use mate_search_branch_certificates_tool::graph::{Board, Branch, Landing, Outcome, Ply, Role, State, Stop};
use mate_search_branch_certificates_tool::puzzle::{decode_move, encode_move};
use minase_core::movegen::CheckContext;
use minase_core::{Move, MoveGenerator, Position};
use sha2::{Digest, Sha256};

use super::Failure;

pub(super) struct Record {
    pub vertices: u32,
    pub horizon: Option<u32>,
    replies: Vec<Move>,
}

pub(super) struct Stream {
    pub sha256: String,
    pub record: Result<Record, Failure>,
}

#[derive(Default)]
pub(super) struct Match {
    pub arrival: Option<Ply>,
    pub is_vertex: bool,
    pub opened: bool,
}

pub(super) struct Node {
    pub arrival: Ply,
    pub order: u32,
    pub exit: bool,
    pub reply: Option<Move>,
    pub generated: Match,
}

pub(super) type Trace = HashMap<BoardOnly, Node>;

pub(super) fn read(input: impl Read, branch: BranchId) -> io::Result<Stream> {
    let mut hashing = Hashing { input, digest: Sha256::new() };
    let mut buffered = BufReader::new(&mut hashing);
    let record = read_record(&mut buffered, branch);
    // Capture the identity of the exact uncompressed stream, even for a report
    // about an invalid format or a record not present in the stream.
    io::copy(&mut buffered, &mut io::sink())?;
    Ok(Stream { sha256: digest_text(hashing.digest.finalize().into()), record })
}

struct Hashing<R> { input: R, digest: Sha256 }
impl<R: Read> Read for Hashing<R> {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        let n = self.input.read(output)?;
        self.digest.update(&output[..n]);
        Ok(n)
    }
}

fn read_record(mut input: impl BufRead, branch: BranchId) -> Result<Record, Failure> {
    let mut result = None;
    while !input.fill_buf().map_err(Failure::public_input)?.is_empty() {
        if word(&mut input)? != 0x50394d43 { return Err(Failure::public_input("unknown CP9 record magic")); }
        let ply = word(&mut input)?;
        let horizon = match word(&mut input)? as i32 {
            -1 => None,
            n if n >= 0 => Some(n as u32),
            _ => return Err(Failure::public_input("invalid CP9 horizon")),
        };
        let vertices = word(&mut input)?;
        if word(&mut input)? != 0 || word(&mut input)? != 1 {
            return Err(Failure::public_input("unsupported CP9 context or departure count"));
        }
        let departure = decode_move(word(&mut input)?.to_le_bytes()).map_err(Failure::public_input)?;
        let count = word(&mut input)?;
        if ply == 0 || count > vertices { return Err(Failure::public_input("invalid CP9 departure or reply count")); }
        if BranchId::new(ply.into(), departure) == branch {
            if result.is_some() { return Err(Failure::public_input("duplicate requested CP9 departure")); }
            let mut replies = Vec::new();
            // Do not reserve the declared size before checking that bytes exist.
            for _ in 0..count {
                let mv = decode_move(word(&mut input)?.to_le_bytes()).map_err(Failure::public_input)?;
                replies.try_reserve(1).map_err(Failure::public_input)?;
                replies.push(mv);
            }
            result = Some(Record { vertices, horizon, replies });
        } else {
            let mut skip = input.by_ref().take(u64::from(count) * 4);
            io::copy(&mut skip, &mut io::sink()).map_err(Failure::public_input)?;
            if skip.limit() != 0 { return Err(Failure::public_input("truncated CP9 record")); }
        }
    }
    result.ok_or_else(|| Failure::new("missing_public_branch", Some(branch.ply), "no record for this departure"))
}

fn word(input: &mut impl Read) -> Result<u32, Failure> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes).map_err(Failure::public_input)?;
    Ok(u32::from_le_bytes(bytes))
}

impl Record {
    pub fn reply_count(&self) -> usize { self.replies.len() }

    pub fn trace(
        self,
        branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
        prefix: &HashMap<BoardOnly, Ply>,
    ) -> Result<Trace, Failure> {
        let generator = MoveGenerator::standard();
        let mut start = branch.before.key.position();
        start.make_move_unchecked(branch.departure, generator.rules());
        let attacker = branch.before.key.audit_identity().1;
        let deadline = self.horizon.map(|h| branch.ply + Ply::from(h));
        let mut trace = Trace::new();
        let mut count = 0;
        let mut queue = VecDeque::new();
        let mut push = |position: &Position, ply, trace: &mut Trace, queue: &mut VecDeque<_>| {
            let key = board_only(position);
            if let std::collections::hash_map::Entry::Vacant(entry) = trace.entry(key) {
                let exit = prefix.get(&key).is_some_and(|&q| q < branch.ply);
                if !exit {
                    if count == self.vertices { return Err(Failure::uncovered(ply, "CP9 omits a reached position")); }
                    queue.push_back((position.clone(), ply, key));
                    count += 1;
                }
                entry.insert(Node { arrival: ply, order: count, exit, reply: None, generated: Match::default() });
            }
            Ok(())
        };
        push(&start, branch.ply, &mut trace, &mut queue)?;
        let mut replies = self.replies.into_iter();
        let mut moves = Vec::new();
        let mut scratch = Vec::new();
        while let Some((mut position, ply, key)) = queue.pop_front() {
            let at_horizon = deadline == Some(ply);
            if position.side_to_move() != attacker {
                let reply = replies.next().ok_or_else(|| Failure::uncovered(ply, "CP9 omits a defending reply"))?;
                if !generator.is_legal_move(&position, reply, &mut scratch, &mut moves) {
                    return Err(Failure::illegal_reply(ply, reply));
                }
                trace.get_mut(&key).expect("queued wire position").reply = Some(reply);
                if !at_horizon {
                    position.make_move_unchecked(reply, generator.rules());
                    push(&position, ply + 1, &mut trace, &mut queue)?;
                }
            } else if !at_horizon {
                moves.clear();
                generator.generate_moves(&position, &mut moves);
                let mut checks = CheckContext::default();
                moves.retain(|&mv| checks.gives_check(&position, &generator, mv));
                moves.sort_unstable_by_key(|&mv| encode_move(mv));
                for &mv in &moves {
                    let undo = position.make_move_unchecked(mv, generator.rules());
                    push(&position, ply + 1, &mut trace, &mut queue)?;
                    position.unmake_move(undo);
                }
            }
        }
        if replies.next().is_some() || count != self.vertices {
            return Err(Failure::new("public_counts_disagree", Some(branch.ply), format!(
                "CP9 records {} positions but the traversal reaches {count}, or replies remain", self.vertices,
            )));
        }
        Ok(trace)
    }
}

pub(super) fn replay(
    board: &Chu,
    branch: &Branch<'_, Chu, impl Fn(&Key) -> Option<Ply>>,
    trace: &Trace,
    horizon: Option<u32>,
) -> Result<(), Failure> {
    let deadline = horizon.map(|h| branch.ply + Ply::from(h));
    let mut seen = HashSet::new();
    let mut queue = VecDeque::new();
    let mut receive = |landing: Landing<Chu>, ply, queue: &mut VecDeque<(State<Chu>, Ply)>| {
        let state = match landing {
            Outcome::AttackerWin => return Err(Failure::new("public_line_loses", Some(ply), "the referee adjudicated an attacker win")),
            Outcome::SafeTerminal => return Ok(()),
            Outcome::Ongoing(state) => state,
        };
        if state.grace.is_none() && (branch.exit)(&state.key).is_some_and(|q| q < branch.ply) { return Ok(()); }
        if !trace.get(&state.key.audit_identity()).is_some_and(|node| !node.exit) {
            return Err(Failure::uncovered(ply, "the referee reached neither a public position nor a valid earlier line exit"));
        }
        if state.grace.is_some() || seen.insert(state.key.clone()) { queue.push_back((state, ply)); }
        Ok(())
    };
    let mut before = board.resume(&branch.before.key, branch.before.grace.as_deref());
    let mut charge = || Ok(());
    let landing = board.play(&mut before, branch.departure, &mut charge).map_err(|stop| Failure::referee(branch.ply, stop))?;
    receive(landing, branch.ply, &mut queue)?;
    while let Some((state, ply)) = queue.pop_front() {
        let mut cursor = board.resume(&state.key, state.grace.as_deref());
        match board.role(&state.key) {
            Role::Attack if deadline != Some(ply) => {
                let mut moves = board.attacks(&cursor);
                moves.sort_unstable_by_key(|&mv| encode_move(mv));
                for mv in moves {
                    let landing = board.play(&mut cursor, mv, &mut charge).map_err(|stop| Failure::referee(ply + 1, stop))?;
                    receive(landing, ply + 1, &mut queue)?;
                }
            }
            Role::Attack => {}
            Role::Defend => {
                let mv = trace.get(&state.key.audit_identity()).and_then(|node| node.reply)
                    .ok_or_else(|| Failure::uncovered(ply, "no public reply for the referee's position"))?;
                let landing = board.visit(&mut cursor, mv, &mut (), |_| Ok(()), |child, _| {
                    // CP9 requires an evasion even when no subsequent check is
                    // enumerated: at the horizon or one ply before it. At the
                    // horizon itself the reply's child is not in the stream.
                    let last_reply = deadline.is_some_and(|end| ply + 1 >= end);
                    let exposed = last_reply && board.can_capture_last_royal(child);
                    let follow = (!exposed && deadline != Some(ply)).then(|| board.state(child));
                    Ok((follow, exposed))
                }).map_err(|stop| match stop {
                    Stop::IllegalMove => Failure::illegal_reply(ply, mv),
                    other => Failure::referee(ply + 1, other),
                })?;
                match landing {
                    Outcome::Ongoing((_, true)) => return Err(Failure::new("public_line_loses", Some(ply + 1), "the horizon reply leaves all royal pieces capturable")),
                    Outcome::Ongoing((Some(state), false)) => receive(Outcome::Ongoing(state), ply + 1, &mut queue)?,
                    Outcome::Ongoing((None, false)) | Outcome::SafeTerminal => {},
                    Outcome::AttackerWin => receive(Outcome::AttackerWin, ply + 1, &mut queue)?,
                }
            }
        }
    }
    Ok(())
}
