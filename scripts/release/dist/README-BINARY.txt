minase {version} for {target_id}

CPU requirements for this build: {cpu_requirements}.

Choose a build for your OS and CPU architecture. On an x86-64 machine, choose
sse42 if unsure. Choose avx2 if your CPU has AVX2 and BMI2 and meets the other
requirements for that build. On ARM64, choose the aarch64 build.

On Linux, glibc 2.28 or newer is required. On macOS, macOS 11 or newer is
required. Windows builds do not require the Visual C++ Redistributable.

This archive does not include an evaluation network. Download a compatible
network from https://huggingface.co/stepney141/minase-nets, as recommended in
the release notes, and keep it somewhere your client can access it.

Start the engine as `{exe_name} --protocol usi` or `{exe_name} --protocol cecp`.
Replace <path> below with the local path to the network file.

USI settings (before isready):
  setoption name RuleSet value JCSA
  setoption name EvalFile value <path>

CECP settings (before new):
  option RuleSet=JCSA
  option EvalFile=<path>

If Windows SmartScreen warns about an unrecognized app, check that you have
verified the download before selecting More info, then Run anyway.
If macOS blocks the download, verify it first, then use Open Anyway in
Privacy & Security or run `xattr -d com.apple.quarantine ./minase` from the
extracted directory.

These binaries are tested for NNUE alpha-beta search over USI and CECP.
PV-MCTS (which uses ONNX Runtime) and developer subcommands are not covered
by this guarantee.
