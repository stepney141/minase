import { spawnSync } from "node:child_process";

if (process.env.CARGO_ENCODED_RUSTFLAGS !== undefined) {
  throw new Error("Unset CARGO_ENCODED_RUSTFLAGS: it overrides RUSTFLAGS and prevents isolating the WASM build from inherited Rust flags.");
}

const cwd = new URL("../", import.meta.url);
const env = { ...process.env, RUSTFLAGS: "" };
const target = "wasm32-unknown-unknown";
const build = ["build", "--locked", "--release", "--target", target];
const engineDir = "crates/engine/web/wasm";

function run(command, args) {
  const { error, status, signal } = spawnSync(command, args, { cwd, env, stdio: "inherit" });
  if (error) throw error;
  if (signal) throw new Error(`${command} was terminated by ${signal}`);
  if (status !== 0) process.exit(status);
}

function bindgen(dir, name, crate) {
  run("wasm-bindgen", [
    "--target", "web", "--out-dir", dir, "--out-name", name,
    `target/${target}/release/${crate}.wasm`,
  ]);
}

run("cargo", build);
bindgen(engineDir, "engine", "minase_wasm_engine");
bindgen("site/wasm", "rules", "minase_wasm_rules");
run("cargo", [...build, "-p", "minase-wasm-engine", "--features", "tuning"]);
bindgen(engineDir, "engine-tuning", "minase_wasm_engine");
