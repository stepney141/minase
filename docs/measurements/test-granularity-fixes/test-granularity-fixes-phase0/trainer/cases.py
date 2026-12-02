"""Pinned replacements, baseline witnesses, and phase 4 owners."""
DATA = []
T = 'crates/minase-trainer/'
S = T + 'src/'
I = T + 'tests/'
SIMPLE = S + 'nnue/simple/'
LAYER = S + 'nnue/layerstack/'
TRAIN = S + 'nnue/train/'
CHECK = S + 'nn/checkpoint.rs'
VALUE = '実学習、モデル、子プロセス'
SMALL_NNUE = '幅16のSimple、GPU、子プロセス'
FILES = '準備のための実学習、GPU、子プロセス'


def tests(target, names, prefix=''):
    return {target: [prefix + name for name in names.split()]}


def union(*groups):
    result = {}
    for group in groups:
        for target, names in group.items():
            result[target] = sorted(set(result.get(target, ())) | set(names))
    return result


def entry(id, file, function, description, witnesses, owner, excluded, *changes, direct=False):
    DATA.append(dict(id=id, file=file, function=function, description=description,
                     tests=witnesses, future=owner, excluded=excluded, changes=changes, direct=direct))


spill = tests('spill', 'epochs_preserve_records_across_bucket_and_batch_boundaries')
spill_order = union(spill, tests('lib', 'epoch_records_match_reference_permutation_across_bucket_and_batch_boundaries', 'data::spill::tests::'))
assign = union(spill_order, tests('spill', 'bucket_assigner_draws_each_bucket_uniformly'))
entry('GC01-A1', S+'data/spill.rs', 'SpillStore::create', 'storeで上限4096を拒否する。', spill,
      (I+'spill.rs', 'spill_store_checks_bucket_count_without_starting_epoch'), 'bucketファイル、epoch、ネット',
      ('!(2..=4096).contains(&buckets)', '!(2..4096).contains(&buckets)'))
entry('GC01-A2', S+'data/spill.rs', 'EpochReader::next_chunk', '空bucketで次へ進まず、epochを途中で終える。', spill_order,
      (I+'spill.rs', 'epochs_preserve_records_across_bucket_and_batch_boundaries'), '4096個のbucketファイル、ネット',
      ('if count == 0 {\n                    continue;', 'if count == 0 {\n                    break;'))
entry('GC01-A3', S+'data/spill.rs', 'EpochReader::next_chunk', '末尾の満たないバッチを捨てる。', spill_order,
      (I+'spill.rs', 'epochs_preserve_records_across_bucket_and_batch_boundaries'), '4096個のbucketファイル、ネット',
      ('Ok((!result.is_empty()).then_some(result))', 'Ok((result.len() == n).then_some(result))'))
entry('GC01-B1', S+'data/shuffle.rs', 'BucketAssigner::next', '割り当てたbucket番号をu8に切り詰める。', assign,
      (I+'spill.rs', 'bucket_assigner_preserves_high_bucket_numbers'), 'bucketファイル、epoch、教師データ',
      ('bounded(&mut self.state, u64::from(self.buckets)) as u32', 'u32::from(bounded(&mut self.state, u64::from(self.buckets)) as u8)'))
entry('GC01-B2', TRAIN+'args.rs', 'Args::validate', '引数側で上限4096を拒否する。', spill,
      (TRAIN+'args/tests.rs', 'bucket_arguments_check_memory_and_spill_boundaries'), 'bucketファイル、epoch、教師データ',
      ('!(1..=4096).contains(&self.buckets)', '!(1..4096).contains(&self.buckets)'))
entry('GC01-B3', S+'data/spill.rs', 'SpillStore::create', 'storeが上限直後の4097も受理する。', spill,
      (I+'spill.rs', 'spill_store_checks_bucket_count_without_starting_epoch'), 'bucketファイル、epoch、ネット',
      ('!(2..=4096).contains(&buckets)', '!(2..=4097).contains(&buckets)'))
entry('GC01-B4', S+'data/spill.rs', 'SpillStore::create', 'storeがメモリ専用のbucket数1も受理する。', spill,
      (I+'spill.rs', 'spill_store_checks_bucket_count_without_starting_epoch'), 'bucketファイル、epoch、ネット',
      ('!(2..=4096).contains(&buckets)', '!(1..=4096).contains(&buckets)'))


def simple(names):
    return tests('lib', names, 'nnue::simple::tests::')


def layer(names):
    return tests('lib', names, 'nnue::layerstack::tests::')


simple_cp = simple('checkpoint_preserves_next_update_bits_and_checks_settings_and_arrays')
layer_cp = layer('checkpoint_rejects_missing_extra_wrong_shape_type_and_inconsistent_settings checkpoint_resume_preserves_next_update_bits')
formats = union(simple_cp, layer_cp)
entry('GC02-A1', SIMPLE+'checkpoint.rs', 'Checkpoint::check_settings', '設定の比較でseedだけを無視する。', simple_cp,
      (SIMPLE+'tests.rs', 'checkpoint_settings_reject_each_trajectory_change'), VALUE,
      ('if self.settings != *current {', 'let mut saved = self.settings.clone();\n        saved.seed = current.seed;\n        if saved != *current {'))
entry('GC02-A2', CHECK, 'Reader::finish', '余分な配列を拒否しない。', formats,
      (S+'nn/checkpoint/tests.rs', 'array_schema_rejects_missing_extra_type_and_shape'), '幅16のモデル、学習、子プロセス',
      ('if !self.0.is_empty() {\n            return Err(Error::Format("unexpected checkpoint array"));\n        }', 'let _ = self;'))
entry('GC02-A3', CHECK, 'Reader::take', '要素数が同じ配列のshape違いを見過ごす。', formats,
      (S+'nn/checkpoint/tests.rs', 'array_schema_rejects_missing_extra_type_and_shape'), '幅16のモデル、学習、子プロセス',
      ('array.dtype != dtype || array.shape != shape', 'array.dtype != dtype || array.shape.iter().product::<usize>() != shape.iter().product::<usize>()'))
entry('GC02-A4', CHECK, 'Reader::take', '要素のバイト幅が同じならdtype違いを見過ごす。', formats,
      (S+'nn/checkpoint/tests.rs', 'array_schema_rejects_missing_extra_type_and_shape'), '幅16のモデル、学習、子プロセス',
      ('array.dtype != dtype || array.shape != shape', 'array.dtype.as_bytes().last() != dtype.as_bytes().last() || array.shape != shape'))
entry('GC02-B1', SIMPLE+'checkpoint.rs', 'Checkpoint::read_from', '復元時に1次モーメントの代わりに2次を読む。', simple_cp,
      (SIMPLE+'tests.rs', 'checkpoint_round_trip_preserves_next_update_bits'), SMALL_NNUE,
      ('let m = read("m")?;\n        let v = read("v")?;', 'let v = read("m")?;\n        let m = read("v")?;'))
entry('GC02-B2', LAYER+'checkpoint.rs', 'Checkpoint::read_from', 'LayerStackで保存名 `psqt` の代わりに `psqt_weights` を要求する。', layer_cp,
      (LAYER+'tests.rs', 'checkpoint_reads_own_keys_and_rejects_bad_dimensions'), 'CPU/GPU学習、幅16のSimple',
      ('&r.values::<f32>(&format!("{prefix}.{}", p.name()), p.dimensions())?', '&r.values::<f32>(&format!("{prefix}.{}", if p == Parameter::Psqt { "psqt_weights" } else { p.name() }), p.dimensions())?'))
entry('GC02-B3', LAYER+'checkpoint.rs', 'Checkpoint::read_from', 'LayerStackヘッダの幅検査を読み捨てに変える。', layer_cp,
      (LAYER+'tests.rs', 'checkpoint_rejects_wrong_architecture_features_width_and_scale'), 'ネットと全重みを持つヘッダ検査、幅16のSimple',
      ('|| r.scalar::<u64>("width")? != H as u64', '|| { let _ = r.scalar::<u64>("width")?; false }'))
entry('GC02-B4', CHECK, 'Reader::take', '必須配列の欠落を、余分な配列と同じ原因にする。', formats,
      (S+'nn/checkpoint/tests.rs', 'array_schema_rejects_missing_extra_type_and_shape'), '幅16のモデル、学習、子プロセス',
      ('.ok_or(Error::Format("missing checkpoint array"))?;', '.ok_or(Error::Format("unexpected checkpoint array"))?;'))

adam = simple('adam_two_steps_groups_and_clipping adam_rejects_unrepresentable_rates_and_step_overflow_without_updates')
entry('GC03-A1', SIMPLE+'optimizer.rs', 'Coefficients::new', 'f32への丸めで学習率が0になる入力を受理する。', adam,
      (SIMPLE+'optimizer/tests.rs', 'adam_coefficients_reject_unrepresentable_effective_rates'), VALUE,
      ('lr as f32 <= 0.0', '(lr as f32) < 0.0'))
entry('GC03-A2', SIMPLE+'optimizer.rs', 'Coefficients::update', '2次モーメントの補正に1次用の係数を使う。', adam,
      (SIMPLE+'optimizer/tests.rs', 'adam_scalar_updates_both_moments_and_bias_correction'), VALUE,
      ('(*v / self.correction2).sqrt()', '(*v / self.correction1).sqrt()'))
entry('GC03-A3', SIMPLE+'optimizer.rs', 'AdamW::update', '仮想行に後段の係数を適用する。', adam,
      (SIMPLE+'tests.rs', 'adam_update_assigns_groups_and_clamps_required_arrays'), SMALL_NNUE,
      ('if matches!(p, Parameter::FtWeights | Parameter::FtVirtual)', 'if matches!(p, Parameter::FtWeights)'))
entry('GC03-A4', SIMPLE+'optimizer.rs', 'AdamW::update', '更新後の配列のクリップを省く。', adam,
      (SIMPLE+'tests.rs', 'adam_update_assigns_groups_and_clamps_required_arrays'), SMALL_NNUE,
      ('if let Some(limit) = p.limit() {\n                        value = value.clamp(-limit, limit);\n                    }\n                    if commit', 'if commit'))
entry('GC03-A5', SIMPLE+'optimizer.rs', 'AdamW::update', '最大stepの次を0へ折り返して処理する。', adam,
      (SIMPLE+'tests.rs', 'adam_update_preserves_state_on_step_overflow'), SMALL_NNUE,
      ('.checked_add(1)\n            .ok_or(Error::Invalid("AdamW step overflow"))?', '.wrapping_add(1)'),
      ('let ft = Coefficients::new(step, self.config.ft, multiplier)?;', 'let ft = Coefficients::new(step.max(1), self.config.ft, multiplier)?;'),
      ('let head = Coefficients::new(step, self.config.head, multiplier)?;', 'let head = Coefficients::new(step.max(1), self.config.head, multiplier)?;'))
entry('GC03-B1', SIMPLE+'optimizer.rs', 'AdamW::update', '全要素の事前試算を省き、先頭を変更した後でも後半の異常を返す。', adam,
      (SIMPLE+'tests.rs', 'adam_update_preserves_weights_moments_and_step_on_late_overflow'), SMALL_NNUE,
      ('for commit in [false, true]', 'for commit in [true]'))

marks = simple('checkpoint_marks_round_trip_recover_legacy_and_reject_invalid_members')
entry('GC04-A1', SIMPLE+'optimizer.rs', 'ft_row_requires_update', '符号付きゼロのモーメントを正の0と同じ扱いにする。', marks,
      (SIMPLE+'optimizer/tests.rs', 'real_rows_require_marks_for_signed_zero_moments_and_outliers'), '繰り返すNPZ書き出し、幅16のモデル',
      ('m.to_bits() | v.to_bits() != 0', '*m != 0.0 || *v != 0.0'))
entry('GC04-A2', SIMPLE+'optimizer.rs', 'ft_row_requires_update', 'クリップと同値の行にも印を要求する。', marks,
      (SIMPLE+'optimizer/tests.rs', 'real_rows_require_marks_for_signed_zero_moments_and_outliers'), '繰り返すNPZ書き出し、幅16のモデル',
      ('w.abs() > limit', 'w.abs() >= limit'))
entry('GC04-A3', CHECK, 'Reader::mask', '真偽の符号2をtrueとして受理する。', marks,
      (S+'nn/checkpoint/tests.rs', 'mask_rejects_non_boolean_bytes_and_wrong_shape'), '学習、幅16のモデル',
      ('_ => Err(Error::Format("checkpoint mask must be bool")),', '_ => Ok(true),'))
entry('GC04-B1', SIMPLE+'checkpoint.rs', 'Checkpoint::read_from', '印が存在しても型または形が壊れていれば旧版扱いにする。', marks,
      (SIMPLE+'tests.rs', 'checkpoint_restores_missing_marks_but_rejects_malformed_marks'), '幅16のモデル、全行分のNPZ再符号化の表',
      ('Err(error) => return Err(error.into()),', 'Err(_) => None,'))
entry('GC04-B2', SIMPLE+'checkpoint.rs', 'Checkpoint::read_from', '印つきの形式でも重みから印を再推定して、更新履歴だけを示す行を失う。', marks,
      (SIMPLE+'tests.rs', 'checkpoint_round_trips_marks_including_history_only_rows'), '幅16のモデル、学習',
      ('                marks\n            }\n            None => initial_marks', '                initial_marks(&checkpoint.parameters, Some(&checkpoint.optimizer))\n            }\n            None => initial_marks'))

simple_run = simple('cpu_loop_records_three_files_exports_and_resumes_with_larger_budget')
layer_run = tests('train_cli', 'cpu_records_initial_validation_planned_updates_and_tatara_export')
training_diagnostics = union(simple_run, layer_run)
entry('GC05-A1', TRAIN+'mod.rs', 'Session::finish', '学習の成果物から駒除去の診断を落とす。', training_diagnostics,
      (I+'train_cli.rs', 'training_report_matches_selected_network_and_samples'), '多数の対局、幅16のSimple、診断の子プロセス',
      ('summary.removal_sign = Some(crate::diagnostics::measure_removal_sign(&path, &samples)?);', 'summary.removal_sign = None;'))
entry('GC05-B4', TRAIN+'mod.rs', 'Session::advance', '訓練済みの行に対応するlatest.npzを途中では確定せず、完了時だけ保存する。', training_diagnostics,
      (TRAIN+'tests.rs', 'completed_superbatch_is_recoverable_before_finish'), '多数の対局、幅16のSimple、診断の子プロセス',
      ('append_superbatch(&self.log_path(), &record)?;\n            self.save_latest()', 'append_superbatch(&self.log_path(), &record)'))
entry('GC05-B1', TRAIN+'mod.rs', 'Session::finish', '駒除去の診断に選んだ検証標本の先頭1個しか渡さない。', training_diagnostics,
      (I+'train_cli.rs', 'training_report_matches_selected_network_and_samples'), '多数の対局、幅16のSimple、診断の子プロセス',
      ('measure_removal_sign(&path, &samples)?', 'measure_removal_sign(&path, &samples[..samples.len().min(1)])?'))
entry('GC05-B2', TRAIN+'mod.rs', 'Session::finish', '診断だけは出力先の整数ネットに代えて学習チェックポイントを読む。', training_diagnostics,
      (I+'train_cli.rs', 'training_report_matches_selected_network_and_samples'), '多数の対局、幅16のSimple、診断の子プロセス',
      ('measure_removal_sign(&path, &samples)?', 'measure_removal_sign(&self.args.output_dir.join("latest.npz"), &samples)?'))
entry('GC05-B3', TRAIN+'mod.rs', 'Session::finish', '最良が別epochなら、診断だけは最新の有効な整数ネットを使う。',
      union(training_diagnostics, tests('train_cli', 'validation_exports_best_weights_even_when_training_moves_farther')),
      (I+'train_cli.rs', 'training_report_matches_selected_network_and_samples'), '多数の対局、幅16のSimple、診断の子プロセス',
      ('            summary.removal_sign = Some(crate::diagnostics::measure_removal_sign(&path, &samples)?);',
       '''            let diagnostic_net = if checkpoint.is_some() {
                let latest = self.args.output_dir.join("latest-diagnostic.bin");
                self.backend.export(&latest, &samples, None)?;
                latest
            } else {
                path.clone()
            };
            summary.removal_sign = Some(crate::diagnostics::measure_removal_sign(&diagnostic_net, &samples)?);'''))
entry('GC05-A3', S+'diagnostics/nnue_removal.rs', 'integer_removals', 'モデルの除去差分だけを除去前から除去後を引いた符号で報告する。',
      training_diagnostics, (S+'diagnostics/nnue_removal/tests.rs', 'integer_removals_compare_deltas_in_the_original_perspective'),
      '実学習、幅16のSimple、診断の子プロセス',
      ('delta: net.evaluate(&after, perspective)? - integer_before,', 'delta: integer_before - net.evaluate(&after, perspective)?,'))
entry('GC05-A4', S+'diagnostics/nnue_removal.rs', 'integer_removals', '最後の王駒を除く候補を集計から除くが、終局除外数には入れない。',
      union(training_diagnostics, tests('diagnostics', 'simple_removal_includes_prince_and_records_last_royal_removal')),
      (S+'diagnostics/nnue_removal/tests.rs', 'integer_removals_count_terminal_prince_removal_without_evaluating'),
      '実学習、幅16のSimple、診断の子プロセス',
      ('terminal_removal_count += 1;\n                continue;', 'continue;'))

moves = union(tests('diagnostics', 'simple_moves_record_capture_of_last_king_without_static_evaluation'),
              tests('lib', 'terminal_moves_never_reach_the_static_evaluator', 'diagnostics::nnue_moves::tests::'))
removal = tests('diagnostics', 'simple_removal_includes_prince_and_records_last_royal_removal removal_rejects_scale_mismatch_and_empty_removals_without_report')
entry('GC06-A1', S+'diagnostics/nnue_moves.rs', 'move_rows', '終局手を数えるが除外せず、静的評価へ進める。', moves,
      (I+'diagnostics.rs', 'simple_moves_record_capture_of_last_king_without_static_evaluation'), '浮動小数checkpoint、幅16のネット',
      ('terminal_count += 1;\n            continue;', 'terminal_count += 1;'))
entry('GC06-A2', S+'diagnostics/nnue_removal.rs', 'integer_removals', 'HalfKP_vmでも太子の除去を調べない。', removal,
      (I+'diagnostics.rs', 'simple_removal_includes_prince_and_records_last_royal_removal'), SMALL_NNUE,
      ('state == 11 || (net.feature_set() == FeatureSet::A && state == 21)', 'state == 11 || state == 21'))
entry('GC06-B1', S+'diagnostics/nnue_moves.rs', 'run', '整数ネットの隣にある未使用の `best.npz` を必須にする。', moves,
      (I+'diagnostics.rs', 'simple_moves_record_capture_of_last_king_without_static_evaluation'), '浮動小数checkpoint、幅16のネット',
      ('let net = IntegerNetwork::read(&args.net)?;', 'let _ = std::fs::File::open(args.net.with_file_name("best.npz"))?;\n    let net = IntegerNetwork::read(&args.net)?;'))

bench = simple('cpu_bench_restores_checkpoint_and_reports_measured_skip_fractions')
entry('GC07-A1', SIMPLE+'bench.rs', 'run', '教師の尺度の比較を丸め済み出力除数だけにする。', bench,
      (SIMPLE+'tests.rs', 'bench_settings_reject_different_teacher_scales_for_same_divisor'), VALUE,
      ('if checkpoint.settings.scale != scale {', 'if checkpoint.settings.scale.divisor() != scale.divisor() {'))
entry('GC07-A2', SIMPLE+'bench.rs', 'SkipEstimate::sample', '勾配clearの率に前回でなく現在の使用行を使う。', bench,
      (SIMPLE+'bench/tests.rs', 'skip_fractions_distinguish_previous_present_and_cumulative_marks'), 'チェックポイント、実更新、GPU',
      ('        self.clear\n            .record((rows - self.previous_present) as f64 / rows as f64, first);\n        self.mark_batch(batch);', '        self.mark_batch(batch);\n        self.clear\n            .record((rows - self.previous_present) as f64 / rows as f64, first);'))
entry('GC07-B1', SIMPLE+'bench.rs', 'run', '幅照合の要求側にも保存幅を渡し、不一致を見逃す。', bench,
      (SIMPLE+'tests.rs', 'cpu_bench_rejects_checkpoint_for_another_width'), '幅16のモデル、実更新、GPU',
      ('if checkpoint.settings.width != width {', 'let requested_width = checkpoint.settings.width;\n        if checkpoint.settings.width != requested_width {'))
entry('GC07-B2', SIMPLE+'bench.rs', 'run', '保存済みモーメントを捨て、新しい最適化器で更新を始める。', bench,
      (SIMPLE+'tests.rs', 'cpu_bench_first_update_uses_restored_moments'), '幅16のモデル、GPU、子プロセス',
      ('(checkpoint.parameters, checkpoint.optimizer, Some(estimate))', '(checkpoint.parameters, AdamW::new(checkpoint.optimizer.config, width)?, Some(estimate))'))

pst_stop = tests('pst_train', 'epoch_zero_is_not_a_candidate_and_equal_losses_stop_at_patience')
fm_stop = tests('fm_train', 'equal_losses_keep_epoch_one_and_stop_at_patience_with_zero_output_exclusion')
nnue_stop = tests('train_cli', 'validation_plateau_keeps_first_trained_checkpoint_across_resume')
stop = union(pst_stop, fm_stop, tests('nn', 'epoch_zero_ties_strict_improvements_and_patience_boundaries'))
entry('GC08-A1', S+'nn/stopping.rs', 'update_best', '未学習のepoch 0を最良候補に入れる。', stop,
      (I+'nn.rs', 'epoch_zero_ties_strict_improvements_and_patience_boundaries'), VALUE,
      ('    if epoch == 0 {\n        return Ok(false);\n    }\n', ''))
entry('GC08-A2', S+'nn/stopping.rs', 'patience_reached', 'patienceと等しいときに終了せず、次のepochまで進める。', stop,
      (I+'nn.rs', 'epoch_zero_ties_strict_improvements_and_patience_boundaries'), VALUE,
      ('elapsed >= patience', 'elapsed > patience'))
entry('GC08-A3', TRAIN+'record.rs', 'ValidationHistory::record', 'NNUEで同率なら後の重みに最良を更新する。', nnue_stop,
      (TRAIN+'record/tests.rs', 'validation_history_excludes_initial_and_keeps_first_tie'), VALUE,
      ('|(_, best)| loss < best', '|(_, best)| loss <= best'))
entry('GC08-A4', TRAIN+'mod.rs', 'Session::stopping_condition', 'NNUEのpatience到達を1回遅らせる。', nnue_stop,
      (TRAIN+'tests.rs', 'validation_patience_stops_at_the_configured_count'), VALUE,
      ('self.validation.unimproved >= p.get()', 'self.validation.unimproved > p.get()'))
for index, (model, witnesses) in enumerate([('pst', pst_stop), ('fm', fm_stop)], 1):
    entry(f'GC08-B{index}', S+f'{model}/train.rs', 'epoch_stop_reason',
          '同じepochでpatienceと予算に達した場合に予算を優先する。', witnesses,
          (S+f'{model}/train/tests.rs', 'patience_takes_precedence_over_epoch_budget'), VALUE,
          ('if patience_reached(progress.best, progress.epoch, patience) {',
           'if progress.epoch < epochs && patience_reached(progress.best, progress.epoch, patience) {'))
entry('GC08-B3', TRAIN+'mod.rs', 'Session::finish', '最良が最新でなくても、保存済み最良の代わりに現在の重みを書き出す。',
      union(nnue_stop, tests('train_cli', 'validation_exports_best_weights_even_when_training_moves_farther')),
      (I+'train_cli.rs', 'validation_exports_best_weights_even_when_training_moves_farther'), '多数の対局、GPU、幅16のSimple',
      ('let checkpoint = (selected.0 != completed).then_some((best.as_path(), selected.0));', 'let _ = best;\n            let checkpoint = None;'))
entry('GC08-B4', TRAIN+'record.rs', 'reconcile_log', '再開時の復元で初期損失だけを読み、学習済みの損失を反映しない。', nnue_stop,
      (TRAIN+'record/tests.rs', 'resume_reconciles_validation_history_at_committed_checkpoint'), FILES,
      ('if let Some(loss) = record.validation_loss {\n            history.record', 'if let Some(loss) = record.validation_loss.filter(|_| expected == 0) {\n            history.record'))
entry('GC08-B5', S+'fm/train.rs', 'Session::finish', '量子化に成功すれば、補正0でも採用候補として報告する。', fm_stop,
      (I+'fm_train.rs', 'zero_correction_is_exported_but_excluded'), '多epochの学習、GPU',
      ('let passed = report.quantization.passed;\n        summary.status = if passed {\n            report.status', 'let passed = report.quantization.passed;\n        summary.status = if passed {\n            "candidate"'))

fm_zero = tests('fm_train', 'five_zero_embedding_gradients_fail_and_preserve_their_record')
fm_norm = union(fm_zero, tests('fm_train', 'continuous_and_resumed_training_match_weights_moments_losses_and_exports'))
joint_zero = tests('joint_train', 'five_zero_coefficient_gradients_fail_with_norms_preserved')
for index, (model, witnesses, group) in enumerate([('fm', fm_zero, 'embedding'), ('joint', joint_zero, 'coefficient')], 1):
    entry(f'GC09-A{index}', S+f'{model}/train.rs', 'Session::train_epoch',
          'ゼロ勾配を5件目ではなく4件目で拒否する。', witnesses,
          (S+f'{model}/train/tests.rs', f'first_five_{group}_gradients_distinguish_zero_and_nonzero'), VALUE,
          ('self.checkpoint.gradients.len() == 5', 'self.checkpoint.gradients.len() == 4'))
entry('GC09-B1', S+'fm/train.rs', 'Session::train_epoch', 'FMで埋め込みの代わりに係数aを判定する。', fm_zero,
      (S+'fm/train/tests.rs', 'first_five_embedding_gradients_distinguish_zero_and_nonzero'), VALUE,
      ('.iter().all(|g| g.embedding == 0.0)', '.iter().all(|g| g.a == 0.0)'))
entry('GC09-B2', S+'joint/train.rs', 'Session::train_epoch', '同時学習で係数aの代わりに埋め込みを判定する。', joint_zero,
      (S+'joint/train/tests.rs', 'first_five_coefficient_gradients_distinguish_zero_and_nonzero'), VALUE,
      ('GradientGroup::Coefficient => g.a == 0.0,', 'GradientGroup::Coefficient => g.embedding == 0.0,'))
entry('GC09-B3', S+'fm/train.rs', 'Session::train_epoch', '5件がすべてゼロではなく、どれか1件がゼロなら拒否する。', fm_norm,
      (S+'fm/train/tests.rs', 'first_five_embedding_gradients_distinguish_zero_and_nonzero'), VALUE,
      ('.iter().all(|g| g.embedding == 0.0)', '.iter().any(|g| g.embedding == 0.0)'))
entry('GC09-B4', S+'joint/train.rs', 'train', '異常で拒否するときでも書き出し先を先に作ってしまう。', joint_zero,
      (I+'joint_train.rs', 'five_zero_coefficient_gradients_fail_with_norms_and_no_export'), '多数epochの学習、GPU、子プロセス',
      ('match session.advance() {\n            Ok(true) => {}\n            Ok(false) => break,\n            Err(error) => {\n                write_json(',
       'match session.advance() {\n            Ok(true) => {}\n            Ok(false) => break,\n            Err(error) => {\n                std::fs::File::create(session.args.output_dir.join("pst.bin"))?;\n                write_json('))
entry('GC09-B5', S+'fm/train.rs', 'train', '失敗のsummaryを保存するときに観測したノルムを空にする。', fm_zero,
      (I+'fm_train.rs', 'five_zero_embedding_gradients_fail_and_preserve_their_record'), '多数epochの学習、GPU、子プロセス',
      ('"gradients":session.checkpoint.gradients', '"gradients":[]'))
entry('GC09-B6', S+'joint/compute.rs', 'GradientNorm::new', '記録用の係数aに埋め込みのノルムを入れる。', joint_zero,
      (I+'joint_train.rs', 'five_zero_coefficient_gradients_fail_with_norms_and_no_export'), '多数epochの学習、GPU、子プロセス',
      ('a: norm(&gradients.fm[fm::model::V_LEN..]),', 'a: norm(&gradients.fm[..fm::model::V_LEN]),'))

nnue_resume = tests('train_cli', 'resume_rejects_changed_trajectory_and_inputs_without_mutating_artifacts resume_rejects_config_without_updates_per_epoch_without_mutating_artifacts')
pst_resume = tests('pst_train', 'resume_rejects_changes_to_trajectory_settings_and_input_without_changing_saved_run')
fm_resume = tests('fm_train', 'resume_rejects_trajectory_changes_and_input_changes_before_writing')
joint_resume = tests('joint_train', 'resume_rejects_trajectory_changes_before_writing')
bucket_resume = tests('spill', 'resume_rejects_a_changed_bucket_count')
cal_resume = tests('calibration', 'resume_requires_the_same_calibration_source_and_rejects_earlier_preprocessing')
resume = union(nnue_resume, pst_resume, fm_resume, joint_resume, bucket_resume, cal_resume)
entry('GC11-A1', CHECK, 'Configuration::check', 'seedの差を固有の原因ではなく一般のSettingsへ分類する。', resume,
      (S+'nn/checkpoint/tests.rs', 'configuration_classifies_field_mismatches'), VALUE,
      ('            ("seed", MismatchField::Seed),\n', ''))
entry('GC11-A2', CHECK, 'Configuration::check', '文書全体の比較から前処理の欄を外す。', resume,
      (S+'nn/checkpoint/tests.rs', 'configuration_classifies_field_mismatches'), VALUE,
      ('            (\n                &self.preprocessing,\n                &current.preprocessing,\n                MismatchField::Preprocessing,\n            ),\n', ''))
entry('GC11-A3', TRAIN+'record.rs', 'configuration', 'NNUEの軌跡を決めるbucket数を設定に含めない。', union(nnue_resume, bucket_resume),
      (TRAIN+'record/tests.rs', 'nnue_resume_settings_include_bucket_count_and_exclude_budget'), VALUE,
      ('        "bucket_positions",\n        "scratch_dir",', '        "bucket_positions",\n        "buckets",\n        "scratch_dir",'))
entry('GC11-A4', S+'data/calibration.rs', 'TeacherCpPerLogitSource::resolve_estimates', '校正ファイルの同一性から文書の内容を落とす。', cal_resume,
      (I+'calibration.rs', 'resume_rejects_changes_to_calibration_path_or_document'), FILES,
      ('json!({"calibration_file": path, "calibration": document})', 'json!({"calibration_file": path})'))
entry('GC11-B8', CHECK, 'Configuration::from_document', '前処理欄が存在しない原因をinputs欠落として報告する。', resume,
      (S+'nn/checkpoint/tests.rs', 'configuration_reports_which_required_field_is_missing'), VALUE,
      ('Error::Format("missing preprocessing")', 'Error::Format("missing inputs")'))

nnue_check = 'crate::nn::checkpoint::Configuration::from_document(&saved)?.check(&expected)?;'
config_check = '''crate::nn::checkpoint::Configuration::from_document(&saved)?.check(
                &crate::nn::checkpoint::Configuration::from_document(&config.document)?,
            )?;'''
for index, (model, file, owner, witnesses, check) in enumerate([
    ('nnue', TRAIN+'mod.rs', I+'train_cli.rs', union(nnue_resume, bucket_resume), nnue_check),
    ('pst', S+'pst/train.rs', I+'pst_train.rs', pst_resume, config_check),
    ('fm', S+'fm/train.rs', I+'fm_train.rs', fm_resume, config_check),
    ('joint', S+'joint/train.rs', I+'joint_train.rs', joint_resume, config_check),
], 1):
    entry(f'GC11-B{index}', file, 'Session::new',
          '設定不一致の原因を保ったまま、拒否時に既存のlatest.npzへ追記する。', witnesses,
          (owner, f'{model}_resume_rejection_preserves_all_artifact_bytes'), FILES,
          (check, f'''if let Err(error) = {check[:-2]} {{
                let mut latest = std::fs::OpenOptions::new().append(true).open(resume.join("latest.npz"))?;
                std::io::Write::write_all(&mut latest, b"\\n")?;
                return Err(error.into());
            }}'''))
for index, (model, witnesses, key) in enumerate([
    ('pst', pst_resume, 'batch'), ('fm', fm_resume, 'batch'), ('joint', joint_resume, 'pst_lr'),
], 5):
    entry(f'GC11-B{index}', S+f'{model}/record.rs', 'configuration',
          f'{model}の保存設定から軌跡を決める`{key}`のトップレベル欄を落とす。', witnesses,
          (S+f'{model}/record/tests.rs', f'{model}_resume_configuration_keeps_all_trajectory_fields'), VALUE,
          ('        "epochs",\n        "patience",', f'        "{key}",\n        "epochs",\n        "patience",'))

cal = tests('calibration', 'invalid_calibrations_fail_before_training_and_keep_typed_causes all_six_class_attributes_are_required_to_match reordered_inputs_match_by_attributes_and_allow_zero_lambda_without_entries')
entry('GC12-A1', S+'data/calibration.rs', 'match_calibration', '尺度0を正として受理する。', cal,
      (S+'data/calibration/tests.rs', 'calibration_rejects_invalid_scale_with_entry_number'), FILES,
      ('|v| v.is_finite() && v > 0.0', '|v| v.is_finite() && v >= 0.0'))
entry('GC12-A2', S+'data/calibration.rs', 'match_calibration', '重複を余分な分類として報告する。', cal,
      (S+'data/calibration/tests.rs', 'calibration_distinguishes_duplicate_missing_and_unexpected_classes'), FILES,
      ('return Err(Error::DuplicateCalibrationClass { entry });', 'return Err(Error::UnexpectedCalibrationClass { entry });'))
entry('GC12-A3', S+'data/calibration.rs', 'match_calibration', '教師分類の照合で探索予算を無視する。', cal,
      (S+'data/calibration/tests.rs', 'calibration_matches_all_six_teacher_class_attributes'), FILES,
      ('.position(|key| *key == value.key)', '''.position(|key| {
                key.generation_commit == value.key.generation_commit
                    && key.network_checksum == value.key.network_checksum
                    && key.rule_set == value.key.rule_set
                    && key.origin == value.key.origin
                    && key.lookahead == value.key.lookahead
            })'''))
entry('GC12-A4', S+'data/calibration.rs', 'TeacherCpPerLogitSource::resolve_estimates', 'raw JSONの構文エラーをファイル形式識別子の不一致へ置き換える。', cal,
      (S+'data/calibration/tests.rs', 'calibration_preserves_raw_json_decode_error'), FILES,
      ('let document: Value = serde_json::from_slice(&fs::read(&path)?)?;',
       'let document: Value = serde_json::from_slice(&fs::read(&path)?).map_err(|_| Error::CalibrationFormat)?;'))
entry('GC12-B1', S+'pst/train.rs', 'Session::new', '校正エラーをPSTで包み直し、元の分類を失う。', cal,
      (I+'calibration.rs', 'pst_calibration_failure_keeps_cause_without_creating_output'), FILES,
      ('.resolve(&dataset, base.cp_per_logit)?;', '.resolve(&dataset, base.cp_per_logit).map_err(|_| Error::Invalid("teacher calibration"))?;'))
entry('GC12-B2', S+'pst/train.rs', 'Session::new', '校正を検査する前に新規の出力先を作る。', cal,
      (I+'calibration.rs', 'pst_calibration_failure_keeps_cause_without_creating_output'), FILES,
      ('        let calibration = args', '        std::fs::create_dir_all(&args.output_dir)?;\n        let calibration = args'))

rule = tests('train_cli', 'rules_are_parsed_and_checked_for_every_teacher')
entry('GC13-A1', TRAIN+'store.rs', 'Store::check_rules', '2つ目以降の入力のヘッダを検査しない。', rule,
      (TRAIN+'store/tests.rs', 'rules_are_checked_for_every_teacher_including_the_second'), '多数の教師レコード、学習、子プロセス',
      ('for header in headers {', 'for header in headers.into_iter().take(1) {'))
entry('GC13-B1', TRAIN+'record.rs', 'configuration', '正規化した規則コードでなく入力された別名をsettingsへ保存する。', rule,
      (TRAIN+'record/tests.rs', 'resume_configuration_normalizes_named_and_coded_rules'), '多数の教師レコード、学習、子プロセス',
      ('json!(args.parsed_rules()?.to_string())', 'json!(args.rules)'))
entry('GC13-B2', TRAIN+'mod.rs', 'Session::new', '学習入口が明示の規則でなくJCSAをstoreへ渡す。', rule,
      (I+'train_cli.rs', 'training_checks_teachers_against_explicit_nondefault_rules'), '多数の教師レコード、GPU、子プロセス',
      ('dataset.check_rules(args.parsed_rules()?)?;', 'dataset.check_rules(minase_core::rules::Rules::JCSA)?;'))

fm_corruption = tests('fm_train', 'checkpoint_rejects_corruption_and_output_directory_must_be_empty')
entry('GC28-A1', S+'nn/npz.rs', 'decode_members', 'ZIPのメンバー本文をCRC32と照合しない。',
      union(fm_corruption, tests('lib', 'checkpoint_reader_rejects_zip_corruption_with_the_existing_errors', 'nn::checkpoint::tests::')),
      (I+'fm_train.rs', 'fm_checkpoint_rejects_crc_corruption_and_another_model_kind'), FILES,
      ('if crc32(&data) != crc {', 'if false && crc32(&data) != crc {'))
entry('GC28-B3', CHECK, 'Reader::with_metadata', 'チェックポイントのモデル種別の照合を省く。', fm_corruption,
      (S+'nn/checkpoint/tests.rs', 'checkpoint_rejects_mismatched_model_kind_before_arrays'), FILES,
      ('if meta.kind != kind {', 'if false && meta.kind != kind {'))
entry('GC28-A2', S+'fm/train.rs', 'Session::new', '空であっても作成済みの出力ディレクトリを拒否する。', fm_corruption,
      (I+'fm_train.rs', 'fm_training_accepts_existing_empty_output_directory'), '準備のための学習、GPU',
      ('if args.output_dir.exists() && std::fs::read_dir(&args.output_dir)?.next().is_some() {', 'if args.output_dir.exists() {'))
entry('GC28-B1', S+'fm/train.rs', 'Session::new', '新規出力先の拒否を非空から最新チェックポイントがある場合だけへ狭める。', fm_corruption,
      (I+'fm_train.rs', 'nonempty_output_without_checkpoint_is_rejected_and_untouched'), FILES,
      ('if args.output_dir.exists() && std::fs::read_dir(&args.output_dir)?.next().is_some() {', 'if args.output_dir.join("latest.npz").is_file() {'))
entry('GC28-B2', S+'fm/train.rs', 'Session::new', '非空の出力先の拒否を返す直前に構成を書き換える。', fm_corruption,
      (I+'fm_train.rs', 'nonempty_output_without_checkpoint_is_rejected_and_untouched'), FILES,
      ('                return Err(ContractError::OutputNotEmpty.into());', '                write_json(&args.output_dir.join("config.json"), &config.document)?;\n                return Err(ContractError::OutputNotEmpty.into());'))

cli = tests('train_cli', 'layerstack_commands_expose_the_scale_and_cli_checks_its_domain_before_input')
scales = union(cli, layer('scales_validate_teacher_and_rounded_divisor'))
entry('GC29-A1', LAYER+'model.rs', 'Scale::new', '教師尺度0を教師尺度エラーにせず、出力除数のエラーへ進める。', scales,
      (LAYER+'tests.rs', 'scales_validate_teacher_and_rounded_divisor'), '子プロセス、教師データ、ネット',
      ('teacher <= 0.0', 'teacher < 0.0'))
entry('GC29-A2', LAYER+'model.rs', 'Scale::new', '丸めた除数の上限にi32の最大値を含めない。', scales,
      (LAYER+'tests.rs', 'scales_validate_teacher_and_rounded_divisor'), '子プロセス、教師データ、ネット',
      ('1.0..=f64::from(i32::MAX)', '1.0..f64::from(i32::MAX)'))
entry('GC29-B1', TRAIN+'args.rs', 'Args::teacher_cp_per_logit', '学習コマンドで尺度の指定を省略できるようにする。', cli,
      (S+'main/tests.rs', 'layerstack_commands_parse_required_teacher_scale_in_process'), '子プロセス、教師データ、ネット',
      ('#[arg(long)]\n    pub teacher_cp_per_logit: f64,', '#[arg(long, default_value_t = 1016.0)]\n    pub teacher_cp_per_logit: f64,'), direct=True)
entry('GC29-B2', LAYER+'commands.rs', 'CheckArgs::teacher_cp_per_logit', 'check-equivalenceとbench-stepの尺度引数を誤った長い名前で登録する。', cli,
      (S+'main/tests.rs', 'layerstack_commands_parse_required_teacher_scale_in_process'), '子プロセス、教師データ、ネット',
      ('    #[arg(long)]\n    /// 教師の勝率尺度、cp/ロジット。', '    #[arg(long = "teacher-scale")]\n    /// 教師の勝率尺度、cp/ロジット。'), direct=True)
entry('GC29-B3', S+'main.rs', 'main', '値域エラーの原因を表示するが終了コードを成功にする。', cli,
      (I+'train_cli.rs', 'invalid_teacher_scale_exits_before_reading_input'), '実教師ファイル、ネット、GPU',
      ('std::process::ExitCode::FAILURE', 'std::process::ExitCode::SUCCESS'))
