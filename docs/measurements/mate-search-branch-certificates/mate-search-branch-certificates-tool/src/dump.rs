//! 探索終了時のグラフの記録。分岐の証明書ではない。
//!
//! 全整数は小端。先頭に `MSBCDUMP`（8バイト）、版（u32、2）、分岐手数
//! （u64）、別の王手（証明書と同じ4バイト）、分岐直前の局面、頂点数（u32）、
//! 探索の結果（1バイト。0=停止、1=閉じた、2=攻め方の勝ち）、入口を置く。
//! 停止時は結果の直後に理由（1バイト。訪問、時間、頂点、辺、メモリの各上限、
//! 確保失敗、違法手、審判の不整合の順に0〜7）を置く。
//! 入口には辺の行き先と同じ表記（下記）を使い、4は着手の途中で停止したことを表す。
//!
//! 局面は盤上の駒（`Square::dense_index` 順の144バイト、`PieceCode` の表添字）、
//! 手番（0=先手、1=後手）、先獅子の升（同じ升順。144=なし）、成り権の保留
//! （升番号に対応する18バイトのビット列、下位ビットが若い番号）、駒枯れの猶予の
//! 有無（0/1）からなる。猶予つきの頂点は別々の番号を持ち、履歴は保存しない。
//!
//! 続く頂点の番号は出現順で0から始まる。局面、開いた辺だけをたどった最早の到着
//! 手数（u64）、探索上の状態（0=未確定、1=攻め方の勝ち、2=出口で打ち切った）に、
//! 出口になりうるかの印（0/1。1の後に受理できる最早手数 u64）が続く。
//! 早く着いて展開した局面でも、遅く着けば出口になる場合はこの手数を記録する。
//! その後に、全王手を開いた印（0/1）、開いた辺の数（u32）と辺を置く。
//! 攻め方の勝ちに至る辺で列挙を省いた場合、全王手を開いた印は0にする。
//! 辺は着手（4バイト）、応手の状態（0=その他、1=選択中、2=負け）、行き先を持つ。
//! 行き先は0=格納した頂点（その番号 u32）、1=安全な終局、2=攻め方の勝ち、
//! 3=格納しなかった出口（受理できる最早手数 u64 と局面）。
//! 行き先まで記録できなかった辺は、着手を試した場合も保存しない。

use std::io::{self, Read, Write};

use minase_core::{BOARD_SQUARE_COUNT, Color, Move, PieceCode, PieceKind, Position, PositionBuilder, Square};

use crate::certificate::BranchId;
use crate::graph::{Ply, Stop};
use crate::puzzle::{decode_move, encode_move};

const MAGIC: [u8; 8] = *b"MSBCDUMP";
const VERSION: u32 = 2;
const MASK_BYTES: usize = BOARD_SQUARE_COUNT.div_ceil(8);
const POSITION_BYTES: usize = BOARD_SQUARE_COUNT + 3 + MASK_BYTES;
const NO_SQUARE: u8 = BOARD_SQUARE_COUNT as u8;
const STOP_REASONS: [Stop; 8] = [
    Stop::VisitLimit, Stop::TimeLimit, Stop::VertexLimit, Stop::EdgeLimit,
    Stop::MemoryBudget, Stop::Allocation, Stop::IllegalMove, Stop::RefereeState,
];

pub type BoardOnly = ([PieceCode; BOARD_SQUARE_COUNT], Color);

pub fn board_only(position: &Position) -> BoardOnly {
    let mut pieces = [PieceCode::EMPTY; BOARD_SQUARE_COUNT];
    for square in position.occupied() {
        pieces[square.dense_index()] = position.piece_at(square).expect("occupied square");
    }
    (pieces, position.side_to_move())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PositionRecord {
    board: BoardOnly,
    lion: Option<Square>,
    deferred: [u8; MASK_BYTES],
    grace: bool,
}

impl PositionRecord {
    pub fn new(position: &Position, grace: bool) -> Self {
        let mut deferred = [0; MASK_BYTES];
        for square in position.promotion_deferred() {
            let i = square.dense_index();
            deferred[i / 8] |= 1 << (i % 8);
        }
        Self { board: board_only(position), lion: position.lion_capture_square(), deferred, grace }
    }

    pub fn board(&self) -> &BoardOnly { &self.board }
    pub fn grace(&self) -> bool { self.grace }

    pub fn restore(&self) -> io::Result<Position> {
        let mut builder = PositionBuilder::new(self.board.1);
        for (square, piece) in Square::all().zip(self.board.0.iter().copied()) {
            if !piece.is_empty() { builder.put(square, piece).map_err(invalid)?; }
            let i = square.dense_index();
            if self.deferred[i / 8] & (1 << (i % 8)) != 0 {
                builder.mark_promotion_deferred(square).map_err(invalid)?;
            }
        }
        let mut position = builder.finish().map_err(invalid)?;
        position.set_lion_capture(self.lion).map_err(invalid)?;
        Ok(position)
    }

    fn write(&self, output: &mut (impl Write + ?Sized)) -> io::Result<()> {
        let mut data = [0; POSITION_BYTES];
        for (out, piece) in data.iter_mut().zip(&self.board.0) { *out = piece.table_index() as u8; }
        let tail = &mut data[BOARD_SQUARE_COUNT..];
        tail[0] = self.board.1.index() as u8;
        tail[1] = self.lion.map_or(NO_SQUARE, |square| square.dense_index() as u8);
        tail[2..2 + MASK_BYTES].copy_from_slice(&self.deferred);
        tail[2 + MASK_BYTES] = u8::from(self.grace);
        output.write_all(&data)
    }

    fn read(input: &mut impl Read) -> io::Result<Self> {
        let data = bytes::<POSITION_BYTES>(input)?;
        let mut pieces = [PieceCode::EMPTY; BOARD_SQUARE_COUNT];
        for (out, &byte) in pieces.iter_mut().zip(&data) {
            *out = PIECES[usize::from(byte)].ok_or_else(|| invalid("invalid dump piece code"))?;
        }
        let tail = &data[BOARD_SQUARE_COUNT..];
        let side = if flag(tail[0])? { Color::White } else { Color::Black };
        let lion = match tail[1] {
            NO_SQUARE => None,
            index => Some(Square::all().nth(usize::from(index)).ok_or_else(|| invalid("invalid dump lion square"))?),
        };
        let mut deferred = [0; MASK_BYTES];
        deferred.copy_from_slice(&tail[2..2 + MASK_BYTES]);
        let grace = flag(tail[2 + MASK_BYTES])?;
        let position = Self { board: (pieces, side), lion, deferred, grace };
        if lion.is_some() || deferred.iter().any(|&bits| bits != 0) {
            position.restore()?;
        }
        Ok(position)
    }
}

// Construct only values that are valid pieces in this version of minase-core.
const PIECES: [Option<PieceCode>; 256] = {
    let mut table = [None; 256];
    table[PieceCode::EMPTY.table_index()] = Some(PieceCode::EMPTY);
    let mut i = 0;
    while i < PieceKind::ALL.len() {
        let mut side = 0;
        while side < Color::ALL.len() {
            let color = Color::ALL[side];
            let kind = PieceKind::ALL[i];
            if let Some(piece) = PieceCode::new(color, kind) { table[piece.table_index()] = Some(piece); }
            if let Some(piece) = PieceCode::new_promoted(color, kind) { table[piece.table_index()] = Some(piece); }
            side += 1;
        }
        i += 1;
    }
    table
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum End { Stopped(Stop), Closed, AttackerWin }

impl End {
    pub fn code(self) -> &'static str {
        match self { Self::Stopped(stop) => stop.code(), Self::Closed => "closed", Self::AttackerWin => "attacker_win" }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State { Unresolved, AttackerWin, Exit }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reply { Other, Selected, Losing }

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    Vertex(u32),
    SafeTerminal,
    AttackerWin,
    Exit { earliest: Ply, position: PositionRecord },
}

pub struct Header {
    pub branch: BranchId,
    pub before: PositionRecord,
    pub vertices: u32,
    pub root: Option<Target>,
    pub end: End,
}

pub struct Vertex {
    pub position: PositionRecord,
    pub arrival: Ply,
    pub state: State,
    pub earliest_exit: Option<Ply>,
    pub all_attacks_open: bool,
    pub edges: u32,
}

pub struct Edge {
    pub mv: Move,
    pub reply: Reply,
    pub target: Target,
}

pub fn write_header(output: &mut (impl Write + ?Sized), header: &Header) -> io::Result<()> {
    output.write_all(&MAGIC)?;
    output.write_all(&VERSION.to_le_bytes())?;
    output.write_all(&header.branch.ply.to_le_bytes())?;
    output.write_all(&encode_move(header.branch.departure.0))?;
    header.before.write(output)?;
    output.write_all(&header.vertices.to_le_bytes())?;
    match header.end {
        End::Stopped(stop) => {
            let code = STOP_REASONS.iter().position(|&known| known == stop).expect("dump stop reason is supported");
            output.write_all(&[0, code as u8])?;
        }
        End::Closed => output.write_all(&[1])?,
        End::AttackerWin => output.write_all(&[2])?,
    }
    match header.root { Some(target) => write_target(output, target), None => output.write_all(&[4]) }
}

pub fn write_vertex(output: &mut (impl Write + ?Sized), vertex: &Vertex) -> io::Result<()> {
    vertex.position.write(output)?;
    output.write_all(&vertex.arrival.to_le_bytes())?;
    let state = match vertex.state { State::Unresolved => 0, State::AttackerWin => 1, State::Exit => 2 };
    output.write_all(&[state, u8::from(vertex.earliest_exit.is_some())])?;
    if let Some(ply) = vertex.earliest_exit { output.write_all(&ply.to_le_bytes())?; }
    output.write_all(&[u8::from(vertex.all_attacks_open)])?;
    output.write_all(&vertex.edges.to_le_bytes())
}

pub fn write_edge(output: &mut (impl Write + ?Sized), edge: &Edge) -> io::Result<()> {
    output.write_all(&encode_move(edge.mv))?;
    output.write_all(&[match edge.reply { Reply::Other => 0, Reply::Selected => 1, Reply::Losing => 2 }])?;
    write_target(output, edge.target)
}

fn write_target(output: &mut (impl Write + ?Sized), target: Target) -> io::Result<()> {
    match target {
        Target::Vertex(id) => { output.write_all(&[0])?; output.write_all(&id.to_le_bytes()) }
        Target::SafeTerminal => output.write_all(&[1]),
        Target::AttackerWin => output.write_all(&[2]),
        Target::Exit { earliest, position } => {
            output.write_all(&[3])?;
            output.write_all(&earliest.to_le_bytes())?;
            position.write(output)
        }
    }
}

pub struct Reader<R> {
    input: R,
    header: Header,
    vertices_left: u32,
    edges_left: u32,
}

impl<R: Read> Reader<R> {
    pub fn new(mut input: R) -> io::Result<Self> {
        if bytes::<8>(&mut input)? != MAGIC { return Err(invalid("unknown dump magic")); }
        if u32::from_le_bytes(bytes(&mut input)?) != VERSION { return Err(invalid("unsupported dump version")); }
        let ply = u64::from_le_bytes(bytes(&mut input)?);
        if ply == 0 { return Err(invalid("invalid dump departure ply")); }
        let branch = BranchId::new(ply, read_move(&mut input)?);
        let before = PositionRecord::read(&mut input)?;
        let vertices = u32::from_le_bytes(bytes(&mut input)?);
        let end = match bytes::<1>(&mut input)?[0] {
            0 => End::Stopped(*STOP_REASONS.get(usize::from(bytes::<1>(&mut input)?[0]))
                .ok_or_else(|| invalid("invalid dump stop reason"))?),
            1 => End::Closed,
            2 => End::AttackerWin,
            _ => return Err(invalid("invalid dump generation outcome")),
        };
        let tag = bytes::<1>(&mut input)?[0];
        let root = if tag == 4 { None } else { Some(read_target(&mut input, tag, vertices)?) };
        if matches!(root, Some(Target::Vertex(_))) != (vertices != 0) {
            return Err(invalid("dump entrance and vertex count disagree"));
        }
        Ok(Self { input, header: Header { branch, before, vertices, root, end }, vertices_left: vertices, edges_left: 0 })
    }

    pub fn header(&self) -> &Header { &self.header }

    pub fn vertex(&mut self) -> io::Result<Option<Vertex>> {
        if self.edges_left != 0 { return Err(invalid("dump vertex still has unread edges")); }
        if self.vertices_left == 0 { return Ok(None); }
        let position = PositionRecord::read(&mut self.input)?;
        let arrival = u64::from_le_bytes(bytes(&mut self.input)?);
        if arrival < self.header.branch.ply { return Err(invalid("dump vertex precedes the departure")); }
        let state = match bytes::<1>(&mut self.input)?[0] {
            0 => State::Unresolved, 1 => State::AttackerWin,
            2 => State::Exit,
            _ => return Err(invalid("invalid dump vertex state")),
        };
        let earliest_exit = if flag(bytes::<1>(&mut self.input)?[0])? {
            if position.grace() { return Err(invalid("dump exit still has exhaustion grace")); }
            Some(exit_ply(&mut self.input)?)
        } else {
            if state == State::Exit { return Err(invalid("dump exit has no arrival bound")); }
            None
        };
        let all_attacks_open = flag(bytes::<1>(&mut self.input)?[0])?;
        let edges = u32::from_le_bytes(bytes(&mut self.input)?);
        self.vertices_left -= 1;
        self.edges_left = edges;
        Ok(Some(Vertex { position, arrival, state, earliest_exit, all_attacks_open, edges }))
    }

    pub fn edge(&mut self) -> io::Result<Edge> {
        if self.edges_left == 0 { return Err(invalid("no edges remain in the current dump vertex")); }
        let mv = read_move(&mut self.input)?;
        let reply = match bytes::<1>(&mut self.input)?[0] {
            0 => Reply::Other, 1 => Reply::Selected, 2 => Reply::Losing,
            _ => return Err(invalid("invalid dump reply state")),
        };
        let tag = bytes::<1>(&mut self.input)?[0];
        let target = read_target(&mut self.input, tag, self.header.vertices)?;
        self.edges_left -= 1;
        Ok(Edge { mv, reply, target })
    }

    pub fn finish(mut self) -> io::Result<()> {
        if self.vertices_left != 0 || self.edges_left != 0 { return Err(invalid("unread graph records")); }
        match self.input.read(&mut [0])? {
            0 => Ok(()),
            _ => Err(invalid("extra bytes after the graph")),
        }
    }
}

fn read_target(input: &mut impl Read, tag: u8, vertices: u32) -> io::Result<Target> {
    match tag {
        0 => {
            let id = u32::from_le_bytes(bytes(input)?);
            if id >= vertices { return Err(invalid("dump target exceeds the vertex count")); }
            Ok(Target::Vertex(id))
        }
        1 => Ok(Target::SafeTerminal),
        2 => Ok(Target::AttackerWin),
        3 => {
            let earliest = exit_ply(input)?;
            let position = PositionRecord::read(input)?;
            if position.grace() { return Err(invalid("dump exit still has exhaustion grace")); }
            Ok(Target::Exit { earliest, position })
        }
        _ => Err(invalid("invalid dump edge target")),
    }
}

fn exit_ply(input: &mut impl Read) -> io::Result<Ply> {
    let ply = u64::from_le_bytes(bytes(input)?);
    if ply == Ply::MAX { return Err(invalid("invalid dump exit arrival")); }
    Ok(ply)
}

fn read_move(input: &mut impl Read) -> io::Result<Move> {
    decode_move(bytes(input)?).map_err(|error| invalid(error.to_string()))
}

fn bytes<const N: usize>(input: &mut impl Read) -> io::Result<[u8; N]> {
    let mut data = [0; N];
    input.read_exact(&mut data)?;
    Ok(data)
}

fn flag(byte: u8) -> io::Result<bool> {
    match byte { 0 => Ok(false), 1 => Ok(true), _ => Err(invalid("invalid dump flag")) }
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}
