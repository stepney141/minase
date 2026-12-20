//! Read-only replay for comparisons. Original certificate numbers remain
//! intact, including the gaps left by removing dependents.

use super::*;
use crate::verify::WitnessRule;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeRequest {
    pub upto: u64,
    pub branch: BranchId,
    pub exclude_dependents: bool,
    pub witness_rule: WitnessRule,
}

fn exclusions(records: &[BranchRecord], branch: BranchId) -> Vec<u64> {
    let mut excluded = Vec::new();
    for record in records {
        if record.branch == branch || record.references.iter().any(|id| excluded.binary_search(id).is_ok()) {
            excluded.push(record.number);
        }
    }
    excluded
}

pub fn start_probe(
    dir: &Path,
    manifest: &Manifest,
    request: ProbeRequest,
    observe: impl FnMut(Move, Move, &mut Memory) -> Result<(), Stop>,
) -> Result<(Session, Vec<u64>), Error> {
    let records = usize::try_from(request.upto).ok().and_then(|upto| manifest.certificates.get(..upto))
        .ok_or(Error::ProbeCutoff { upto: request.upto, available: manifest.certificates.len() })?;
    if !manifest.branches.contains(&request.branch) { return Err(Error::UnknownBranch(request.branch)); }
    if !request.exclude_dependents && manifest.certificates.iter().any(|record| record.branch == request.branch) {
        return Err(Error::OwnProof(request.branch));
    }
    let mut session = Session::start(dir, manifest, manifest.upper.is_none())?;
    if request.witness_rule == WitnessRule::LineReach {
        session.verifier.track_line_reach().map_err(Rejection::from)?;
    }
    let excluded = if request.exclude_dependents { exclusions(records, request.branch) } else { Vec::new() };
    // Old proofs have a canonical visitation order under Ply, not under
    // the rule under comparison. Only the new trial changes its rule.
    session.replay_records(dir, records, &excluded, observe)?;
    session.verifier.use_witness_rule(request.witness_rule).map_err(Rejection::from)?;
    Ok((session, excluded))
}

impl Session {
    pub fn verify_trial(&mut self, file: &Path, branch: BranchId) -> Result<(), Error> {
        self.verify_file(file, self.accepted.len() as u64 + 1, None, Some(branch), |_, _, _| Ok(()))
    }
}

pub struct ExitCounts {
    pub plies: Vec<Ply>,
    // Counts by ply, by line reach, and by both rules, for each row.
    pub counts: Vec<[usize; 3]>,
}

pub fn count_exits(dir: &Path, manifest: &Manifest) -> Result<ExitCounts, Error> {
    let mut session = Session::start(dir, manifest, manifest.upper.is_none())?;
    session.verifier.track_line_reach().map_err(Rejection::from)?;
    session.replay(dir, manifest, |_, _, _| Ok(()))?;
    let mut plies: Vec<_> = session.branches.iter().map(|branch| branch.ply).collect();
    plies.dedup();
    let counts = session.verifier.exit_counts(&plies);
    Ok(ExitCounts { plies, counts })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::puzzle::decode_move;

    #[test]
    fn excludes_direct_and_indirect_dependents_without_removing_their_other_sources() {
        let mv = decode_move([1, 2, 144, 0]).unwrap();
        let record = |number, references| BranchRecord { number, branch: BranchId::new(number, mv), references,
            file: branch_name(number), sha256: String::new(), kind: Kind::Closed, vertices: 0, replies: 0 };
        let records = [record(1, vec![]), record(2, vec![]), record(3, vec![1, 2]), record(4, vec![2]), record(5, vec![3, 4])];
        assert_eq!(exclusions(&records, records[0].branch), [1, 3, 5]);
        assert_eq!(exclusions(&records[..4], records[0].branch), [1, 3]);
    }
}
