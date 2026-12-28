//! 読み込んだ対局を分割し、回帰と龍馬の度数に別々の選択条件を適用する。
use std::collections::{BTreeMap, HashSet};

use super::{
    Error, Result,
    table::{Features, Layout, count_horses},
};
use crate::data::{Outcome, Sample, hash64, is_validation};
use minase::training::records::{
    Entry, Exclusion, Header, Origin, Outcome as GameOutcome, Reader, TeacherKind, Value,
};
use minase_core::{Color, Position};
use serde_json::{Value as Json, json};

#[derive(Default)]
struct Headers {
    first: Option<Header>,
    seeds: HashSet<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Split {
    Training,
    Selection,
    Decision,
}

pub(super) struct Point {
    pub(super) sample: Sample,
    pub(super) evaluation: i32,
    pub(super) features: Features,
}
pub(super) type Game = Box<[Point]>;

pub(super) struct Dataset {
    headers: Headers,
    pub(super) training: Vec<Game>,
    pub(super) selection: Vec<Game>,
    pub(super) decision: Vec<Game>,
    pub(super) horses: [u64; 144],
    pub(super) endings: BTreeMap<&'static str, u64>,
}

impl Default for Dataset {
    fn default() -> Self {
        Self {
            headers: Headers::default(),
            training: Vec::new(),
            selection: Vec::new(),
            decision: Vec::new(),
            horses: [0; 144],
            endings: BTreeMap::new(),
        }
    }
}

impl Headers {
    fn add(&mut self, h: &Header) -> Result<()> {
        if h.teacher_kind() != TeacherKind::AlphaBeta {
            return Err(Error::TeacherKind(h.teacher_kind()));
        }
        if let Some(first) = &self.first {
            if first.rules() != h.rules()
                || !first
                    .generation_commit()
                    .eq_ignore_ascii_case(h.generation_commit())
                || first.network_checksum() != h.network_checksum()
                || first.teacher_search_budget() != h.teacher_search_budget()
            {
                return Err(Error::MixedTeacher);
            }
        } else {
            self.first = Some(h.clone());
        }
        if !self.seeds.insert(h.seed()) {
            return Err(Error::DuplicateSeed(h.seed()));
        }
        Ok(())
    }
}

fn assignment(seed: u64, header: u64, game: u32) -> (Split, u64) {
    let h = hash64(seed ^ hash64(header, game), 0);
    let split = if is_validation(header, game) {
        Split::Decision
    } else if h.is_multiple_of(10) {
        Split::Selection
    } else {
        Split::Training
    };
    (split, h)
}

// GameRecord 保証の start + i は u16 に収まる。先に安価な条件で絞り、最大5件を評価値で選ぶ。
fn select(
    entries: &[Entry],
    start: u16,
    h: u64,
    mut evaluate: impl FnMut(usize) -> Result<i32>,
) -> Result<Vec<(usize, i32)>> {
    let mut indices: Vec<_> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let ply = start + i as u16;
            ((60..160).contains(&ply)
                && e.exclusion() == Exclusion::None
                && matches!(e.value(), Value::AlphaBeta(_)))
            .then_some(i)
        })
        .collect();
    indices.sort_unstable_by_key(|&i| (hash64(h, u32::from(start + i as u16)), i));
    let mut selected = Vec::new();
    for i in indices {
        let value = evaluate(i)?;
        if value.unsigned_abs() < 3000 {
            selected.push((i, value));
            if selected.len() == 5 {
                break;
            }
        }
    }
    selected.sort_unstable_by_key(|&(i, _)| i);
    Ok(selected)
}

impl Point {
    pub(super) fn target(&self) -> f64 {
        match self.sample.outcome() {
            Outcome::Win => 1.0,
            Outcome::Draw => 0.5,
            Outcome::Loss => 0.0,
        }
    }

    pub(super) fn band(&self) -> usize {
        usize::from((self.sample.ply() - 60) / 20)
    }

    pub(super) fn side(&self) -> usize {
        usize::from(self.sample.side_to_move() == Color::White)
    }
}

impl Dataset {
    pub(super) fn ingest(
        &mut self,
        raw: &[u8],
        seed: u64,
        layout: Layout,
        mut eval: impl FnMut(&Position) -> Result<i32>,
    ) -> Result<Json> {
        let mut reader = Reader::new(raw)?;
        let h = reader.header().clone();
        self.headers.add(&h)?;
        if h.game_count() == 0 {
            return Err(Error::EmptyTeacher);
        }
        let mut selected_games = 0_u64;
        let mut selected_positions = 0_u64;
        while let Some(game) = reader.read_game()? {
            let r = game.record();
            if r.origin() != Origin::RandomSelfplay {
                return Err(Error::Origin(r.game_number()));
            }
            let reason = match r.outcome() {
                GameOutcome::Game(_) => "game",
                GameOutcome::EvaluationAdjudication { .. } => "evaluation",
                GameOutcome::MateInThree { .. } => "mate_in_three",
                GameOutcome::MaxPlyDraw => "max_ply_draw",
                GameOutcome::NotFromGame => return Err(Error::MissingOutcome(r.game_number())),
            };
            *self.endings.entry(reason).or_default() += 1;
            let (split, hash) = assignment(seed, h.seed(), r.game_number());
            if split == Split::Training {
                for (i, p) in game.positions().iter().take(97).enumerate() {
                    count_horses(&mut self.horses, r.start_ply() + i as u16, p);
                }
            }
            let chosen = select(r.entries(), r.start_ply(), hash, |i| {
                eval(&game.positions()[i])
            })?;
            if chosen.is_empty() {
                continue;
            }
            selected_games += 1;
            selected_positions += chosen.len() as u64;
            let mut group = Vec::with_capacity(chosen.len());
            for (i, evaluation) in chosen {
                let position = &game.positions()[i];
                let Value::AlphaBeta(score) = r.entries()[i].value() else {
                    unreachable!("select requires an alpha-beta score")
                };
                let outcome = Outcome::from_record(r.outcome(), position.side_to_move())
                    .expect("NotFromGame rejected before selection");
                let sample = Sample::from_position(
                    position,
                    score,
                    outcome,
                    r.game_number(),
                    r.start_ply() + i as u16,
                    r.origin(),
                )?;
                group.push(Point {
                    sample,
                    evaluation,
                    features: Features::new(position, layout),
                });
            }
            match split {
                Split::Training => &mut self.training,
                Split::Selection => &mut self.selection,
                Split::Decision => &mut self.decision,
            }
            .push(group.into_boxed_slice());
        }
        Ok(json!({
            "rule_set":h.rules().to_string(), "generation_commit":h.generation_commit(),
            "network_checksum":crate::nn::hex(h.network_checksum()), "teacher_search_budget":h.teacher_search_budget(),
            "seed":h.seed(), "games":h.game_count(), "entries":h.entry_count(),
            "selected_games": selected_games, "selected_positions":selected_positions
        }))
    }

    pub(super) fn require_splits(&self) -> Result<()> {
        for (kind, groups) in [
            ("training", &self.training),
            ("tau selection", &self.selection),
            ("decision", &self.decision),
        ] {
            if groups.is_empty() {
                return Err(Error::EmptySplit(kind));
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests;
