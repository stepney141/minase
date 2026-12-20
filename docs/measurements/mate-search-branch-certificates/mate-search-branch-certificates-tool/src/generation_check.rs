use crate::graph::{Board, Branch, Ply, Visits};
use crate::hints::Hints;
use crate::verify::{Check, Checked, Claim, Rejection, Verifier, WalkOptions};

pub(crate) enum HintUse<'a, M> {
    Off,
    Read(&'a Hints<M>),
    Collect(&'a mut Hints<M>),
}

pub(crate) struct Candidate<'a, M> {
    pub(crate) hints: HintUse<'a, M>,
    pub(crate) reply_bytes: usize,
    pub(crate) trial: bool,
    pub(crate) record: Option<&'a mut Vec<M>>,
    pub(crate) allow_shared: bool,
}

impl<M> Default for Candidate<'_, M> {
    fn default() -> Self {
        Self { hints: HintUse::Off, reply_bytes: 0, trial: false, record: None, allow_shared: true }
    }
}

pub(crate) fn check<B: Board>(
    verifier: &mut Verifier<B::Key>,
    board: &B,
    branch: &Branch<'_, B, impl Fn(&B::Key) -> Option<Ply>>,
    replies: impl Fn(&B::Key) -> Option<B::Move>,
    claim: Claim,
    capacity: usize,
    visits: &mut Visits,
    mut candidate: Candidate<'_, B::Move>,
) -> Checked {
    let extra_bytes = match &candidate.hints {
        HintUse::Off => 0,
        HintUse::Read(table) => table.resource_bytes(),
        HintUse::Collect(table) => table.resource_bytes(),
    };
    let collect = matches!(candidate.hints, HintUse::Collect(_));
    let mut from_branch = Hints::new();
    let Check { result, mut stats } = verifier.walk(
        board, branch,
        WalkOptions {
            references: (!candidate.allow_shared).then_some(&[]),
            record_references: candidate.record.is_some(),
            reply_bytes: candidate.reply_bytes,
            extra_bytes,
            ..WalkOptions::new(claim, capacity)
        },
        visits,
        |key| Ok(replies(key)),
        |previous, reply, memory| {
            if let Some(record) = &mut candidate.record {
                memory.reserve_vec(record, 1)?;
                record.push(reply);
            }
            if collect { from_branch.add_checked(previous, reply, memory)?; }
            Ok(())
        },
    );
    stats.temporary_hint_bytes = from_branch.bytes();
    let result = result.and_then(|walk| {
        if candidate.trial { return Ok(()); }
        let (peak, published) = if let HintUse::Collect(table) = candidate.hints {
            let (additional, growth) = table.extend_growth(&from_branch).map_err(Rejection::from)?;
            let result = verifier.publish(walk, growth, |memory| table.reserve_extend(additional, memory));
            if result.1.is_ok() { table.extend(from_branch); }
            result
        } else {
            verifier.publish(walk, 0, |_| Ok(()))
        };
        stats.resources.peak_bytes = peak;
        published.map_err(Rejection::from)
    });
    Checked { result, stats }
}
