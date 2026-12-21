use std::collections::HashMap;
use std::hash::Hash;

use crate::graph::{Stop, table_bytes};
use crate::resources::{Memory, hash_bytes};

#[derive(Clone, Copy, Default, Eq, PartialEq)]
pub(crate) enum HintMode {
    #[default]
    Off,
    Line,
    Checked,
    LineAndChecked,
}

impl HintMode {
    pub(crate) fn line(self) -> bool {
        matches!(self, Self::Line | Self::LineAndChecked)
    }

    pub(crate) fn checked(self) -> bool {
        matches!(self, Self::Checked | Self::LineAndChecked)
    }

    pub(crate) fn code(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Line => "line",
            Self::Checked => "checked",
            Self::LineAndChecked => "line-and-checked",
        }
    }
}

pub(crate) struct Hints<M> {
    counts: HashMap<(M, M), u64>,
}

impl<M: Copy + Eq + Hash> Hints<M> {
    pub(crate) fn new() -> Self {
        Self {
            counts: HashMap::new(),
        }
    }

    pub(crate) fn add(&mut self, check: M, reply: M) -> Result<(), Stop> {
        if let Some(count) = self.counts.get_mut(&(check, reply)) {
            *count += 1;
        } else {
            self.counts.try_reserve(1).map_err(|_| Stop::Allocation)?;
            self.counts.insert((check, reply), 1);
        }
        Ok(())
    }

    pub(crate) fn add_checked(&mut self, check: M, reply: M, memory: &mut Memory) -> Result<(), Stop> {
        let pair = (check, reply);
        if let Some(count) = self.counts.get_mut(&pair) {
            *count += 1;
        } else {
            memory.reserve_map(&mut self.counts, 1)?;
            self.counts.insert(pair, 1);
        }
        Ok(())
    }

    pub(crate) fn extend_growth(&self, other: &Self) -> Result<(usize, usize), Stop> {
        let added = other.counts.keys().filter(|pair| !self.counts.contains_key(*pair)).count();
        Ok((added, Memory::map_growth(&self.counts, added)?))
    }

    pub(crate) fn reserve_extend(&mut self, added: usize, memory: &mut Memory) -> Result<(), Stop> {
        memory.reserve_map(&mut self.counts, added)
    }

    pub(crate) fn extend(&mut self, other: Self) {
        for (pair, count) in other.counts {
            *self.counts.entry(pair).or_default() += count;
        }
    }

    // Only legal moves are candidates. Preserve the generated order on ties.
    pub(crate) fn first(&self, check: M, legal: &[M]) -> Option<usize> {
        let mut best = None;
        let mut high = 0;
        for (i, &reply) in legal.iter().enumerate() {
            if let Some(&count) = self.counts.get(&(check, reply))
                && count > high
            {
                high = count;
                best = Some(i);
            }
        }
        best
    }

    pub(crate) fn len(&self) -> usize {
        self.counts.len()
    }

    pub(crate) fn resource_bytes(&self) -> usize {
        hash_bytes::<(M, M), u64>(self.counts.capacity())
    }

    pub(crate) fn bytes(&self) -> usize {
        table_bytes::<(M, M), u64>(self.counts.capacity())
    }
}
