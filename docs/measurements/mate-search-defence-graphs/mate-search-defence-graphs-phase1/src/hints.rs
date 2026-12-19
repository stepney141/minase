use std::collections::HashMap;
use std::hash::Hash;

use crate::graph::table_bytes;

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

    pub(crate) fn add(&mut self, check: M, reply: M) {
        *self.counts.entry((check, reply)).or_default() += 1;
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

    pub(crate) fn bytes(&self) -> usize {
        table_bytes::<(M, M), u64>(self.counts.capacity())
    }
}
