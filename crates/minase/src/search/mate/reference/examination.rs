use super::{
    CheckCondition, Color, Line, MateRules, Move, MoveGenerator, Position, bounded_mate_with,
    can_capture_royals, finish_score, is_attack_candidate_with,
};

#[derive(Debug, PartialEq, Eq)]
pub(in crate::search::mate) struct BestLine {
    pub(in crate::search::mate) moves: Vec<Move>,
    // Includes the diagram at index 0 and the terminal position at index N.
    pub(in crate::search::mate) positions: Vec<Position>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::search::mate) enum NoteKind {
    Variation { merge: Option<usize> },
    PenultimateVariation { merge: Option<usize>, escapes: bool },
    Cook,
    NonUnique { merge: usize },
    FinalCook,
    // Production reports an upper bound: reference plies <= bound <= query limit.
    LongCook { plies: u32 },
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::search::mate) struct Note {
    pub(in crate::search::mate) ply: usize,
    pub(in crate::search::mate) mv: Move,
    pub(in crate::search::mate) kind: NoteKind,
    // Suffix from P_p, including the branch move.
    pub(in crate::search::mate) continuation: Vec<Move>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(in crate::search::mate) struct Notes {
    pub(in crate::search::mate) entries: Vec<Note>,
    pub(in crate::search::mate) not_same_length: usize,
    pub(in crate::search::mate) short_variations: usize,
    pub(in crate::search::mate) ignored_final_replies: usize,
}

pub(in crate::search::mate) struct Examination {
    pub(in crate::search::mate) plies: u32,
    pub(in crate::search::mate) lines: Vec<BestLine>,
    pub(in crate::search::mate) principal: usize,
    pub(in crate::search::mate) notes: Notes,
}

pub(in crate::search::mate) fn examine(
    position: &Position,
    rules: MateRules,
    condition: CheckCondition,
    max_ply: u32,
    extra_plies: u32,
) -> Option<Examination> {
    let attacker = position.side_to_move();
    let oracle = Oracle {
        attacker,
        condition,
        generator: MoveGenerator::new(rules.moves),
    };
    let mut root = Line::new(position, rules);
    let plies = root.shortest_with(attacker, max_ply, condition)?;
    let mut lines = Vec::new();
    oracle.enumerate(&mut root, plies, &mut Vec::new(), &mut lines);
    let principal = select_main(&lines, attacker);
    let notes = oracle.notes(&mut root, plies, &lines, principal, extra_plies);
    Some(Examination {
        plies,
        lines,
        principal,
        notes,
    })
}

pub(in crate::search::mate) fn notes_for_line(
    position: &Position,
    rules: MateRules,
    condition: CheckCondition,
    examination: &Examination,
    main: &[Move],
    extra_plies: u32,
) -> Option<Notes> {
    let index = examination
        .lines
        .iter()
        .position(|path| path.moves == main)?;
    let oracle = Oracle {
        attacker: position.side_to_move(),
        condition,
        generator: MoveGenerator::new(rules.moves),
    };
    Some(oracle.notes(
        &mut Line::new(position, rules),
        examination.plies,
        &examination.lines,
        index,
        extra_plies,
    ))
}

// Depth-first enumeration preserves the lexicographic order of generated moves.
pub(super) fn select_main(lines: &[BestLine], attacker: Color) -> usize {
    lines
        .iter()
        .enumerate()
        .min_by_key(|(_, path)| finish_score(path.positions.last().unwrap(), attacker))
        .expect("a mate has an optimal line")
        .0
}

struct Oracle {
    attacker: Color,
    condition: CheckCondition,
    generator: MoveGenerator,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choice {
    Edge,
    ExposedReply,
    ShortReply,
    FailedAttack { ongoing: bool },
}

impl Oracle {
    fn choices(&self, line: &mut Line, remaining: u32) -> Vec<(Move, Choice)> {
        let attacking = line.position().side_to_move() == self.attacker;
        let mut result = Vec::new();
        for mv in line.game.legal_moves() {
            let (_, undo) = line.play(mv).expect("legal move");
            let outcome = line.outcome(self.attacker);
            let choice = if attacking {
                is_attack_candidate_with(&line.game, self.attacker, &self.generator, self.condition)
                    .then(|| match outcome {
                        Some(true) => {
                            assert_eq!(remaining, 1);
                            Choice::Edge
                        }
                        None if remaining > 1 && self.mates(line, remaining - 1) => Choice::Edge,
                        _ => Choice::FailedAttack {
                            ongoing: outcome.is_none(),
                        },
                    })
            } else {
                Some(match outcome {
                    Some(true) if remaining == 1 => Choice::Edge,
                    Some(true) => Choice::ShortReply,
                    Some(false) => panic!("a winning node has a losing reply"),
                    None => {
                        assert!(remaining >= 2);
                        let exposed = can_capture_royals(
                            line.position(),
                            &self.generator,
                            CheckCondition::AllRoyals,
                        );
                        if remaining == 2 {
                            if exposed {
                                Choice::ExposedReply
                            } else {
                                Choice::Edge
                            }
                        } else if exposed || self.mates(line, remaining - 2) {
                            Choice::ShortReply
                        } else {
                            Choice::Edge
                        }
                    }
                })
            };
            line.unplay(undo);
            if let Some(choice) = choice {
                result.push((mv, choice));
            }
        }
        result
    }

    fn mates(&self, line: &mut Line, bound: u32) -> bool {
        bounded_mate_with(line, self.attacker, bound, &self.generator, self.condition)
    }

    fn enumerate(
        &self,
        line: &mut Line,
        remaining: u32,
        moves: &mut Vec<Move>,
        result: &mut Vec<BestLine>,
    ) {
        if remaining == 0 {
            assert_eq!(line.outcome(self.attacker), Some(true));
            let mut positions = line.ancestors.clone();
            positions.push(line.position().clone());
            result.push(BestLine {
                moves: moves.clone(),
                positions,
            });
            return;
        }
        let choices = self.choices(line, remaining);
        for (mv, _) in optimal_choices(&choices) {
            let (_, undo) = line.play(mv).expect("legal move");
            moves.push(mv);
            self.enumerate(line, remaining - 1, moves, result);
            moves.pop();
            line.unplay(undo);
        }
    }

    fn notes(
        &self,
        line: &mut Line,
        plies: u32,
        lines: &[BestLine],
        main_index: usize,
        extra: u32,
    ) -> Notes {
        let limit = plies
            .checked_add(extra)
            .expect("extended limit fits in u32");
        let main = &lines[main_index];
        let mut notes = Notes::default();
        for (ply, (remaining, &principal)) in (1..=plies).rev().zip(&main.moves).enumerate() {
            let attacking = line.position().side_to_move() == self.attacker;
            let choices = self.choices(line, remaining);
            let prefer_escape = choices.iter().any(|&(_, choice)| choice == Choice::Edge);
            for (mv, choice) in choices {
                if mv == principal {
                    continue;
                }
                let (kind, continuation) = match choice {
                    Choice::ShortReply => {
                        notes.short_variations += 1;
                        continue;
                    }
                    Choice::ExposedReply if prefer_escape => {
                        notes.ignored_final_replies += 1;
                        continue;
                    }
                    Choice::FailedAttack { ongoing } => {
                        notes.not_same_length += 1;
                        if !ongoing || extra == 0 {
                            continue;
                        }
                        let (_, undo) = line.play(mv).expect("legal move");
                        let bound = limit - u32::try_from(ply).unwrap() - 1;
                        let longer = line
                            .shortest_with(self.attacker, bound, self.condition)
                            .map(|suffix| {
                                let mut continuation = vec![mv];
                                self.first_suffix(line, suffix, &mut continuation);
                                (NoteKind::LongCook { plies: suffix }, continuation)
                            });
                        line.unplay(undo);
                        let Some(longer) = longer else { continue };
                        longer
                    }
                    Choice::Edge if attacking && remaining == 1 => (NoteKind::FinalCook, vec![mv]),
                    Choice::Edge | Choice::ExposedReply => {
                        let (merge, continuation) =
                            branch_witness(lines, main, ply, mv, self.attacker);
                        let kind = if attacking {
                            merge.map_or(NoteKind::Cook, |merge| NoteKind::NonUnique { merge })
                        } else if remaining == 2 {
                            NoteKind::PenultimateVariation {
                                merge,
                                escapes: choice == Choice::Edge,
                            }
                        } else {
                            NoteKind::Variation { merge }
                        };
                        (kind, continuation)
                    }
                };
                notes.entries.push(Note {
                    ply,
                    mv,
                    kind,
                    continuation,
                });
            }
            line.play(principal)
                .expect("optimal line contains only legal moves");
        }
        notes
    }

    fn first_suffix(&self, line: &mut Line, remaining: u32, suffix: &mut Vec<Move>) {
        if remaining > 0 {
            let choices = self.choices(line, remaining);
            let (mv, _) = optimal_choices(&choices)
                .next()
                .expect("mate has an optimal move");
            let (_, undo) = line.play(mv).expect("legal move");
            suffix.push(mv);
            self.first_suffix(line, remaining - 1, suffix);
            line.unplay(undo);
        }
    }
}

fn optimal_choices(choices: &[(Move, Choice)]) -> impl Iterator<Item = (Move, Choice)> {
    let has_edge = choices.iter().any(|&(_, choice)| choice == Choice::Edge);
    choices.iter().copied().filter(move |&(_, choice)| {
        choice == Choice::Edge || (!has_edge && choice == Choice::ExposedReply)
    })
}

pub(super) fn branch_witness(
    lines: &[BestLine],
    main: &BestLine,
    ply: usize,
    mv: Move,
    attacker: Color,
) -> (Option<usize>, Vec<Move>) {
    let branches = || {
        lines
            .iter()
            .filter(|path| path.moves[..ply] == main.moves[..ply] && path.moves[ply] == mv)
    };
    let merge = branches()
        .filter_map(|path| {
            (ply + 1..main.positions.len())
                .find(|&j| path.positions[j] == main.positions[j])
                .map(|j| (j, path))
        })
        .min_by_key(|&(j, _)| j);
    if let Some((j, path)) = merge {
        let mut continuation = path.moves[ply..j].to_vec();
        continuation.extend_from_slice(&main.moves[j..]);
        (Some(j), continuation)
    } else {
        let path = branches()
            .min_by_key(|path| finish_score(path.positions.last().unwrap(), attacker))
            .expect("each optimal branch has a line");
        (None, path.moves[ply..].to_vec())
    }
}
