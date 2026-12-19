// The table keeps at most one solved slot and one work slot per position.
// Only the solved bounds can answer whether mate is possible within a given limit.
// Bounded and unbounded queries in one generation share the work slot, but the
// solver advances the generation when it switches to the bounded phase.

use minase_core::Position;

use super::MateSolverError;
use super::verifier::Claim;

pub(super) const INF: u32 = u32::MAX / 2;
pub(super) const FINITE_MAX: u32 = INF - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Numbers {
    pub(super) pn: u32,
    pub(super) dn: u32,
}

impl Numbers {
    pub(super) const UNEXPANDED: Self = Self { pn: 1, dn: 1 };
    pub(super) const PROVED: Self = Self { pn: 0, dn: INF };
    pub(super) const DISPROVED: Self = Self { pn: INF, dn: 0 };
    pub(super) const UNBOUNDED: Self = Self { pn: INF, dn: INF };

    pub(super) fn claim(self) -> Option<Claim> {
        if self.pn == 0 {
            Some(Claim::Proof)
        } else if self.dn == 0 {
            Some(Claim::Disproof)
        } else {
            None
        }
    }

    pub(super) fn reaches(self, thresholds: Self) -> bool {
        self.pn >= thresholds.pn || self.dn >= thresholds.dn
    }

    // At an AND node the disproof number is minimized and the proof numbers are summed.
    pub(super) fn oriented(self, attacking: bool) -> Self {
        if attacking {
            self
        } else {
            Self {
                pn: self.dn,
                dn: self.pn,
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Record {
    pub(super) numbers: Numbers,
    pub(super) height: Option<u32>,
}

impl Record {
    pub(super) const UNEXPANDED: Self = Self::unresolved(Numbers::UNEXPANDED);

    pub(super) const fn unresolved(numbers: Numbers) -> Self {
        Self {
            numbers,
            height: None,
        }
    }

    pub(super) const fn solved(claim: Claim, height: u32) -> Self {
        Self {
            numbers: match claim {
                Claim::Proof => Numbers::PROVED,
                Claim::Disproof => Numbers::DISPROVED,
            },
            height: Some(height),
        }
    }
}

const FIELD_BITS: u32 = 14;
const FIELD_MASK: u64 = (1 << FIELD_BITS) - 1;
const SOLVED_BIT: u64 = 1 << FIELD_BITS;
const GENERATION_SHIFT: u32 = FIELD_BITS + 1;
const GENERATION_MASK: u8 = 0x7f;
const TAG_SHIFT: u32 = GENERATION_SHIFT + 7;
const UNLIMITED: u32 = FIELD_MASK as u32;
const _: () = assert!(super::MAX_PLY + 1 < UNLIMITED);

#[derive(Clone, Copy)]
pub(super) struct Entry {
    // High to low: 42-bit position tag, 7-bit generation, solved bit, 14-bit field.
    // Only solved slots use the 14-bit field: it holds the lower bound plus one,
    // with zero for no lower bound and all ones for unconditional disproof.
    header: u64,
    // Solved: proof and disproof heights plus one, or 0 if absent.
    // Work: proof and disproof numbers.
    proof: u32,
    disproof: u32,
}

const _: () = assert!(size_of::<Entry>() == 16);

impl Entry {
    const EMPTY: Self = Self {
        header: 0,
        proof: 0,
        disproof: 0,
    };

    fn matches(self, tag: u64) -> bool {
        self.header >> GENERATION_SHIFT == tag >> GENERATION_SHIFT
    }

    fn generation(self) -> u8 {
        (self.header >> GENERATION_SHIFT) as u8 & GENERATION_MASK
    }

    fn is_solved(self) -> bool {
        self.header & SOLVED_BIT != 0
    }

    fn field(self) -> u32 {
        (self.header & FIELD_MASK) as u32
    }

    fn solved_at(self, remaining: u32) -> Option<(Record, bool)> {
        if self.proof != 0 && (remaining == UNLIMITED || self.proof - 1 <= remaining) {
            Some((Record::solved(Claim::Proof, self.proof - 1), false))
        } else {
            let lower = self.field();
            (lower == UNLIMITED || remaining < lower).then(|| {
                (
                    Record::solved(Claim::Disproof, self.disproof - 1),
                    lower != UNLIMITED,
                )
            })
        }
    }

    fn update_bound(&mut self, claim: Claim, height: u32, lower: u32) {
        let height = height + 1;
        // Approximate claims can conflict. Keep the side just written.
        match claim {
            Claim::Proof => {
                if self.proof == 0 || height < self.proof {
                    self.proof = height;
                }
                if self.field() == UNLIMITED || self.proof <= self.field() {
                    self.header &= !FIELD_MASK;
                    self.disproof = 0;
                }
            }
            Claim::Disproof => {
                let previous = self.field();
                if lower > previous {
                    self.header = (self.header & !FIELD_MASK) | u64::from(lower);
                    self.disproof = height;
                } else if lower == previous {
                    self.disproof = self.disproof.min(height);
                }
                if self.field() == UNLIMITED || self.proof <= self.field() {
                    self.proof = 0;
                }
            }
        }
    }
}

pub(super) struct Table {
    entries: Vec<Entry>,
    ways: usize,
    set_mask: usize,
    generation: u8,
}

impl Table {
    pub(super) fn new(count: usize) -> Result<Self, MateSolverError> {
        assert!(count.is_power_of_two());
        let ways = count.min(4);
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| MateSolverError::AllocationFailed)?;
        entries.resize(count, Entry::EMPTY);
        Ok(Self {
            entries,
            ways,
            set_mask: count / ways - 1,
            generation: 0,
        })
    }

    pub(super) fn advance(&mut self) {
        if self.generation == GENERATION_MASK {
            self.entries.fill(Entry::EMPTY);
            self.generation = 1;
        } else {
            self.generation += 1;
        }
    }

    pub(super) fn lookup(&self, key: u64) -> Option<Record> {
        self.lookup_for(key, UNLIMITED).map(|(record, _)| record)
    }

    pub(super) fn lookup_bounded(&self, key: u64, remaining: u32) -> Option<(Record, bool)> {
        self.lookup_for(key, remaining)
    }

    fn lookup_for(&self, key: u64, remaining: u32) -> Option<(Record, bool)> {
        if self.generation == 0 {
            return None;
        }
        let tag = self.tag(key);
        let base = self.set_start(key);
        let mut estimate = None;
        for &entry in &self.entries[base..base + self.ways] {
            if !entry.matches(tag) {
                continue;
            }
            if entry.is_solved() {
                if let Some(solved) = entry.solved_at(remaining) {
                    return Some(solved);
                }
            } else {
                estimate = Some((
                    Record::unresolved(Numbers {
                        pn: entry.proof,
                        dn: entry.disproof,
                    }),
                    false,
                ));
            }
        }
        estimate
    }

    // Store methods return true only when a solved value could not be stored.
    pub(super) fn store(&mut self, key: u64, record: Record) -> bool {
        self.store_for(key, UNLIMITED, record, false)
    }

    pub(super) fn store_bounded(
        &mut self,
        key: u64,
        remaining: u32,
        record: Record,
        cutoff: bool,
    ) -> bool {
        self.store_for(key, remaining, record, cutoff)
    }

    fn store_for(&mut self, key: u64, remaining: u32, record: Record, cutoff: bool) -> bool {
        debug_assert_ne!(self.generation, 0);
        let base = self.set_start(key);
        let tag = self.tag(key);
        let set = &mut self.entries[base..base + self.ways];
        let claim = record.numbers.claim();
        let mut empty = None;
        let mut stale = None;
        let mut work = None;
        let mut matched = None;
        for (index, &entry) in set.iter().enumerate() {
            if entry.header == 0 {
                empty.get_or_insert(index);
            } else if entry.generation() != self.generation {
                stale.get_or_insert(index);
            } else if entry.is_solved() {
                if entry.matches(tag) {
                    if claim.is_some() {
                        matched = Some(index);
                        break;
                    }
                    if entry.solved_at(remaining).is_some() {
                        return false;
                    }
                }
            } else {
                if claim.is_none() && entry.matches(tag) {
                    matched = Some(index);
                    // A later solved slot may already cover the requested depth.
                }
                work.get_or_insert(index);
            }
        }

        let Some(index) = matched.or(empty).or(stale).or(work) else {
            return claim.is_some();
        };
        if let Some(claim) = claim {
            if matched.is_none() {
                set[index] = Entry {
                    header: tag | SOLVED_BIT,
                    ..Entry::EMPTY
                };
            }
            set[index].update_bound(
                claim,
                record.height.expect("a solved record has a height"),
                if cutoff { remaining + 1 } else { UNLIMITED },
            );
            let solved = set[index];
            // The first uncovered ply is the encoded lower bound, and the first
            // proved ply is the encoded proof minus one. Equal endpoints leave no gap.
            // An unbounded search makes only unbounded queries in its generation, so
            // its proof supersedes work even when some finite depths remain unresolved.
            // The caller advances the generation before switching to bounded queries.
            if solved.field() == UNLIMITED
                || solved.proof == solved.field() + 1
                || (remaining == UNLIMITED && solved.proof != 0)
            {
                for entry in set {
                    if entry.matches(tag) && !entry.is_solved() {
                        *entry = Entry::EMPTY;
                        break;
                    }
                }
            }
        } else {
            set[index] = Entry {
                header: tag,
                proof: record.numbers.pn,
                disproof: record.numbers.dn,
            };
        }
        false
    }

    fn set_start(&self, key: u64) -> usize {
        set_index(key, self.set_mask) * self.ways
    }

    fn tag(&self, key: u64) -> u64 {
        position_tag(key) | (u64::from(self.generation) << GENERATION_SHIFT)
    }
}

fn set_index(key: u64, mask: usize) -> usize {
    key as usize & mask
}

fn position_tag(key: u64) -> u64 {
    // Fold bits 14–21 into the top byte, then keep only the high 42 bits.
    let folded = key ^ (((key >> 14) & 0xff) << 56);
    folded & (u64::MAX << TAG_SHIFT)
}

pub(super) fn search_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}

#[cfg(test)]
mod tests;
