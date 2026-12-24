//! 対局と教師情報を保存するMNSD版3の二進形式。
//! 多バイト数値はリトルエンディアンである。以下の範囲は区画の先頭を0とし、上端を含まない。
//!
//! # ヘッダ（152バイト）
//!
//! | 位置 | 型 | 内容と値域 |
//! |---|---|---|
//! | 0..4 | `u8[4]` | 識別子`MNSD` |
//! | 4..8 | u32 | 版3 |
//! | 8..40 | `u8[32]` | UTF-8の規則セット名。NULを含まない最大32バイトを0で埋める |
//! | 40..80 | `u8[40]` | 生成コミット。大小文字を許す40桁のASCII 16進数字 |
//! | 80..112 | `u8[32]` | 教師の重みの検査和。駒得評価または探索なしでは全0 |
//! | 112 | u8 | 教師の種類。αβ探索0、モンテカルロ木探索（MCTS）1、探索なし2 |
//! | 113..120 | `u8[7]` | 予約。全0 |
//! | 120..128 | u64 | 教師の規模。αβのノード上限、MCTSの探索回数、探索なしでは0 |
//! | 128..136 | u64 | 生成の基本シード |
//! | 136..144 | u64 | 対局数 |
//! | 144..152 | u64 | 手順の項目の総数 |
//!
//! 規則セット名は[`parse_rule_set`]と[`Rules::from_codes`]の両方を通る必要がある。
//! NUL以後の非0バイト、不正なUTF-8、未知の規則、規則の欠落・重複・矛盾を拒否する。
//! 探索なしでは検査和と規模が0でなければ拒否する。
//! それ以外の規模とシードはu64全域を許す。件数は[`Writer::finish`]で確定する。
//!
//! # 対局ヘッダ（161バイト）
//!
//! | 位置 | 型 | 内容と値域 |
//! |---|---|---|
//! | 0..4 | u32 | 対局番号。0も許す。ファイル内では厳密な昇順 |
//! | 4 | u8 | 由来。乱数開始の自己対局0、実戦開始の自己対局1、実戦対局2、合成3 |
//! | 5 | u8 | 結果。先手勝ち0、後手勝ち1、引き分け2 |
//! | 6 | u8 | 終局理由。下記の0〜14 |
//! | 7 | u8 | 予約。0 |
//! | 8..10 | u16 | 開始局面までの着手数。0〜65,535手 |
//! | 10..14 | u32 | 項目数n。1以上で、開始手数+n−1が65,535以下 |
//! | 14..158 | `u8[144]` | `Square::dense_index`順の盤。下記の駒コードと保留印 |
//! | 158 | u8 | 開始局面の手番。先手0、後手1 |
//! | 159 | u8 | 先獅子の対象升。dense_indexの0〜143、なければ255 |
//! | 160 | u8 | 獅子を取った麒麟が同じ着手で成った印。0か1 |
//!
//! 理由0は対局に由来しないことを表し、合成かつ結果2の場合に限る。
//! 合成以外は理由0を使えない。勝ちの理由は王駒の捕獲1、反復2、駒枯れ3、裸玉4、
//! 合法手なし5、詰み6、投了7で、結果0か1の場合に限る。
//! 引き分けの理由は反復8、駒枯れ9、裸玉10、合意11で、結果2の場合に限る。
//! 理由12は王手限定の3手以内の勝ちによる打ち切りで、結果0か1の場合に限る。
//! この打ち切りは審判層の裁定ではなく、[`Outcome::MateInThree`]として保持する。
//! 理由13は評価値による裁定で、結果0か1に限り、[`Outcome::EvaluationAdjudication`]として保持する。
//! 理由14は手数上限による引き分けで、結果2に限り、[`Outcome::MaxPlyDraw`]として保持する。
//! 理由の追加は既存の符号化を変えないため、版3を保つ。
//! 結果は来歴として保持する。投了・合意・理由12〜14の打ち切りもあるため、再生結果との一致は要求しない。
//!
//! 空升は0、駒は`1 + PieceKind::index() + 29×成りビット + 64×陣営`で表す。
//! 先手は1〜58、後手は65〜122のうち、`PieceCode`の検査付きコンストラクタが受理する組だけを許す。
//! 最上位ビット128は成り権保留を表す。空升や保留不適格な駒の印を拒否する。
//! 復元は`PositionBuilder`で配置と保留印を戻し、`set_lion_capture`と`validate`で検査する。
//! 対象升が255なら麒麟成りの印は0とし、印は盤から復元した値と一致しなければならない。
//! 王駒の存在など到達可能性は要求しないので、検査を通る合成局面も保存できる。
//!
//! # 手順の項目と方策の候補
//!
//! k番目の項目は開始局面からk手後の局面を表す。最後の項目だけが指した手を持たない。
//! 固定部はαβと探索なしで7バイト、MCTSで11バイトであり、その直後に候補を並べる。
//!
//! | 位置 | 型 | 内容と値域 |
//! |---|---|---|
//! | 0..2 | u16 | 指した手の番号。なしは65,535 |
//! | 2..4 | i16 / u16 | 手番側の価値。αβはセンチポーン、MCTSは期待得点で1を65,535とする |
//! | 4 | u8 | 下位3ビットは除外理由。なし0、詰みの帯1、戦術的な局面2、反復の局面3、王手4。5〜7は拒否 |
//! | 同上 | 同上 | ビット3は価値なし、ビット4は指した手が最善手、ビット5〜7は0 |
//! | 5..7 | u16 | 方策の候補数。0なら方策なし、ただしビット4が立つ場合を除く |
//! | 7..11 | u32 | MCTSだけの根の総訪問回数。探索しなかった局面では0 |
//!
//! 価値なしなら価値欄は0。ビット4は指した手がある場合だけ使い、候補数は0とする。
//! この印は指した手を確率1とする方策である。価値の種類と訪問回数の有無はヘッダと一致させる。
//! 探索なしの項目は、価値なしのビット3が立ち、価値欄は0で、訪問回数と除外理由を持たない。
//! 方策は指した手があれば[`Policy::PlayedMove`]、最後の項目では[`Policy::None`]に限る。
//! これらの制約は読み込みと書き込みの両方で検査する。
//! 候補1つは4バイトで、0..2が着手番号u16、2..4が確率u16である。
//! 候補は着手番号の厳密な昇順で、重複、合法手数以上の番号、確率0、確率和が65,535でない列を拒否する。
//! メモリ上の候補も同じ順序で渡す。候補が明示されない合法手の確率は0である。
//!
//! 着手番号は、開始局面からファイルの規則で再生した[`Game::legal_moves`]を並べた0始まりの位置である。
//! R2・R3の禁止手は履歴から除かれる。開始局面より前の履歴は含まない。
//! 整列鍵は移動元dense_index、経由升dense_index（なければ255）、到達升dense_index、成り0か1を
//! 上位から並べた4バイトの符号なし整数とする。鍵の重複と合法手数65,535以上を拒否する。
//! 書き込みでは番号から戻した着手との一致も検査する。着手または候補がある項目だけ合法手を生成する。
//! 終局後にさらに指した手がある記録は拒否する。
//!
//! [`quantize_policy`]は非負の有限な重みを正の和で正規化し、65,535倍を切り捨てる。
//! 不足分は端数の大きい順に1ずつ配り、同率なら番号の小さい順を優先する。
//! 0になった候補を除いて番号順に返す。番号の重複、負・非有限の重み、和0は拒否する。
//! 有限な重みの総和のオーバーフローを避けるため、正規化前に最大重みで全体を割る。
//!
//! 読み込みでは途中切れ、予約欄の非0、未定義値、件数の不一致、末尾の余分なバイトを拒否する。
//! 最終対局を返す前に総数と末尾を検査し、空ファイルはヘッダの直後に末尾を検査する。
//! 入出力に失敗した読み書き器は再利用できない。書き出し先は空のストリームに限る。

use core::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};

use minase_core::piece::PIECE_KIND_COUNT;
use minase_core::rules::{RuleSetParseError, RulesError, parse_rule_set};
use minase_core::{
    Color, DrawReason, Game, GameError, GameResult, Move, PieceCode, PieceKind, Position,
    PositionBuildError, PositionBuilder, PositionError, Rules, Square, WinReason,
};

/// ファイル識別子。
pub const MAGIC: [u8; 4] = *b"MNSD";
/// 形式の版。
pub const FORMAT_VERSION: u32 = 3;
/// ヘッダ長（バイト）。
pub const HEADER_LEN: usize = 152;
/// 対局ヘッダ長（バイト）。
pub const GAME_HEADER_LEN: usize = 161;

/// 途中で切れた区画。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    /// ファイルヘッダ。
    Header,
    /// 対局ヘッダ。
    GameHeader,
    /// 項目の固定部。
    Entry,
    /// 方策の候補。
    Candidate,
}

/// 形式の検査、局面の復元、入出力の失敗。
#[derive(Debug)]
pub enum Error {
    /// 識別子が異なる。
    InvalidMagic([u8; 4]),
    /// 対応していない版。
    UnsupportedVersion(u32),
    /// 規則セット名が32バイトを超えるかNULを含む。
    InvalidRuleSetName,
    /// 規則セット名がUTF-8かNUL埋めの規約に違反する。
    InvalidEncodedRuleSetName,
    /// 規則セットの構文が不正。
    RuleSetParse(RuleSetParseError),
    /// 規則セットの組み合わせが不正。
    Rules(RulesError),
    /// 生成コミットが40桁の16進ASCIIではない。
    InvalidGenerationCommit,
    /// 教師の種類が0〜2ではない。
    InvalidTeacherKind(u8),
    /// 探索なしの教師に非0の検査和または探索規模がある。
    NoSearchTeacherFields,
    /// 予約欄に非0の値がある。
    NonzeroReservedBytes,
    /// 由来が0〜3ではない。
    InvalidOrigin(u8),
    /// 結果が0〜2ではない。
    InvalidOutcome(u8),
    /// 終局理由が0〜14ではない。
    InvalidEndReason(u8),
    /// 結果と終局理由が整合しない。
    OutcomeReasonMismatch,
    /// 合成の由来と対局に由来しない結果が対応しない。
    OriginOutcomeMismatch,
    /// 項目が1つもない。
    EmptyGame,
    /// 最後の局面の手数がu16を超える。
    PlyOverflow,
    /// 対局番号が直前の番号以下。
    GameNumberNotIncreasing,
    /// 保存用の駒コードが不正。
    InvalidPieceCode(u8),
    /// 手番が0か1ではない。
    InvalidSideToMove(u8),
    /// 先獅子の升が0〜143か255ではない。
    InvalidLionSquare(u8),
    /// 麒麟成りの印が0か1ではない。
    InvalidLionPromotionFlag(u8),
    /// 先獅子の升なしで麒麟成りの印がある。
    LionPromotionWithoutSquare,
    /// 麒麟成りの印が復元局面と異なる。
    LionPromotionMismatch,
    /// 局面の構築に失敗した。
    PositionBuild(PositionBuildError),
    /// 局面の不変条件に違反した。
    Position(PositionError),
    /// 指した手が最後の項目にある。
    MoveOnLastEntry,
    /// 最後以外の項目に指した手がない。
    MissingPlayedMove,
    /// 項目の上位3ビットまたは除外理由に未定義の印がある。
    InvalidEntryFlags(u8),
    /// 価値なしの項目の価値欄が非0。
    NonzeroAbsentValue,
    /// 価値の種類がファイルの教師と異なる。
    ValueKindMismatch,
    /// αβまたは探索なしの項目に訪問回数がある。
    UnexpectedVisits,
    /// 探索なしの項目に除外理由がある。
    NoSearchExclusion,
    /// 探索なしの項目の方策が、指した手または最後の方策なしではない。
    NoSearchPolicy,
    /// MCTSの項目に訪問回数がない。
    MissingVisits,
    /// 最善手が指した手と同じ印に指した手がない。
    BestMoveWithoutPlayedMove,
    /// 最善手が指した手と同じ印に候補の列がある。
    BestMoveWithCandidates,
    /// 候補の列が空。方策なしには`Policy::None`を使う。
    EmptyPolicy,
    /// 候補数がu16に収まらない。
    TooManyCandidates,
    /// 方策の候補が昇順でない。
    CandidatesNotSorted,
    /// 方策の候補が重複している。
    DuplicateCandidate,
    /// 候補の確率が0。
    ZeroProbability,
    /// 候補の確率和が65,535ではない。
    InvalidProbabilitySum,
    /// 合法手の番号が範囲外。
    InvalidMoveIndex(u16),
    /// 書こうとした着手が合法手と一致しない。
    IllegalMove(Move),
    /// 合法手に同一の整列鍵がある。
    DuplicateMoveKey,
    /// 合法手数が65,535以上。
    TooManyLegalMoves,
    /// 終局後に指した手がある。
    MoveAfterGameOver,
    /// 手順の再生に失敗した。
    Replay(GameError),
    /// 量子化の重みが負か非有限。
    InvalidWeight,
    /// 量子化の重みの和が0。
    ZeroWeightSum,
    /// 量子化の番号が重複。
    DuplicateWeightIndex,
    /// 浮動小数点の誤差により最大剰余法の配分ができない。
    QuantizationPrecision,
    /// 件数がu64に収まらない。
    CountOverflow,
    /// ヘッダの項目総数と対局ごとの合計が異なる。
    EntryCountMismatch,
    /// 必要な区画が途中で切れている。
    Truncated(Section),
    /// 最終対局の後にバイトが残っている。
    TrailingBytes,
    /// 書き出し先が空でない。
    NonemptyOutput,
    /// 以前の入出力・復号失敗後の再利用。
    StreamFailed,
    /// 入出力の失敗。
    Io(io::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RuleSetParse(e) => write!(f, "invalid rule set: {e}"),
            Self::Rules(e) => write!(f, "invalid rules: {e}"),
            Self::PositionBuild(e) => write!(f, "cannot build position: {e}"),
            Self::Position(e) => write!(f, "invalid position: {e}"),
            Self::Replay(e) => write!(f, "cannot replay game: {e}"),
            Self::Io(e) => e.fmt(f),
            Self::NoSearchTeacherFields => {
                f.write_str("no-search teacher checksum and search budget must be zero")
            }
            Self::NoSearchExclusion => f.write_str("no-search entries must have no exclusion"),
            Self::NoSearchPolicy => {
                f.write_str("no-search policy must be the played move or absent on the last entry")
            }
            _ => write!(f, "invalid MNSD v3 data: {self:?}"),
        }
    }
}
impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::RuleSetParse(e) => Some(e),
            Self::Rules(e) => Some(e),
            Self::PositionBuild(e) => Some(e),
            Self::Position(e) => Some(e),
            Self::Replay(e) => Some(e),
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}
impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// 教師の価値と探索規模の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TeacherKind {
    /// αβ探索。
    AlphaBeta = 0,
    /// モンテカルロ木探索。
    Mcts = 1,
    /// 探索値、訪問回数、および探索の方策を持たない対局記録。
    NoSearch = 2,
}

/// 検証済みのファイルヘッダ。件数は書き込み完了時に設定される。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    rule_set: String,
    rules: Rules,
    generation_commit: String,
    network_checksum: [u8; 32],
    teacher_kind: TeacherKind,
    teacher_search_budget: u64,
    seed: u64,
    game_count: u64,
    entry_count: u64,
}
impl Header {
    /// 規則セットと来歴を検査し、件数0のヘッダを作る。
    /// `teacher_search_budget`は教師の探索規模で、αβ探索ならノード上限、モンテカルロ木探索なら探索回数を表す。
    /// `network_checksum`は`--eval-file`で読んだtatara形式のネットのファイル全体のSHA-256である。
    /// 探索なしでは`network_checksum`と`teacher_search_budget`をすべて0にする。
    pub fn new(
        rule_set: String,
        generation_commit: String,
        network_checksum: [u8; 32],
        teacher_kind: TeacherKind,
        teacher_search_budget: u64,
        seed: u64,
    ) -> Result<Self, Error> {
        if rule_set.len() > 32 || rule_set.as_bytes().contains(&0) {
            return Err(Error::InvalidRuleSetName);
        }
        let codes = parse_rule_set(&rule_set).map_err(Error::RuleSetParse)?;
        let rules = Rules::from_codes(&codes).map_err(Error::Rules)?;
        if generation_commit.len() != 40
            || !generation_commit.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::InvalidGenerationCommit);
        }
        if teacher_kind == TeacherKind::NoSearch
            && (network_checksum != [0; 32] || teacher_search_budget != 0)
        {
            return Err(Error::NoSearchTeacherFields);
        }
        Ok(Self {
            rule_set,
            rules,
            generation_commit,
            network_checksum,
            teacher_kind,
            teacher_search_budget,
            seed,
            game_count: 0,
            entry_count: 0,
        })
    }
    /// 規則セット名を返す。
    pub fn rule_set(&self) -> &str {
        &self.rule_set
    }
    /// 解釈した規則集合を返す。
    pub fn rules(&self) -> Rules {
        self.rules
    }
    /// 生成コミットを返す。
    pub fn generation_commit(&self) -> &str {
        &self.generation_commit
    }
    /// `--eval-file`で読んだネットのファイル全体のSHA-256を返す。
    /// 探索なしの対局記録ではすべて0を返す。
    pub fn network_checksum(&self) -> &[u8; 32] {
        &self.network_checksum
    }
    /// 教師の種類を返す。
    pub fn teacher_kind(&self) -> TeacherKind {
        self.teacher_kind
    }
    /// 教師の探索規模を返す。αβ探索ならノード上限、MCTSなら探索回数、探索なしなら0である。
    pub fn teacher_search_budget(&self) -> u64 {
        self.teacher_search_budget
    }
    /// 基本シードを返す。
    pub fn seed(&self) -> u64 {
        self.seed
    }
    /// 対局数を返す。
    pub fn game_count(&self) -> u64 {
        self.game_count
    }
    /// 項目の総数を返す。
    pub fn entry_count(&self) -> u64 {
        self.entry_count
    }

    /// 指定した件数を持つ152バイトの符号化済みヘッダを返す。
    ///
    /// 元のヘッダが保持する件数は変更しない。
    pub fn encode_with_counts(&self, game_count: u64, entry_count: u64) -> [u8; HEADER_LEN] {
        let mut bytes = [0; HEADER_LEN];
        bytes[..4].copy_from_slice(&MAGIC);
        bytes[4..8].copy_from_slice(&FORMAT_VERSION.to_le_bytes());
        for (dst, src) in bytes[8..40].iter_mut().zip(self.rule_set.bytes()) {
            *dst = src;
        }
        bytes[40..80].copy_from_slice(self.generation_commit.as_bytes());
        bytes[80..112].copy_from_slice(&self.network_checksum);
        bytes[112] = self.teacher_kind as u8;
        bytes[120..128].copy_from_slice(&self.teacher_search_budget.to_le_bytes());
        bytes[128..136].copy_from_slice(&self.seed.to_le_bytes());
        bytes[136..144].copy_from_slice(&game_count.to_le_bytes());
        bytes[144..152].copy_from_slice(&entry_count.to_le_bytes());
        bytes
    }

    fn write(&self, w: &mut impl Write) -> Result<(), Error> {
        w.write_all(&self.encode_with_counts(self.game_count, self.entry_count))?;
        Ok(())
    }
    fn read(r: &mut impl Read) -> Result<Self, Error> {
        let bytes = input::<HEADER_LEN>(r, Section::Header)?;
        let mut r = bytes.as_slice();
        let magic = input::<4>(&mut r, Section::Header)?;
        if magic != MAGIC {
            return Err(Error::InvalidMagic(magic));
        }
        let version = u32::from_le_bytes(input(&mut r, Section::Header)?);
        if version != FORMAT_VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        let name = input::<32>(&mut r, Section::Header)?;
        let mut rule_set = Vec::new();
        let mut padding = false;
        for byte in name {
            if byte == 0 {
                padding = true;
            } else if padding {
                return Err(Error::InvalidEncodedRuleSetName);
            } else {
                rule_set.push(byte);
            }
        }
        let rule_set = String::from_utf8(rule_set).map_err(|_| Error::InvalidEncodedRuleSetName)?;
        let commit = String::from_utf8(input::<40>(&mut r, Section::Header)?.to_vec())
            .map_err(|_| Error::InvalidGenerationCommit)?;
        let checksum = input(&mut r, Section::Header)?;
        let [kind] = input(&mut r, Section::Header)?;
        let kind = match kind {
            0 => TeacherKind::AlphaBeta,
            1 => TeacherKind::Mcts,
            2 => TeacherKind::NoSearch,
            x => return Err(Error::InvalidTeacherKind(x)),
        };
        if input::<7>(&mut r, Section::Header)? != [0; 7] {
            return Err(Error::NonzeroReservedBytes);
        }
        let teacher_search_budget = u64::from_le_bytes(input(&mut r, Section::Header)?);
        let seed = u64::from_le_bytes(input(&mut r, Section::Header)?);
        let mut header = Self::new(
            rule_set,
            commit,
            checksum,
            kind,
            teacher_search_budget,
            seed,
        )?;
        header.game_count = u64::from_le_bytes(input(&mut r, Section::Header)?);
        header.entry_count = u64::from_le_bytes(input(&mut r, Section::Header)?);
        Ok(header)
    }
}

/// 教師データの局面を作った経路。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
#[repr(u8)]
pub enum Origin {
    /// 乱数開始の自己対局。
    RandomSelfplay = 0,
    /// 実戦開始の自己対局。
    HumanOpeningSelfplay = 1,
    /// 実戦対局。
    HumanGame = 2,
    /// 対局に由来しない合成局面。
    Synthetic = 3,
}
impl Origin {
    /// 永続形式の由来コードを検査する。
    pub fn from_code(value: u8) -> Result<Self, Error> {
        match value {
            0 => Ok(Self::RandomSelfplay),
            1 => Ok(Self::HumanOpeningSelfplay),
            2 => Ok(Self::HumanGame),
            3 => Ok(Self::Synthetic),
            x => Err(Error::InvalidOrigin(x)),
        }
    }
}

/// 対局結果、または対局に由来しないことを表す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 実際の対局の結果と終局理由。
    Game(GameResult),
    /// 王手限定の3手以内の勝ちによる打ち切り。審判層の裁定とは区別する。
    MateInThree {
        /// 打ち切り時の手番側であり、勝ちが確認された側。
        winner: Color,
    },
    /// 評価値による裁定。審判層の裁定とは区別する。
    EvaluationAdjudication {
        /// 連続して優勢だった側。
        winner: Color,
    },
    /// 手数上限による引き分け。審判層の裁定とは区別する。
    MaxPlyDraw,
    /// 合成局面であり対局結果がない。
    NotFromGame,
}
impl Outcome {
    fn codes(self) -> (u8, u8) {
        match self {
            Self::NotFromGame => (2, 0),
            Self::MaxPlyDraw => (2, 14),
            Self::MateInThree { winner } => (winner as u8, 12),
            Self::EvaluationAdjudication { winner } => (winner as u8, 13),
            Self::Game(GameResult::Win { winner, reason }) => (
                winner as u8,
                match reason {
                    WinReason::RoyalCapture => 1,
                    WinReason::Repetition => 2,
                    WinReason::PieceExhaustion => 3,
                    WinReason::BareKing => 4,
                    WinReason::Stalemate => 5,
                    WinReason::Mate => 6,
                    WinReason::Resignation => 7,
                },
            ),
            Self::Game(GameResult::Draw { reason }) => (
                2,
                match reason {
                    DrawReason::Repetition => 8,
                    DrawReason::PieceExhaustion => 9,
                    DrawReason::BareKing => 10,
                    DrawReason::Agreement => 11,
                },
            ),
        }
    }
    fn decode(result: u8, reason: u8) -> Result<Self, Error> {
        if result > 2 {
            return Err(Error::InvalidOutcome(result));
        }
        let winner = if result == 0 {
            Color::Black
        } else {
            Color::White
        };
        let value = match reason {
            0 => Self::NotFromGame,
            1..=7 => Self::Game(GameResult::Win {
                winner,
                reason: match reason {
                    1 => WinReason::RoyalCapture,
                    2 => WinReason::Repetition,
                    3 => WinReason::PieceExhaustion,
                    4 => WinReason::BareKing,
                    5 => WinReason::Stalemate,
                    6 => WinReason::Mate,
                    _ => WinReason::Resignation,
                },
            }),
            8..=11 => Self::Game(GameResult::Draw {
                reason: match reason {
                    8 => DrawReason::Repetition,
                    9 => DrawReason::PieceExhaustion,
                    10 => DrawReason::BareKing,
                    _ => DrawReason::Agreement,
                },
            }),
            12 => Self::MateInThree { winner },
            13 => Self::EvaluationAdjudication { winner },
            14 => Self::MaxPlyDraw,
            x => return Err(Error::InvalidEndReason(x)),
        };
        if value.codes().0 != result {
            return Err(Error::OutcomeReasonMismatch);
        }
        Ok(value)
    }
    fn validate_origin(self, origin: Origin) -> Result<(), Error> {
        if (origin == Origin::Synthetic) != (self == Self::NotFromGame) {
            return Err(Error::OriginOutcomeMismatch);
        }
        Ok(())
    }
}

/// 手番側の価値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// 探索値を持たない。
    None,
    /// αβの探索値（センチポーン）。
    AlphaBeta(i16),
    /// MCTSの期待得点。1を65,535とする。
    Mcts(u16),
}
/// 学習用途ごとの選別に使う除外理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Exclusion {
    /// 除外しない。
    None = 0,
    /// 詰みの帯。
    MateBand = 1,
    /// 戦術的な局面。
    Tactical = 2,
    /// 反復の局面。
    Repetition = 3,
    /// 手番側への王手。
    Check = 4,
}
/// 方策の指定。候補の列は[`Entry::new`]で検査される。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Policy {
    /// 方策がない。
    None,
    /// 指した手が最善手で、確率1。
    PlayedMove,
    /// 整列鍵の昇順の候補と量子化した確率。
    Candidates(Vec<(Move, u16)>),
}
/// 1局面の着手と教師情報。ファイルの教師との整合は書き込み時に検査する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    played_move: Option<Move>,
    value: Value,
    exclusion: Exclusion,
    policy: Policy,
    visits: Option<u32>,
}
impl Entry {
    /// 方策の順序、確率和、最善手の印を検査して項目を作る。
    pub fn new(
        played_move: Option<Move>,
        value: Value,
        exclusion: Exclusion,
        policy: Policy,
        visits: Option<u32>,
    ) -> Result<Self, Error> {
        match &policy {
            Policy::PlayedMove if played_move.is_none() => {
                return Err(Error::BestMoveWithoutPlayedMove);
            }
            Policy::Candidates(candidates) => {
                if candidates.is_empty() {
                    return Err(Error::EmptyPolicy);
                }
                if candidates.len() > usize::from(u16::MAX) {
                    return Err(Error::TooManyCandidates);
                }
                validate_probabilities(candidates.iter().map(|(mv, p)| (move_key(*mv), *p)))?;
            }
            _ => {}
        }
        Ok(Self {
            played_move,
            value,
            exclusion,
            policy,
            visits,
        })
    }
    /// 指した手を返す。
    pub fn played_move(&self) -> Option<Move> {
        self.played_move
    }
    /// 価値を返す。
    pub fn value(&self) -> Value {
        self.value
    }
    /// 除外理由を返す。
    pub fn exclusion(&self) -> Exclusion {
        self.exclusion
    }
    /// 方策を返す。
    pub fn policy(&self) -> &Policy {
        &self.policy
    }
    /// 根の総訪問回数を返す。
    pub fn visits(&self) -> Option<u32> {
        self.visits
    }
    fn validate_teacher(&self, kind: TeacherKind) -> Result<(), Error> {
        if matches!(
            (kind, self.value),
            (TeacherKind::AlphaBeta, Value::Mcts(_))
                | (TeacherKind::Mcts, Value::AlphaBeta(_))
                | (TeacherKind::NoSearch, Value::AlphaBeta(_) | Value::Mcts(_))
        ) {
            return Err(Error::ValueKindMismatch);
        }
        match (kind, self.visits) {
            (TeacherKind::AlphaBeta | TeacherKind::NoSearch, Some(_)) => {
                return Err(Error::UnexpectedVisits);
            }
            (TeacherKind::Mcts, None) => return Err(Error::MissingVisits),
            _ => {}
        }
        if kind == TeacherKind::NoSearch {
            if self.exclusion != Exclusion::None {
                return Err(Error::NoSearchExclusion);
            }
            if !matches!(
                (self.played_move, &self.policy),
                (Some(_), Policy::PlayedMove) | (None, Policy::None)
            ) {
                return Err(Error::NoSearchPolicy);
            }
        }
        Ok(())
    }
}

/// 開始局面と途切れない手順を持つ対局記録。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameRecord {
    game_number: u32,
    origin: Origin,
    outcome: Outcome,
    start_ply: u16,
    start_position: Position,
    entries: Vec<Entry>,
}
impl GameRecord {
    /// 局面、由来、手数、および最後だけ着手なしであることを検査する。
    /// 規則・履歴に依存する着手と教師の検査は[`Writer::write_game`]で行う。
    pub fn new(
        game_number: u32,
        origin: Origin,
        outcome: Outcome,
        start_ply: u16,
        start_position: Position,
        entries: Vec<Entry>,
    ) -> Result<Self, Error> {
        outcome.validate_origin(origin)?;
        start_position.validate().map_err(Error::Position)?;
        validate_entry_count(start_ply, entries.len() as u64)?;
        for (i, entry) in entries.iter().enumerate() {
            validate_played_move(entry.played_move.is_some(), i + 1 == entries.len())?;
        }
        Ok(Self {
            game_number,
            origin,
            outcome,
            start_ply,
            start_position,
            entries,
        })
    }
    /// 対局番号を返す。
    pub fn game_number(&self) -> u32 {
        self.game_number
    }
    /// 由来を返す。
    pub fn origin(&self) -> Origin {
        self.origin
    }
    /// 対局結果を返す。
    pub fn outcome(&self) -> Outcome {
        self.outcome
    }
    /// 開始局面の手数を返す。
    pub fn start_ply(&self) -> u16 {
        self.start_ply
    }
    /// 開始局面を返す。
    pub fn start_position(&self) -> &Position {
        &self.start_position
    }
    /// 手順の項目を返す。
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }
}

/// 復号した対局と各項目の局面。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedGame {
    record: GameRecord,
    positions: Vec<Position>,
}
impl DecodedGame {
    /// 復号した対局を返す。
    pub fn record(&self) -> &GameRecord {
        &self.record
    }
    /// 項目kの局面を添字kで保持する列を返す。項目数と同じ長さである。
    pub fn positions(&self) -> &[Position] {
        &self.positions
    }
    /// 対局と復元局面の所有権を返す。
    pub fn into_parts(self) -> (GameRecord, Vec<Position>) {
        (self.record, self.positions)
    }
}

fn move_key(mv: Move) -> u32 {
    u32::from_be_bytes([
        mv.from.dense_index() as u8,
        mv.mid.map_or(255, |s| s.dense_index() as u8),
        mv.to.dense_index() as u8,
        u8::from(mv.promote),
    ])
}
/// 履歴を含む合法手を形式の4バイト鍵で整列し、鍵の重複と手数の上限を検査する。
pub fn sorted_legal_moves(game: &Game) -> Result<Vec<Move>, Error> {
    let mut moves = game.legal_moves();
    if moves.len() >= usize::from(u16::MAX) {
        return Err(Error::TooManyLegalMoves);
    }
    moves.sort_unstable_by_key(|mv| move_key(*mv));
    let mut previous = None;
    for mv in &moves {
        let key = move_key(*mv);
        if previous == Some(key) {
            return Err(Error::DuplicateMoveKey);
        }
        previous = Some(key);
    }
    Ok(moves)
}

/// 最大剰余法で重みを量子化し、番号順・非0・和65,535の候補を返す。
pub fn quantize_policy(weights: &[(u16, f64)]) -> Result<Vec<(u16, u16)>, Error> {
    let mut sorted = weights.to_vec();
    sorted.sort_unstable_by_key(|(index, _)| *index);
    let mut previous = None;
    let mut maximum = 0.0_f64;
    for &(index, weight) in &sorted {
        if previous == Some(index) {
            return Err(Error::DuplicateWeightIndex);
        }
        previous = Some(index);
        if !weight.is_finite() || weight < 0.0 {
            return Err(Error::InvalidWeight);
        }
        maximum = maximum.max(weight);
    }
    if maximum == 0.0 {
        return Err(Error::ZeroWeightSum);
    }
    let sum: f64 = sorted.iter().map(|(_, weight)| weight / maximum).sum();
    let mut candidates = Vec::new();
    let mut allocated = 0_u32;
    for (index, weight) in sorted {
        let scaled = (weight / maximum) / sum * f64::from(u16::MAX);
        let floor = scaled.floor() as u16;
        allocated = allocated
            .checked_add(u32::from(floor))
            .ok_or(Error::QuantizationPrecision)?;
        candidates.push((index, floor, scaled.fract()));
    }
    let missing = u32::from(u16::MAX)
        .checked_sub(allocated)
        .ok_or(Error::QuantizationPrecision)?;
    if missing as usize > candidates.len() {
        return Err(Error::QuantizationPrecision);
    }
    candidates.sort_unstable_by(|a, b| b.2.total_cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    for (_, value, _) in candidates.iter_mut().take(missing as usize) {
        *value = value.checked_add(1).ok_or(Error::QuantizationPrecision)?;
    }
    candidates.sort_unstable_by_key(|c| c.0);
    Ok(candidates
        .into_iter()
        .filter(|c| c.1 != 0)
        .map(|(i, p, _)| (i, p))
        .collect())
}

fn validate_probabilities(candidates: impl IntoIterator<Item = (u32, u16)>) -> Result<(), Error> {
    let mut previous = None;
    let mut sum = 0_u64;
    for (index, probability) in candidates {
        if previous == Some(index) {
            return Err(Error::DuplicateCandidate);
        }
        if previous.is_some_and(|p| p > index) {
            return Err(Error::CandidatesNotSorted);
        }
        if probability == 0 {
            return Err(Error::ZeroProbability);
        }
        previous = Some(index);
        sum += u64::from(probability);
    }
    if sum != u64::from(u16::MAX) {
        return Err(Error::InvalidProbabilitySum);
    }
    Ok(())
}
fn validate_entry_count(ply: u16, count: u64) -> Result<(), Error> {
    if count == 0 {
        return Err(Error::EmptyGame);
    }
    if count > u64::from(u16::MAX - ply) + 1 {
        return Err(Error::PlyOverflow);
    }
    Ok(())
}
fn validate_played_move(has_move: bool, last: bool) -> Result<(), Error> {
    match (has_move, last) {
        (true, true) => Err(Error::MoveOnLastEntry),
        (false, false) => Err(Error::MissingPlayedMove),
        _ => Ok(()),
    }
}
fn validate_game_number(previous: Option<u32>, next: u32) -> Result<(), Error> {
    if previous.is_some_and(|p| p >= next) {
        return Err(Error::GameNumberNotIncreasing);
    }
    Ok(())
}
fn input<const N: usize>(r: &mut impl Read, section: Section) -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    r.read_exact(&mut bytes).map_err(|e| {
        if e.kind() == io::ErrorKind::UnexpectedEof {
            Error::Truncated(section)
        } else {
            Error::Io(e)
        }
    })?;
    Ok(bytes)
}
fn decode_piece(value: u8) -> Result<PieceCode, Error> {
    let (color, payload) = match value {
        1..=58 => (Color::Black, value - 1),
        65..=122 => (Color::White, value - 65),
        _ => return Err(Error::InvalidPieceCode(value)),
    };
    let kind = PieceKind::from_index(payload % PIECE_KIND_COUNT as u8)
        .ok_or(Error::InvalidPieceCode(value))?;
    if payload >= PIECE_KIND_COUNT as u8 {
        PieceCode::new_promoted(color, kind)
    } else {
        PieceCode::new(color, kind)
    }
    .ok_or(Error::InvalidPieceCode(value))
}
/// 升順に144個の駒コードを返す。最上位ビットは成り権保留を表す。
/// 駒種または陣営が不正な場合は局面エラーを返す。
pub fn encode_board(position: &Position) -> Result<[u8; 144], Error> {
    let mut board = [0; 144];
    for square in Square::all() {
        let code = match position.piece_at(square) {
            None => 0,
            Some(piece) => {
                let kind = piece
                    .kind()
                    .ok_or(Error::Position(PositionError::InvalidPieceCode { square }))?;
                let color = piece
                    .color()
                    .ok_or(Error::Position(PositionError::InvalidPieceCode { square }))?;
                1 + kind.index() as u8
                    + PIECE_KIND_COUNT as u8 * u8::from(piece.is_promoted())
                    + 64 * color as u8
            }
        };
        board[square.dense_index()] =
            code | (u8::from(position.promotion_deferred().contains(square)) << 7);
    }
    Ok(board)
}
fn write_position(w: &mut impl Write, position: &Position) -> Result<(), Error> {
    w.write_all(&encode_board(position)?)?;
    w.write_all(&[
        position.side_to_move() as u8,
        position
            .lion_capture_square()
            .map_or(255, |square| square.dense_index() as u8),
        u8::from(position.lion_capturer_promoted_to_lion()),
    ])?;
    Ok(())
}
fn read_position(r: &mut impl Read) -> Result<Position, Error> {
    let board = input::<144>(r, Section::GameHeader)?;
    let [side, lion, flag] = input(r, Section::GameHeader)?;
    let side = match side {
        0 => Color::Black,
        1 => Color::White,
        x => return Err(Error::InvalidSideToMove(x)),
    };
    let lion = if lion == 255 {
        None
    } else {
        Some(Square::from_dense(usize::from(lion)).ok_or(Error::InvalidLionSquare(lion))?)
    };
    if flag > 1 {
        return Err(Error::InvalidLionPromotionFlag(flag));
    }
    decode_position(&board, side, lion, flag == 1)
}

/// 駒コード、手番、先獅子の升と麒麟成りの印から検査済みの局面を復元する。
/// 駒コード、成り権保留、先獅子の印と局面の不変条件に違反する入力は拒否する。
pub fn decode_position(
    board: &[u8; 144],
    side: Color,
    lion: Option<Square>,
    lion_promotion: bool,
) -> Result<Position, Error> {
    if lion.is_none() && lion_promotion {
        return Err(Error::LionPromotionWithoutSquare);
    }
    let mut builder = PositionBuilder::new(side);
    for (square, &code) in Square::all().zip(board) {
        let piece = code & 127;
        if piece != 0 {
            builder
                .put(square, decode_piece(piece)?)
                .map_err(Error::PositionBuild)?;
        }
        if code & 128 != 0 {
            builder
                .mark_promotion_deferred(square)
                .map_err(Error::PositionBuild)?;
        }
    }
    let mut position = builder.finish().map_err(Error::PositionBuild)?;
    position.set_lion_capture(lion).map_err(Error::Position)?;
    position.validate().map_err(Error::Position)?;
    if position.lion_capturer_promoted_to_lion() != lion_promotion {
        return Err(Error::LionPromotionMismatch);
    }
    Ok(position)
}
fn move_index(moves: &[Move], mv: Move) -> Result<u16, Error> {
    let index = moves
        .binary_search_by_key(&move_key(mv), |m| move_key(*m))
        .map_err(|_| Error::IllegalMove(mv))?;
    if moves.get(index) != Some(&mv) {
        return Err(Error::IllegalMove(mv));
    }
    u16::try_from(index).map_err(|_| Error::TooManyLegalMoves)
}
fn move_at(moves: &[Move], index: u16) -> Result<Move, Error> {
    moves
        .get(usize::from(index))
        .copied()
        .ok_or(Error::InvalidMoveIndex(index))
}
fn legal_moves_for_entry(
    game: &Game,
    has_move: bool,
    has_candidates: bool,
) -> Result<Vec<Move>, Error> {
    if has_move && game.result().is_some() {
        return Err(Error::MoveAfterGameOver);
    }
    if has_move || has_candidates {
        sorted_legal_moves(game)
    } else {
        Ok(Vec::new())
    }
}
fn write_entry(
    w: &mut impl Write,
    entry: &Entry,
    game: &mut Game,
    kind: TeacherKind,
) -> Result<(), Error> {
    entry.validate_teacher(kind)?;
    let candidates = match &entry.policy {
        Policy::Candidates(c) => c.as_slice(),
        _ => &[],
    };
    let moves = legal_moves_for_entry(game, entry.played_move.is_some(), !candidates.is_empty())?;
    let played = match entry.played_move {
        Some(mv) => move_index(&moves, mv)?,
        None => u16::MAX,
    };
    w.write_all(&played.to_le_bytes())?;
    let value = match entry.value {
        Value::None => [0; 2],
        Value::AlphaBeta(v) => v.to_le_bytes(),
        Value::Mcts(v) => v.to_le_bytes(),
    };
    w.write_all(&value)?;
    let flags = entry.exclusion as u8
        | (u8::from(entry.value == Value::None) << 3)
        | (u8::from(entry.policy == Policy::PlayedMove) << 4);
    w.write_all(&[flags])?;
    w.write_all(
        &u16::try_from(candidates.len())
            .map_err(|_| Error::TooManyCandidates)?
            .to_le_bytes(),
    )?;
    if let Some(visits) = entry.visits {
        w.write_all(&visits.to_le_bytes())?;
    }
    for &(mv, probability) in candidates {
        w.write_all(&move_index(&moves, mv)?.to_le_bytes())?;
        w.write_all(&probability.to_le_bytes())?;
    }
    if let Some(mv) = entry.played_move {
        game.play(mv).map_err(Error::Replay)?;
    }
    Ok(())
}
fn read_entry(
    r: &mut impl Read,
    game: &mut Game,
    kind: TeacherKind,
    last: bool,
) -> Result<Entry, Error> {
    let played = u16::from_le_bytes(input(r, Section::Entry)?);
    let value_bytes = input::<2>(r, Section::Entry)?;
    let [flags] = input(r, Section::Entry)?;
    let count = u16::from_le_bytes(input(r, Section::Entry)?);
    let visits = match kind {
        TeacherKind::AlphaBeta | TeacherKind::NoSearch => None,
        TeacherKind::Mcts => Some(u32::from_le_bytes(input(r, Section::Entry)?)),
    };
    if flags & 0xe0 != 0 || flags & 7 > 4 {
        return Err(Error::InvalidEntryFlags(flags));
    }
    let value = if flags & 8 != 0 {
        if value_bytes != [0; 2] {
            return Err(Error::NonzeroAbsentValue);
        }
        Value::None
    } else {
        match kind {
            TeacherKind::AlphaBeta => Value::AlphaBeta(i16::from_le_bytes(value_bytes)),
            TeacherKind::Mcts => Value::Mcts(u16::from_le_bytes(value_bytes)),
            TeacherKind::NoSearch => return Err(Error::ValueKindMismatch),
        }
    };
    if flags & 16 != 0 {
        if played == u16::MAX {
            return Err(Error::BestMoveWithoutPlayedMove);
        }
        if count != 0 {
            return Err(Error::BestMoveWithCandidates);
        }
    }
    validate_played_move(played != u16::MAX, last)?;
    let moves = legal_moves_for_entry(game, played != u16::MAX, count != 0)?;
    let played_move = if played == u16::MAX {
        None
    } else {
        Some(move_at(&moves, played)?)
    };
    let mut candidates = Vec::new();
    for _ in 0..count {
        let index = u16::from_le_bytes(input(r, Section::Candidate)?);
        let probability = u16::from_le_bytes(input(r, Section::Candidate)?);
        candidates.push((move_at(&moves, index)?, probability));
    }
    let policy = if flags & 16 != 0 {
        Policy::PlayedMove
    } else if count == 0 {
        Policy::None
    } else {
        Policy::Candidates(candidates)
    };
    let exclusion = match flags & 7 {
        0 => Exclusion::None,
        1 => Exclusion::MateBand,
        2 => Exclusion::Tactical,
        3 => Exclusion::Repetition,
        4 => Exclusion::Check,
        _ => return Err(Error::InvalidEntryFlags(flags)),
    };
    let entry = Entry::new(played_move, value, exclusion, policy, visits)?;
    entry.validate_teacher(kind)?;
    if let Some(mv) = played_move {
        game.play(mv).map_err(Error::Replay)?;
    }
    Ok(entry)
}

/// 対局を検証して書き、完了時に件数を確定する書き込み器。
pub struct Writer<W> {
    inner: W,
    header: Header,
    previous_number: Option<u32>,
    failed: bool,
}
impl<W: Write + Seek> Writer<W> {
    /// 空の出力先に対局数0・項目数0の仮ヘッダを書く。
    pub fn new(mut inner: W, mut header: Header) -> Result<Self, Error> {
        if inner.seek(SeekFrom::End(0))? != 0 {
            return Err(Error::NonemptyOutput);
        }
        header.game_count = 0;
        header.entry_count = 0;
        header.write(&mut inner)?;
        Ok(Self {
            inner,
            header,
            previous_number: None,
            failed: false,
        })
    }
    /// 全項目を再生して検査した後、1局を書き出す。検査エラーでは出力を変更しない。
    pub fn write_game(&mut self, record: &GameRecord) -> Result<(), Error> {
        if self.failed {
            return Err(Error::StreamFailed);
        }
        validate_game_number(self.previous_number, record.game_number)?;
        let games = self
            .header
            .game_count
            .checked_add(1)
            .ok_or(Error::CountOverflow)?;
        let entries = self
            .header
            .entry_count
            .checked_add(record.entries.len() as u64)
            .ok_or(Error::CountOverflow)?;
        let mut bytes = Vec::new();
        bytes.write_all(&record.game_number.to_le_bytes())?;
        let (outcome, reason) = record.outcome.codes();
        bytes.write_all(&[record.origin as u8, outcome, reason, 0])?;
        bytes.write_all(&record.start_ply.to_le_bytes())?;
        bytes.write_all(&(record.entries.len() as u32).to_le_bytes())?;
        write_position(&mut bytes, &record.start_position)?;
        let mut game = Game::from_position(self.header.rules, record.start_position.clone());
        for entry in &record.entries {
            write_entry(&mut bytes, entry, &mut game, self.header.teacher_kind)?;
        }
        if let Err(error) = self.inner.write_all(&bytes) {
            self.failed = true;
            return Err(Error::Io(error));
        }
        self.header.game_count = games;
        self.header.entry_count = entries;
        self.previous_number = Some(record.game_number);
        Ok(())
    }
    /// ヘッダへ件数を書き戻してフラッシュし、末尾に位置する出力先を返す。
    pub fn finish(mut self) -> Result<W, Error> {
        if self.failed {
            return Err(Error::StreamFailed);
        }
        self.inner.seek(SeekFrom::Start(0))?;
        self.header.write(&mut self.inner)?;
        self.inner.seek(SeekFrom::End(0))?;
        self.inner.flush()?;
        Ok(self.inner)
    }
}

/// 対局を逐次復号し、手順を再生して各項目の局面を返す読み込み器。
pub struct Reader<R> {
    inner: R,
    header: Header,
    read_games: u64,
    read_entries: u64,
    previous_number: Option<u32>,
    failed: bool,
}
impl<R: Read> Reader<R> {
    /// ヘッダを検査する。対局数0なら項目数0と直後の末尾も検査する。
    pub fn new(mut inner: R) -> Result<Self, Error> {
        let header = Header::read(&mut inner)?;
        let mut reader = Self {
            inner,
            header,
            read_games: 0,
            read_entries: 0,
            previous_number: None,
            failed: false,
        };
        if reader.header.game_count == 0 {
            reader.check_end()?;
        }
        Ok(reader)
    }
    /// 復号したヘッダを返す。
    pub fn header(&self) -> &Header {
        &self.header
    }
    /// 次の対局を返す。最終対局を返す前に項目総数と末尾を検査する。
    pub fn read_game(&mut self) -> Result<Option<DecodedGame>, Error> {
        if self.failed {
            return Err(Error::StreamFailed);
        }
        let result = self.read_next();
        if result.is_err() {
            self.failed = true;
        }
        result
    }
    /// 入力の所有権を返す。未読の対局は検査しない。
    pub fn into_inner(self) -> R {
        self.inner
    }
    fn read_next(&mut self) -> Result<Option<DecodedGame>, Error> {
        if self.read_games == self.header.game_count {
            return Ok(None);
        }
        let bytes = input::<GAME_HEADER_LEN>(&mut self.inner, Section::GameHeader)?;
        let mut r = bytes.as_slice();
        let number = u32::from_le_bytes(input(&mut r, Section::GameHeader)?);
        validate_game_number(self.previous_number, number)?;
        let [origin, outcome, reason, reserved] = input(&mut r, Section::GameHeader)?;
        let origin = Origin::from_code(origin)?;
        let outcome = Outcome::decode(outcome, reason)?;
        outcome.validate_origin(origin)?;
        if reserved != 0 {
            return Err(Error::NonzeroReservedBytes);
        }
        let ply = u16::from_le_bytes(input(&mut r, Section::GameHeader)?);
        let count = u32::from_le_bytes(input(&mut r, Section::GameHeader)?);
        validate_entry_count(ply, u64::from(count))?;
        let total = self
            .read_entries
            .checked_add(u64::from(count))
            .ok_or(Error::CountOverflow)?;
        if total > self.header.entry_count {
            return Err(Error::EntryCountMismatch);
        }
        let start = read_position(&mut r)?;
        let mut game = Game::from_position(self.header.rules, start.clone());
        let mut entries = Vec::new();
        let mut positions = Vec::new();
        for index in 0..count {
            positions.push(game.position().clone());
            entries.push(read_entry(
                &mut self.inner,
                &mut game,
                self.header.teacher_kind,
                index + 1 == count,
            )?);
        }
        let record = GameRecord::new(number, origin, outcome, ply, start, entries)?;
        self.read_entries = total;
        self.read_games = self.read_games.checked_add(1).ok_or(Error::CountOverflow)?;
        self.previous_number = Some(number);
        if self.read_games == self.header.game_count {
            self.check_end()?;
        }
        Ok(Some(DecodedGame { record, positions }))
    }
    fn check_end(&mut self) -> Result<(), Error> {
        if self.read_entries != self.header.entry_count {
            return Err(Error::EntryCountMismatch);
        }
        let mut byte = [0];
        loop {
            match self.inner.read(&mut byte) {
                Ok(0) => return Ok(()),
                Ok(_) => return Err(Error::TrailingBytes),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Error::Io(e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use minase_core::test_util::sq;
    use std::io::Cursor;

    #[test]
    fn quantization_matches_hand_calculated_largest_remainders() {
        assert_eq!(
            quantize_policy(&[(5, 1.0), (2, 1.0)]).unwrap(),
            vec![(2, 32_768), (5, 32_767)]
        );
        // 1:3は16,383.75と49,151.25となり、端数の大きい前者に1を配る。
        assert_eq!(
            quantize_policy(&[(8, 1.0), (1, 3.0)]).unwrap(),
            vec![(1, 49_151), (8, 16_384)]
        );
        assert_eq!(
            quantize_policy(&[(7, 1.0), (1, 1.0), (3, 1.0)]).unwrap(),
            vec![(1, 21_845), (3, 21_845), (7, 21_845)]
        );
        assert_eq!(
            quantize_policy(&[(0, 0.0), (1, 1e-20), (2, 1.0)]).unwrap(),
            vec![(2, 65_535)]
        );
        assert_eq!(
            quantize_policy(&[(0, f64::MAX), (1, f64::MAX)]).unwrap(),
            vec![(0, 32_768), (1, 32_767)]
        );
        assert_eq!(
            quantize_policy(&[(0, f64::from_bits(1))]).unwrap(),
            vec![(0, 65_535)]
        );
        for weights in [vec![], vec![(1, 0.0)]] {
            assert!(matches!(
                quantize_policy(&weights),
                Err(Error::ZeroWeightSum)
            ));
        }
        for weight in [-1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(matches!(
                quantize_policy(&[(0, weight)]),
                Err(Error::InvalidWeight)
            ));
        }
        assert!(matches!(
            quantize_policy(&[(1, 1.0), (1, 2.0)]),
            Err(Error::DuplicateWeightIndex)
        ));
        for size in [2_u16, 10, 100, 1000] {
            let weights: Vec<_> = (0..size).map(|i| (i, f64::from(i + 1))).collect();
            let result = quantize_policy(&weights).unwrap();
            assert_eq!(
                result.iter().map(|(_, p)| u64::from(*p)).sum::<u64>(),
                65_535
            );
            assert!(result.iter().all(|(_, p)| *p > 0));
            assert!(result.windows(2).all(|w| w[0].0 < w[1].0));
        }
    }

    #[test]
    fn board_codes_round_trip_all_piece_states_colors_and_deferred_promotions() {
        // MNSDの駒コード式と、成り権保留を含む局面の保存契約を検証する。
        for color in Color::ALL {
            let square = sq(5, if color == Color::Black { 11 } else { 0 });
            for kind in PieceKind::ALL {
                for promoted in [false, true] {
                    let piece = if promoted {
                        PieceCode::new_promoted(color, kind)
                    } else {
                        PieceCode::new(color, kind)
                    };
                    let Some(piece) = piece else { continue };
                    for deferred in [false, true] {
                        if deferred && (promoted || !kind.can_promote()) {
                            continue;
                        }
                        for side in Color::ALL {
                            let mut builder = PositionBuilder::new(side);
                            builder.put(square, piece).unwrap();
                            if deferred {
                                builder.mark_promotion_deferred(square).unwrap();
                            }
                            let position = builder.finish().unwrap();
                            let codes = encode_board(&position).unwrap();
                            assert_eq!(
                                codes[square.dense_index()],
                                1 + kind.index() as u8
                                    + 29 * u8::from(promoted)
                                    + 64 * color as u8
                                    + 128 * u8::from(deferred)
                            );
                            assert_eq!(codes.iter().filter(|&&code| code != 0).count(), 1);
                            assert_eq!(
                                decode_position(&codes, side, None, false).unwrap(),
                                position
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn board_decoder_checks_deferred_and_lion_flags() {
        let mut codes = [0; 144];
        codes[0] = 63;
        assert!(matches!(
            decode_position(&codes, Color::Black, None, false),
            Err(Error::InvalidPieceCode(63))
        ));
        codes[0] = 128;
        assert!(matches!(
            decode_position(&codes, Color::Black, None, false),
            Err(Error::PositionBuild(_))
        ));
        codes[0] = 0;
        assert!(matches!(
            decode_position(&codes, Color::Black, None, true),
            Err(Error::LionPromotionWithoutSquare)
        ));
        for side in Color::ALL {
            for promoted in [false, true] {
                let square = sq(6, 6);
                let mut builder = PositionBuilder::new(side);
                let piece = if promoted {
                    PieceCode::new_promoted(side.opposite(), PieceKind::Lion)
                } else {
                    PieceCode::new(side.opposite(), PieceKind::Pawn)
                }
                .unwrap();
                builder.put(square, piece).unwrap();
                let mut position = builder.finish().unwrap();
                position.set_lion_capture(Some(square)).unwrap();
                let codes = encode_board(&position).unwrap();
                assert_eq!(
                    decode_position(&codes, side, Some(square), promoted).unwrap(),
                    position
                );
                assert!(matches!(
                    decode_position(&codes, side, Some(square), !promoted),
                    Err(Error::LionPromotionMismatch)
                ));
                assert!(matches!(
                    decode_position(&codes, side.opposite(), Some(square), promoted),
                    Err(Error::Position(_))
                ));
            }
        }
    }

    fn no_search_header() -> Header {
        Header::new(
            Rules::LISHOGI.to_string(),
            "a".repeat(40),
            [0; 32],
            TeacherKind::NoSearch,
            0,
            20261113,
        )
        .unwrap()
    }

    fn no_search_game() -> GameRecord {
        let mut game = Game::new(Rules::LISHOGI);
        let mut entries = Vec::new();
        for text in ["1i1h", "1d1e"] {
            let mv = minase_core::notation::usi::parse(game.position(), text).unwrap();
            game.play(mv).unwrap();
            entries.push(
                Entry::new(
                    Some(mv),
                    Value::None,
                    Exclusion::None,
                    Policy::PlayedMove,
                    None,
                )
                .unwrap(),
            );
        }
        entries.push(Entry::new(None, Value::None, Exclusion::None, Policy::None, None).unwrap());
        GameRecord::new(
            1,
            Origin::HumanGame,
            Outcome::Game(GameResult::Win {
                winner: Color::White,
                reason: WinReason::Resignation,
            }),
            0,
            Position::initial(),
            entries,
        )
        .unwrap()
    }

    fn no_search_bytes() -> Vec<u8> {
        let mut writer = Writer::new(Cursor::new(Vec::new()), no_search_header()).unwrap();
        writer.write_game(&no_search_game()).unwrap();
        writer.finish().unwrap().into_inner()
    }

    // フェーズ1指示書: 版3、教師コード2、固定部7バイト、最後だけ着手なし。
    #[test]
    fn no_search_round_trips_header_game_and_entries_in_v3() {
        let bytes = no_search_bytes();
        assert_eq!(bytes.len(), 152 + 161 + 3 * 7);
        assert_eq!(&bytes[4..8], &3_u32.to_le_bytes());
        assert_eq!(bytes[112], 2);
        assert_eq!(&bytes[80..112], &[0; 32]);
        assert_eq!(&bytes[120..128], &[0; 8]);
        for (index, flags) in [(0, 24), (1, 24), (2, 8)] {
            let start = 152 + 161 + index * 7;
            assert_eq!(&bytes[start + 2..start + 7], &[0, 0, flags, 0, 0]);
        }
        let mut reader = Reader::new(bytes.as_slice()).unwrap();
        let header = reader.header();
        assert_eq!(header.game_count(), 1);
        assert_eq!(header.entry_count(), 3);
        assert_eq!(header.rule_set(), Rules::LISHOGI.to_string());
        assert_eq!(header.rules(), Rules::LISHOGI);
        assert_eq!(header.generation_commit(), "a".repeat(40));
        assert_eq!(header.network_checksum(), &[0; 32]);
        assert_eq!(header.teacher_kind(), TeacherKind::NoSearch);
        assert_eq!(header.teacher_search_budget(), 0);
        assert_eq!(header.seed(), 20261113);
        assert_eq!(
            reader.read_game().unwrap().unwrap().record(),
            &no_search_game()
        );
        assert!(reader.read_game().unwrap().is_none());
    }

    #[test]
    fn no_search_rejects_nonzero_teacher_fields_on_construction_and_read() {
        for (checksum, budget, offset) in [([1; 32], 0, 80), ([0; 32], 1, 120)] {
            assert!(matches!(
                Header::new(
                    "lishogi".into(),
                    "a".repeat(40),
                    checksum,
                    TeacherKind::NoSearch,
                    budget,
                    1
                ),
                Err(Error::NoSearchTeacherFields)
            ));
            let mut bytes = no_search_header().encode_with_counts(0, 0);
            bytes[offset] = 1;
            assert!(matches!(
                Reader::new(bytes.as_slice()),
                Err(Error::NoSearchTeacherFields)
            ));
        }
        for kind in [3, 255] {
            let mut bytes = no_search_header().encode_with_counts(0, 0);
            bytes[112] = kind;
            assert!(
                matches!(Reader::new(bytes.as_slice()), Err(Error::InvalidTeacherKind(actual)) if actual == kind)
            );
        }
    }

    #[test]
    fn no_search_rejects_values_visits_exclusions_and_other_policies_on_write() {
        let valid = no_search_game();
        let mv = valid.entries()[0].played_move().unwrap();
        let candidates = Policy::Candidates(vec![(mv, 65_535)]);
        for (index, value, visits, exclusion, policy, expected) in [
            (
                0,
                Value::AlphaBeta(0),
                None,
                Exclusion::None,
                Policy::PlayedMove,
                Error::ValueKindMismatch,
            ),
            (
                0,
                Value::Mcts(0),
                None,
                Exclusion::None,
                Policy::PlayedMove,
                Error::ValueKindMismatch,
            ),
            (
                0,
                Value::None,
                Some(0),
                Exclusion::None,
                Policy::PlayedMove,
                Error::UnexpectedVisits,
            ),
            (
                0,
                Value::None,
                None,
                Exclusion::Check,
                Policy::PlayedMove,
                Error::NoSearchExclusion,
            ),
            (
                0,
                Value::None,
                None,
                Exclusion::None,
                Policy::None,
                Error::NoSearchPolicy,
            ),
            (
                0,
                Value::None,
                None,
                Exclusion::None,
                candidates.clone(),
                Error::NoSearchPolicy,
            ),
            (
                2,
                Value::None,
                None,
                Exclusion::None,
                candidates,
                Error::NoSearchPolicy,
            ),
        ] {
            let mut entries = valid.entries().to_vec();
            entries[index] = Entry::new(
                entries[index].played_move(),
                value,
                exclusion,
                policy,
                visits,
            )
            .unwrap();
            let record = GameRecord::new(
                valid.game_number(),
                valid.origin(),
                valid.outcome(),
                valid.start_ply(),
                valid.start_position().clone(),
                entries,
            )
            .unwrap();
            let mut writer = Writer::new(Cursor::new(Vec::new()), no_search_header()).unwrap();
            let error = writer.write_game(&record).unwrap_err();
            assert_eq!(
                std::mem::discriminant(&error),
                std::mem::discriminant(&expected),
                "{error}"
            );
            let bytes = writer.finish().unwrap().into_inner();
            assert_eq!(bytes.len(), 152);
            let reader = Reader::new(bytes.as_slice()).unwrap();
            assert_eq!(reader.header().game_count(), 0);
            assert_eq!(reader.header().entry_count(), 0);
        }
    }

    #[test]
    fn no_search_rejects_value_exclusion_and_missing_policy_flags_on_read() {
        // 正しい1項目のフラグだけを書き換え、値0も「価値あり」なら拒否する。
        for (flags, expected) in [
            (16, Error::ValueKindMismatch),
            (25, Error::NoSearchExclusion),
            (8, Error::NoSearchPolicy),
        ] {
            let mut bytes = no_search_bytes();
            bytes[152 + 161 + 4] = flags;
            let error = Reader::new(bytes.as_slice())
                .unwrap()
                .read_game()
                .unwrap_err();
            assert_eq!(
                std::mem::discriminant(&error),
                std::mem::discriminant(&expected),
                "{error}"
            );
        }
    }

    #[test]
    fn no_search_rejects_candidate_policies_on_read_including_the_last_entry() {
        for index in [0, 2] {
            let valid = no_search_game();
            let mut entries = valid.entries().to_vec();
            let mut game = Game::new(Rules::LISHOGI);
            for entry in &entries[..index] {
                game.play(entry.played_move().unwrap()).unwrap();
            }
            entries[index] = Entry::new(
                entries[index].played_move(),
                Value::None,
                Exclusion::None,
                Policy::Candidates(vec![(game.legal_moves()[0], 65_535)]),
                None,
            )
            .unwrap();
            let record = GameRecord::new(
                valid.game_number(),
                valid.origin(),
                valid.outcome(),
                valid.start_ply(),
                valid.start_position().clone(),
                entries,
            )
            .unwrap();
            let header = Header::new(
                Rules::LISHOGI.to_string(),
                "a".repeat(40),
                [0; 32],
                TeacherKind::AlphaBeta,
                0,
                20261113,
            )
            .unwrap();
            let mut writer = Writer::new(Cursor::new(Vec::new()), header).unwrap();
            writer.write_game(&record).unwrap();
            let mut bytes = writer.finish().unwrap().into_inner();
            bytes[112] = 2;
            assert!(matches!(
                Reader::new(bytes.as_slice()).unwrap().read_game(),
                Err(Error::NoSearchPolicy)
            ));
        }
    }

    #[test]
    fn header_encoding_uses_requested_counts_without_changing_the_header() {
        let header = Header::new(
            "JCSA".into(),
            "a".repeat(40),
            [3; 32],
            TeacherKind::AlphaBeta,
            100,
            7,
        )
        .unwrap();

        let bytes = header.encode_with_counts(11, 29);

        assert_eq!(bytes.len(), HEADER_LEN);
        assert_eq!(u64::from_le_bytes(bytes[136..144].try_into().unwrap()), 11);
        assert_eq!(u64::from_le_bytes(bytes[144..152].try_into().unwrap()), 29);
        assert_eq!(header.game_count(), 0);
        assert_eq!(header.entry_count(), 0);
        assert_eq!(bytes[..136], header.encode_with_counts(0, 0)[..136]);
    }

    #[test]
    fn mate_in_three_round_trips_with_reason_twelve_and_rejects_a_draw() {
        // MNSD版3の対局ヘッダ: 結果は5バイト目、理由は6バイト目。
        // 理由12は両陣営の勝ちを表せるが、結果2とは組み合わせられない。
        let [mut malformed, _] = Color::ALL.map(|winner| {
            let header = Header::new(
                "JCSA".into(),
                "a".repeat(40),
                [0; 32],
                TeacherKind::Mcts,
                32,
                7,
            )
            .unwrap();
            let record = GameRecord::new(
                1,
                Origin::RandomSelfplay,
                Outcome::MateInThree { winner },
                0,
                Position::initial(),
                vec![
                    Entry::new(None, Value::None, Exclusion::None, Policy::None, Some(0)).unwrap(),
                ],
            )
            .unwrap();
            let mut writer = Writer::new(Cursor::new(Vec::new()), header).unwrap();
            writer.write_game(&record).unwrap();
            let bytes = writer.finish().unwrap().into_inner();
            assert_eq!(bytes[HEADER_LEN + 5], winner as u8);
            assert_eq!(bytes[HEADER_LEN + 6], 12);
            let mut reader = Reader::new(bytes.as_slice()).unwrap();
            assert_eq!(reader.read_game().unwrap().unwrap().record(), &record);
            assert!(reader.read_game().unwrap().is_none());
            bytes
        });
        malformed[HEADER_LEN + 5] = 2;
        assert!(matches!(
            Reader::new(malformed.as_slice()).unwrap().read_game(),
            Err(Error::OutcomeReasonMismatch)
        ));
    }
    #[test]
    fn evaluation_adjudication_and_check_round_trip_in_v3_and_reject_invalid_codes() {
        let flags = HEADER_LEN + GAME_HEADER_LEN + 4;
        let [mut malformed, _] = Color::ALL.map(|winner| {
            let header = Header::new(
                "lishogi".into(),
                "a".repeat(40),
                [0; 32],
                TeacherKind::AlphaBeta,
                100,
                7,
            )
            .unwrap();
            let mut game = Game::new(Rules::LISHOGI);
            let mv = game.legal_moves()[0];
            game.play(mv).unwrap();
            let record = GameRecord::new(
                1,
                Origin::RandomSelfplay,
                Outcome::EvaluationAdjudication { winner },
                0,
                Position::initial(),
                vec![
                    Entry::new(
                        Some(mv),
                        Value::AlphaBeta(4250),
                        Exclusion::Check,
                        Policy::PlayedMove,
                        None,
                    )
                    .unwrap(),
                    Entry::new(None, Value::None, Exclusion::None, Policy::None, None).unwrap(),
                ],
            )
            .unwrap();
            let mut writer = Writer::new(Cursor::new(Vec::new()), header).unwrap();
            writer.write_game(&record).unwrap();
            let bytes = writer.finish().unwrap().into_inner();
            assert_eq!(bytes[HEADER_LEN + 5], winner as u8);
            assert_eq!(bytes[HEADER_LEN + 6], 13);
            assert_eq!(bytes[flags], 0b0001_0100);
            assert_eq!(bytes[flags + 7], 0b0000_1000);
            let decoded = Reader::new(bytes.as_slice())
                .unwrap()
                .read_game()
                .unwrap()
                .unwrap();
            assert_eq!(decoded.record(), &record);
            assert_eq!(decoded.positions().last(), Some(game.position()));
            bytes
        });
        for invalid in [5, 6, 7, 32, 64, 128] {
            malformed[flags] = invalid;
            assert!(
                matches!(Reader::new(malformed.as_slice()).unwrap().read_game(), Err(Error::InvalidEntryFlags(value)) if value == invalid)
            );
        }
        malformed[flags] = 0b0001_0100;
        malformed[HEADER_LEN + 5] = 2;
        assert!(matches!(
            Reader::new(malformed.as_slice()).unwrap().read_game(),
            Err(Error::OutcomeReasonMismatch)
        ));
        malformed[4..8].copy_from_slice(&2_u32.to_le_bytes());
        assert!(matches!(
            Reader::new(malformed.as_slice()),
            Err(Error::UnsupportedVersion(2))
        ));
    }
}
