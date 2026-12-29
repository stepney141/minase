//! CECP（XBoard）セッションの初期化、送信、および応答の解釈。
//!
//! 起動後に`xboard`と`protover 2`を送り、`feature done=1`を待つ。
//! `RuleSet`オプションの宣言があれば、`new`より前に`PlayerConfig::rule_set_text`を`option RuleSet=`で送る。
//! 宣言と照合した追加オプションを指定順に`option <名前>=<値>`として送り、続けて`memory`、`new`、`variant chu`、`easy`、`nopost`、`force`を送り、
//! 深さ固定なら`sd`、秒読みだけの固定時間なら`st`、それ以外の時間制御なら`level`を送る。
//! 最後に`ping 0`を送り、応答期限内に`pong 0`を受けて初期化を完了する。
//! 表現できる制限は[`validate_cecp_limit`]が定める。
//!
//! エンジンが対局状態を持つため、毎手は前回の送信以降の着手だけを`usermove`で送る。
//! エンジン自身の着手も送信済みに数える。
//! 続けて`time`、`otim`、`go`、`ping <手数>`を送り、対応する`pong`まで読む。
//! HaChuは先読みしないとき思考中の入力を読まないため、`pong`は着手と結果の行の後に届く。
//! 着手を受けたら`force`を送る。2段階移動はコンマで終わる中間の`move`行と最後の`move`行を連結する。
//! HaChuのじっと`@@@@`は、審判層の合法手から[`canonical_jitto`]が選ぶ代表手へ割り当てる。
//!
//! `pong`までに`Illegal move`があれば、着手行との前後を問わず拒否着手とする。
//! 着手のない結果行だけの応答は投了、応答行のない`pong`はクラッシュとする。
//! 同期方式はオリジナル版HaChuのコミット`df26f4a`で確認している。
//! 調査記録は`docs/research/hachu.md`にある。

use crate::harness::engine::channel::receive_until;
use crate::harness::engine::{EngineProcess, EngineResponse, Link, ThinkRequest, ThinkResult};
use crate::harness::failure::EngineFailure;
use crate::harness::limit::{SearchLimit, TimeControl};
use minase_core::Move;
use minase_core::notation::cecp;
use std::collections::HashSet;
use std::io;
use std::time::{Duration, Instant};

/// CECPエンジンへ割り当てる置換表容量の既定値。HaChuは`memory`受信前の`go`で
/// 異常終了するため明示し、256 MBはminaseの`USI_Hash`既定値に合わせる。
pub(super) const CECP_MEMORY_MB: u64 = 256;

/// 固定制限時にCECPエンジンへ通知する時計残量。時計残量0ではHaChuが
/// 反復深化を即座に打ち切り、HaChuは5倍した残量を32ビット整数で計算するため、
/// 十分大きくかつその範囲に収まる3,000,000センチ秒とする。
pub(in crate::harness) const CECP_FIXED_TIME_CS: u64 = 3_000_000;

impl<L: Link> EngineProcess<L> {
    /// 複数行のfeature宣言を`done=1`まで読み、宣言されたオプション名を返す。
    pub(super) fn read_cecp_features(&self) -> Result<HashSet<String>, EngineFailure> {
        let mut options = HashSet::new();
        self.receive_until(|line| read_feature_line(line, &mut options))?;
        Ok(options)
    }

    /// CECPの差分着手と時計を送り、`pong`までの応答を解釈する。
    pub(super) fn bestmove_cecp(
        &mut self,
        history: &[Move],
        request: &ThinkRequest,
    ) -> Result<ThinkResult, EngineFailure> {
        for &mv in &history[self.sent_moves..] {
            self.send(&format!("usermove {}", cecp::legs(mv).concat()))?;
        }
        self.sent_moves = history.len();
        self.send(&format!("time {}", request.own_cs))?;
        self.send(&format!("otim {}", request.opponent_cs))?;
        let start = self.link.now();
        self.send("go")?;
        let pong_number = history.len();
        self.send(&format!("ping {pong_number}"))?;
        let (response, elapsed) =
            receive_cecp_response(&self.link, self.timeout, pong_number, start)?;
        if matches!(response, EngineResponse::Move(_)) {
            self.send("force")?;
            self.sent_moves += 1;
        }
        Ok(ThinkResult {
            response,
            elapsed,
            ponder: None,
            evaluation: None,
            stop_reason: None,
            completed_time_ms: None,
        })
    }
}

/// 宣言されたオプション名を取り込み、同じ行に`done=1`があったかを返す。
fn read_feature_line(line: &str, options: &mut HashSet<String>) -> bool {
    let mut fields = line.splitn(2, char::is_whitespace);
    if fields.next() != Some("feature") {
        return false;
    }
    let Some(mut rest) = fields.next() else {
        return false;
    };
    let mut done = false;
    while !rest.trim_start().is_empty() {
        rest = rest.trim_start();
        let Some((name, value)) = rest.split_once('=') else {
            break;
        };
        let (value, tail) = if let Some(quoted) = value.strip_prefix('"') {
            let Some(pair) = quoted.split_once('"') else {
                break;
            };
            pair
        } else {
            match value.split_once(char::is_whitespace) {
                Some(pair) => pair,
                None => (value, ""),
            }
        };
        if name == "option" {
            let words: Vec<_> = value.split_whitespace().collect();
            if let Some(index) = words.iter().position(|word| word.starts_with('-'))
                && index > 0
            {
                options.insert(words[..index].join(" "));
            }
        }
        done |= name == "done" && value == "1";
        rest = tail;
    }
    done
}

/// 時間制御をCECPの`level`コマンドへ変換する。
///
/// 持ち時間が60秒の倍数なら分だけ、それ以外なら`分:秒`として秒を2桁で表す。
/// 加算は秒で送る。整数秒の制約は[`validate_cecp_limit`]で検査する。
pub(super) fn cecp_level_text(time: TimeControl) -> String {
    let total_seconds = time.base_ms / 1_000;
    let minutes = total_seconds / 60;
    let seconds = total_seconds % 60;
    let base = if seconds == 0 {
        minutes.to_string()
    } else {
        format!("{minutes}:{seconds:02}")
    };
    format!("level 0 {base} {}", time.increment_ms / 1_000)
}

/// 1手固定時間をCECPの`st`コマンドへ変換する。
/// HaChuでは`st`が固定時間モードを設定し、毎手の`time`が表す時間の0.4倍を目標、
/// 約0.98倍を強制中断の上限とするため、`time`にも1手分の時間を送る必要がある。
pub(super) fn cecp_fixed_time_text(time: TimeControl) -> String {
    format!("st {}", time.byoyomi_ms / 1_000)
}

/// CECPの着手・結果・拒否のいずれかを示す行かどうかを返す。
fn is_cecp_response_line(line: &str) -> bool {
    let line = line.trim_start();
    line.starts_with("move ")
        || line.starts_with("Illegal move")
        || ["1-0", "0-1", "1/2-1/2", "resign"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
}

/// `pong`までのCECP応答行を着手または投了へ解釈する。
///
/// 応答行がない`pong`はプロトコル違反であり、クラッシュ相当に分類する。
fn interpret_cecp_response(lines: &[String]) -> Result<EngineResponse, EngineFailure> {
    if lines
        .iter()
        .any(|line| line.trim_start().starts_with("Illegal move"))
    {
        return Err(EngineFailure::RejectedMove);
    }

    let mut moves = lines
        .iter()
        .filter_map(|line| line.trim_start().strip_prefix("move ").map(str::trim));
    if let Some(first) = moves.next() {
        let mut text = first.to_owned();
        if text.ends_with(',')
            && let Some(second) = moves.next()
        {
            text.push_str(second);
        }
        return Ok(EngineResponse::Move(text));
    }

    if lines.iter().any(|line| {
        let line = line.trim_start();
        ["1-0", "0-1", "1/2-1/2", "resign"]
            .iter()
            .any(|prefix| line.starts_with(prefix))
    }) {
        Ok(EngineResponse::Resigned)
    } else {
        Err(EngineFailure::Crash)
    }
}

/// CECP応答を最初の着手または結果から`pong`まで読み切る。
///
/// 思考時間は`go`の送信直前から、着手、結果、または拒否の行を受け取るまでとする。
/// 1回目の受信の期限は`ping`の送信完了後から数える。
/// 着手などの行が先に届いた場合は、1回目の受信を終えた時点から2回目の期限を数え直す。
/// 着手が期限内に届いても、対応する`pong`が2回目の期限を過ぎれば期限切れになる。
fn receive_cecp_response(
    link: &impl Link,
    timeout: Duration,
    pong_number: usize,
    start: Instant,
) -> Result<(EngineResponse, Duration), EngineFailure> {
    let expected_pong = format!("pong {pong_number}");
    let mut received = Vec::new();
    let mut response_elapsed = None;
    let first = receive_until(link, timeout, |line| {
        received.push(line.to_owned());
        if is_cecp_response_line(line) {
            response_elapsed = Some(link.now().duration_since(start));
            true
        } else {
            line.trim() == expected_pong
        }
    })?;
    if first.trim() != expected_pong {
        receive_until(link, timeout, |line| {
            received.push(line.to_owned());
            line.trim() == expected_pong
        })?;
    }
    let response = interpret_cecp_response(&received)?;
    let elapsed = response_elapsed.expect("a valid CECP response has a response line");
    Ok((response, elapsed))
}

/// 明示容量または既定容量を設定するCECPコマンドを返す。
pub(super) fn cecp_memory_text(hash_mb: Option<u64>) -> String {
    format!("memory {}", hash_mb.unwrap_or(CECP_MEMORY_MB))
}

/// CECPで表現できる思考制限かどうかを検証する。
///
/// 深さ固定、整数秒の持ち時間と加算、および基本時間と加算が0で整数秒の秒読みだけを受理する。
/// 最後の形式は1手固定時間として送る。
/// `nodes`、`movetime`、基本時間か加算を伴う秒読み、および秒未満の値は、
/// エンジンの解決時に[`io::ErrorKind::InvalidInput`]で拒否する。
pub(in crate::harness) fn validate_cecp_limit(limit: SearchLimit) -> io::Result<()> {
    match limit {
        SearchLimit::Movetime { .. } => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "CECP engine does not support a movetime limit",
        )),
        SearchLimit::Fixed { nodes: Some(_), .. } => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "CECP engine does not support a fixed node limit",
        )),
        SearchLimit::Fixed {
            depth: Some(_),
            nodes: None,
        } => Ok(()),
        SearchLimit::Fixed {
            depth: None,
            nodes: None,
        } => unreachable!("a validated fixed limit contains depth or nodes"),
        SearchLimit::Time(time) if time.byoyomi_ms > 0 => {
            if time.base_ms == 0 && time.increment_ms == 0 && time.byoyomi_ms % 1_000 == 0 {
                Ok(())
            } else {
                Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "CECP engine supports byoyomi only as a fixed time per move: base 0, increment 0, whole seconds",
                ))
            }
        }
        SearchLimit::Time(time) if time.base_ms % 1_000 != 0 || time.increment_ms % 1_000 != 0 => {
            Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "CECP time control requires base time and increment in whole seconds",
            ))
        }
        SearchLimit::Time(_) => Ok(()),
    }
}

/// 合法手集合から移動元の内部升番号が最小の正準じっとを選ぶ。
pub(in crate::harness) fn canonical_jitto(legal_moves: &[Move]) -> Option<Move> {
    legal_moves
        .iter()
        .copied()
        .filter(|mv| mv.mid.is_none() && mv.from == mv.to)
        .min_by_key(|mv| mv.from.raw_index())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::clock::GameClocks;
    use crate::harness::engine::EngineResourceUsage;
    use crate::harness::engine::test_support::{ScriptStep, ScriptedLink};
    use crate::harness::limit::parse_search_limit;
    use crate::harness::player::{Protocol, parse_player_spec, resolve_player};
    use minase_core::{Color, Square};

    #[test]
    fn feature_lines_preserve_full_option_names_and_done() {
        for (lines, expected) in [
            (
                &["feature option=\"RuleSet -string \"", "feature done=1"][..],
                &["RuleSet"][..],
            ),
            (
                &[
                    "feature done=0",
                    "feature myname=\"fake engine\" option=\"Other Name -string x\"",
                    "feature done=1 option=\"RuleSet -string \"",
                ][..],
                &["Other Name", "RuleSet"][..],
            ),
            (
                &["unrelated done=1", "feature myname=\"fake engine\" done=1"][..],
                &[][..],
            ),
            (
                &[
                    "feature option=\"RuleSetExtra -string x\" option=\"Other -string RuleSet -string x\" done=1",
                ][..],
                &["RuleSetExtra", "Other"][..],
            ),
            (&["feature option=\"bad without type\" done=1"][..], &[][..]),
        ] {
            let mut options = HashSet::new();
            for (index, line) in lines.iter().enumerate() {
                assert_eq!(
                    read_feature_line(line, &mut options),
                    index + 1 == lines.len(),
                    "{line}"
                );
            }
            assert_eq!(
                options,
                expected.iter().map(|name| (*name).to_owned()).collect(),
                "{lines:?}"
            );
        }
    }

    // CECPへ届いた初期化列で、分秒、秒読み、メモリ容量の線上表現を確認する。
    #[test]
    fn cecp_initialization_sends_time_control_and_memory_before_pong() {
        for (limit, hash_mb, time, memory) in [
            ("time=60000+1000", None, "level 0 1 1", "memory 256"),
            ("time=61000+2000", Some(1), "level 0 1:01 2", "memory 1"),
            ("time=0+0,byoyomi=2000", Some(512), "st 2", "memory 512"),
        ] {
            let player = resolve_player(
                parse_player_spec("cecp:python3").unwrap(),
                parse_search_limit(limit).unwrap(),
                hash_mb,
                "JCSA",
                Vec::new(),
                None,
            )
            .unwrap();
            let link = ScriptedLink::new(
                [
                    ScriptStep::new("xboard"),
                    ScriptStep::new("protover 2").reply(Duration::ZERO, "feature done=1"),
                    ScriptStep::new(memory),
                    ScriptStep::new("new"),
                    ScriptStep::new("variant chu"),
                    ScriptStep::new("easy"),
                    ScriptStep::new("nopost"),
                    ScriptStep::new("force"),
                    ScriptStep::new(time),
                    ScriptStep::new("ping 0")
                        .reply(Duration::ZERO, "pong 99")
                        .reply(Duration::ZERO, "pong 0")
                        .reply(Duration::ZERO, "# initialized"),
                ],
                EngineResourceUsage::default(),
            );
            let mut process =
                EngineProcess::connected(link, Protocol::Cecp, Duration::from_secs(1));

            process.initialize(&player, 1).unwrap();

            assert_eq!(
                process.link.receive(Duration::ZERO).as_deref(),
                Ok("# initialized"),
                "{limit}, memory={hash_mb:?}"
            );
        }
    }

    // 本モジュールのじっとの解釈と`docs/research/hachu.md`第8節に従う。
    #[test]
    fn cecp_null_move_selects_the_lowest_origin_canonical_jitto() {
        let low = Move {
            from: Square::new(2, 3).unwrap(),
            mid: None,
            to: Square::new(2, 3).unwrap(),
            promote: false,
        };
        let high = Move {
            from: Square::new(9, 8).unwrap(),
            mid: None,
            to: Square::new(9, 8).unwrap(),
            promote: false,
        };
        let ordinary = Move {
            from: Square::new(0, 0).unwrap(),
            mid: None,
            to: Square::new(0, 1).unwrap(),
            promote: false,
        };
        assert_eq!(canonical_jitto(&[high, ordinary, low]), Some(low));
        assert_eq!(canonical_jitto(&[ordinary]), None);
    }

    // 本モジュールの応答分類を検査する。
    // 異常の裁定理由は`docs/adr/score-engine-faults-as-losses-and-discard-max-ply-pairs.md`にある。
    #[test]
    fn cecp_response_lines_are_interpreted_through_pong() {
        let limit = parse_search_limit("time=1000+0").unwrap();
        let clocks = GameClocks::new(Color::Black, limit, limit);
        let rejected = "Illegal move (repetition): e7d8";
        for (lines, expected) in [
            (
                &["# debug", "move e7d8,", "move d8d7"][..],
                Ok(EngineResponse::Move("e7d8,d8d7".to_owned())),
            ),
            (&[rejected][..], Err(EngineFailure::RejectedMove)),
            (
                &[rejected, "move e7d8"][..],
                Err(EngineFailure::RejectedMove),
            ),
            (
                &["move e7d8", rejected][..],
                Err(EngineFailure::RejectedMove),
            ),
            (&["0-1 {resign}"][..], Ok(EngineResponse::Resigned)),
            (
                &["move c9i3+", "1-0 {royal capture}"][..],
                Ok(EngineResponse::Move("c9i3+".to_owned())),
            ),
            // 対応するpongまでに指し手も結果もなければクラッシュとする。
            (&[][..], Err(EngineFailure::Crash)),
        ] {
            let mut ping = ScriptStep::new("ping 0");
            for &line in lines {
                ping = ping.reply(Duration::ZERO, line);
            }
            let link = ScriptedLink::new(
                [
                    ScriptStep::new("time 100"),
                    ScriptStep::new("otim 100"),
                    ScriptStep::new("go"),
                    ping.reply(Duration::ZERO, "pong 0")
                        .reply(Duration::ZERO, "# after pong"),
                    ScriptStep::new("force"),
                ],
                EngineResourceUsage::default(),
            );
            let mut process =
                EngineProcess::connected(link, Protocol::Cecp, Duration::from_secs(1));

            let result = process
                .bestmove(&[], &[], &clocks, Color::Black, limit)
                .map(|result| result.response);

            assert_eq!(result, expected, "{lines:?}");
            assert_eq!(
                process.link.receive(Duration::ZERO).as_deref(),
                Ok("# after pong"),
                "{lines:?}"
            );
        }
    }
}
