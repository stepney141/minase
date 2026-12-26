use std::collections::HashMap;
use std::ops::Range;

use minase_core::{Color, Move, PieceCode, Position};

mod score;
use score::{FinishScore, finish_score};

use super::{MateExaminationReason as Reason, MateMerge, MateUndecidedReason};
use crate::search::mate::packed::PositionIdentity;
use crate::search::mate::tt::search_key;

pub(super) type Id = u32;
const NONE: Id = Id::MAX;

#[derive(Default)]
pub(super) struct Counts {
    pub(super) not_same_length: u32,
    pub(super) shorter: u32,
    pub(super) final_unescaping: u32,
    pub(super) final_escaping: bool,
}

struct Node {
    identity: PositionIdentity,
    piece_start: u32,
    remaining: u32,
    next: Id,
    main: bool,
    scanned: bool,
    edges: Range<u32>,
    unknown: Range<u32>,
    counts: Counts,
}

#[derive(Clone, Copy)]
pub(super) struct Edge {
    pub(super) mv: Move,
    pub(super) to: Id,
    pub(super) order: u16,
}

type Unknown = (Move, MateUndecidedReason);

// 保持量は節点数×NODE_BYTES＋占有升の総数×PIECE_BYTES＋辺数×EDGE_BYTES
// ＋不明候補数×UNKNOWN_BYTES。節点の固定費には索引の2枠、終局順の添字、
// 合流と選択の作業領域を含む。x64 ではそれぞれ166、1、12、6バイト。
// 上限は置換表の確保バイト数の1/8で、追加前に課金する。平坦な配列の容量は
// 約4 KiBずつ（要素数に切り下げ）増やす。保持量は実際の確保量とは区別する。
pub(super) const NODE_BYTES: usize = size_of::<Node>()
    + 2 * (size_of::<(u64, Id)>() + 1)
    + size_of::<Id>()
    + size_of::<Summary>()
    + size_of::<Best>();
pub(super) const PIECE_BYTES: usize = size_of::<PieceCode>();
pub(super) const EDGE_BYTES: usize = size_of::<Edge>();
pub(super) const UNKNOWN_BYTES: usize = size_of::<Unknown>();
const _: () = assert!(NODE_BYTES <= 184 && EDGE_BYTES <= 48 && PIECE_BYTES == 1);
#[cfg(target_pointer_width = "64")]
const _: () = assert!(NODE_BYTES == 166 && EDGE_BYTES == 12 && UNKNOWN_BYTES == 6);

// 辺を1本進むたびに残り最短手数 R が1減る。詰上がりも R=0 の節点とする。
// 同じ局面が異なる R で現れるのは矛盾。ハッシュ一致後も局面の実体を比較する。
// 同手数の照会上限は着手後 R−1 以下。問題図への復帰を失敗とした上で、
// 照会中の最短勝ち手順の残り手数は既出の最善経路上の R 以上の局面より少ない。
// その経路への復帰は勝ち手順に不要なので、辺の結論は節点までの経路によらない。
pub(super) struct Graph {
    index: HashMap<u64, Id>,
    nodes: Vec<Node>,
    pieces: Vec<PieceCode>,
    edges: Vec<Edge>,
    unknown: Vec<Unknown>,
    budget: usize,
}

impl Graph {
    pub(super) fn new(budget: usize) -> Self {
        Self {
            index: HashMap::new(),
            nodes: Vec::new(),
            pieces: Vec::new(),
            edges: Vec::new(),
            unknown: Vec::new(),
            budget,
        }
    }

    pub(super) fn intern(
        &mut self,
        position: &Position,
        remaining: u32,
        main: bool,
    ) -> Result<Id, Reason> {
        self.intern_key(position, search_key(position), remaining, main)
    }

    fn intern_key(
        &mut self,
        position: &Position,
        key: u64,
        remaining: u32,
        main: bool,
    ) -> Result<Id, Reason> {
        let head = self.index.get(&key).copied().unwrap_or(NONE);
        let mut id = head;
        while id != NONE {
            let node = &mut self.nodes[id as usize];
            if node
                .identity
                .matches(position, |i| self.pieces[node.piece_start as usize + i])
            {
                if node.remaining != remaining {
                    return Err(Reason::Search(super::MateReason::Contradiction));
                }
                node.main |= main;
                return Ok(id);
            }
            id = node.next;
        }
        let identity = PositionIdentity::new(position);
        let cost = NODE_BYTES + PIECE_BYTES * identity.piece_count();
        let id = index(self.nodes.len())?;
        index(self.pieces.len() + identity.piece_count())?;
        let piece_start = self.pieces.len() as u32;
        self.charge(cost)?;
        reserve(&mut self.nodes, 1);
        reserve(&mut self.pieces, identity.piece_count());
        self.pieces.extend(identity.pieces(position));
        self.nodes.push(Node {
            identity,
            piece_start,
            remaining,
            next: head,
            main,
            scanned: remaining == 0,
            edges: 0..0,
            unknown: 0..0,
            counts: Counts::default(),
        });
        self.index.insert(key, id);
        Ok(id)
    }

    fn charge(&mut self, bytes: usize) -> Result<(), Reason> {
        self.budget = self.budget.checked_sub(bytes).ok_or(Reason::GraphLimit)?;
        Ok(())
    }

    pub(super) fn begin(&mut self, id: Id) {
        let node = &mut self.nodes[id as usize];
        let edge = self.edges.len() as u32;
        let unknown = self.unknown.len() as u32;
        node.edges = edge..edge;
        node.unknown = unknown..unknown;
    }

    pub(super) fn add_generated_edge(
        &mut self,
        from: Id,
        mv: Move,
        to: Id,
        order: usize,
    ) -> Result<(), Reason> {
        let end = index(self.edges.len() + 1)?;
        self.charge(EDGE_BYTES)?;
        reserve(&mut self.edges, 1);
        // Even a two-step piece has at most 144 destinations plus 8 * 8
        // adjacent paths per origin, with at most two promotion choices.
        let order = u16::try_from(order).expect("generation order fits in 16 bits");
        self.edges.push(Edge { mv, to, order });
        self.nodes[from as usize].edges.end = end;
        Ok(())
    }

    pub(super) fn add_unknown(
        &mut self,
        from: Id,
        mv: Move,
        reason: MateUndecidedReason,
    ) -> Result<(), Reason> {
        let end = index(self.unknown.len() + 1)?;
        self.charge(UNKNOWN_BYTES)?;
        reserve(&mut self.unknown, 1);
        self.unknown.push((mv, reason));
        self.nodes[from as usize].unknown.end = end;
        Ok(())
    }

    pub(super) fn discard(&mut self, id: Id) {
        let node = &mut self.nodes[id as usize];
        self.budget += node.edges.len() * EDGE_BYTES + node.unknown.len() * UNKNOWN_BYTES;
        self.edges.truncate(node.edges.start as usize);
        self.unknown.truncate(node.unknown.start as usize);
        node.edges.end = node.edges.start;
        node.unknown.end = node.unknown.start;
    }

    pub(super) fn finish(&mut self, id: Id, counts: Counts) {
        let node = &mut self.nodes[id as usize];
        node.scanned = true;
        node.counts = counts;
    }

    pub(super) fn has_decision(&self, id: Id) -> bool {
        let node = &self.nodes[id as usize];
        !node.edges.is_empty() || !node.unknown.is_empty()
    }

    pub(super) fn counts(&self, id: Id) -> &Counts {
        &self.nodes[id as usize].counts
    }

    pub(super) fn scanned(&self, id: Id) -> bool {
        self.nodes[id as usize].scanned
    }
    pub(super) fn is_main(&self, id: Id) -> bool {
        self.nodes[id as usize].main
    }
    pub(super) fn remaining(&self, id: Id) -> u32 {
        self.nodes[id as usize].remaining
    }

    pub(super) fn is_unknown(&self, id: Id, mv: Move) -> bool {
        let range = &self.nodes[id as usize].unknown;
        self.unknown[range.start as usize..range.end as usize]
            .iter()
            .any(|&(candidate, _)| candidate == mv)
    }

    pub(super) fn edges(&self, id: Id) -> &[Edge] {
        let range = &self.nodes[id as usize].edges;
        &self.edges[range.start as usize..range.end as usize]
    }

    fn leaf_first(&self) -> Vec<Id> {
        let mut order: Vec<_> = (0..self.nodes.len() as Id).collect();
        order.sort_unstable_by_key(|&id| self.remaining(id));
        order
    }

    // 終局側から最良の詰上がりを伝える。攻め方・受け方の手番で比較の向きは変えない。
    // 同点では生成順の最初の辺を残すので、着手列を問題図から比較した順と一致する。
    pub(super) fn best_paths(&self, attacker: Color) -> BestPaths {
        let mut best = vec![
            Best {
                score: FinishScore::WORST,
                next: NONE
            };
            self.nodes.len()
        ];
        let order = self.leaf_first();
        for &id in &order {
            let node = &self.nodes[id as usize];
            if node.remaining == 0 {
                let pieces = node
                    .identity
                    .occupied_squares()
                    .zip(self.pieces[node.piece_start as usize..].iter().copied());
                best[id as usize].score = finish_score(pieces, attacker);
            } else {
                let mut chosen = best[id as usize];
                for (index, edge) in self.edges(id).iter().enumerate() {
                    let child = best[edge.to as usize];
                    if child.score < chosen.score {
                        chosen = Best {
                            score: child.score,
                            next: index as u32,
                        };
                    }
                }
                best[id as usize] = chosen;
            }
        }
        BestPaths {
            by_node: best,
            order,
        }
    }

    // 未展開の節点や不明の候補手が残れば暫定手順のままとする。
    // 保持量の上限などで走査が止まった場合、呼び出し側は選択を試みない。
    pub(super) fn choose(
        &self,
        root: Id,
        best: &BestPaths,
    ) -> Option<(Vec<Move>, Vec<Option<Id>>)> {
        if self
            .nodes
            .iter()
            .any(|node| !node.scanned || !node.unknown.is_empty())
        {
            return None;
        }
        let n = self.remaining(root) as usize;
        let mut line = Vec::with_capacity(n);
        let mut principal = Vec::with_capacity(n + 1);
        let mut id = root;
        principal.push(Some(id));
        while let Some(edge) = self.preferred_edge(id, best) {
            line.push(edge.mv);
            id = edge.to;
            principal.push(Some(id));
        }
        debug_assert_eq!(line.len(), n);
        Some((line, principal))
    }

    pub(super) fn mark_principal(&mut self, principal: &[Option<Id>]) {
        for node in &mut self.nodes {
            node.main = false;
        }
        for &id in principal.iter().flatten() {
            self.nodes[id as usize].main = true;
        }
    }

    // 本手順上の節点は分岐からの到達を調べるときの終端とする。
    // explored はそこに戻る前に届く全節点が展開済みかつ不明候補なしであること。
    // 到達できる本手順上の最小の手数を伝え、同じ手数なら生成順の先の辺を残す。
    // explored でなければ、発見済みの合流が最小とは限らず、不在も確定しない。
    pub(super) fn summarize(&self, n: u32, best: &BestPaths) -> Summaries {
        let mut summaries = vec![Summary::default(); self.nodes.len()];
        for &id in &best.order {
            let node = &self.nodes[id as usize];
            if node.main {
                summaries[id as usize] = Summary {
                    explored: true,
                    merge: n - node.remaining,
                    next: NONE,
                };
                continue;
            }
            let mut summary = Summary {
                explored: node.scanned && node.unknown.is_empty(),
                merge: NONE,
                next: NONE,
            };
            for (offset, edge) in self.edges(id).iter().enumerate() {
                let child = summaries[edge.to as usize];
                summary.explored &= child.explored;
                if child.merge < summary.merge {
                    summary.merge = child.merge;
                    summary.next = offset as u32;
                }
            }
            summaries[id as usize] = summary;
        }
        Summaries(summaries)
    }

    fn preferred_edge(&self, id: Id, best: &BestPaths) -> Option<&Edge> {
        self.edges(id).get(best.by_node[id as usize].next as usize)
    }

    // 完了した分岐では、最も早い合流点まで生成順の先の経路を選んで本手順に戻る。
    // 合流しなければ選択と同じ詰上がりの比較を使う。
    // 未完の分岐では呼び出し側が攻め方の照会手順を残し、受け方には手順を添えない。
    pub(super) fn suffix(
        &self,
        mut id: Id,
        summaries: &Summaries,
        main: &[Move],
        best: &BestPaths,
    ) -> Vec<Move> {
        let mut suffix = Vec::with_capacity(self.remaining(id) as usize);
        let merge = summaries.0[id as usize].merge;
        if merge != NONE {
            loop {
                let next = summaries.0[id as usize].next;
                if next == NONE {
                    break;
                }
                let edge = self.edges(id)[next as usize];
                suffix.push(edge.mv);
                id = edge.to;
            }
            suffix.extend_from_slice(&main[merge as usize..]);
        } else {
            while let Some(edge) = self.preferred_edge(id, best) {
                suffix.push(edge.mv);
                id = edge.to;
            }
        }
        suffix
    }
}

#[derive(Clone, Copy)]
struct Best {
    score: FinishScore,
    next: u32,
}

pub(super) struct BestPaths {
    by_node: Vec<Best>,
    order: Vec<Id>,
}

fn reserve<T>(array: &mut Vec<T>, additional: usize) {
    let needed = array.len() + additional;
    if needed > array.capacity() {
        let chunk = 4096 / size_of::<T>();
        let capacity = needed.next_multiple_of(chunk);
        array.reserve_exact(capacity - array.len());
    }
}

fn index(len: usize) -> Result<u32, Reason> {
    u32::try_from(len)
        .ok()
        .filter(|&id| id != NONE)
        .ok_or(Reason::GraphLimit)
}

#[derive(Clone, Copy, Default)]
struct Summary {
    explored: bool,
    merge: u32,
    next: u32,
}

pub(super) struct Summaries(Vec<Summary>);

impl Summaries {
    pub(super) fn merge(&self, id: Id) -> MateMerge {
        match self.0[id as usize] {
            Summary {
                explored: true,
                merge: NONE,
                ..
            } => MateMerge::None,
            Summary {
                explored: false,
                merge: NONE,
                ..
            } => MateMerge::Unknown,
            Summary {
                explored: true,
                merge,
                ..
            } => MateMerge::Earliest(merge),
            Summary {
                explored: false,
                merge,
                ..
            } => MateMerge::Found(merge),
        }
    }

    pub(super) fn coverage(&self, graph: &Graph, principal: &[Option<Id>]) -> (bool, bool) {
        let mut branches = true;
        let mut principal_complete = true;
        for id in principal {
            let Some(&id) = id.as_ref() else {
                return (false, false);
            };
            let node = &graph.nodes[id as usize];
            principal_complete &= node.scanned && node.unknown.is_empty();
            branches &= graph
                .edges(id)
                .iter()
                .all(|edge| self.0[edge.to as usize].explored);
        }
        (branches, branches && principal_complete)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::{
        Color, PieceKind, PositionBuilder, Rules, notation::sfen::parse_extended_sfen,
        notation::usi, test_util::sq,
    };

    impl Graph {
        fn add_edge(&mut self, from: Id, mv: Move, to: Id) -> Result<(), Reason> {
            self.add_generated_edge(from, mv, to, self.edges(from).len())
        }

        pub(in crate::search::mate::examination) fn used_for_test(&self, capacity: usize) -> usize {
            capacity - self.budget
        }
    }

    fn position(file: u8, deferred: bool) -> Position {
        let mut builder = PositionBuilder::new(Color::Black);
        let square = sq(file, 8);
        builder
            .put(
                square,
                PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap(),
            )
            .unwrap();
        if deferred {
            builder.mark_promotion_deferred(square).unwrap();
        }
        builder.finish().unwrap()
    }

    #[test]
    fn article_24_1_graph_identity_compares_board_and_both_rights_after_key_collision() {
        let mut graph = Graph::new(8192);
        let root = position(0, false);
        let mut lion = root.clone();
        lion.set_lion_capture(Some(sq(6, 6))).unwrap();
        let a = graph.intern_key(&root, 1, 2, false).unwrap();
        let different = [lion, position(0, true), position(1, false)];
        let ids = different
            .each_ref()
            .map(|position| graph.intern_key(position, 1, 2, false).unwrap());
        assert_eq!(ids, [a + 1, a + 2, a + 3]);
        assert_eq!(
            different
                .each_ref()
                .map(|position| graph.intern_key(position, 1, 2, false).unwrap()),
            ids
        );
        assert_eq!(
            graph.intern_key(&root, 1, 1, false),
            Err(Reason::Search(super::super::MateReason::Contradiction))
        );
    }

    #[test]
    fn article_24_1_graph_distinguishes_turn_kind_owner_and_promotion_with_equal_keys() {
        let position = |side, code| {
            let mut builder = PositionBuilder::new(side);
            builder
                .put(
                    sq(0, 0),
                    PieceCode::new(Color::White, PieceKind::King).unwrap(),
                )
                .unwrap();
            builder.put(sq(8, 8), code).unwrap();
            builder.finish().unwrap()
        };
        let gold = PieceCode::new(Color::Black, PieceKind::GoldGeneral).unwrap();
        let positions = [
            position(Color::Black, gold),
            position(Color::White, gold),
            position(
                Color::Black,
                PieceCode::new(Color::Black, PieceKind::SilverGeneral).unwrap(),
            ),
            position(
                Color::Black,
                PieceCode::new(Color::White, PieceKind::GoldGeneral).unwrap(),
            ),
            position(
                Color::Black,
                PieceCode::new_promoted(Color::Black, PieceKind::GoldGeneral).unwrap(),
            ),
        ];
        let mut graph = Graph::new(8192);
        let ids = positions
            .each_ref()
            .map(|position| graph.intern_key(position, 7, 2, false).unwrap());
        assert_eq!(ids, [0, 1, 2, 3, 4]);
    }

    #[test]
    fn graph_stops_coverage_at_the_principal_line_and_preserves_partial_witnesses() {
        use super::super::{MateNote, MateNoteKind, annotate_graph};
        for interrupted in [false, true] {
            let mut graph = Graph::new(8192);
            let mut node = |file, remaining, main| {
                graph
                    .intern(&position(file, false), remaining, main)
                    .unwrap()
            };
            let p0 = node(0, 4, true);
            let p1 = node(1, 3, true);
            let p2 = node(2, 2, true);
            let p3 = node(3, 1, true);
            let p4 = node(4, 0, true);
            let attack = node(5, 3, false);
            let defense = node(6, 2, false);
            let missing = node(7, 1, false);
            let through = node(8, 2, false);
            let [a, b, c, d, e, f] = [1, 2, 3, 4, 5, 6].map(|file| Move {
                from: sq(0, 8),
                mid: None,
                to: sq(file, 8),
                promote: false,
            });
            let main = [a, b, c, d];
            for (id, edges) in [
                (p0, &[(a, p1), (e, attack)][..]),
                (p1, &[(b, p2), (f, defense)]),
                (p2, &[(c, p3)]),
                (p3, &[(d, p4)]),
                (attack, &[(e, p2)]),
                (defense, &[(f, p3)]),
            ] {
                graph.begin(id);
                for &(mv, to) in edges {
                    graph.add_edge(id, mv, to).unwrap();
                }
                if id == p2 {
                    graph
                        .add_unknown(id, b, MateUndecidedReason::NoWitness)
                        .unwrap();
                }
                if interrupted && id == defense {
                    graph.add_edge(id, e, missing).unwrap();
                }
                if interrupted && id == attack {
                    graph.add_edge(id, f, through).unwrap();
                }
                graph.finish(id, Counts::default());
            }
            if interrupted {
                graph.begin(through);
                graph.add_edge(through, f, missing).unwrap();
                graph.finish(through, Counts::default());
                graph.begin(missing);
                graph.budget = EDGE_BYTES - 1;
                assert_eq!(graph.add_edge(missing, e, p4), Err(Reason::GraphLimit));
            }
            let witness = vec![a, b, c];
            let mut notes = [
                (
                    0,
                    MateNote {
                        ply: 0,
                        alternative: e,
                        kind: MateNoteKind::SameLengthAttack {
                            moves: witness.clone(),
                        },
                    },
                ),
                (
                    1,
                    MateNote {
                        ply: 1,
                        alternative: f,
                        kind: MateNoteKind::Variation {
                            merge: MateMerge::Unknown,
                            moves: vec![],
                        },
                    },
                ),
            ];
            assert_eq!(
                annotate_graph(
                    &graph,
                    &[p0, p1, p2, p3, p4].map(Some),
                    &main,
                    &mut notes,
                    &graph.best_paths(Color::Black)
                ),
                (!interrupted, false)
            );
            assert_eq!(
                [notes[0].1.kind(), notes[1].1.kind()],
                [
                    &MateNoteKind::NonLimiting {
                        merge: 2,
                        explored: !interrupted,
                        moves: if interrupted { witness } else { vec![e, c, d] },
                    },
                    &MateNoteKind::Variation {
                        merge: if interrupted {
                            MateMerge::Found(3)
                        } else {
                            MateMerge::Earliest(3)
                        },
                        moves: if interrupted { vec![] } else { vec![f, d] },
                    }
                ]
            );
        }
    }

    #[test]
    fn graph_keeps_a_terminal_child_as_a_merge_point() {
        let mut graph = Graph::new(8192);
        let root = graph.intern(&position(0, false), 1, true).unwrap();
        let terminal = graph.intern(&position(1, false), 0, true).unwrap();
        let mv = Move {
            from: sq(0, 8),
            mid: None,
            to: sq(1, 8),
            promote: false,
        };
        graph.begin(root);
        graph.add_edge(root, mv, terminal).unwrap();
        graph.finish(root, Counts::default());
        assert_eq!(graph.edges(root)[0].to, terminal);
        assert_eq!(graph.remaining(terminal), 0);
        assert_eq!(
            graph
                .summarize(1, &graph.best_paths(Color::Black))
                .merge(terminal),
            MateMerge::Earliest(1)
        );
    }

    #[test]
    fn graph_charges_each_edge_and_unknown_before_insertion() {
        let mv = Move {
            from: sq(0, 8),
            mid: None,
            to: sq(1, 8),
            promote: false,
        };
        let mut graph = Graph::new(2 * (NODE_BYTES + PIECE_BYTES) + EDGE_BYTES - 1);
        let from = graph.intern(&position(0, false), 1, true).unwrap();
        let to = graph.intern(&position(1, false), 0, true).unwrap();
        graph.begin(from);
        let edge = (graph.add_edge(from, mv, to), graph.edges(from).is_empty());

        let mut graph = Graph::new(NODE_BYTES + PIECE_BYTES + UNKNOWN_BYTES - 1);
        let from = graph.intern(&position(0, false), 1, true).unwrap();
        graph.begin(from);
        let unknown = (
            graph.add_unknown(from, mv, MateUndecidedReason::NoWitness),
            !graph.has_decision(from),
        );
        assert_eq!([edge, unknown], [(Err(Reason::GraphLimit), true); 2]);
    }

    fn finish(black: PieceKind, white: PieceKind, distance: u8, extra: bool) -> Position {
        let mut builder = PositionBuilder::new(Color::Black);
        builder
            .put(sq(0, 0), PieceCode::new(Color::Black, black).unwrap())
            .unwrap();
        builder
            .put(
                sq(distance, 0),
                PieceCode::new(Color::White, white).unwrap(),
            )
            .unwrap();
        if extra {
            builder
                .put(
                    sq(1, 0),
                    PieceCode::new(Color::Black, PieceKind::Pawn).unwrap(),
                )
                .unwrap();
        }
        builder.finish().unwrap()
    }

    #[test]
    fn selection_compares_terminal_positions_in_priority_order() {
        use PieceKind::{Bishop, CopperGeneral, GoldGeneral, Rook, SilverGeneral};

        let base = || finish(Rook, SilverGeneral, 3, false);
        // Equal dimensions except for the named field; then three conflicting adjacent
        // priorities. Each tuple gives the independently expected chosen edge.
        let cases = [
            (
                finish(Rook, SilverGeneral, 3, true),
                base(),
                Color::Black,
                1,
            ),
            (
                base(),
                finish(Rook, SilverGeneral, 2, false),
                Color::Black,
                1,
            ),
            (
                finish(Bishop, SilverGeneral, 3, false),
                base(),
                Color::Black,
                1,
            ),
            (
                base(),
                finish(Rook, CopperGeneral, 3, false),
                Color::Black,
                1,
            ),
            (
                finish(Rook, SilverGeneral, 2, true),
                base(),
                Color::Black,
                1,
            ),
            (
                base(),
                finish(Bishop, SilverGeneral, 2, false),
                Color::Black,
                1,
            ),
            (
                base(),
                finish(Bishop, CopperGeneral, 3, false),
                Color::Black,
                0,
            ),
            (base(), base(), Color::Black, 0),
            (base(), finish(Rook, GoldGeneral, 3, false), Color::White, 1),
        ];
        let mut chosen_edges = Vec::new();
        let mut expected_edges = Vec::new();
        for (first, second, attacker, expected) in cases {
            let mut graph = Graph::new(8192);
            let mut diagram = PositionBuilder::new(attacker);
            diagram
                .put(sq(0, 8), PieceCode::new(attacker, GoldGeneral).unwrap())
                .unwrap();
            let root = graph.intern(&diagram.finish().unwrap(), 1, true).unwrap();
            let children =
                [&first, &second].map(|position| graph.intern(position, 0, false).unwrap());
            let moves = [1, 2].map(|file| Move {
                from: sq(0, 8),
                mid: None,
                to: sq(file, 8),
                promote: false,
            });
            graph.begin(root);
            for (mv, child) in moves.into_iter().zip(children) {
                graph.add_edge(root, mv, child).unwrap();
            }
            graph.finish(root, Counts::default());
            let (line, principal) = graph.choose(root, &graph.best_paths(attacker)).unwrap();
            assert_eq!(principal[0], Some(root));
            assert_eq!(line.len(), 1);
            let chosen = moves.iter().position(|&mv| mv == line[0]).unwrap();
            assert_eq!(principal[1], Some(children[chosen]));
            chosen_edges.push(chosen);
            expected_edges.push(expected);
        }
        assert_eq!(chosen_edges, expected_edges);
    }

    #[test]
    fn selection_follows_the_best_suffix_after_a_merge_and_requires_all_candidates() {
        use PieceKind::{Bishop, Rook, SilverGeneral};

        let mut graph = Graph::new(8192);
        let mut node = |file, remaining| {
            graph
                .intern(&position(file, false), remaining, false)
                .unwrap()
        };
        let root = node(0, 3);
        let a = node(1, 2);
        let b = node(2, 2);
        let shared = node(3, 1);
        let poor = graph
            .intern(&finish(Bishop, SilverGeneral, 3, false), 0, false)
            .unwrap();
        let good = graph
            .intern(&finish(Rook, SilverGeneral, 3, false), 0, false)
            .unwrap();
        let [x, y, z, w] = [1, 2, 3, 4].map(|file| Move {
            from: sq(0, 8),
            mid: None,
            to: sq(file, 8),
            promote: false,
        });
        for (id, edges) in [
            (root, &[(x, a), (y, b)][..]),
            (a, &[(x, shared)]),
            (b, &[(x, shared)]),
            (shared, &[(z, poor), (w, good)]),
        ] {
            graph.begin(id);
            for &(mv, to) in edges {
                graph.add_edge(id, mv, to).unwrap();
            }
            if id != b {
                graph.finish(id, Counts::default());
            }
        }
        let best = graph.best_paths(Color::Black);
        assert_eq!(graph.choose(root, &best), None);
        graph.finish(b, Counts::default());
        assert_eq!(
            graph.choose(root, &best),
            Some((
                vec![x, x, w],
                vec![Some(root), Some(a), Some(shared), Some(good)]
            ))
        );
        graph
            .add_unknown(b, y, MateUndecidedReason::NoWitness)
            .unwrap();
        assert_eq!(graph.choose(root, &best), None);
    }

    #[test]
    fn graph_witness_uses_generation_order_at_merges_and_score_elsewhere() {
        let mut graph = Graph::new(8192);
        let mut node = |file, remaining, main| {
            graph
                .intern(&position(file, false), remaining, main)
                .unwrap()
        };
        let from = node(0, 2, false);
        let first = node(1, 1, false);
        let second = node(2, 1, false);
        let terminal = node(3, 0, true);
        let nonmerging = node(4, 1, false);
        let end_a = graph
            .intern(
                &finish(PieceKind::Bishop, PieceKind::SilverGeneral, 3, false),
                0,
                false,
            )
            .unwrap();
        let end_b = graph
            .intern(
                &finish(PieceKind::Rook, PieceKind::SilverGeneral, 3, false),
                0,
                false,
            )
            .unwrap();
        let moves = [1, 2, 3, 4].map(|file| Move {
            from: sq(0, 8),
            mid: None,
            to: sq(file, 8),
            promote: false,
        });
        let [a, b, c, d] = moves;
        for (id, edges) in [
            (from, &[(a, first), (b, second)][..]),
            (first, &[(c, terminal)]),
            (second, &[(d, terminal)]),
            (nonmerging, &[(b, end_a), (a, end_b)]),
        ] {
            graph.begin(id);
            for &(mv, to) in edges {
                graph.add_edge(id, mv, to).unwrap();
            }
            graph.finish(id, Counts::default());
        }
        let summary = graph.summarize(2, &graph.best_paths(Color::Black));
        assert_eq!(summary.merge(from), MateMerge::Earliest(2));
        assert_eq!(summary.merge(nonmerging), MateMerge::None);
        let best = graph.best_paths(Color::Black);
        assert_eq!(
            (
                graph.suffix(from, &summary, &moves[..2], &best),
                graph.suffix(nonmerging, &summary, &moves[..2], &best)
            ),
            (vec![a, c], vec![a]),
        );
    }

    #[test]
    fn graph_uses_earliest_merge_and_does_not_infer_absence_from_unfinished_nodes() {
        let mut graph = Graph::new(8192);
        let root = parse_extended_sfen(
            "11k/12/12/12/12/12/12/12/12/12/12/K11 b - 1",
            Rules::LISHOGI.moves,
        )
        .unwrap()
        .restore_position()
        .unwrap();
        let [late, early, last] =
            ["12l12k", "12l11l", "12l11k"].map(|text| usi::parse(&root, text).unwrap());
        let mut node = |file, remaining, main| {
            graph
                .intern(&position(file, false), remaining, main)
                .unwrap()
        };
        let branch = node(0, 3, false);
        let side = node(1, 2, false);
        let shared = node(2, 1, false);
        let terminal = node(3, 0, true);
        let main = node(4, 2, true);
        let unknown = node(5, 3, false);
        let unexpanded = node(6, 2, false);
        let dead = node(7, 0, false);
        for (id, edges) in [
            (branch, &[(late, side), (early, main)][..]),
            (side, &[(late, shared)]),
            (shared, &[(last, terminal)]),
            (main, &[(early, shared)]),
            (unknown, &[(late, unexpanded)]),
        ] {
            graph.begin(id);
            for &(mv, to) in edges {
                graph.add_edge(id, mv, to).unwrap();
            }
            if id == unknown {
                graph
                    .add_unknown(id, early, MateUndecidedReason::NoWitness)
                    .unwrap();
            }
            graph.finish(id, Counts::default());
        }
        let line = [late, late, late, early, last];
        let summary = graph.summarize(5, &graph.best_paths(Color::Black));
        assert_eq!(summary.merge(terminal), MateMerge::Earliest(5));
        assert_eq!(summary.merge(side), MateMerge::Earliest(5));
        assert_eq!(summary.merge(main), MateMerge::Earliest(3));
        assert_eq!(summary.merge(branch), MateMerge::Earliest(3));
        assert_eq!(
            graph.suffix(branch, &summary, &line, &graph.best_paths(Color::Black)),
            [early, early, last]
        );
        assert_eq!(summary.merge(dead), MateMerge::None);
        assert_eq!(summary.merge(unknown), MateMerge::Unknown);
        assert_eq!(summary.merge(unexpanded), MateMerge::Unknown);

        graph.begin(unexpanded);
        graph.add_edge(unexpanded, late, shared).unwrap();
        graph.finish(unexpanded, Counts::default());
        assert_eq!(
            graph
                .summarize(5, &graph.best_paths(Color::Black))
                .merge(unknown),
            MateMerge::Found(5)
        );
    }
}
