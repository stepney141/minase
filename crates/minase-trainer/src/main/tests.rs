use super::*;
use clap::error::ErrorKind;
use minase_trainer::nnue::layerstack::LossKind;

#[test]
fn layerstack_commands_require_both_scales_and_parse_loss() {
    for (subcommand, args) in [
        (
            "train",
            &[
                "--data",
                "teacher.mnsd",
                "--output-dir",
                "output",
                "--rules",
                "JCSA",
                "--lambda",
                "0.75",
                "--superbatches",
                "1",
                "--validation-superbatches",
                "1",
                "--lr-schedule",
                "constant:1",
            ][..],
        ),
        (
            "check-equivalence",
            &["--batch", "1", "--seed", "7", "--lambda", "0.75"],
        ),
        (
            "bench-step",
            &[
                "--batch",
                "1",
                "--seed",
                "7",
                "--lambda",
                "0.75",
                "--data",
                "teacher.mnsd",
            ],
        ),
    ] {
        let argv = |network| {
            ["minase-trainer", "nnue", subcommand, network]
                .into_iter()
                .chain(args.iter().copied())
        };
        let teacher = ["--teacher-cp-per-logit", "1039.58"];
        let divisor = ["--fv-scale", "11"];
        for (given, missing) in [(teacher, divisor[0]), (divisor, teacher[0])] {
            let error = Cli::try_parse_from(argv("layerstack").chain(given))
                .err()
                .expect("scale is required");
            assert_eq!(
                error.kind(),
                ErrorKind::MissingRequiredArgument,
                "{subcommand}"
            );
            assert!(error.to_string().contains(missing), "{error}");
        }

        for (loss_args, loss) in [(&[][..], LossKind::Mse), (&["--loss", "kl"], LossKind::Kl)] {
            let cli = Cli::try_parse_from(
                argv("layerstack")
                    .chain(teacher)
                    .chain(divisor)
                    .chain(loss_args.iter().copied()),
            )
            .unwrap();
            let parsed = match cli.command {
                Command::Nnue(NnueCommand::Train(TrainCommand::Layerstack(args))) => {
                    (args.base.teacher_cp_per_logit, args.fv_scale, args.loss)
                }
                Command::Nnue(NnueCommand::CheckEquivalence(CheckCommand::Layerstack(args))) => {
                    (args.teacher_cp_per_logit, args.fv_scale, args.loss)
                }
                Command::Nnue(NnueCommand::BenchStep(BenchCommand::Layerstack(args))) => (
                    args.check.teacher_cp_per_logit,
                    args.check.fv_scale,
                    args.check.loss,
                ),
                _ => panic!("wrong command for {subcommand}"),
            };
            assert_eq!(parsed, (1039.58, 11, loss), "{subcommand}");
        }

        assert!(Cli::try_parse_from(argv("simple").chain(teacher)).is_ok());
        for extra in [divisor, ["--loss", "kl"]] {
            let error = Cli::try_parse_from(argv("simple").chain(teacher).chain(extra))
                .err()
                .expect("LayerStack options are rejected by Simple");
            assert_eq!(error.kind(), ErrorKind::UnknownArgument, "{subcommand}");
        }
    }
}
