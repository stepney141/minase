use minase_core::{PieceCode, Position};

use super::MateSolverError;
use super::packed::PositionIdentity;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Guarantee {
    Finite(u16),
    Unbounded,
}

impl Guarantee {
    pub(super) fn plus_one(self) -> Self {
        match self {
            Self::Finite(plies) => Self::Finite(plies.saturating_add(1)),
            Self::Unbounded => Self::Unbounded,
        }
    }
}

struct Record {
    key: u64,
    identity: PositionIdentity,
    piece_start: u32,
    guarantee: Guarantee,
}

const FIXED_BYTES: usize = size_of::<Record>() + 2 * size_of::<u32>();
const TYPICAL_PIECES: usize = 40;
const BOARD_SQUARES: usize = 144;
const _: () = assert!(FIXED_BYTES == 80 && size_of::<PieceCode>() == 1);

fn face_capacity(bytes: usize) -> (usize, usize) {
    let records = (bytes / (FIXED_BYTES + TYPICAL_PIECES))
        .min(bytes.saturating_sub(BOARD_SQUARES) / FIXED_BYTES);
    let pieces = if records == 0 {
        0
    } else {
        bytes - records * FIXED_BYTES
    };
    (records, pieces)
}

fn reserve<T>(count: usize) -> Result<Vec<T>, MateSolverError> {
    let mut storage = Vec::new();
    storage
        .try_reserve_exact(count)
        .map_err(|_| MateSolverError::AllocationFailed)?;
    Ok(storage)
}

struct Face {
    // Each slot is a record index plus one; zero is empty.
    slots: Vec<u32>,
    records: Vec<Record>,
    pieces: Vec<PieceCode>,
}

impl Face {
    fn reserve(records: usize, pieces: usize) -> Result<Self, MateSolverError> {
        let slots = records
            .checked_mul(2)
            .ok_or(MateSolverError::SizeOverflow)?;
        Ok(Self {
            slots: reserve(slots)?,
            records: reserve(records)?,
            pieces: reserve(pieces)?,
        })
    }

    fn clear(&mut self) {
        if !self.records.is_empty() {
            self.slots.fill(0);
            self.records.clear();
            self.pieces.clear();
        }
    }

    fn bucket(&self, key: u64) -> usize {
        (key % self.slots.len() as u64) as usize
    }

    fn find(&self, key: u64, position: &Position) -> (usize, Option<usize>) {
        let mut slot = self.bucket(key);
        loop {
            let index = self.slots[slot];
            if index == 0 {
                return (slot, None);
            }
            let index = index as usize - 1;
            let record = &self.records[index];
            if record.key == key
                && record.identity.matches(position, |offset| {
                    self.pieces[record.piece_start as usize + offset]
                })
            {
                return (slot, Some(index));
            }
            slot += 1;
            if slot == self.slots.len() {
                slot = 0;
            }
        }
    }
}

pub(super) struct LowerBoundTable {
    // New face first, old face second.
    faces: [Face; 2],
    max_records: usize,
    max_pieces: usize,
}

impl LowerBoundTable {
    pub(super) fn with_budget(bytes: usize) -> Result<Self, MateSolverError> {
        let (records, pieces) = face_capacity(bytes / 2);
        Self::reserve(records, pieces)
    }

    fn reserve(max_records: usize, max_pieces: usize) -> Result<Self, MateSolverError> {
        u32::try_from(max_records).map_err(|_| MateSolverError::SizeOverflow)?;
        u32::try_from(max_pieces).map_err(|_| MateSolverError::SizeOverflow)?;
        Ok(Self {
            faces: [
                Face::reserve(max_records, max_pieces)?,
                Face::reserve(max_records, max_pieces)?,
            ],
            max_records,
            max_pieces,
        })
    }

    pub(super) fn clear(&mut self) {
        for face in &mut self.faces {
            face.clear();
        }
    }

    pub(super) fn lookup(&self, key: u64, position: &Position) -> Option<Guarantee> {
        self.faces
            .iter()
            .filter(|face| !face.records.is_empty())
            .find_map(|face| {
                let (_, record) = face.find(key, position);
                record.map(|index| face.records[index].guarantee)
            })
    }

    pub(super) fn insert(&mut self, key: u64, position: &Position, guarantee: Guarantee) {
        if self.max_records == 0 {
            return;
        }
        let new = &self.faces[0];
        let found = (!new.records.is_empty()).then(|| new.find(key, position));
        let existing = found
            .and_then(|(_, record)| record)
            .map(|index| (0, index))
            .or_else(|| {
                let old = &self.faces[1];
                if old.records.is_empty() {
                    None
                } else {
                    old.find(key, position).1.map(|index| (1, index))
                }
            });
        if let Some((face, index)) = existing {
            let bound = &mut self.faces[face].records[index].guarantee;
            *bound = (*bound).max(guarantee);
            return;
        }

        let identity = PositionIdentity::new(position);
        let slot = if new.records.len() == self.max_records
            || self.max_pieces - new.pieces.len() < identity.piece_count()
        {
            self.faces[1].clear();
            self.faces.swap(0, 1);
            None
        } else {
            found.map(|(slot, _)| slot)
        };
        let face = &mut self.faces[0];
        // Reservation leaves both indexes untouched. Only initialize the face being used.
        if face.slots.is_empty() {
            face.slots.resize(2 * self.max_records, 0);
        }
        let slot = slot.unwrap_or_else(|| face.bucket(key));
        let piece_start = face.pieces.len() as u32;
        face.pieces.extend(identity.pieces(position));
        face.records.push(Record {
            key,
            identity,
            piece_start,
            guarantee,
        });
        face.slots[slot] = face.records.len() as u32;
    }
}

#[cfg(test)]
mod tests;
