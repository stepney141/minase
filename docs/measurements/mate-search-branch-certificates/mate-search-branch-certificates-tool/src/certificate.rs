//! 目録と分岐証明書は第2版。バイナリはすべて小端で、詰め物はない。
//!
//! `upper.cert` は独立した第1版: `MSBCUPPR` (8B), 版 (u32), 根の高さ
//! U (u64), 攻め方の着手数 (u64), 検査順の着手。順序と合流の規則は `upper` にある。
//! `branch-N.cert`: `MSBCBRCH` (8B), 版 (u32), 問題の照合値 (32B),
//! 番号 (u64), 分岐手数 (u64),
//! 別の王手 (4B), 種類 (u8: 0=閉じたグラフ, 1=期限つきグラフ,
//! 2=残り手数つきの木), 期限または残り手数 (u64; 種類0は0),
//! 展開局面数 (u64), 応手数 (u64), 参照数 (u64), 参照番号 (u64) の昇順列、
//! 検査順の応手。種類2は参照を持たず、応手は `bounded_check` の深さ優先順とする。
//! 着手は移動元、移動先、経由升 (なし=144)、成り (0/1) の
//! 各1B。移動元・先と有効な経由升は、監査の升順で0..143。
//!
//! `manifest.json`: 版、`problem` (JCSA、事前の履歴を含まないSFEN、U、
//! 最長手順)、問題の照合値、列挙順の分岐、上界のファイル名・SHA-256・U・
//! 展開局面数、確定順の分岐証明書 (番号、ファイル名、SHA-256、分岐、
//! 種類、参照番号、展開局面数、応手数)、確定順の試行 (分岐、巡回番号、
//! 実行番号、結果、理由)。早詰みの手数は別の王手を指した直後から数える。
//! `runs` は実行順に並び、番号は先頭を1とする。各実行は生成部、検査器、
//! `bounded` の場合は照会用の実行ファイルのSHA-256を記録する。
//! `witness_rule` は実行で使った共有の規則であり、欄がなければ `ply` と読む。
//! 目録の照合値は小文字の16進、着手は上の4数のCSV文字列。
//! 目録の改名が確定点であり、一覧にないファイルは検査に使わない。
//! 診断用のディレクトリでは `upper` が null になる。通常の検査はこれを拒む。
//!
//! `attempts.jsonl` は生成部の詳細記録。検査器は読まない。再開時は目録の
//! `journal` が記録する確定範囲の長さ（バイト）とSHA-256を検査し、それ以後の
//! 未確定分だけを切り捨てる。

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, BufWriter, Read, Seek, Write};
use std::num::NonZeroU64;
use std::path::Path;

use minase_core::Move;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::graph::Ply;
use crate::puzzle::{csv_move, decode_move, encode_move, format_move};
use crate::verify::WitnessRule;

pub const VERSION: u32 = 2;
const UPPER_VERSION: u32 = 1;
pub const MANIFEST: &str = "manifest.json";
pub const UPPER: &str = "upper.cert";
const UPPER_MAGIC: [u8; 8] = *b"MSBCUPPR";
const BRANCH_MAGIC: [u8; 8] = *b"MSBCBRCH";
const UPPER_HEADER: u64 = 28;
const BRANCH_HEADER: u64 = 97;

pub type ProblemDigest = [u8; 32];

#[derive(Debug)]
pub enum FormatError {
    Io(io::Error),
    Json(serde_json::Error),
    Magic,
    Version(u32),
    Length,
    Move([u8; 4]),
    Kind(u8),
    Inconsistent(&'static str),
    Reference(u64),
    Digest(String),
    ProblemMismatch,
}

impl fmt::Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Json(error) => error.fmt(f),
            Self::Magic => f.write_str("invalid certificate identifier"),
            Self::Version(version) => write!(f, "unsupported certificate format version {version}"),
            Self::Length => f.write_str("certificate length does not match its header"),
            Self::Move(bytes) => write!(f, "invalid four-byte move {bytes:?}"),
            Self::Kind(kind) => write!(f, "unknown certificate kind {kind}"),
            Self::Inconsistent(field) => write!(f, "invalid or inconsistent certificate {field}"),
            Self::Reference(number) => write!(f, "invalid certificate reference {number}"),
            Self::Digest(file) => write!(f, "SHA-256 mismatch: {file}"),
            Self::ProblemMismatch => f.write_str("certificate problem SHA-256 does not match the manifest problem"),
        }
    }
}

impl std::error::Error for FormatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for FormatError {
    fn from(error: io::Error) -> Self { Self::Io(error) }
}

impl From<serde_json::Error> for FormatError {
    fn from(error: serde_json::Error) -> Self { Self::Json(error) }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct CsvMove(pub Move);

impl Serialize for CsvMove {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format_move(self.0))
    }
}

impl<'de> Deserialize<'de> for CsvMove {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let csv = String::deserialize(deserializer)?;
        csv_move(&csv).map(Self).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchId {
    pub ply: Ply,
    #[serde(rename = "move")]
    pub departure: CsvMove,
}

impl BranchId {
    pub fn new(ply: Ply, mv: Move) -> Self { Self { ply, departure: CsvMove(mv) } }
    pub fn order_key(self) -> (Ply, [u8; 4]) { (self.ply, encode_move(self.departure.0)) }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
    pub rules: String,
    pub sfen: String,
    pub upper_bound: Ply,
    pub line: Vec<CsvMove>,
}

pub fn problem_digest(problem: &Problem, canonical_sfen: &str, upper_sha256: Option<&str>) -> ProblemDigest {
    // Prefix the two UTF-8 strings and the move sequence with their lengths.
    // SFEN is regenerated from the parsed position with next move number 1.
    let mut hash = Sha256::new();
    hash.update(b"MSBC-PROBLEM\0");
    for text in [problem.rules.as_str(), canonical_sfen] {
        hash.update((text.len() as u64).to_le_bytes());
        hash.update(text.as_bytes());
    }
    hash.update(problem.upper_bound.to_le_bytes());
    hash.update((problem.line.len() as u64).to_le_bytes());
    for &CsvMove(mv) in &problem.line {
        hash.update(encode_move(mv));
    }
    if let Some(sha) = upper_sha256 {
        hash.update([1]);
        hash.update(sha.as_bytes());
    } else {
        hash.update([0]);
    }
    hash.finalize().into()
}

pub fn digest_text(digest: ProblemDigest) -> String {
    format!("{:x}", sha2::digest::Output::<Sha256>::from(digest))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpperRecord {
    pub file: String,
    pub sha256: String,
    pub height: Ply,
    pub vertices: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Kind {
    Closed = 0,
    Timed = 1,
    Bounded = 2,
}

impl TryFrom<u8> for Kind {
    type Error = FormatError;
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Closed),
            1 => Ok(Self::Timed),
            2 => Ok(Self::Bounded),
            other => Err(FormatError::Kind(other)),
        }
    }
}

impl From<Kind> for u8 {
    fn from(kind: Kind) -> Self { kind as u8 }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BranchRecord {
    pub number: u64,
    pub file: String,
    pub sha256: String,
    pub branch: BranchId,
    pub kind: Kind,
    pub references: Vec<u64>,
    pub vertices: u64,
    pub replies: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrialResult { Verified, Unresolved, EarlyMateConfirmed, Excluded }

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrialRecord {
    pub branch: BranchId,
    pub round: NonZeroU64,
    pub run: NonZeroU64,
    pub result: TrialResult,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mate_plies: Option<Ply>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub version: u32,
    pub problem: Problem,
    pub problem_sha256: String,
    pub branches: Vec<BranchId>,
    pub upper: Option<UpperRecord>,
    pub certificates: Vec<BranchRecord>,
    pub attempts: Vec<TrialRecord>,
    pub runs: Vec<Execution>,
    pub journal: JournalPrefix,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    pub generator_sha256: String,
    pub checker_sha256: String,
    #[serde(default)]
    pub witness_rule: WitnessRule,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query_sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalPrefix {
    pub bytes: u64,
    pub sha256: String,
}

impl JournalPrefix {
    pub fn empty() -> Self {
        Self { bytes: 0, sha256: format!("{:x}", Sha256::digest([])) }
    }
}

impl Manifest {
    pub fn read(dir: &Path) -> Result<Self, FormatError> {
        let value: Self = serde_json::from_reader(BufReader::new(File::open(dir.join(MANIFEST))?))?;
        check_version(value.version, VERSION)?;
        if let Some(upper) = &value.upper && upper.file != UPPER {
            return Err(FormatError::Inconsistent("upper certificate filename"));
        }
        Ok(value)
    }

    pub fn replace(&self, dir: &Path) -> Result<(), FormatError> {
        let temp = dir.join("manifest.json.tmp");
        let mut file = BufWriter::new(create_temp(&temp)?);
        serde_json::to_writer(&mut file, self)?;
        file.write_all(b"\n")?;
        file.flush()?;
        file.get_ref().sync_all()?;
        fs::rename(temp, dir.join(MANIFEST))?;
        sync_directory(dir)?;
        Ok(())
    }
}

pub fn branch_name(number: u64) -> String { format!("branch-{number}.cert") }
pub fn temporary_branch_name(number: u64) -> String { format!("{}.tmp", branch_name(number)) }

pub fn create_temp(path: &Path) -> io::Result<File> {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    OpenOptions::new().write(true).create_new(true).open(path)
}

pub fn sync_directory(dir: &Path) -> io::Result<()> { File::open(dir)?.sync_all() }

pub fn sha256_file(path: &Path) -> io::Result<String> { sha256(&mut File::open(path)?) }

fn sha256(input: &mut impl Read) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let len = input.read(&mut buffer)?;
        if len == 0 { return Ok(format!("{:x}", hash.finalize())); }
        hash.update(&buffer[..len]);
    }
}

fn open(path: &Path, digest: Option<&str>) -> Result<(BufReader<File>, u64), FormatError> {
    let mut file = File::open(path)?;
    if let Some(expected) = digest {
        if sha256(&mut file)? != expected {
            return Err(FormatError::Digest(path.display().to_string()));
        }
        file.rewind()?;
    }
    let length = file.metadata()?.len();
    Ok((BufReader::new(file), length))
}

fn bytes<const N: usize>(input: &mut impl Read) -> Result<[u8; N], FormatError> {
    let mut bytes = [0; N];
    match input.read_exact(&mut bytes) {
        Ok(()) => Ok(bytes),
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => Err(FormatError::Length),
        Err(error) => Err(error.into()),
    }
}

fn check_version(version: u32, expected: u32) -> Result<(), FormatError> {
    if version == expected { Ok(()) } else { Err(FormatError::Version(version)) }
}

fn identifier(input: &mut impl Read, magic: [u8; 8], version: u32) -> Result<(), FormatError> {
    if bytes(input)? != magic { return Err(FormatError::Magic); }
    check_version(u32::from_le_bytes(bytes(input)?), version)
}

fn read_u64(input: &mut impl Read) -> Result<u64, FormatError> {
    Ok(u64::from_le_bytes(bytes(input)?))
}

fn read_move(input: &mut impl Read) -> Result<Move, FormatError> {
    let mv = bytes(input)?;
    decode_move(mv).map_err(|_| FormatError::Move(mv))
}

fn expected_length(header: u64, references: u64, moves: u64) -> Option<u64> {
    header.checked_add(references.checked_mul(8)?)?.checked_add(moves.checked_mul(4)?)
}

pub struct Moves<R> {
    input: R,
    remaining: u64,
}

impl<R: Read> Moves<R> {
    pub fn take(&mut self) -> Result<Option<Move>, FormatError> {
        if self.remaining == 0 { return Ok(None); }
        let mv = read_move(&mut self.input)?;
        self.remaining -= 1;
        Ok(Some(mv))
    }

    pub fn finish(mut self) -> Result<(), FormatError> {
        if self.remaining != 0 {
            return Err(FormatError::Inconsistent("unused moves"));
        }
        if self.input.read(&mut [0])? != 0 { return Err(FormatError::Length); }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct UpperHeader {
    pub height: Ply,
    pub attacks: u64,
}

impl UpperHeader {
    pub(crate) fn read<R: Read>(mut input: R, length: u64) -> Result<(Self, Moves<R>), FormatError> {
        identifier(&mut input, UPPER_MAGIC, UPPER_VERSION)?;
        let height = read_u64(&mut input)?;
        let attacks = read_u64(&mut input)?;
        if height == 0 || attacks == 0 { return Err(FormatError::Inconsistent("upper counts")); }
        if expected_length(UPPER_HEADER, 0, attacks) != Some(length) { return Err(FormatError::Length); }
        Ok((Self { height, attacks }, Moves { input, remaining: attacks }))
    }

    pub fn open(path: &Path, digest: Option<&str>) -> Result<(Self, Moves<BufReader<File>>), FormatError> {
        let (file, len) = open(path, digest)?;
        Self::read(file, len)
    }

    pub fn write(output: &mut impl Write, height: Ply, attacks: &[Move]) -> io::Result<()> {
        output.write_all(&UPPER_MAGIC)?;
        output.write_all(&UPPER_VERSION.to_le_bytes())?;
        output.write_all(&height.to_le_bytes())?;
        output.write_all(&(attacks.len() as u64).to_le_bytes())?;
        write_moves(output, attacks)
    }
}

#[derive(Debug)]
pub struct BranchHeader {
    pub number: u64,
    pub problem: ProblemDigest,
    pub branch: BranchId,
    pub kind: Kind,
    pub limit: Ply,
    pub vertices: u64,
    pub replies: u64,
    pub references: Vec<u64>,
}

impl BranchHeader {
    fn read_problem(input: &mut impl Read) -> Result<ProblemDigest, FormatError> {
        identifier(input, BRANCH_MAGIC, VERSION)?;
        bytes(input)
    }

    pub fn check_problem(path: &Path, expected: ProblemDigest) -> Result<(), FormatError> {
        let actual = Self::read_problem(&mut BufReader::new(File::open(path)?))?;
        if actual != expected { return Err(FormatError::ProblemMismatch); }
        Ok(())
    }

    fn read<R: Read>(mut input: R, length: u64, expected_number: u64) -> Result<(Self, Moves<R>), FormatError> {
        let problem = Self::read_problem(&mut input)?;
        let number = read_u64(&mut input)?;
        if number == 0 || number != expected_number { return Err(FormatError::Inconsistent("number")); }
        let ply = read_u64(&mut input)?;
        if ply == 0 { return Err(FormatError::Inconsistent("departure ply")); }
        let branch = BranchId::new(ply, read_move(&mut input)?);
        let [kind] = bytes(&mut input)?;
        let kind = Kind::try_from(kind)?;
        let limit = read_u64(&mut input)?;
        let vertices = read_u64(&mut input)?;
        let replies = read_u64(&mut input)?;
        let count = read_u64(&mut input)?;
        if kind == Kind::Closed && limit != 0 || replies > vertices || count >= number {
            return Err(FormatError::Inconsistent("limit/vertex/reply/reference counts"));
        }
        if expected_length(BRANCH_HEADER, count, replies) != Some(length) { return Err(FormatError::Length); }
        let mut references = Vec::new();
        references.try_reserve_exact(usize::try_from(count).map_err(|_| FormatError::Length)?)
            .map_err(|_| FormatError::Inconsistent("reference allocation"))?;
        let mut previous = 0;
        for _ in 0..count {
            let source = read_u64(&mut input)?;
            if source <= previous || source >= number { return Err(FormatError::Reference(source)); }
            references.push(source);
            previous = source;
        }
        Ok((Self { number, problem, branch, kind, limit, vertices, replies, references }, Moves { input, remaining: replies }))
    }

    pub fn open(path: &Path, digest: Option<&str>, number: u64) -> Result<(Self, Moves<BufReader<File>>), FormatError> {
        let (file, len) = open(path, digest)?;
        Self::read(file, len, number)
    }

    pub fn write(&self, output: &mut impl Write, moves: &[Move]) -> Result<(), FormatError> {
        if moves.len() as u64 != self.replies { return Err(FormatError::Inconsistent("reply count")); }
        output.write_all(&BRANCH_MAGIC)?;
        output.write_all(&VERSION.to_le_bytes())?;
        output.write_all(&self.problem)?;
        output.write_all(&self.number.to_le_bytes())?;
        output.write_all(&self.branch.ply.to_le_bytes())?;
        output.write_all(&encode_move(self.branch.departure.0))?;
        output.write_all(&[self.kind.into()])?;
        for field in [self.limit, self.vertices, self.replies, self.references.len() as u64] {
            output.write_all(&field.to_le_bytes())?;
        }
        for &source in &self.references { output.write_all(&source.to_le_bytes())?; }
        Ok(write_moves(output, moves)?)
    }

    pub fn matches(&self, record: &BranchRecord) -> bool {
        self.number == record.number && self.branch == record.branch && self.kind == record.kind
            && self.references == record.references && self.vertices == record.vertices && self.replies == record.replies
    }
}

fn write_moves(output: &mut impl Write, moves: &[Move]) -> io::Result<()> {
    for &mv in moves { output.write_all(&encode_move(mv))?; }
    Ok(())
}

#[cfg(test)]
mod tests;
