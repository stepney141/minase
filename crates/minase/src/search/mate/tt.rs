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

#[derive(Clone, Copy)]
pub(super) struct Entry {
    // Keep the upper 50 key bits and put the generation in the low 14 bits.
    tag: u64,
    raw_pn: u32,
    raw_dn: u32,
}

const _: () = assert!(size_of::<Entry>() == 16);

const GENERATION_BITS: u32 = 14;
const GENERATION_MASK: u16 = (1 << GENERATION_BITS) - 1;

// For a cutoff disproof, raw_pn holds a marker, 14 bits of remaining plies,
// and 17 bits for the disproof height plus one. An ordinary disproof never uses bit 31.
const CUTOFF_MARK: u32 = 1 << 31;
const CUTOFF_HEIGHT_BITS: u32 = 17;
const CUTOFF_HEIGHT_MASK: u32 = (1 << CUTOFF_HEIGHT_BITS) - 1;
const CUTOFF_REMAINING_MASK: u32 = 0x3fff;
const _: () = assert!(super::MAX_PLY <= CUTOFF_REMAINING_MASK);

impl Entry {
    const EMPTY: Self = Self {
        tag: 0,
        raw_pn: 0,
        raw_dn: 0,
    };

    fn is_solved(&self) -> bool {
        self.raw_pn == 0 || self.raw_dn == 0
    }

    fn cutoff_remaining(&self) -> Option<u32> {
        (self.raw_dn == 0 && self.raw_pn & CUTOFF_MARK != 0)
            .then_some((self.raw_pn & !CUTOFF_MARK) >> CUTOFF_HEIGHT_BITS)
    }

    // A zero identifies the claim; the other field stores height plus one.
    fn record(&self) -> Record {
        if self.raw_pn == 0 {
            Record::solved(Claim::Proof, self.raw_dn - 1)
        } else if self.raw_dn == 0 {
            Record::solved(Claim::Disproof, self.raw_pn - 1)
        } else {
            Record::unresolved(Numbers {
                pn: self.raw_pn,
                dn: self.raw_dn,
            })
        }
    }
}

pub(super) struct Table {
    entries: Vec<Entry>,
    ways: usize,
    set_mask: usize,
    generation: u16,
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
        self.entry_for(key).map(Entry::record)
    }

    // Returns true when a solved value could not be stored.
    pub(super) fn store(&mut self, key: u64, record: Record) -> bool {
        let tag = self.tag(key);
        let claim = record.numbers.claim();
        let Some(entry) = self.entry_for_store(key, tag) else {
            return claim.is_some();
        };
        if entry.tag == tag && entry.is_solved() {
            let Some(claim) = claim else {
                return false;
            };
            if entry.cutoff_remaining().is_some() {
                return true;
            }
            let old = entry.record();
            if old.numbers.claim() == Some(claim) && old.height <= record.height {
                return false;
            }
        }
        let (raw_pn, raw_dn) = match claim {
            Some(claim) => {
                let height = record.height.expect("a solved record has a height");
                let encoded = height.min(FINITE_MAX) + 1;
                match claim {
                    Claim::Proof => (0, encoded),
                    Claim::Disproof => (encoded, 0),
                }
            }
            None => (record.numbers.pn, record.numbers.dn),
        };
        *entry = Entry {
            tag,
            raw_pn,
            raw_dn,
        };
        false
    }

    pub(super) fn lookup_bounded(&self, key: u64, remaining: u32) -> Option<(Record, bool)> {
        if let Some(entry) = self.entry_for(key)
            && entry.raw_pn & CUTOFF_MARK == 0
            && (entry.raw_dn == 0 || entry.raw_pn == 0 && entry.raw_dn - 1 <= remaining)
        {
            return Some((entry.record(), false));
        }

        let entry = self.entry_for(bounded_key(key, remaining))?;
        if entry.raw_dn == 0 {
            return (entry.cutoff_remaining() == Some(remaining)).then(|| {
                let height = (entry.raw_pn & CUTOFF_HEIGHT_MASK) - 1;
                (Record::solved(Claim::Disproof, height), true)
            });
        }
        (entry.raw_pn != 0 && entry.raw_pn & CUTOFF_MARK == 0).then(|| (entry.record(), false))
    }

    fn set_start(&self, key: u64) -> usize {
        (key as usize & self.set_mask) * self.ways
    }

    fn entry_for(&self, key: u64) -> Option<&Entry> {
        if self.generation == 0 {
            return None;
        }
        let tag = self.tag(key);
        let base = self.set_start(key);
        self.entries[base..base + self.ways]
            .iter()
            .find(|entry| entry.tag == tag)
    }

    fn entry_for_store(&mut self, key: u64, tag: u64) -> Option<&mut Entry> {
        debug_assert!(self.generation != 0);
        let base = self.set_start(key);
        let entries = &mut self.entries[base..base + self.ways];
        if let Some(index) = entries.iter().position(|entry| entry.tag == tag) {
            return Some(&mut entries[index]);
        }

        let way_mask = self.ways - 1;
        let start = (key >> GENERATION_BITS) as usize & way_mask;
        let mut unresolved = None;
        for offset in 0..self.ways {
            let index = (start + offset) & way_mask;
            let entry = &entries[index];
            if entry.tag as u16 & GENERATION_MASK != self.generation {
                return Some(&mut entries[index]);
            }
            if unresolved.is_none() && !entry.is_solved() {
                unresolved = Some(index);
            }
        }
        unresolved.map(|index| &mut entries[index])
    }

    pub(super) fn store_bounded(
        &mut self,
        key: u64,
        remaining: u32,
        record: Record,
        repetition_dependent: bool,
        cutoff_dependent: bool,
    ) -> bool {
        if repetition_dependent {
            self.store(bounded_key(key, remaining), Record::UNEXPANDED);
            return false;
        }
        match record.numbers.claim() {
            Some(Claim::Disproof) if cutoff_dependent => self.store_cutoff(
                bounded_key(key, remaining),
                remaining,
                record.height.expect("a solved record has a height"),
            ),
            Some(_) => self.store(key, record),
            None => self.store(bounded_key(key, remaining), record),
        }
    }

    fn store_cutoff(&mut self, key: u64, remaining: u32, height: u32) -> bool {
        assert!(remaining <= CUTOFF_REMAINING_MASK);
        let tag = self.tag(key);
        let Some(entry) = self.entry_for_store(key, tag) else {
            return true;
        };
        let encoded_height = height.min(CUTOFF_HEIGHT_MASK - 1) + 1;
        if entry.tag == tag && entry.is_solved() {
            if entry.cutoff_remaining() != Some(remaining) {
                return true;
            }
            if entry.raw_pn & CUTOFF_HEIGHT_MASK <= encoded_height {
                return false;
            }
        }
        *entry = Entry {
            tag,
            raw_pn: CUTOFF_MARK | (remaining << CUTOFF_HEIGHT_BITS) | encoded_height,
            raw_dn: 0,
        };
        false
    }

    fn tag(&self, key: u64) -> u64 {
        (key & !u64::from(GENERATION_MASK)) | u64::from(self.generation)
    }
}

// The odd multiplier and rotation map distinct remaining ply counts to distinct
// nonzero masks, mixing them into both the set index and the stored tag.
pub(super) fn bounded_key(key: u64, remaining: u32) -> u64 {
    key ^ (u64::from(remaining) + 1)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .rotate_left(17)
}

pub(super) fn search_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}

#[cfg(test)]
mod tests;
