use minase_core::{Bitboard, Color, Move, PieceCode, Position, Square};

use super::MateSolverError;

struct Entry {
    key: u64,
    remaining_plies: u32,
    next_move: Option<Move>,
    board: [PieceCode; 144],
    side: Color,
    lion_capture: Option<Square>,
    deferred: Bitboard,
}

const _: () = assert!(size_of::<Entry>() == 192);

impl Entry {
    fn new(key: u64, position: &Position, remaining_plies: u32, next_move: Option<Move>) -> Self {
        let mut board = [PieceCode::EMPTY; 144];
        for (piece, square) in board.iter_mut().zip(Square::all()) {
            *piece = position.piece_at(square).unwrap_or(PieceCode::EMPTY);
        }
        Self {
            key,
            remaining_plies,
            next_move,
            board,
            side: position.side_to_move(),
            lion_capture: position.lion_capture_square(),
            deferred: position.promotion_deferred(),
        }
    }

    fn matches(&self, position: &Position) -> bool {
        self.side == position.side_to_move()
            && self.lion_capture == position.lion_capture_square()
            && self.deferred == position.promotion_deferred()
            && self
                .board
                .iter()
                .zip(Square::all())
                .all(|(&piece, square)| {
                    piece == position.piece_at(square).unwrap_or(PieceCode::EMPTY)
                })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lookup {
    Miss,
    KeyCollision,
    Match {
        remaining_plies: u32,
        next_move: Option<Move>,
    },
}

impl Lookup {
    pub(super) fn remaining_plies(self) -> Option<u32> {
        match self {
            Self::Match {
                remaining_plies, ..
            } => Some(remaining_plies),
            Self::Miss | Self::KeyCollision => None,
        }
    }
}

#[derive(Default)]
pub(super) struct ReuseTable {
    // Each slot is an index into entries plus one; zero is empty.
    // The storage is reserved at construction but initialized on the first insert after each clear.
    slots: Vec<u32>,
    entries: Vec<Entry>,
    max_entries: usize,
}

impl ReuseTable {
    pub(super) fn with_budget(bytes: usize) -> Result<Self, MateSolverError> {
        Self::with_max_entries(
            (bytes / (size_of::<Entry>() + 2 * size_of::<u32>())).min(u32::MAX as usize),
        )
    }

    pub(super) fn with_max_entries(max_entries: usize) -> Result<Self, MateSolverError> {
        u32::try_from(max_entries).map_err(|_| MateSolverError::SizeOverflow)?;
        let slot_count = max_entries
            .checked_mul(2)
            .ok_or(MateSolverError::SizeOverflow)?;
        let mut slots = Vec::new();
        slots
            .try_reserve_exact(slot_count)
            .map_err(|_| MateSolverError::AllocationFailed)?;
        let mut entries = Vec::new();
        entries
            .try_reserve_exact(max_entries)
            .map_err(|_| MateSolverError::AllocationFailed)?;
        Ok(Self {
            slots,
            entries,
            max_entries,
        })
    }

    pub(super) fn can_record(&self) -> bool {
        self.max_entries != 0
    }

    pub(super) fn verified_bounds(&self) -> impl Iterator<Item = (u64, u32)> + '_ {
        self.entries
            .iter()
            .map(|entry| (entry.key, entry.remaining_plies))
    }

    pub(super) fn clear(&mut self) {
        self.slots.clear();
        self.entries.clear();
    }

    fn slot(&self, key: u64) -> usize {
        let mut index = (key % self.slots.len() as u64) as usize;
        loop {
            let slot = self.slots[index];
            if slot == 0 || self.entries[slot as usize - 1].key == key {
                return index;
            }
            index += 1;
            if index == self.slots.len() {
                index = 0;
            }
        }
    }

    pub(super) fn lookup(&self, key: u64, position: &Position) -> Lookup {
        if self.entries.is_empty() {
            return Lookup::Miss;
        }
        let slot = self.slots[self.slot(key)];
        if slot == 0 {
            return Lookup::Miss;
        }
        let entry = &self.entries[slot as usize - 1];
        if entry.matches(position) {
            Lookup::Match {
                remaining_plies: entry.remaining_plies,
                next_move: entry.next_move,
            }
        } else {
            Lookup::KeyCollision
        }
    }

    pub(super) fn insert(
        &mut self,
        key: u64,
        position: &Position,
        remaining_plies: u32,
        next_move: Option<Move>,
    ) {
        if self.entries.len() == self.max_entries {
            return;
        }
        if self.slots.is_empty() {
            self.slots.resize(2 * self.max_entries, 0);
        }
        let slot = self.slot(key);
        if self.slots[slot] != 0 {
            return;
        }
        self.entries
            .push(Entry::new(key, position, remaining_plies, next_move));
        self.slots[slot] = self.entries.len() as u32;
    }
}

#[cfg(test)]
mod tests {
    use minase_core::{Rules, notation::sfen::parse_extended_sfen, rules::parse_rule_set};

    use super::*;
    use crate::search::mate::MateSolver;

    impl ReuseTable {
        pub(in crate::search::mate) fn capacity_for_test(&self) -> (usize, usize) {
            let bytes = self.entries.capacity() * size_of::<Entry>()
                + self.slots.capacity() * size_of::<u32>();
            (self.max_entries, bytes)
        }
    }

    const BOARD: &str = "11k/12/4S7/12/12/12/12/12/12/12/12/K11";

    fn position(board: &str, state: &str) -> Position {
        let rules = Rules::from_codes(&parse_rule_set("L0,P1,R1,E2").unwrap()).unwrap();
        parse_extended_sfen(&format!("{board} {state}"), rules.moves)
            .unwrap()
            .restore_position()
            .unwrap()
    }

    #[test]
    fn budget_for_1024_mib_transposition_table_covers_1006632_records() {
        let bytes_per_record = size_of::<Entry>() + 2 * size_of::<u32>();
        // With a 1,024 MiB transposition table, the 3/16 share is 192 MiB.
        assert_eq!((192 * 1024 * 1024) / bytes_per_record, 1_006_632);
    }

    #[test]
    fn budget_must_cover_one_record_and_its_two_index_slots() {
        let a = position(BOARD, "b - 1");
        let bytes = size_of::<Entry>() + 2 * size_of::<u32>();
        let mut short = ReuseTable::with_budget(bytes - 1).unwrap();
        short.insert(7, &a, 5, None);
        assert_eq!(short.lookup(7, &a), Lookup::Miss);

        let mut exact = ReuseTable::with_budget(bytes).unwrap();
        let next_move = Some(minase_core::notation::usi::parse(&a, "8c8b").unwrap());
        exact.insert(7, &a, 5, next_move);
        exact.insert(8, &a, 6, None);
        assert_eq!(bytes, 200);
        assert_eq!(
            exact.lookup(7, &a),
            Lookup::Match {
                remaining_plies: 5,
                next_move
            }
        );
        assert_eq!(exact.lookup(8, &a), Lookup::Miss);
    }

    #[test]
    fn a_collision_at_the_last_slot_probes_from_the_first_slot() {
        let a = position(BOARD, "b - 1");
        let mut table = ReuseTable::with_max_entries(3).unwrap();
        table.insert(5, &a, 2, None);
        table.insert(11, &a, 3, None);
        assert_eq!(
            table.lookup(5, &a),
            Lookup::Match {
                remaining_plies: 2,
                next_move: None
            }
        );
        assert_eq!(
            table.lookup(11, &a),
            Lookup::Match {
                remaining_plies: 3,
                next_move: None
            }
        );
        assert_eq!(table.lookup(17, &a), Lookup::Miss);
    }

    #[test]
    fn one_key_keeps_its_first_record_even_with_room_for_more() {
        let mut table = ReuseTable::with_max_entries(3).unwrap();
        let a = position(BOARD, "b - 1");
        let b = position(BOARD, "w - 1");
        table.insert(7, &a, 5, None);
        table.insert(7, &a, 1, None);
        table.insert(7, &b, 3, None);
        assert_eq!(
            table.lookup(7, &a),
            Lookup::Match {
                remaining_plies: 5,
                next_move: None
            }
        );
        assert_eq!(table.lookup(7, &b), Lookup::KeyCollision);
        // The duplicate attempts must not consume either of the other two records.
        table.insert(13, &a, 7, None);
        table.insert(19, &b, 9, None);
        assert_eq!(
            table.lookup(13, &a),
            Lookup::Match {
                remaining_plies: 7,
                next_move: None
            }
        );
        assert_eq!(
            table.lookup(19, &b),
            Lookup::Match {
                remaining_plies: 9,
                next_move: None
            }
        );
    }

    #[test]
    fn a_full_table_refuses_new_keys_until_cleared() {
        let mut table = ReuseTable::with_max_entries(1).unwrap();
        let a = position(BOARD, "b - 1");
        table.insert(1, &a, 5, None);
        table.insert(3, &a, 7, None);
        assert_eq!(table.lookup(3, &a), Lookup::Miss);
        assert_eq!(
            table.lookup(1, &a),
            Lookup::Match {
                remaining_plies: 5,
                next_move: None
            }
        );
        table.clear();
        assert_eq!(table.lookup(1, &a), Lookup::Miss);
        table.insert(3, &a, 7, None);
        assert_eq!(
            table.lookup(3, &a),
            Lookup::Match {
                remaining_plies: 7,
                next_move: None
            }
        );
    }

    #[test]
    fn first_record_after_clear_does_not_expose_old_records() {
        let mut table = ReuseTable::with_max_entries(3).unwrap();
        let a = position(BOARD, "b - 1");
        table.insert(1, &a, 5, None);
        table.insert(7, &a, 7, None);

        table.clear();
        table.insert(3, &a, 9, None);

        assert_eq!(table.lookup(7, &a), Lookup::Miss);
        assert_eq!(
            table.lookup(3, &a),
            Lookup::Match {
                remaining_plies: 9,
                next_move: None
            }
        );
    }

    #[test]
    fn zero_budget_refuses_the_first_record() {
        let a = position(BOARD, "b - 1");
        let mut tiny_solver = MateSolver::with_entry_count(2).unwrap();
        for table in [
            &mut ReuseTable::with_max_entries(0).unwrap(),
            &mut tiny_solver.reuse,
        ] {
            table.insert(7, &a, 5, None);
            assert_eq!(table.lookup(7, &a), Lookup::Miss);
        }
    }

    #[test]
    fn each_snapshot_component_can_independently_disqualify_a_key_match() {
        let mut table = ReuseTable::with_max_entries(1).unwrap();
        let a = position(BOARD, "b - 1");
        table.insert(7, &a, 5, None);
        for different in [
            position(&BOARD.replace("4S7", "5S6"), "b - 1"),
            position(BOARD, "w - 1"),
            position(BOARD, "b 1a 1"),
            position(BOARD, "b - 1 8c"),
        ] {
            assert_eq!(table.lookup(7, &different), Lookup::KeyCollision);
        }
        assert_eq!(
            table.lookup(7, &a),
            Lookup::Match {
                remaining_plies: 5,
                next_move: None
            }
        );
    }
}
