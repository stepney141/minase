import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { extname } from "node:path";
import { parseArgs } from "node:util";
import puppeteer from "puppeteer-core";
import { createServer } from "vite";

const ORIENTATION = { black: "sente", white: "gote" };
// ffmpeg reads one PNG per position at the replay rate; the extension of the output selects these arguments.
const ENCODER = {
  ".gif": ["-filter_complex", "split[frames][sample];[sample]palettegen[palette];[frames][palette]paletteuse"],
  // Players handle a constant 30 fps more reliably than one frame per move.
  ".mp4": ["-vf", "fps=30", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart"],
};

function readOptions() {
  const { values, positionals } = parseArgs({
    allowPositionals: true,
    options: {
      out: { type: "string" },
      rules: { type: "string", default: "L0,P0,R1,E0" },
      orientation: { type: "string", default: "black" },
      "ms-per-move": { type: "string", default: "800" },
    },
  });
  assert(values.out !== undefined, "--out: 出力先のファイルを指定してください。");
  const extension = extname(values.out);
  assert(Object.hasOwn(ENCODER, extension), "--out: 拡張子は .gif または .mp4 にしてください。");
  assert(Object.hasOwn(ORIENTATION, values.orientation), "--orientation: black | white");
  const msPerMove = Number(values["ms-per-move"]);
  assert(/^\d+$/.test(values["ms-per-move"]) && msPerMove >= 20 && msPerMove <= 60_000,
    "--ms-per-move: 20〜60000 の整数を指定してください。");
  assert(positionals.length > 0, "USI の position コマンド（position startpos moves ... など）を指定してください。");
  return {
    out: values.out,
    encoder: ENCODER[extension],
    rules: values.rules,
    orientation: ORIENTATION[values.orientation],
    msPerMove,
    position: positionals.join(" "),
  };
}

const options = readOptions();
const host = "127.0.0.1";
// The development server serves site/replay/, which the build for the public site leaves out.
const server = await createServer({ logLevel: "silent", server: { host, port: 0, hmr: false, watch: null } });
try {
  await server.listen();
  const { port } = server.httpServer.address();
  const executablePath = execFileSync("sh", ["-c", 'command -v "$1"', "sh", "google-chrome-stable"], { encoding: "utf8" }).trim();
  const browser = await puppeteer.launch({ executablePath, defaultViewport: { width: 684, height: 744 } });
  try {
    const page = await browser.newPage();
    await page.goto(new URL(`${server.config.base}replay/`, `http://${host}:${port}`));
    await page.waitForFunction(() => "replay" in window);
    const frames = await page.evaluate((position, rules, orientation) => window.replay.load(position, rules, orientation),
      options.position, options.rules, options.orientation);
    const stage = await page.$("#stage");
    const ffmpeg = spawn("ffmpeg", [
      "-y", "-loglevel", "error", "-f", "image2pipe", "-framerate", `1000/${options.msPerMove}`, "-c:v", "png", "-i", "-",
      ...options.encoder, options.out,
    ], { stdio: ["pipe", "inherit", "inherit"] });
    try {
      for (let index = 0; index < frames; index++) {
        await page.evaluate((index) => window.replay.show(index), index);
        if (!ffmpeg.stdin.write(await stage.screenshot())) await once(ffmpeg.stdin, "drain");
      }
      ffmpeg.stdin.end();
      const [code] = await once(ffmpeg, "close");
      assert.equal(code, 0, "ffmpeg が動画の出力に失敗しました。");
    } finally {
      ffmpeg.kill();
    }
    console.log(`${options.out}: ${frames - 1} 手`);
  } finally {
    await browser.close();
  }
} finally {
  await server.close();
}
