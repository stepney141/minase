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

#[derive(Clone, Copy)]
pub(super) struct Entry {
    // Keep the upper 48 key bits and put the generation in the low 16 bits.
    tag: u64,
    numbers: Numbers,
}

const _: () = assert!(size_of::<Entry>() == 16);

impl Entry {
    const EMPTY: Self = Self {
        tag: 0,
        numbers: Numbers { pn: 0, dn: 0 },
    };
}

pub(super) struct Table {
    entries: Vec<Entry>,
    mask: usize,
    generation: u16,
}

impl Table {
    pub(super) fn new(count: usize) -> Result<Self, MateSolverError> {
        assert!(count.is_power_of_two());
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(count)
            .map_err(|_| MateSolverError::AllocationFailed)?;
        entries.resize(count, Entry::EMPTY);
        Ok(Self {
            entries,
            mask: count - 1,
            generation: 0,
        })
    }

    pub(super) fn advance(&mut self) {
        if self.generation == u16::MAX {
            self.entries.fill(Entry::EMPTY);
            self.generation = 1;
        } else {
            self.generation += 1;
        }
    }

    pub(super) fn lookup(&self, key: u64) -> Option<Numbers> {
        let entry = self.entries[key as usize & self.mask];
        (self.generation != 0 && entry.tag == self.tag(key)).then_some(entry.numbers)
    }

    // Returns true only when a solved value was lost to another current solved key.
    pub(super) fn store(&mut self, key: u64, numbers: Numbers) -> bool {
        debug_assert!(self.generation != 0);
        let tag = self.tag(key);
        let entry = &mut self.entries[key as usize & self.mask];
        if entry.tag as u16 == self.generation && entry.numbers.claim().is_some() {
            if numbers.claim().is_none() {
                return false;
            }
            if entry.tag != tag {
                return true;
            }
        }
        *entry = Entry { tag, numbers };
        false
    }

    fn tag(&self, key: u64) -> u64 {
        (key & !u64::from(u16::MAX)) | u64::from(self.generation)
    }
}

pub(super) fn search_key(position: &Position) -> u64 {
    position.zobrist() ^ position.rights_zobrist()
}
