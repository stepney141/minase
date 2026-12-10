use super::*;

#[test]
fn layerstack_commands_parse_required_teacher_scale_in_process() {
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
        let argv = || {
            ["minase-trainer", "nnue", subcommand, "layerstack"]
                .into_iter()
                .chain(args.iter().copied())
        };
        let error = Cli::try_parse_from(argv())
            .err()
            .expect("scale is required");
        assert_eq!(
            error.kind(),
            clap::error::ErrorKind::MissingRequiredArgument,
            "{subcommand}"
        );
        assert!(
            error.to_string().contains("--teacher-cp-per-logit"),
            "{error}"
        );

        let cli = Cli::try_parse_from(argv().chain(["--teacher-cp-per-logit", "679.125"])).unwrap();
        let scale = match cli.command {
            Command::Nnue(NnueCommand::Train(TrainCommand::Layerstack(args))) => {
                args.teacher_cp_per_logit
            }
            Command::Nnue(NnueCommand::CheckEquivalence(CheckCommand::Layerstack(args))) => {
                args.teacher_cp_per_logit
            }
            Command::Nnue(NnueCommand::BenchStep(BenchCommand::Layerstack(args))) => {
                args.check.teacher_cp_per_logit
            }
            _ => panic!("wrong command for {subcommand}"),
        };
        assert_eq!(scale, 679.125, "{subcommand}");
    }
}
