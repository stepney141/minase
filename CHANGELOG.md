## v4.0.0-alpha.1 (2026-12-30)

minase 4.0.0-alpha.1 is a prerelease for adapting GUIs and bots to the new rule-set input, and its options, output, and library API may still change before 4.0.0.
`RuleSet` and `--rules` no longer accept rule codes such as `L0,P0,R1,E0`: write a preset (`JCSA`, `lishogi`, or the new `hachu`), a preset followed by `+`-separated changes (for example, `lishogi+exhaustion:none`), or a complete `+`-separated option list, or put one element per line in a file and pass it with the new `RulesFile` option or `--rules-file`.
For `go mate`, the `MateGoal` value `shortest_and_cooks` is replaced by `examine`, which reports alternatives as `mate-note` and `mate-notes` lines instead of `mate-cook`; the `MateCookFinalMove` option is removed, and the new `MateCheck` option selects which attacks on the defender's royals count as check.
PV-MCTS computes first-play urgency from each visited child's prior once and chooses the final move by a lower confidence bound.
MNSD and MNPT version 3 files and match run directories with manifest version 8 are rejected, and the engine depends on `minase-core` 0.7.0.

### Features

- **spsa:** Pass launch arguments to commit engines with --engine-args
- **mcts:** Sum FPU priors once per visited child and pick the final move by LCB (**breaking**)
- **search:** Replace the mate cook check with an examination of every attacking alternative (**breaking**)
- **search:** Examine the defender's replies on the provisional mate line
- **search:** Build the best-line graph of a mate and classify branches by merging
- **search:** Select the mate main line by the finishing position
- **search:** Add the any-royal check condition to the mate search
- **rules:** Replace rule codes with English rule options (**breaking**)
- **rules:** Accept a leading preset followed by changes in rule-set strings (**breaking**)
- **protocol:** Read a rule set from a file through the RulesFile option
- **match:** Take the rule set from a file and send canonical rule strings to engines

### Bug fixes

- **match:** Validate GSPRT hypotheses and bound time controls to u32 (**breaking**)
- **zero:** Return a typed error when saved self-play counts overflow
- **search:** Observe external stop at iteration boundaries
- **cecp:** Reject zero st and reset clocks and depth on new
- **usi:** Refuse go in usi-random when the position is not synchronized
- **match:** Restore engine display names in the same form as new runs
- **zero:** Report zero positions per second when no time has elapsed
- **harness:** Skip the directory sync on platforms that cannot open directories
- **harness:** Sync temporary files through a writable handle on Windows and make path-dependent tests portable

### Refactoring

- **mcts:** Give TreeViolation::PendingPath a typed reason (**breaking**)
- **search:** Remove the iteration hook and test-only readers and extract ponder, history-loan, and cache-home decisions
- **match:** Type the option-probe and report errors and extract protocol and harness decisions
- **selfplay:** Type the sparse-search options, narrow the search seam, and separate chunk assembly and the summary sink
- **training:** Store rule sets as five binary bytes in MNSD and MNPT version 4 (**breaking**)
- **rules:** Name rule types by behaviour and make the lion rule a three-way choice (**breaking**)

## v3.9.0 (2026-12-25)

minase 3.9.0 changes how `go mate` and `MateSolver` treat repeated positions: if a position recurs at or after the position where the mate search starts, by either side's move, that line ends as the attacker's failure (rulebook article 34), whichever repetition rule (`R1`, `R2`, or `R3`) `RuleSet` selects and whatever moves preceded the starting position.
A returned mating line therefore never repeats a position, and it must be replayed from the complete starting position (the five-field extended SFEN printed by `d`) without earlier game history; replaying it with the earlier moves under the game's repetition rule can reject it.
In the library, `MateSolver::solve` and `MateSolver::solve_with_callbacks` take a `Position` and the new `MateRules` instead of a `Game`, and `MateSolveError::GameOver` is removed.
The periodic 2,507-ply problem whose cook inspection did not finish within 100 million visits in 3.8.0 now has its shortest mate confirmed, its principal line restored, and its cook inspection completed in 8,205,381 visits, the median time to solve the 121-problem set through cook inspection (1,024 MiB) falls from 283.64 to 235.22 seconds, and all 338 positions of the fixed corpus give the same result whether or not the earlier moves and the repetition rule are supplied.
The output format of `go mate`, USI options, startup arguments, alpha-beta search, PV-MCTS, and evaluation are unchanged, and the engine still depends on `minase-core` 0.6.1.

### Features

- **mate:** Add the mate-search referee and rules type
- **mate:** Adjudicate recurrence in mate search by the mate-search referee (**breaking**)
- **mate:** Exclude the attacker's returning moves in bounded df-pn search

## v3.8.0 (2026-12-24)

minase 3.8.0 lets `go mate` and `MateSolver` solve more of the long mate problems and finish shortest-mate determination and cook inspection sooner, and it stops PV-MCTS from treating two-occurrence repetition cutoffs as proofs.
In mate search, the transposition table now shares one working estimate per position across remaining plies, df-pn attack nodes generate only checking moves through `minase-core` 0.6.1's `MoveGenerator::generate_checking_moves`, the subtree reuse table grows from 1/16 to 3/16 of the transposition table while the lower-bound table shrinks from 1/4 to 1/8 (so the three tables still total at most 21/16 of `USI_Hash`), and the verifier closes back edges and shares verified lower bounds while restoring lines and checking cooks.
On the 121-problem set (1,024 MiB), the verifier changes cut total visits from 203,491,829 to 87,817,289 and the median time from request to answer from 617.44 to 277.07 seconds; among the long problems, the 109-ply problem 30 now has its shortest mate confirmed, the 1,341-ply problem 60 now returns a verified mate with a 256 MiB table within 20 million visits, and the 1,601-ply tail of "Matenro" now has its mating line restored.
In PV-MCTS, `Proof::approximate` is removed, `NodeState::ApproximateRepetition(Outcome)` and `Child::ApproximateRepetition(Outcome)` are added, scores that are not proofs are clamped to ±28,999, and the `VerboseMoveStats` output reports approximate repetition wins and losses without ply distances and only on direct root children; under the `JCSA` rule set at 10+0.1 s with the same network, this change scored 49.29% over 989 valid pairs against the engine before it with no crashes or illegal moves, and the non-inferiority GSPRT (-10 Elo against 0 Elo) was stopped undecided at a log-likelihood ratio of +0.018.
Alpha-beta search, evaluation, USI options, and startup arguments are unchanged, and the alpha-beta `bench` gives the same search results as 3.7.0.

### Features

- **mate:** Share one working estimate per position across remaining plies
- **search:** Do not treat MCTS repetition approximations as proofs (**breaking**)

### Performance

- **mate:** Check cooks by advancing and unplaying one game
- **mate:** Initialize the reuse table index on the first insertion
- **mate:** Generate captures first when the defender may take every attacking royal
- **mate:** Reuse the royal capture witness across defender replies
- **mate:** Probe advice by making and unmaking moves on one position
- **mate:** Expand subtree reuse table to 3H/16 and shrink lower-bound table to H/8
- **mate:** Generate check-only moves in df-pn attack nodes
- **mate:** Close back edges and share verified lower bounds while restoring lines and checking cooks
- **mate:** Take restored attacking moves from the latest proof verification
- **mate:** Leave immediate royal captures out of the subtree reuse table
- **mate:** Skip transposition probes for replies that leave the royal in check
- **mate:** Classify only the first royal capture in immediate-capture proof frames

## v3.7.0 (2026-12-19)

minase 3.7.0 adds inference support for A-type direct squared clipped ReLU (SCReLU) networks in the `DSA1` format with piece-count-interpolated midgame and endgame linear scores, restores the 83 alpha-beta search coefficients and 17 time-allocation coefficients from v2.6.0 for the new standard network `nnue/a/minase-nnue-direct_a_128-lishogi-20261215-546d2085.nnue`, and adds `DirectNetwork::with_midgame_deltas` and `LayerStackNetwork::with_psqt_deltas`.
Under the `lishogi` rule set with the new standard network, the network and search-coefficient changes scored 79.25% at 10+0.1 s with 316 wins, 2 draws, and 82 losses over 200 valid pairs and 75.75% at 60+0.2 s with 301 wins, 1 draw, and 96 losses over 199 valid pairs against the v3.6.0-equivalent engine using the generation 3 network.
Restoring the 17 time-allocation coefficients on top of those changes then passed the 60+0.2 s generalized sequential probability ratio test (GSPRT) gate at 57.86% with 319 wins, 61 draws, and 224 losses over 302 valid pairs.
In the public library API, `Network` gains the `Direct` variant holding `DirectNetwork` and `FormatError` gains the five variants `DirectMultiplier`, `DirectBias`, `DirectWeight`, `MirrorOutput`, and `TableOverflow`, so exhaustive matches on either enum must be updated; USI `eval` now prints `structure Direct` breakdowns, mate search is unchanged, and the restored time-allocation defaults also apply to PV-MCTS.

### Features

- **eval:** Support direct SCReLU networks with tapered linear scores (**breaking**)
- **search:** Use v2.6.0 coefficients for normal search
- **trainer:** Fit piece-square corrections from self-play outcomes

### Performance

- **search:** Restore the v2.6.0 time allocation settings

## v3.6.0 (2026-12-16)

minase 3.6.0 cuts memory use and speeds up shortest-mate determination in `go mate` and `MateSolver`: the mate verifier now advances and rewinds a single `Game` via `minase-core` 0.6.0's reversible play, `go mate` releases the alpha-beta transposition table once accepted, bounded disproof verification closes ancestor back-edges and reuses verified lower bounds (reserving an additional lower-bound table sized at one quarter of the transposition table in `MateSolver::new`), and the core df-pn table stores per-position mate upper and lower bounds while resolving R1 repetitions at cycle starts.
On the 121-problem set (5 minutes each, 1,024 MiB), shortest-mate confirmation and cook inspection now complete for all 121 problems (up from 120 confirmed and 119 cook-checked in 3.5.1), on the 7 over-300-ply problems confirmed shortest mates rise from 1 to 3 (adding 483-ply and 315-ply problems), and solving "Matenro" under default settings drops peak RSS from 1,030 MiB to 517 MiB while verification time falls by 30.5% (about 20.1 seconds total).
Alpha-beta search, PV-MCTS, and evaluation are unchanged, and the fixed-position `bench` gives the same search results as 3.5.1.

### Features

- **core,search:** Add reversible Game play and use it in the mate verifier
- **search:** Close back edges and reuse lower bounds in bounded disproof verification (**breaking**)
- **search:** Keep per-position mate bounds in the core table and resolve repetition at cycle starts

### Performance

- **usi,search:** Release the alpha-beta transposition table when go mate is accepted

## v3.5.1 (2026-12-15)

minase 3.5.1 fixes the mate lines returned by `go mate` and `MateSolver`: the default `MateGoal::Any` goal now collects and returns the verified proof tree's upper-bound line (and populates `MateResult::upper_bound_moves` and `MateResult::upper_bound`) instead of recording only each defending turn's first legal reply.
When comparing equal-height defending replies in upper-bound lines and `ReuseTable` records, the verifier now prefers replies that do not allow all remaining royals to be captured in one move (check-escaping replies), eliminating premature check-ignoring lines on multi-thousand-ply problems such as the 3,257-ply "Matenro" (which now returns a 3,271-ply mating line in about 21.6 seconds under default settings).
Alpha-beta search, PV-MCTS, and evaluation are unchanged, and the fixed-position `bench` gives the same search results as 3.5.0.
### Bug fixes

- **search:** Prefer escaping defender replies on equal proof heights
- **search:** Return upper-bound mate lines for MateGoal::Any (**breaking**)

## v3.5.0 (2026-12-13)

minase 3.5.0 extends mate search to multi-thousand-ply problems and speeds up principal-line restoration: `go mate` and `MateSolver` raise the maximum mate search depth from 256 to 8,192 plies, look up df-pn path repetitions in a hash table, skip known proof candidates that return to an ancestor position under root-only R1 unbounded proof verification, and make the 16-byte mate transposition table 4-way set-associative.
With the default 256 MiB table, `go mate` solves the 3,257-ply mate problem "Matenro" in about 21.5 seconds (and within 10 million visits down to 16 MiB), while reusing defender replies recorded during bounded disproof verification raises restored principal lines on the 121-problem set (5 minutes each) from 115 to 120.
Alpha-beta search, PV-MCTS, and evaluation are unchanged, and the fixed-position `bench` gives the same search results as 3.4.0.

### Features

- **search:** Record disproof lines during bounded mate disproof verification
- **search:** Restore principal mate lines from recorded disproof replies
- **search:** Raise mate search ply limit to 8,192
- **search:** Make mate transposition table 4-way set-associative

### Bug fixes

- **search:** Skip returning known proof candidates in R1 root-only verification

### Performance

- **search:** Look up df-pn path repetitions in a hash table

## v3.4.0 (2026-12-12)

minase 3.4.0 adds a mate search: `go mate` now runs a check-only df-pn search and answers `checkmate` only after an independent verifier has replayed the result, instead of answering `checkmate notimplemented`.
The new options `MateGoal`, `MateCookExtraPlies`, and `MateCookFinalMove` make it determine the shortest mate length, restore the principal line, and inspect cooks; on 86 held-out mate problems with 5 minutes each, it settled the shortest length for 85 and decided the cook inspection for 82.
Alpha-beta search, PV-MCTS, and evaluation are unchanged, and the fixed-position `bench` gives the same search results as 3.3.0. The library gains the `MateSolver` API and the `IdleAction::StartMate` variant, and the engine now depends on minase-core 0.5.0.

### Features

- **search:** Add mate solver public API skeleton and share royal helpers
- **search:** Implement mate verifier, reference search, and rule tests
- **search:** Implement iterative df-pn mate solver and transposition table
- **usi:** Implement USI go mate across threaded and local sessions (**breaking**)
- **search:** Widen df-pn child thresholds and store solved heights
- **search:** Order mate verification by height and re-search per node (**breaking**)
- **search:** Support two defending royals in mate search (**breaking**)
- **search:** Reuse verified mate subtrees under R1 repetition bounds (**breaking**)
- **search:** Close ancestor back-edges in root-only R1 mate disproof verification
- **search:** Track proof upper bounds and verify bounded mate disproofs
- **search:** Determine shortest mate length with bounded dual-key df-pn (**breaking**)
- **search,usi:** Restore principal mate lines and report shortest-mate stages
- **search,usi:** Inspect cooks along principal mate lines

### Bug fixes

- **mate:** Accept mate problems without an attacking royal (**breaking**)
- **search:** Run stage-3 witness recovery after failed known moves

### Performance

- **search:** Monomorphize df-pn search over bounded mode

## v3.3.0 (2026-12-10)

minase 3.3.0 speeds up PV-MCTS on the GPU: it looks up the NN output cache while collecting leaves, keeps collecting after collisions, and overlaps inference with collecting the next batch.
Against the previous PV-MCTS, the combined changes passed non-inferiority gates at 10+0.1 s and 60+0.2 s with scores of 55.3% and 62.3%; alpha-beta search and evaluation are unchanged.
Teacher generation gains playout cap randomization, and the engine now depends on minase-core 0.4.0.

### Features

- **search:** Report the PV-MCTS time breakdown and batch statistics in VerboseMoveStats
- **search:** Enable the NN output cache and batch deduplication in match PV-MCTS
- **search:** Look up the NN cache while collecting PV-MCTS leaves and back up hits at once
- **search:** Keep collecting PV-MCTS leaves after collisions up to an lc0-style budget
- **search:** Count in-flight PV-MCTS visits only in the exploration term
- **search:** Overlap PV-MCTS inference with collecting the next batch
- **datagen:** Add playout cap randomization to teacher generation

### Bug fixes

- **search:** Stop collecting the next PV-MCTS batch at the soft limit while inference runs
- **search:** Carry the PV-MCTS time per leaf across searches

### Refactoring

- **search:** Encode PV-MCTS network inputs on the search side before inference
- **position:** Derive the lion-capturer promotion from the board (**breaking**)
- **search:** Summarize the worker outcomes in one function
- **lishogi:** Decide and record each opening candidate in one function
- **selfplay:** Carry the game number and failed operation in PlayError
- **mcts:** Split the pipelined loop into deciding and executing one step
- **match:** Put the engine connection behind a Link type parameter
- **search:** Allocate the history tables at preparation and test protocol decisions where they are made
- **search:** Test search, evaluation, and position decisions at the stage that makes them
- **data:** Test record generation and resume decisions on prepared records
- Forbid clock reads and timed waits through clippy and allow each remaining one with a reason
- Move test-only functions and imports into test child modules
- **search:** Remove the test-only stop point and check path state at node entry under invariants

## v3.2.0 (2026-11-29)

With `default-features = false`, minase 3.2.0 builds as a library for `wasm32-unknown-unknown` without the host-dependent libraries and tools now gated behind the default `native` feature, and a browser Worker can drive alpha-beta search through the thread-free local USI session.
The native executable behaves as before, and `bench` returned identical search results for each test position.
The `embedded-pst-search` feature, disabled by default, lets only the local USI session select the embedded PST+FM evaluation.

### Features

- **search:** Add a thread-free search entry and gate host-only modules behind the native feature
- **usi:** Drive USI line by line and add a thread-free local session for the browser
- **search:** Add the embedded PST and FM as a search evaluation source for the local session

### Performance

- **nn:** Reuse network outputs and merge duplicate inputs in zero self-play

### Refactoring

- **match:** Run the worker pool through a function that returns every worker error

## v3.1.1 (2026-11-27)

minase 3.1.1 searches faster without changing any search result at a fixed amount of work: the A-type NNUE dense stage now runs in 16-bit lanes that the compiler vectorizes, and minase-core 0.3.1 decodes piece codes through 256-entry tables.
On the measurement machine, by CPU cycles, the same 15-position search to depth 16 runs 1.160 times as fast and two 20,000-node self-play games run 1.179 times as fast; with the standard generation 3 network under `JCSA`, the faster engine beat 3.1.0 by +38 Elo at 10+0.1 s (381 pairs) and +59 Elo at 60+0.2 s (240 pairs).
This version requires minase-core 0.3.1.

### Performance

- **eval:** Compute the LayerStack pair products and L1 in 16-bit lanes
- **eval:** Compute the LayerStack L2 from input-major 16-bit weight pairs
- **eval:** Look up piece states and piece values by piece code

## v3.1.0 (2026-11-25)

minase 3.1.0 retunes 100 of the search and time-management coefficients for the generation 3 network (`nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`), tuned by SPSA over 30,000 game pairs under the `lishogi` rule set.
Against the same engine before retuning (3.0.1 with the stack fix below), with the same network under `lishogi`, the retuned engine passed both the short time control (10+0.1 s, 0.622 score over 156 pairs) and the long time control (60+0.2 s, 0.615 score over 211 pairs); strength under `JCSA` was not measured.
Search threads now run on an 8 MiB stack, which fixes a crash when a search was extended close to the maximum ply.

### Features

- **search:** Apply the nnue-gen3-search-retune SPSA values

### Bug fixes

- **search:** Run every search worker on an 8 MiB stack

## v3.0.1 (2026-11-24)

minase 3.0.1 renames the king-unconditioned NNUE input feature set from P to A, the name nnue-pytorch uses for features over all pieces including kings; search and evaluation are unchanged.
`EvalFile` now accepts only networks whose architecture string reads `Features=A(Friend)`, and rejects the `Features=P(Friend)` networks that minase 3.0.0 reads.
Converted networks are published under `nnue/a/` at [stepney141/minase-nets on Hugging Face Hub](https://huggingface.co/stepney141/minase-nets); the standard network is `nnue/a/minase-nnue-sfnn_a_256x16x32_psqt-lishogi-20261124-41502087.nnue`.

### Refactoring

- **eval:** Rename the P-type NNUE feature set to A

## v3.0.0 (2026-11-24)

minase 3.0.0 is the first stable release of the 3.0 series. It contains every change listed under v3.0.0-alpha.1, plus the change in this section.
The engine no longer embeds an NNUE network and no longer accepts the `--rules` startup argument: start it with `--protocol` only, then send the `RuleSet` and `EvalFile` options before `isready` (USI) or `new` (CECP).
`EvalFile` reads networks in the tatara format (LayerStack for the P-type input, Simple for HalfKP_vm); networks are published at [stepney141/minase-nets on Hugging Face Hub](https://huggingface.co/stepney141/minase-nets).

### Features

- **usi:** Show drunk elephant, blind tiger, and ferocious leopard as 象, 虎, and 豹 in d

## v3.0.0-alpha.1 (2026-11-20)

### Features

- **eval:** Embed the NNUE trained from a piece-value linear initialization
- **nn:** Add network input encoding, policy labels, and evaluator trait
- **nn:** Run network inference through ONNX Runtime
- **search:** Add the position-free MCTS tree with PUCT and Gumbel selection
- **search:** Drive MCTS over positions with repetition rules and time limits
- **usi:** Select MCTS with --search and append engine arguments in matches
- **data:** Add the AlphaZero self-play generator
- **match:** Pass USI options to the candidate and baseline engines and record them
- **search:** Parameterize the Gumbel Q scale and temper the final move noise
- **nn:** Add per-kind pseudo control and control count input planes
- **zero:** Add a check-only mate-in-three detector and its cost tool
- **zero:** Randomize self-play playout caps and stop at mate-in-three wins
- **zero:** Close self-play cycles at the first chunk prefix reaching the target positions
- **zero:** Raise the self-play ply limit to 3000
- **trainer:** Add nnue fit-linear to regress the linear path on game outcomes
- **eval:** Embed the NNUE with the linear path regressed on game outcomes
- **eval:** Replace the NNUE heads with pairwise multiplication and two hidden layers
- **eval:** Hold the NNUE hidden-layer weights in 16 bits with scale 256
- **eval:** Embed the NNUE trained with the fan-in first-layer initialization
- **trainer:** Export the handcrafted evaluation as a linear-only MNUE and read --base from MNUE
- **search:** Prove MCTS nodes whose side to move can capture the last royal
- **search:** Add the PolicyTemperature option to the MCTS engine
- **search:** Set the MCTS policy temperature to 1.4 by default
- **zero:** Choose the self-play start position by a required argument
- **nn:** Spread zero self-play threads over several identical GPUs (**breaking**)

  `ExecutionProvider::TensorRt` and `ExecutionProvider::Cuda` carry a `device_id`, `tensorrt_cache::query_gpu` is replaced by `query_gpus` returning `GpuInventory`, `parse_gpu_query` returns `GpuInventory`, and `GpuQueryError::DeviceCount` is replaced by `NoDevices`, `MixedDevices` and `CudaVisibleDevicesSet`.

- **usi:** Require the RuleSet option and remove the --rules startup argument (**breaking**)

  `minase --protocol <usi|cecp> --rules <rules>` is no longer accepted. Start the engine with `--protocol` only and send `setoption name RuleSet value <rules>` before `isready`, or `option RuleSet=<rules>` before `new` in CECP (XBoard: `-firstOptions "RuleSet=<rules>"`). The RuleSet option now declares `default <empty>`. Match run directories written with manifest format 7 must be resumed and reported by the harness that started them; commits from before this change need `--baseline-args '--rules <codes>'`.

- **usi:** Select the zero network with the NnModel option and verify its checksum in matches (**breaking**)

  `--nn-model` is no longer an engine startup argument; send `setoption name NnModel value <path>` before `isready`. In matches, write `--candidate-args '--search mcts' --candidate-option 'NnModel=<path>'`. Version 8 manifests require the `network_sha256` field.

- **usi:** Run perft and bench as USI commands and remove the dev subcommands (**breaking**)

  `minase dev perft` and `minase dev bench` are removed. Send `perft` or `bench` to an engine started with `--protocol usi`. bench_compare.py handles only commits from this one on.

- **usi:** Run nn-eval, nn-fixture and random-play as USI commands and remove the dev subcommands (**breaking**)

  `minase dev nn-eval`, `minase dev nn-fixture` and `minase dev random-play` are removed. Send `nn-eval`, `nn-fixture` or `random-play` to an engine started with `--protocol usi`.

- **search:** Search every rule code in MCTS without encoding deferred promotion (**breaking**)

  nn::encode no longer returns a Result, and NnError::PromotionDeferred, mcts::Error::PromotionDeferred and EvaluationError::Input are removed. MCTS now accepts rule sets with P1, P2 and P5 instead of reporting "MCTS cannot encode rules P1, P2 or P5".

- **selfplay:** Commit teacher games in fixed-size chunks and resume after interruption
- **datagen:** Exclude checks, screen openings, adjudicate decided games, and generate under lishogi
- **data:** Write lishogi validation games as no-search MNSD records (**breaking**)

  `minase::training::records::TeacherKind` gains the `NoSearch` variant, so exhaustive matches on it must handle the new kind.

- **selfplay:** Start zero self-play from the initial position and calibrate resignation like AobaZero
- **selfplay:** Generate zero self-play under the lishogi rule set
- **usi:** Run bench with PV-MCTS when launched with --search mcts
- **search:** Validate the PV-MCTS tree under the invariants feature
- **usi:** Print PV-MCTS root move statistics with VerboseMoveStats
- **usi:** Carry ranked PV lines in search events and declare MultiPV (**breaking**)

  SearchEvent::Progress loses depth, score, and pv, and SearchEvent::Finished loses pv; both gain lines: Vec<PvLine>.

- **search:** Read N ranked PV lines in alpha-beta search for MultiPV
- **search:** Report N ranked PV lines from PV-MCTS for MultiPV
- **eval:** Read the NNUE network from the EvalFile option (**breaking**)

  The alpha-beta engine requires the USI option EvalFile (or the CECP option EvalFile) before isready or new, and --search mcts requires the USI option NnCpPerLogit before isready.

- **eval:** Take the NNUE network of data commands from --eval-file (**breaking**)

  The library no longer exposes eval::weights(), and NetworkFile exposes the network and its checksum only through methods.

- **eval:** Add P and HalfKP_vm feature set specs and a shared first-layer accumulator
- **eval:** Add LayerStack and Simple networks in the tatara file format
- **eval:** Search with tatara-format LayerStack and Simple networks (**breaking**)

  EvalFile no longer accepts MNUE files; it reads tatara LayerStack (P) and Simple (HalfKP_vm) networks only.

- **trainer:** Export v0 as a LayerStack network and remove MNUE

### Bug fixes

- **search:** Address review findings on MCTS reuse, batch timing, and Gumbel
- **data:** Keep self-play running when the final Gumbel move is unvisited
- **search:** Adjudicate MCTS leaves with the referee before the repetition approximation
- **match:** Keep the sign of mate -0 in the harness score records
- **nn:** Keep the ONNX Runtime environment alive until process exit
- **selfplay:** Check chunk summary numbers and return thread spawn failures
- **trainer:** Print validation losses and stop reasons as plain values and keep game numbers in generator errors

### Performance

- **zero:** Try likely defenses first in the mate-in-three detector
- **eval:** Hold the NNUE accumulator in 16-bit integers
- **eval:** Fold the mirrored pairwise products before the dot products
- **search:** Precompute continuation history rows for quiet ordering
- **search:** Skip the qsearch SEE floor after a stricter threshold passed
- **movegen:** Share the attack state among check tests of a node
- **movegen:** Find capture targets from the first blockers of the rays
- **search:** Narrow attacker lookups and reuse attacker data in SEE
- **search:** Filter the game history before scanning it for repetitions
- **search:** Update the NNUE accumulator only when a node needs it
- **search:** Reuse per-piece values while scoring quiet moves
- **search:** Build the lesser-piece threats by value rank without allocation
- **search:** Generate quiet moves only after the killer stages
- **search:** Stop sorting and returning quiets once late move pruning holds
- **eval:** Expand the NNUE head input to i16 once per evaluation
- **eval:** Pad the second hidden layer to 32 inputs for inference
- **eval:** Use fixed-length arrays for the width-256 mirrored head
- **search:** Skip the second quiet SEE when a stricter threshold passed
- **search:** Store the capture history in 16 bits
- **search:** Share the transposition move legality within a node
- **search:** Compute capture information once per candidate
- **nn:** Receive GPU inference outputs in pinned memory through IoBinding
- **nn:** Send zero network inputs as uint8 and cast them in the graph (**breaking**)

  Networks exported with a float32 input are rejected; re-export them from their checkpoints with minase_zero export-onnx.

- **nn:** Return the zero policy output as FP16 (**breaking**)

  Networks exported with a float32 policy are rejected; re-export them from their checkpoints with minase_zero export-onnx.

- **nn:** Pack the zero policy output to the labels that can be legal (**breaking**)

  Networks without the policy_labels metadata are rejected; re-export them from their checkpoints with minase_zero export-onnx.

### Refactoring

- **search:** Move per-game search state behind a Searcher enum
- Share the random opening, repetition cutoff check, and TensorRT cache root
- **data:** Move the teacher statistics into minase data teacher-stats
- **search:** Move shared items to the module that owns them
- **search:** Use the softmax of the network module in MCTS
- **nn:** Move test-only code out of production types and functions (**breaking**)

  `minase::nn::UniformEvaluator` is now `minase::nn::test_util::UniformEvaluator` and requires the `test-util` feature.

- **nn:** Move the fixed position fixture into the engine crate
- **rules:** Rename the engine-default rule set to JCSA (**breaking**)

  The rule set name `engine-default` is no longer accepted; write `JCSA`. In minase-core, `Rules::ENGINE_DEFAULT` is now `Rules::JCSA`, and `Game::with_default_rules()` is removed; call `Game::new(Rules::JCSA)`. Match and SPSA runs whose manifest stores `engine-default` as the rule text cannot be resumed by this harness.

- **datagen:** Share the output lock and atomic saves with zero-selfplay

## v2.6.0 (2026-10-25)

### Features

- **match:** Add a fixed movetime limit to the match harness
- **search:** Search movetime-only limits to the deadline
- **search:** Play partial results in movetime-only searches

## v2.5.0 (2026-10-23)

### Features

- **eval:** Evaluate with an embedded MNUE v4 NNUE instead of the PST and FM
- **eval:** Expose the feature indexing and add the MNUE v5 encoder
- **bench:** Count accumulator refreshes and convert Rust float checkpoints to npz
- **eval:** Embed the trained P-type NNUE of width 128
- **trainer:** Port the NNUE removal, distribution and move diagnostics to Rust
- **trainer:** Add the PST learner as minase-trainer pst train
- **trainer:** Add FM quantization, MNPT v3 output, fm quarter and fm scale
- **trainer:** Add the FM learner as minase-trainer fm train
- **training:** Record the position origin in MNSD and drop provenance (**breaking**)

  `minase::training::provenance` and `minase::training::rescore` are removed, `Record::from_position` takes an `Origin`, and MNSD readers reject records whose byte 156 is not 0-3.

- **eval:** Keep a single MNPT version and drop version 4 match reports (**breaking**)

  `Pst::decode` rejects MNPT version 2 and `Pst::encode` always writes version 3.

- **training:** Add the game-chained MNSD v2 reader and writer
- **datagen:** Write self-play and lishogi teacher data as MNSD v2
- **search:** Drop root moves that lose by R1 repetition within two plies
- **search:** Add a path-dependent band for repetition outcomes
- **search:** Score R1 repetitions inside the tree by the attacking side
- **search:** Skip the moves that R2 and R3 forbid inside the tree (**breaking**)

  `Game::search_key_history` in minase-core is replaced by `Game::repetition_key_history`, whose values depend on the repetition rule.

- **search:** Return a signed draw value for R1 repetition draws
- **usi:** Add DrawValueBlack and DrawValueWhite options
- **eval:** Embed the cosine-annealed NNUE trained on the regenerated teacher data
- **eval:** Add phase-interpolated and hidden-layer NNUE output heads
- **eval:** Embed the NNUE trained without the piece-removal auxiliary loss
- **eval:** Embed the NNUE trained on search values without lookahead teachers
- **search:** Evaluate every node once with the correction applied
- **search:** Shape reverse futility pruning after Stockfish
- **search:** Halve the late move pruning limit when not improving
- **search:** Rebuild late move reductions from Stockfish's terms
- **search:** Gate zero-window TT cutoffs and IIR by node type
- **search:** Adjust pruning when the previous iteration seeks a mate
- **search:** Apply the search-pruning-forms SPSA values
- **spsa:** Resume a commit-based session after rebuilding the engine
- **search:** Prune quiet moves by futility per move after Stockfish
- **search:** Apply late move pruning at every depth and at PV nodes
- **search:** Prune losing captures and quiet checks by SEE at any depth
- **search:** Add Stockfish's futility pruning for captures
- **search:** Prune quiet moves that lose material by SEE
- **search:** Razor all nodes with a depth-proportional margin after Stockfish
- **search:** Shape null move pruning after Stockfish and verify it at depth 16
- **search:** Return Stockfish's weighted mean from reverse futility pruning
- **search:** Reduce checks less and other moves more when seeking a mate
- **search:** Apply the shallow-pruning-extensions SPSA values
- **search:** Update histories with Stockfish bonus and malus forms
- **search:** Add continuation, pawn and low ply histories
- **search:** Update histories at alpha raises, TT cutoffs and fail lows
- **search:** Order quiet moves by the full Stockfish history sum
- **search:** Use histories in LMR and quiet move pruning
- **search:** Extend LMR to all later moves and the root
- **search:** Score quiet checks by direct check squares
- **search:** Apply the history forms SPSA values
- **search:** Update the material correction table in Stockfish form
- **search:** Add pawn, minor, and non-pawn correction tables
- **search:** Add continuation correction history
- **search:** Carry correction tables through a game and share them
- **search:** Reduce LMR less where the correction is large
- **search:** Apply the correction history tables SPSA values
- **search:** Add the correction to the quiescence stand-pat
- **search:** Prune qsearch captures by an SEE threshold and floor
- **search:** Drop the qsearch entry delta pruning and raise by estimates
- **search:** Count qsearch move limit by candidate order
- **search:** Exempt recaptures, promotions, and checks in qsearch
- **search:** Probe the table before the qsearch stand-pat
- **search:** Blend qsearch fail-high returns toward beta
- **search:** Apply the qsearch forms SPSA values
- **search:** Center aspiration windows on the previous best move average
- **search:** Widen the initial aspiration window with the score magnitude
- **search:** Move both aspiration edges from the failed score
- **search:** Reduce aspiration re-searches after fail highs
- **search:** Apply the aspiration window forms SPSA
- **search:** Tune the stable best move iteration count
- **search:** Require the opponent's remaining time for clocks without byoyomi (**breaking**)

  A USI `go` or a CECP search with a clock that has no byoyomi and no `movetime` is now rejected when the opponent's remaining time is missing. `ClockLimits::new` takes the opponent's remaining time as a new argument, and `SearchError` has the new variant `MissingOpponentClock`.

- **search:** Scale the soft limit by falling eval
- **search:** Scale the soft limit by best move stability
- **search:** Scale the soft limit by best move instability
- **search:** Scale the soft limit by best move effort
- **search:** Shrink the soft limit when behind on the clock
- **search:** Cap the scaled soft limit at 500 ms with one root move
- **search:** Stop increasing the depth after half of the scaled time
- **search:** Stop timed searches early on short mates
- **search:** Add 25% to the soft limit after pondering
- **search:** Apply the time instability scaling SPSA
- **search:** Restrict instability time scaling to clocks without byoyomi

### Bug fixes

- **match:** Judge GSPRT through one stats function and prune harness tests
- **search:** Reread the clock at the iteration boundary

### Performance

- **search:** Reuse the static eval stored in the transposition table
- Read saved JSON records in one buffer

### Refactoring

- **eval:** Generalize the NNUE over feature sets and output heads with MNUE v5
- Remove the Python trainer, the temporary replay paths and the dev probes
- Remove an unread CECP clock field and a duplicated seed mixer
- **training:** Drop MNSD v1 and load trainer files in parallel
- **search:** Drop the test-only probes from the production sources
- **search:** Read elapsed search time through a clock trait
- **search:** Pass the cut-node prediction down the search tree
- **search:** Record the PV flag in transposition table entries
- **search:** Compute LMR reductions in hundredths and tune the cap
- **search:** Let tests pass their own coefficients to the formulas
- **search:** Give each shallow pruning method its own node condition
- **search:** Record path moves, move counts and pawn keys for histories
- **search:** Keep the correction table in the history tables
- **search:** Pass a signed threshold to see_prunes
- **search:** Keep correction keys and path records in quiescence
- **search:** Add a static eval field and eval-only state to tt entries
- **search:** Floor the aspiration delta at one and always widen it
- **search:** Record per-root-move effort and score averages

## v2.4.0 (2026-10-12)

### Features

- **search:** Penalize searched captures when a quiet move cuts off
- **search:** Try killer moves before a losing first capture in shallow zero-window nodes
- **search:** Order quiescence capture groups by capture history
- **search:** Carry the capture history across root searches
- **search:** Break quiet move history ties by the PST delta
- **search:** Order root moves by the subtree sizes of the previous iteration
- **search:** Add a history malus with separate bonus and malus scales

## v2.3.0 (2026-10-08)

### Features

- **eval:** Embed the jointly trained PST and FM weights (candidate J75)
- **eval:** Add the FmScale tuning parameter for the FM correction
- **eval:** Embed the J75 weights with the FM correction scaled by 611/1024

## v2.2.0 (2026-10-08)

### Features

- **eval:** Port the factorization-machine correction to the current PST layout
- **eval:** Embed the quarter FM correction trained with the lookahead teacher (candidate Fa)
- **search:** Search to the byoyomi deadline with a ByoyomiMargin option
- **search:** Adopt interrupted-iteration results in byoyomi clocks

## v2.1.0 (2026-10-06)

### Features

- **cli:** Run the auxiliary tools as subcommands of minase
- **eval:** Adopt the PST retrained for 10 more epochs from G23 (Pc)
- **match:** Resume runs from the recorded conditions
- **spsa:** Resume sessions from the recorded conditions
- **eval:** Adopt the PST retrained for 200 epochs from Pc (candidate L)
- **match:** Let gsprt take the hypothesis Elos for choosing between candidates

## v2.0.1 (2026-10-04)

### Bug Fixes

- Build `cargo install minase` with LTO and one codegen unit

  The 2.0.0 package left out the workspace release profile, so binaries installed from crates.io searched about 14% fewer nodes per second.

## v2.0.0 (2026-10-04)

### Refactoring

- Split the library into the minase-core crate (**breaking**)

  The rules library is now the separate crate `minase-core`. Library types moved from `minase::` to `minase_core::` (for example, `minase::Position` is now `minase_core::Position`), and `minase` no longer re-exports them.

## v1.4.0 (2026-10-04)

### Features

- **search:** Revive capture history, qsearch move limit and history carry (**breaking**)

  Carrying butterfly history between searches changes the search handle API of the library.

- **search:** Revive reverse futility pruning, razoring and the null move eval term
- **search:** Revive the improving flag and a redefined late move pruning
- **search:** Set the revival coefficients to their session start values
- **search:** Re-derive the revival ranges and start values on the G23 PST
- **search:** Apply the search-revival-t SPSA values

### Refactoring

- **train:** Split the training tools into a package by function

## v1.3.0 (2026-10-03)

### Features

- Add d, eval, and tt USI commands and rule-aware perft (**breaking**)

  `perft` now requires `--rules` (for example `--rules engine-default`), and unknown USI commands are no longer silently ignored.

- **usi:** Record protocol I/O with --io-log
- Add the invariants feature for full consistency checks
- **search:** Add the search-stats feature for search statistics
- **usi:** Show the d board in kanji like Stockfish and YaneuraOu
- **eval:** Adopt the PST retrained on generations 2 and 3 (G23)

### Bug fixes

- **search:** Stop repetition detection at the latest null move

### Refactoring

- **harness:** Split the harness module by purpose
- **datagen:** Move code shared by selfplay_gen and lishogi_import into the library
- **selfplay:** Split selfplay_gen and lishogi_import by purpose
- **match:** Split match_runner and match_report by purpose
- **spsa:** Move spsa_runner into its own directory
- **random_play:** Split random_play by purpose
- **core:** Group square, direction, and bitboard under board (**breaking**)

  The items of `minase::core::square`, `minase::core::direction`, and `minase::core::bitboard` are now available only as `minase::core::board::*`.

- **core:** Move promotion and lion capture rules out of rules (**breaking**)

  `minase::core::rules::PromotionChoice` and `minase::core::rules::in_promotion_zone` are now `minase::core::promotion::PromotionChoice` and `minase::core::promotion::in_promotion_zone`.

- **movegen:** Split the move generator by purpose
- **core:** Split the position module by purpose
- **core:** Nest adjudication and repetition under game
- **core:** Split the piece module by type

## v1.2.0 (2026-09-26)

### Features

- **search:** Apply SPSA stage9-20260925-c5 values from 9bc6898
- **search:** Apply SPSA stage9-20260923 values to the search parameters
- **eval:** Retrain the learned PST on the lookahead teacher
- **usi:** Add resignation through the ResignValue option
- **match:** Disable engine resignation in the match harness
- **spsa:** Add spsa_runner with resume and `spsa_runner apply`
- **selfplay:** Add teacher rescoring and provenance files to selfplay_gen, and add lishogi_import

### Bug fixes

- **search:** Count the royal-capturing move in mate distance
- **usi:** Report mate distance in shogi convention

### Performance

- **search:** Evaluate the static score at most once per main-search node

### Refactoring

- **search:** Split the search module by purpose
- **eval:** Split the learned PST into submodules
- **harness:** Move the match execution core into the library harness module
- **training:** Move training data formats out of eval (**breaking**)

  `minase::eval::training_data`, `minase::eval::rescore`, and `minase::eval::provenance` are now `minase::training::records`, `minase::training::rescore`, and `minase::training::provenance`.

## v1.1.0 (2026-09-21)

- Support USI ponder
- Add some forward pruning methods

## v1.0.0 (2026-09-20)

- Initial release
