### すべて未充足（8件）

- `crates/minase/src/bin/minase/selfplay_gen/output.rs:820` `fn generate_chunks(` (`clippy::too_many_arguments`)
- `crates/minase/src/protocol/usi.rs:1905` `fn write_final_info_if_deeper(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/correction.rs:451` `pub(super) fn correction_update_bonus(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/ordering.rs:940` `fn quiet_move_ordering_value(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/searcher.rs:219` `pub(super) piece: PieceCode,` (`dead_code`)
- `crates/minase/src/search/alphabeta/searcher.rs:222` `pub(super) captured: Option<PieceKind>,` (`dead_code`)
- `crates/minase/src/search/alphabeta/tests/mod.rs:794` `fn run_search(` (`clippy::too_many_arguments`)
- `crates/minase-trainer/tests/common/mnsd.rs:1` `mnsd.rs のモジュール全体` (`dead_code`)

### すべて充足（46件）

- `crates/minase/src/bin/minase/match_runner/manifest.rs:75` `pub(super) fn run_manifest(` (`clippy::too_many_arguments`)
- `crates/minase/src/bin/minase/match_runner/scheduler.rs:68` `pub(super) fn run_worker_pool<S>(` (`clippy::too_many_arguments`)
- `crates/minase/src/bin/minase/match_runner/summary.rs:109` `pub(super) fn integrate_pair_statistics(` (`clippy::too_many_arguments`)
- `crates/minase/src/bin/minase/selfplay_gen/output.rs:245` `pub(super) fn new(` (`clippy::too_many_arguments`)
- `crates/minase/src/bin/minase/selfplay_gen/output.rs:503` `pub(super) generated_games: u64,` (`dead_code`)
- `crates/minase/src/bin/minase/selfplay_gen/output.rs:505` `pub(super) committed_games: u64,` (`dead_code`)
- `crates/minase/src/eval/mod.rs:16` `pub mod pst;` (`dead_code`)
- `crates/minase/src/harness/game.rs:75` `pub fn play_game(` (`clippy::too_many_arguments`)
- `crates/minase/src/harness/game.rs:179` `pub(super) fn play_started_game<L: Link>(` (`clippy::too_many_arguments`)
- `crates/minase/src/harness/pair.rs:122` `pub fn run_pair(` (`clippy::too_many_arguments`)
- `crates/minase/src/harness/records/convert.rs:111` `pub(in crate::harness) fn recorded_game<L: Link>(` (`clippy::too_many_arguments`)
- `crates/minase/src/protocol/engine.rs:57` `pub enum EngineCommand {` (`clippy::large_enum_variant`)
- `crates/minase/src/protocol/usi.rs:231` `pub enum IdleAction {` (`clippy::large_enum_variant`)
- `crates/minase/src/protocol/usi.rs:1862` `fn write_info(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/correction.rs:72` `pub(super) fn update_correction(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/deepening.rs:146` `pub(super) fn run_main_worker(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/deepening.rs:211` `pub(super) fn run_main_worker_with_iteration_hook(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/deepening.rs:488` `pub(super) fn run_auxiliary_worker(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/engine.rs:271` `pub(in crate::search) fn start(` (`clippy::result_large_err`)
- `crates/minase/src/search/alphabeta/negamax.rs:900` `pub(super) fn search_move(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/root.rs:538` `pub(super) fn search_root(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/searcher.rs:101` `pub(super) fn new_searcher<'a>(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/team.rs:249` `pub(in crate::search) fn run_search_team(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/team.rs:292` `pub(in crate::search) fn run_search_on_current_thread(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/team.rs:334` `fn run_search_with_workers(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/tests/handle.rs:66` `fn run(` (`clippy::type_complexity`)
- `crates/minase/src/search/alphabeta/tests/mod.rs:816` `fn run_search_with_histories(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/tests/mod.rs:943` `fn event_reports(` (`clippy::type_complexity`)
- `crates/minase/src/search/alphabeta/tests/null_move.rs:47` `fn run_candidate(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/alphabeta/tt.rs:325` `pub(super) fn store(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/handle.rs:229` `pub fn search_on_current_thread(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/mcts/engine/batch.rs:88` `pub(super) fn receive(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/mcts/engine.rs:489` `pub(in crate::search) fn start(` (`clippy::result_large_err`)
- `crates/minase/src/search/mcts/engine.rs:506` `fn start_with_clock(` (`clippy::result_large_err`)
- `crates/minase/src/search/mcts/engine.rs:658` `pub(crate) fn run(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/mcts/engine.rs:784` `fn new(` (`clippy::too_many_arguments`)
- `crates/minase/src/search/params.rs:506` `FmScale(fm_scale): 1024, 0, 1024;` (`dead_code`)
- `crates/minase/src/search/searcher.rs:505` `pub fn start(` (`clippy::result_large_err`)
- `crates/minase-core/src/promotion.rs:97` `pub fn promotion_choice_for(` (`clippy::too_many_arguments`)
- `crates/minase-core/src/rng.rs:54` `pub fn next(&mut self) -> u64 {` (`clippy::should_implement_trait`)
- `crates/minase-trainer/src/data/shuffle.rs:124` `pub fn next(&mut self) -> u32 {` (`clippy::should_implement_trait`)
- `crates/minase-trainer/tests/common/mod.rs:1` `mod.rs のモジュール全体` (`dead_code`)
- `crates/minase-trainer/tests/fm_train.rs:4` `mod checkpoint_contract;` (`dead_code`)
- `crates/minase-trainer/tests/joint_train.rs:6` `mod checkpoint_contract;` (`dead_code`)
- `crates/minase-trainer/tests/pst.rs:4` `mod checkpoint_contract;` (`dead_code`)
- `crates/minase-trainer/tests/pst_train.rs:3` `mod checkpoint_contract;` (`dead_code`)

### 混在(外側)（0件）


### 混在(内側)（0件）


### 既存expect（1件）

- `crates/minase/src/bin/minase/main.rs:94` `enum MatchCommand {` (`clippy::large_enum_variant`)

