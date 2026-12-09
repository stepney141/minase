//! 探索と時間管理で使う整数の調整係数。
//!
//! SPSA（同時摂動確率近似）で調整した値を既定値とし、未調整の係数は各項目で区別する。
//! 百分率は対象の量に係数を掛けてから100で割り、整数除算は0方向へ丸める。
//! 通常ビルドでは定数関数、`tuning`ビルドでは範囲を検査して変更できる原子値として扱う。
//! 深さと手数は、特記しない限り片側の1着手を1手と数える。

#[cfg(feature = "tuning")]
use std::sync::atomic::{AtomicI32, Ordering};

/// 係数の宣言から、通常版の定数関数と調整版の読み出し・設定を生成する。
macro_rules! parameters {
    ($( $(#[$doc:meta])* $name:ident($accessor:ident): $default:literal, $min:literal, $max:literal; )*) => {
        $(
            $(#[$doc])*
            #[cfg(not(feature = "tuning"))]
            #[inline]
            pub(crate) const fn $accessor() -> i32 { $default }

            #[cfg(feature = "tuning")]
            mod $accessor {
                pub(super) static VALUE: super::AtomicI32 = super::AtomicI32::new($default);
            }

            $(#[$doc])*
            #[cfg(feature = "tuning")]
            #[inline]
            pub(crate) fn $accessor() -> i32 {
                $accessor::VALUE.load(Ordering::Relaxed)
            }
        )*

        /// USIへ宣言する係数の名前、既定値、最小値、最大値。
        #[cfg(feature = "tuning")]
        pub(crate) const PARAMETERS: &[(&str, i32, i32, i32)] = &[
            $((stringify!($name), $default, $min, $max),)*
        ];

        /// 名前と範囲を検査し、係数を更新する。
        #[cfg(feature = "tuning")]
        pub(crate) fn set(name: &str, value: i32) -> Result<(), Error> {
            match name {
                $(stringify!($name) => {
                    if !($min..=$max).contains(&value) {
                        return Err(Error::OutOfRange {
                            name: stringify!($name), value, min: $min, max: $max,
                        });
                    }
                    $accessor::VALUE.store(value, Ordering::Relaxed);
                    Ok(())
                },)*
                _ => Err(Error::UnknownName(name.to_owned())),
            }
        }
    };
}

parameters! {
    /// 後順位の静かな手の減深（LMR）に使う対数積の除数を百分率で表す。
    /// 既定値はStockfishの表の積が約0.49 × ln d × ln m手となることから換算した値である
    /// （src/search.cpp:80-82, 1917-1920）。この式の形での値はSPSAで未調整である。
    LmrDivisor(lmr_divisor): 208, 100, 400;
    /// LMRの減深量を1増減するbutterfly historyの閾値。単位は履歴点である。
    /// Stockfishに対応する値はなく、表の上限の変更に合わせて`round(9 × 7183 / 4384)`から15へ換算した。
    /// 開始値は設計書の換算による値であり、この値ではSPSAで未調整である。
    LmrHistoryThreshold(lmr_history_threshold): 499, 0, 2000;
    /// statScoreによってLMRの減深量を減らす倍率。単位は1/4096である。
    /// Stockfishは439（src/search.cpp:1381）、YaneuraOuは428（yaneuraou-search.cpp:3937）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    LmrHistoryScale(lmr_history_scale): 184, 0, 1000;
    /// LMRの減深量の上限。単位は手である。
    /// StockfishとYaneuraOuには減深量の上限がなく、換算する元がないので、従来の定数と同じ3を既定値とする。
    /// 範囲の上限8は暫定の値である。SPSAの調整対象であり、この係数としての値は未調整である。
    /// 上限を設けた判断の根拠は`docs/adr/reduce-all-later-moves-and-root-moves-by-lmr-with-stat-score-and-correction.md`にある。
    LmrMaxReduction(lmr_max_reduction): 6, 1, 8;
    /// LMRの基数。単位は1/100手である。
    /// Stockfishは948/1024で93（src/search.cpp:1919）、YaneuraOuは1133/1024で111。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrBase(lmr_base): 38, 0, 200;
    /// LMRの後半の加算量。単位は1/100手である。
    /// Stockfishは697/1024で68（src/search.cpp:1350）、YaneuraOuは691/1024で67。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrOffset(lmr_offset): 198, 0, 200;
    /// LMRの良化していない場合の表の値の増分。単位は百分率である。
    /// Stockfishは197/512で38（src/search.cpp:1919）、YaneuraOuは206/512で40。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrNonImproving(lmr_non_improving): 5, 0, 100;
    /// LMRのPVノードの減算量。単位は1/100手である。
    /// Stockfishは512/1024で50（src/search.cpp:1186-1187）、YaneuraOuは窓の幅とttPvに依存するため単一の対応値がない。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrPvReduction(lmr_pv_reduction): 113, 0, 200;
    /// LMRのttPvの前半の加算量。単位は1/100手である。
    /// Stockfishは929/1024で91（src/search.cpp:1191-1192）、YaneuraOuは1013/1024で99。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPv(lmr_tt_pv): 38, 0, 200;
    /// LMRのttPvの後半の減算量の基数。単位は1/100手である。
    /// Stockfishは3023/1024で295（src/search.cpp:1346）、YaneuraOuは2819/1024で275。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPvBase(lmr_tt_pv_base): 142, 0, 500;
    /// LMRのttPvかつPVノードの減算量。単位は1/100手である。
    /// Stockfishは1004/1024で98（src/search.cpp:1346）、YaneuraOuは973/1024で95。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPvPv(lmr_tt_pv_pv): 5, 0, 200;
    /// LMRのttPvかつ置換表の値がαを超える場合の減算量。単位は1/100手である。
    /// Stockfishは885/1024で86（src/search.cpp:1346）、YaneuraOuは905/1024で88。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPvValue(lmr_tt_pv_value): 139, 0, 200;
    /// LMRのttPvかつ置換表の深さが足りる場合の減算量。単位は1/100手である。
    /// Stockfishは816/1024で80（src/search.cpp:1347）、YaneuraOuは935/1024で91。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPvDepth(lmr_tt_pv_depth): 12, 0, 200;
    /// LMRのttPvかつ置換表の深さが足りるcutNodeの減算量。単位は1/100手である。
    /// Stockfishは940/1024で92（src/search.cpp:1347）、YaneuraOuは959/1024で94。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtPvDepthCutNode(lmr_tt_pv_depth_cut_node): 178, 0, 200;
    /// LMRの手番号1つあたりの減算量。単位は1/100手である。
    /// Stockfishは65/1024で6（src/search.cpp:1352）、YaneuraOuは65/1024で6。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrMoveCount(lmr_move_count): 0, 0, 20;
    /// 補正量が歩兵価値1枚分のときに、LMRの減深量から引く量。単位は1/100手である。
    /// Stockfishは131072×208×100/(26310×1024)で約101、YaneuraOuは131072×90×100/(25600×1024)で45であり、従来は項がないため0である
    /// （Stockfish src/search.cpp:1353、YaneuraOu yaneuraou-search.cpp:3890）。
    /// 開始値は設計書の換算によるStockfishの値であり、SPSAで未調整である。
    LmrCorrection(lmr_correction): 60, 0, 200;
    /// LMRのcutNodeの加算量。単位は1/100手である。
    /// Stockfishは4026/1024で393（src/search.cpp:1356-1357）、YaneuraOuは3611/1024で353。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrCutNode(lmr_cut_node): 393, 0, 600;
    /// LMRの置換表の手がないcutNodeの加算量。単位は1/100手である。
    /// Stockfishは933/1024で91（src/search.cpp:1356-1357）、YaneuraOuは985/1024で96。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrCutNodeNoTtMove(lmr_cut_node_no_tt_move): 191, 0, 200;
    /// LMRの置換表の手が捕獲手の場合の加算量。単位は1/100手である。
    /// Stockfishは1079/1024で105（src/search.cpp:1360-1361）、YaneuraOuは1054/1024で103。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtCapture(lmr_tt_capture): 9, 0, 250;
    /// LMRの子のβ打ち切り数が1より多い場合の加算量。単位は1/100手である。
    /// Stockfishは264/1024で26（src/search.cpp:1364-1365）、YaneuraOuは251/1024で25。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrCutoffCount(lmr_cutoff_count): 73, 0, 100;
    /// LMRの子のβ打ち切り数が2より多い場合の追加量。単位は1/100手である。
    /// Stockfishは1095/1024で107（src/search.cpp:1364-1365）、YaneuraOuは1124/1024で110。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrCutoffCountMany(lmr_cutoff_count_many): 227, 0, 250;
    /// LMRの子のβ打ち切り数が1より多いallNodeの追加量。単位は1/100手である。
    /// Stockfishは1138/1024で111（src/search.cpp:1364-1365）、YaneuraOuは1042/1024で102。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrCutoffCountAllNode(lmr_cutoff_count_all_node): 157, 0, 250;
    /// LMRの子のβ打ち切り数が1以下の置換表の手の減算量。単位は1/100手である。
    /// Stockfishは2179/1024で213（src/search.cpp:1368-1369）、YaneuraOuは2239/1024で219。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrTtMove(lmr_tt_move): 359, 0, 500;
    /// LMRのαと判定用の評価値の差が歩兵価値1枚分の場合の加算量。単位は1/100手である。
    /// Stockfishは3 × 208/1024で61（src/search.cpp:1383-1384）、YaneuraOuはこの項を持たず0。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrAlphaEval(lmr_alpha_eval): 15, 0, 150;
    /// LMRの分岐を通らず置換表の手がない場合の加算量。単位は1/100手である。
    /// Stockfishは1127/1024で110（src/search.cpp:1431-1432）、YaneuraOuは1057/1024で103。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrNoTtMove(lmr_no_tt_move): 104, 0, 250;
    /// LMRのallNodeで減深量に掛けて足す割合の分子。単位は百分率である。
    /// Stockfishは276/256で108（src/search.cpp:1387-1388）、YaneuraOuは273/256で107。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrAllNode(lmr_all_node): 134, 0, 200;
    /// LMRの再探索を1手深くするための余裕値。単位は歩兵価値に対する百分率である。
    /// Stockfishは53/208で25（src/search.cpp:1414）、YaneuraOuは48/90で53。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrDeeperMargin(lmr_deeper_margin): 93, 0, 100;
    /// LMRの再探索を1手浅くするための余裕値。単位は歩兵価値に対する百分率である。
    /// Stockfishは8/208で4（src/search.cpp:1415）、YaneuraOuは9/90で10。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmrShallowerMargin(lmr_shallower_margin): 35, 0, 40;
    /// Continuation historyによる枝刈りの、残り深さ1あたりの閾値。単位は履歴点である。
    /// Stockfishは4136（src/search.cpp:1234）、YaneuraOuは4097（yaneuraou-search.cpp:3653）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    ContinuationPruning(continuation_pruning): 3196, 1000, 12000;
    /// 静かな手のfutility見積りに加える定数。単位は歩兵価値に対する百分率である。
    /// Stockfishは164/208で79（src/search.cpp:1242-1243）、YaneuraOuは42/90で47（yaneuraou-search.cpp:3663-3664）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    FutilityBase(futility_base): 39, 0, 400;
    /// 静かな手のfutility見積りでlmrDepth 1あたりに加える量。単位は歩兵価値に対する百分率である。
    /// Stockfishは119/208で57（src/search.cpp:1242-1243）、YaneuraOuは120/90で133（yaneuraou-search.cpp:3663-3664）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    FutilityLmrDepth(futility_lmr_depth): 90, 0, 300;
    /// 静的評価がαより大きいときにfutility見積りへ加える量。単位は歩兵価値に対する百分率である。
    /// Stockfishは90/208で43（src/search.cpp:1242-1243）、YaneuraOuは86/90で96（yaneuraou-search.cpp:3663-3664）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    FutilityAboveAlpha(futility_above_alpha): 120, -100, 300;
    /// 静かな手のSEEでlmrDepthの2乗あたりに許容する損。単位は歩兵価値に対する百分率である。
    /// Stockfishは23/208で11、YaneuraOuは25/90で28である（Stockfish src/search.cpp:1255-1258、YaneuraOu yaneuraou-search.cpp:3691-3697）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    QuietSeeMargin(quiet_see_margin): 44, 0, 100;
    /// late move pruningで数える静かな手の上限の切片。単位は1/100手である。
    /// 既定値はStockfishとYaneuraOuの`3 + d²`（Stockfish src/search.cpp:1199、YaneuraOu yaneuraou-search.cpp:3593）を換算した値であり、
    /// この式の形での値はSPSAで未調整である。
    LmpBase(lmp_base): 4264, 0, 8600;
    /// late move pruningの上限に残り深さの2乗を掛けて加える傾き。単位は残り深さの2乗あたり1/100手である。
    /// 既定値はStockfishとYaneuraOuの`3 + d²`（Stockfish src/search.cpp:1199、YaneuraOu yaneuraou-search.cpp:3593）を換算した値であり、
    /// この式の形での値はSPSAで未調整である。
    LmpSlope(lmp_slope): 278, 0, 3600;
    /// improvingでないときにlate move pruningの上限へ掛ける倍率。単位は百分率である。
    /// StockfishとYaneuraOuの`/(2 − improving)`（Stockfish src/search.cpp:1199、YaneuraOu yaneuraou-search.cpp:3593）に当たり、
    /// 両エンジンとも50に相当する。倍率を掛けない現行の式は100に相当する。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    LmpNonImproving(lmp_non_improving): 27, 25, 150;
    /// reverse futilityのmultの定数。単位は歩兵価値に対する百分率である。
    /// Stockfishは45/208で22（src/search.cpp:1025）、YaneuraOuは76/90で84である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityMultBase(reverse_futility_mult_base): 271, 0, 450;
    /// reverse futilityのmultの深さ1あたりの増分。単位は歩兵価値に対する百分率である。
    /// Stockfishは4/208で2（src/search.cpp:1025）、YaneuraOuは深さの項を持たず0である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityMultSlope(reverse_futility_mult_slope): 4, 0, 12;
    /// reverse futilityの置換表の照合に失敗した場合のmultの減算。単位は歩兵価値に対する百分率である。
    /// Stockfishは20/208で10（src/search.cpp:1026）、YaneuraOuは21/90で23である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityNoTtHit(reverse_futility_no_tt_hit): 7, 0, 50;
    /// reverse futilityのimprovingによる減算。単位はmultに対する百分率である。
    /// Stockfishは2789/1024で272（src/search.cpp:1029）、YaneuraOuは2686/1024で262である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityImproving(reverse_futility_improving): 0, 0, 400;
    /// reverse futilityのopponentWorseningによる減算。単位はmultに対する百分率である。
    /// Stockfishは335/1024で33（src/search.cpp:1029）、YaneuraOuは362/1024で35である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityOpponentWorsening(reverse_futility_opponent_worsening): 3, 0, 100;
    /// reverse futilityの補正による加算。単位は補正の値の絶対値に対する百分率である。
    /// Stockfishは131072/198435で66（src/search.cpp:1030）、YaneuraOuは131072/180600で73である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    ReverseFutilityCorrection(reverse_futility_correction): 177, 0, 200;
    /// razoring余裕値の残り深さ1あたりの量。単位は歩兵価値に対する百分率である。
    /// Stockfishは342/208で164（src/search.cpp:1017-1018）、YaneuraOuは`502 + 306 × depth²`で形が異なる
    /// （yaneuraou-search.cpp:3182-3191）。開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    RazoringDepthMargin(razoring_depth_margin): 1109, 0, 3000;
    /// 静的交換評価（SEE）で許容する損の残り深さ1あたりの余裕値。単位は歩兵価値に対する百分率である。
    /// Stockfishは177/208で85、YaneuraOuは167/90で186である（Stockfish src/search.cpp:1222、YaneuraOu yaneuraou-search.cpp:3631）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    SeeDepthMargin(see_depth_margin): 352, 0, 400;
    /// SEEの余裕値に加えるcapture historyの重み。単位は履歴値に対する1/1024である。
    /// StockfishとYaneuraOuはともに34である（Stockfish src/search.cpp:1222、YaneuraOu yaneuraou-search.cpp:3631）。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    SeeCaptureHistory(see_capture_history): 182, -50, 200;
    /// 捕獲手のfutility見積りに加える定数。単位は歩兵価値に対する百分率である。
    /// Stockfishは234/208で113、YaneuraOuは218/90で242である（Stockfish src/search.cpp:1213、YaneuraOu yaneuraou-search.cpp:3616）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CaptureFutilityBase(capture_futility_base): 210, 0, 600;
    /// 捕獲手のfutility見積りでlmrDepth 1あたりに加える量。単位は歩兵価値に対する百分率である。
    /// Stockfishは247/208で119、YaneuraOuは223/90で248である（Stockfish src/search.cpp:1213、YaneuraOu yaneuraou-search.cpp:3616）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CaptureFutilityLmrDepth(capture_futility_lmr_depth): 445, 0, 500;
    /// 捕獲手のfutility見積りに加えるcapture historyの重み。単位は履歴値に対する1/1024である。
    /// Stockfishは134、YaneuraOuは131である（Stockfish src/search.cpp:1214、YaneuraOu yaneuraou-search.cpp:3617）。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    CaptureFutilityHistory(capture_futility_history): 428, -100, 600;
    /// aspiration windowの初期半幅の定数項。単位は歩兵価値に対する百分率である。
    /// Stockfishの定数項5は約2.4%（src/search.cpp:389）、YaneuraOuの定数項5は約5.6%
    /// （yaneuraou-search.cpp:1670）である。開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    AspirationDelta(aspiration_delta): 49, 1, 200;
    /// aspiration windowの初期半幅に根の値の大きさから加える量。
    /// 単位は歩兵価値に対する百分率であり、根の値が歩兵価値の10倍で一定のときに半幅へ加わる量を表す。
    /// Stockfishの`/10193`は約204（src/search.cpp:389）、YaneuraOuの`/9000`は約100
    /// （yaneuraou-search.cpp:1670）である。開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    AspirationScoreWidth(aspiration_score_width): 12, 0, 400;
    /// aspiration windowが窓外れした際に、次の半幅へ掛ける倍率。単位は百分率である。
    /// Stockfishは`delta += 47 * delta / 128`（src/search.cpp:455）で約137%、YaneuraOuは
    /// `delta += delta / 3`（yaneuraou-search.cpp:1795）で約133%である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    AspirationGrowth(aspiration_growth): 185, 125, 400;
    /// null moveの基本減深量 `(切片 + 深さ × 傾き) / 1200` の切片。単位は1/1200手である。
    /// StockfishとYaneuraOuは、子の1手を除いて6手に相当する7200である
    /// （Stockfish src/search.cpp:1044、YaneuraOu yaneuraou-search.cpp:3252）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveBase(null_move_base): 9044, 1200, 10000;
    /// null moveの基本減深量の傾き。単位は残り深さ1手あたり1/1200手である。
    /// StockfishとYaneuraOuは1/3手に相当する400である
    /// （Stockfish src/search.cpp:1044、YaneuraOu yaneuraou-search.cpp:3252）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveSlope(null_move_slope): 519, 100, 600;
    /// 静的評価とβの差から求めるnull moveの追加減深の倍率。単位は百分率である。
    /// Stockfishの`(staticEval - beta) / 256`は163に相当し（src/search.cpp:1044）、YaneuraOuはこの項を持たず0である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveEvalScale(null_move_eval_scale): 248, 0, 400;
    /// null moveを試す静的評価の余裕値の切片。単位は歩兵価値に対する百分率である。
    /// Stockfishは365/208で175（src/search.cpp:1037-1038）、YaneuraOuは378/90で420（yaneuraou-search.cpp:3236-3237）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveEvalMargin(null_move_eval_margin): 317, -1000, 1000;
    /// null moveを試す余裕値から残り深さ1手ごとに引く量。単位は歩兵価値に対する百分率である。
    /// Stockfishは13/208で6（src/search.cpp:1037-1038）、YaneuraOuは16/90で18（yaneuraou-search.cpp:3236-3237）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveEvalDepth(null_move_eval_depth): 76, -50, 100;
    /// improvingのときにnull moveを試す余裕値から引く量。単位は歩兵価値に対する百分率である。
    /// Stockfishは47/208で23（src/search.cpp:1037-1038）、YaneuraOuは53/90で59（yaneuraou-search.cpp:3236-3237）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveEvalImproving(null_move_eval_improving): 297, -200, 400;
    /// 同じ親の先行するnull move打ち切り1回あたり、静的評価へ加える量。単位は歩兵価値に対する百分率である。
    /// Stockfishは50/208で24（src/search.cpp:1037-1038）、YaneuraOuはこの項を持たず0である。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    NullMoveFailHighBonus(null_move_fail_high_bonus): 128, 0, 200;
    /// Historyの加点の残り深さ1手あたりの増分。単位は履歴点である。
    /// Stockfishは133（src/search.cpp:2005）、YaneuraOuは128（yaneuraou-search.cpp:5309）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryBonusSlope(history_bonus_slope): 373, 0, 400;
    /// Historyの加点の1次式から引く切片。単位は履歴点である。
    /// Stockfishは81（src/search.cpp:2005）、YaneuraOuは77（yaneuraou-search.cpp:5309）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryBonusBase(history_bonus_base): -63, -100, 300;
    /// Historyの加点の上限。単位は履歴点である。
    /// Stockfishは1487（src/search.cpp:2005）、YaneuraOuは1529（yaneuraou-search.cpp:5309）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryBonusCap(history_bonus_cap): 3630, 200, 7183;
    /// Historyの減点の残り深さ1手あたりの増分。単位は履歴点である。
    /// Stockfishは968（src/search.cpp:2006）、YaneuraOuは882（yaneuraou-search.cpp:5310）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryMalusSlope(history_malus_slope): 666, 0, 2500;
    /// Historyの減点の1次式から引く切片。単位は履歴点である。
    /// Stockfishは235（src/search.cpp:2006）、YaneuraOuは204（yaneuraou-search.cpp:5310）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryMalusBase(history_malus_base): -190, -200, 800;
    /// Historyの減点の上限。単位は履歴点である。
    /// Stockfishは2244（src/search.cpp:2006）、YaneuraOuは2122（yaneuraou-search.cpp:5310）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryMalusCap(history_malus_cap): 1908, 200, 7183;
    /// 探索済みの静かな手1つごとに減点へ掛ける倍率。単位は1/1024である。
    /// Stockfishは921（src/search.cpp:2021）、YaneuraOuは977（yaneuraou-search.cpp:5327）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryMalusDecay(history_malus_decay): 1022, 700, 1024;
    /// 置換表の静かな打ち切り手へ与える、残り深さ1あたりの加点。単位は履歴点である。
    /// Stockfishは131（src/search.cpp:906）、YaneuraOuは傾き130（yaneuraou-search.cpp:2739-2740）。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    HistoryTtCutoffBonus(history_tt_cutoff_bonus): 61, 0, 300;
    /// 最善手が置換表の手ならhistoryの加点へ加える量。単位は履歴点である。
    /// Stockfishは364（src/search.cpp:2005）、YaneuraOuは353（yaneuraou-search.cpp:5309）。
    /// 開始値はStockfishの値であり、この値ではSPSAで未調整である。
    HistoryTtMoveBonus(history_tt_move_bonus): 264, 0, 1000;
    /// Fail lowで直前の静かな手のbutterfly historyへ与える加点の倍率。単位は1/32768である。
    /// Stockfishは215（src/search.cpp:1630）、YaneuraOuは235（yaneuraou-search.cpp:4336）。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    HistoryPriorBonus(history_prior_bonus): 549, 0, 600;
    /// 静的評価の変化によるbutterfly historyの更新倍率。
    /// Stockfishは11（src/search.cpp:1008）、YaneuraOuは10（yaneuraou-search.cpp:3129）。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    HistoryEvalDiff(history_eval_diff): 0, 0, 40;
    /// 新しい根の探索へ持ち越すbutterfly historyの割合。単位は百分率である。
    /// Stockfishの729/1024を71%へ換算した（src/search.cpp:343）。YaneuraOuは100%に当たる。
    /// 開始値は設計書の換算による値であり、この値ではSPSAで未調整である。
    HistoryDecay(history_decay): 5, 0, 100;
    /// 新しい根の探索へ持ち越す捕獲履歴の割合。単位は百分率である。
    /// SPSAの調整対象であり、この係数としての値は未調整である。
    CaptureHistoryDecay(capture_history_decay): 84, 0, 100;
    /// 整列キーへ加える捕獲履歴の換算値の絶対値の上限。単位は歩兵価値に対する百分率である。
    /// Stockfishの`10692 × 100 / (7 × 208)`を734%へ換算した（src/movepick.cpp:225-226）。YaneuraOuは1697%に当たる。
    /// 開始値は設計書の換算による値であり、この値ではSPSAで未調整である。
    CaptureHistoryScale(capture_history_scale): 1909, 0, 2000;
    /// SEEが−75以上か判定不能である王手の、静かな手の並べ替え値への加点。
    /// Stockfishは16384（src/movepick.cpp:242）、YaneuraOuも16384（yaneuraou-movepick.cpp:371）である。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    OrderingCheckBonus(ordering_check_bonus): 7763, 0, 32768;
    /// 動かす駒が歩兵1枚分の価値を持つときの、価値の低い駒による脅威の項の大きさ。
    /// Stockfishは20 × 208で4160（src/movepick.cpp:246-247）。YaneuraOuはこの項を持たず0である。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    OrderingThreatWeight(ordering_threat_weight): 2723, 0, 12000;
    /// 材料表の要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// StockfishとYaneuraOuには材料表がなく、開始値277は従来の`CorrectionCap`と同じ大きさである。
    /// 範囲は従来の50〜400と、材料表を無効にする0を含む。
    /// 開始値は設計書の換算による値であり、SPSAで未調整である。
    CorrectionMaterialWeight(correction_material_weight): 1, 0, 500;
    /// pawn表の要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// Stockfishの13806は約52、YaneuraOuの12153は約105に当たり、従来は表がないため0である
    /// （Stockfish src/search.cpp:111, 116-118、YaneuraOu yaneuraou-search.cpp:737）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionPawnWeight(correction_pawn_weight): 8, 0, 200;
    /// minor表の要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// Stockfishの9512は約36、YaneuraOuの8620は約75に当たり、従来は表がないため0である
    /// （Stockfish src/search.cpp:111, 116-118、YaneuraOu yaneuraou-search.cpp:737）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionMinorWeight(correction_minor_weight): 41, 0, 200;
    /// 先手と後手のnon-pawn表の要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// Stockfishの11615は約44、YaneuraOuの12355は約107に当たり、従来は表がないため0である
    /// （Stockfish src/search.cpp:111, 116-118、YaneuraOu yaneuraou-search.cpp:737）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionNonPawnWeight(correction_non_pawn_weight): 53, 0, 200;
    /// 2手前と4手前のcontinuation correction historyの要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// Stockfishの7885は約30、YaneuraOuの7982は約69に当たり、従来は表がないため0である
    /// （Stockfish src/search.cpp:105-107、YaneuraOu yaneuraou-search.cpp:737）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionContinuationWeight(correction_continuation_weight): 153, 0, 200;
    /// 6手前のcontinuation correction historyの要素が1024のときの補正量を、歩兵価値に対する百分率で表す。
    /// Stockfishの6307は約24に当たり、YaneuraOuには対応する項がなく、従来は表がないため0である
    /// （Stockfish src/search.cpp:108）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionContinuation6Weight(correction_continuation6_weight): 85, 0, 200;
    /// 上界でないノードの、歩兵価値1枚分の残差と深さ1手あたり、±256で切り詰める前の更新量である。
    /// Stockfishは208×12/128で19.5、YaneuraOuは90×12/128で約8である
    /// （Stockfish src/search.cpp:1670、YaneuraOu yaneuraou-search.cpp:4414）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionBonus(correction_bonus): 50, 4, 60;
    /// 上界のノードの、歩兵価値1枚分の残差と深さ1手あたり、±256で切り詰める前の更新量である。
    /// Stockfishは208×18/128で約29、YaneuraOuは90×17/128で約12である
    /// （Stockfish src/search.cpp:1670、YaneuraOu yaneuraou-search.cpp:4414）。
    /// 開始値はStockfishの値を換算した値であり、SPSAで未調整である。
    CorrectionFailLowBonus(correction_fail_low_bonus): 56, 6, 90;
    /// 静止探索のdelta pruningとSEEの閾値に使う余裕値。単位は歩兵価値に対する百分率である。
    /// Stockfishの306は歩兵価値208で換算すると約147、YaneuraOuの328は歩兵価値90で換算すると約364である
    /// （Stockfish src/search.cpp:1794、YaneuraOu yaneuraou-search.cpp:4837）。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    DeltaMargin(delta_margin): 57, 50, 500;
    /// 静止探索のSEEの下限で許す損を正の値で表す。単位は歩兵価値に対する百分率である。
    /// Stockfishの74は歩兵価値208で換算すると約36である（src/search.cpp:1851）。
    /// YaneuraOuの73は歩兵価値90で換算すると約81である（yaneuraou-search.cpp:4989）。
    /// 0は損のない捕獲だけを読む起点の静止探索に当たる。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    QsearchSeeMargin(qsearch_see_margin): 42, 0, 200;
    /// 静止探索の候補の列で、現在の候補より前に取り出した候補数の上限。単位は手である。
    /// 開始値2はStockfishの値に当たり（src/search.cpp:1825）、範囲1〜16はStockfishの2と起点の6を含む。
    /// 例外は`alphabeta::searcher::Searcher::quiesce`に従う。この形での値はSPSAで未調整である。
    QsearchMoveLimit(qsearch_move_limit): 5, 1, 16;
    /// 1局の開始から終局までに見込む両側の合計着手数。単位は手である。
    /// 値はSPSAで調整した。
    ExpectedPlies(expected_plies): 286, 250, 700;
    /// 時計の配分で見込む手番側の残り着手数の下限。単位は手である。
    /// 値はSPSAで調整した。
    MinMoves(min_moves): 40, 40, 200;
    /// 1手のsoft limitへ配分する加算時間の割合。単位は百分率である。
    /// 値はSPSAで調整した。
    IncrementShare(increment_share): 85, 30, 100;
    /// hard limitをsoft limitの基礎値の何倍までとするかを表す。単位は百分率である。
    /// 値はSPSAで調整した。
    HardSoftRatio(hard_soft_ratio): 644, 150, 800;
    /// hard limitへ配分できる残り持ち時間の割合。単位は百分率である。
    /// 値はSPSAで調整した。
    HardRemainingShare(hard_remaining_share): 44, 10, 50;
    /// 次の反復の完了時刻を予測する、直前の反復の累積経過時間に対する倍率。単位は百分率である。
    /// 値はSPSAで調整した。
    IterationRatio(iteration_ratio): 190, 150, 400;
    /// 最善手の安定を判定する直近の完了反復数。単位は反復である。
    /// 既定値は係数にする前の定数4であり、範囲2〜8は4反復を選んだ診断が比べた3〜5を含む。
    /// SPSAで未調整である。
    StableIterations(stable_iterations): 5, 2, 8;
    /// 評価値の下落による時間の因子（falling eval）の切片。単位は千分率である。
    /// Stockfishの11.48 / 100 × 1000 = 114.8を丸めると115、
    /// YaneuraOuの11.325 / 100 × 1000 = 113.25を丸めると113に当たる
    /// （Stockfish src/search.cpp:594、YaneuraOu yaneuraou-search.cpp:1971）。
    /// 範囲0〜1500は切片を無効にする0と、中立値1000を超える値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeFallingBase(time_falling_base): 69, 0, 1500;
    /// 評価値の下落の因子で前の探索の平均値との差に掛ける係数。単位は歩兵1枚あたりの千分率である。
    /// Stockfishの2.30 / 100 × 1000 × 208 = 4784、
    /// YaneuraOuの2.115 / 100 × 1000 × 90 ≈ 1904に当たる
    /// （Stockfish src/search.cpp:594、YaneuraOu yaneuraou-search.cpp:1971）。
    /// 範囲0〜8000は従来の項なしに当たる0と、両実装の換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeFallingPrevious(time_falling_previous): 2003, 0, 8000;
    /// 評価値の下落の因子で4反復前の値との差に掛ける係数。単位は歩兵1枚あたりの千分率である。
    /// Stockfishの1.1 / 100 × 1000 × 208 = 2288、
    /// YaneuraOuの0.987 / 100 × 1000 × 90 ≈ 888に当たる
    /// （Stockfish src/search.cpp:595、YaneuraOu yaneuraou-search.cpp:1972）。
    /// 範囲0〜5000は従来の項なしに当たる0と、両実装の換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeFallingIteration(time_falling_iteration): 2193, 0, 5000;
    /// 最善手の安定性による短縮率の切片。単位は千分率である。
    /// Stockfishの直線を換算すると、x = 0では
    /// (0.639 − 4.96 × (1.712 − 0.639) / (18.79 − 4.96)) × 1000 ≈ 254となる
    /// （src/search.cpp:600-602）。
    /// 範囲0〜1500は従来の項なしに当たる0と、固定上限1544に近い値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeReductionIntercept(time_reduction_intercept): 511, 0, 1500;
    /// 最善手が変わらない距離1あたりの短縮率の増分。単位は千分率である。
    /// Stockfishの直線の傾きを換算すると、
    /// (1.712 − 0.639) / (18.79 − 4.96) × 1000 ≈ 78となる
    /// （src/search.cpp:600-602）。
    /// 範囲0〜300は従来の項なしに当たる0と、換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeReductionSlope(time_reduction_slope): 34, 0, 300;
    /// 最善手の安定性による時間の因子の分母に掛ける倍率。単位は千分率である。
    /// Stockfishの2.284 × 1000 = 2284に当たる（src/search.cpp:604-605）。
    /// 範囲1000〜4000は中立値1000と換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeReductionScale(time_reduction_scale): 2151, 1000, 4000;
    /// 最善手の変化回数による時間の因子の切片。単位は千分率である。
    /// Stockfishは1.077、YaneuraOuは1.040に当たる（src/search.cpp:607）。
    /// 範囲500〜1500は従来の中立値1000と両実装の値を含む。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    TimeInstabilityBase(time_instability_base): 1373, 500, 1500;
    /// 全ワーカーで平均した最善手の変化1回あたりの増分。単位は千分率である。
    /// Stockfishは2.229、YaneuraOuは1.896に当たる（src/search.cpp:607）。
    /// 範囲0〜4000は従来の項なしに当たる0と両実装の値を含む。
    /// 開始値はStockfishの値であり、SPSAで未調整である。
    TimeInstabilitySlope(time_instability_slope): 646, 0, 4000;
    /// 最善手のノード占有率による時間の因子の切片。単位は千分率である。
    /// Stockfishの直線を換算すると、占有率0%では
    /// 0.969 + 75800 × 0.255 / 28710 ≈ 1.642となる（src/search.cpp:609-610）。
    /// 範囲500〜2500は中立値1000と換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeEffortIntercept(time_effort_intercept): 1630, 500, 2500;
    /// 最善手のノード占有率100%あたりの時間の因子の変化量。単位は千分率である。
    /// Stockfishの直線の傾きを換算すると、−0.255 / 28710 × 100000 × 1000 ≈ −888となる
    /// （src/search.cpp:609-610）。
    /// 範囲−2000〜500は従来の項なしに当たる0と換算値を含む。
    /// 開始値はStockfishの換算値であり、SPSAで未調整である。
    TimeEffortSlope(time_effort_slope): -1076, -2000, 500;
    /// 相手より残り時間が少ないときにsoft limitを縮める係数。単位は千分率である。
    /// Stockfishの0.9に当たり（src/timeman.cpp:155）、上限1000は残り時間の差の割合が
    /// −1に近づいても因子が負にならない値である。SPSAで未調整である。
    TimeAdvantage(time_advantage): 911, 0, 1000;
    /// 因子分解機（FM）の評価補正に掛ける倍率。単位は1/1024であり、調整用ビルドの`Fm::correction`だけが参照する。
    /// 倍率はSPSAで調整して重みに反映するため、係数の既定値は補正を等倍に保つ。
    #[cfg_attr(not(feature = "tuning"), expect(dead_code, reason = "SPSAで調整する倍率を読むのはtuningビルドだけ"))]
    FmScale(fm_scale): 1024, 0, 1024;
}

/// 調整係数の設定時のエラー。
#[cfg(feature = "tuning")]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    /// 宣言にない係数名。
    UnknownName(String),
    /// 宣言された範囲の外にある値。
    OutOfRange {
        name: &'static str,
        value: i32,
        min: i32,
        max: i32,
    },
}

#[cfg(feature = "tuning")]
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownName(name) => write!(f, "unknown tuning parameter '{name}'"),
            Self::OutOfRange {
                name,
                value,
                min,
                max,
            } => {
                write!(f, "Tune_{name} must be from {min} to {max}, got {value}")
            }
        }
    }
}

#[cfg(feature = "tuning")]
impl std::error::Error for Error {}
