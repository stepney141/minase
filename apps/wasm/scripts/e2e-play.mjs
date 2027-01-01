import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { setTimeout as delay } from "node:timers/promises";
import { parseArgs } from "node:util";
import puppeteer, { TimeoutError } from "puppeteer-core";
import net from "../net.json" with { type: "json" };
import lock from "../package-lock.json" with { type: "json" };

const UI_TIMEOUT = 8_000;
const EVALUATION = { nnue: "A型NNUE", pst: "PST＋FM" };
const opposite = (seat) => seat === "black" ? "white" : "black";
const winLabel = (seat) => seat === "black" ? "先手勝ち" : "後手勝ち";
const resignLabel = (seat) => seat === "black" ? "先手の投了" : "後手の投了";
const timeoutLabel = (seat) => seat === "black" ? "先手の時間切れ" : "後手の時間切れ";
const switchesEvaluation = (mode) => mode === "switch" || mode === "public";

function readOptions() {
  const { values } = parseArgs({ options: Object.fromEntries([
    "mode", "browser", "url", "evaluation", "seat", "time", "movetime-ms", "main-seconds",
    "byoyomi-seconds", "multipv", "games", "rules", "seed", "limit-seconds", "ponder",
  ].map((name) => [name, { type: name === "ponder" ? "boolean" : "string" }])) });
  function choice(name, choices, defaultValue) {
    const value = values[name] ?? defaultValue;
    assert(choices.includes(value), `--${name}: ${choices.join(" | ")}`);
    return value;
  }
  function integer(name, defaultValue, min = 1, max = 2_147_483_647) {
    const value = values[name] ?? String(defaultValue);
    const number = Number(value);
    assert(/^\d+$/.test(value) && Number.isInteger(number) && number >= min && number <= max,
      `--${name}: ${min}〜${max} の整数を指定してください。`);
    return number;
  }
  const browser = choice("browser", ["chrome", "firefox"]);
  const mode = choice("mode", ["play", "switch", "restart", "background", "public"], "play");
  const url = values.url === undefined ? undefined : new URL(values.url);
  assert(url === undefined || ["http:", "https:"].includes(url.protocol), "--url には HTTP(S) URL を指定してください。");
  assert(mode !== "public" || url !== undefined, "--mode public には --url が必要です。");
  const time = mode === "background" ? "clock" : choice("time", ["movetime", "clock", "byoyomi"], "movetime");
  const scenarioSettings = mode === "restart" || mode === "background"
    ? ["seat", "time", "movetime-ms", "byoyomi-seconds", "ponder", "limit-seconds"] : [];
  for (const name of [
    ...scenarioSettings,
    ...(mode !== "play" ? ["games"] : []),
    ...(time === "movetime" ? ["main-seconds"] : ["movetime-ms"]),
    ...(time !== "byoyomi" ? ["byoyomi-seconds"] : []),
  ]) assert(values[name] === undefined, `--${name} はこのモード・時間方式では指定できません。`);
  const mainSeconds = time === "movetime" ? 0 : integer("main-seconds", mode === "background" ? 10 : time === "clock" ? 300 : 0,
    time === "byoyomi" ? 0 : 1, 2_000_000);
  const byoyomiSeconds = time === "byoyomi" ? integer("byoyomi-seconds", 1, 1, 100_000) : 0;
  return {
    browser, mode, url, time, mainSeconds, byoyomiSeconds,
    evaluation: choice("evaluation", Object.keys(EVALUATION), "nnue"),
    seat: choice("seat", ["black", "white"], "black"),
    rules: choice("rules", ["lishogi", "federation", "hachu"], "lishogi"),
    movetimeMs: integer("movetime-ms", 25),
    multipv: integer("multipv", 1),
    games: switchesEvaluation(mode) ? 2 : integer("games", 1),
    seed: integer("seed", 1, 0, 0xffff_ffff),
    limitSeconds: integer("limit-seconds", 300, 1, 2_000_000),
    ponder: values.ponder === true,
  };
}

// Seeded selection independent of the DOM order of animated piece elements.
function picker(seed) {
  return (options) => {
    seed = (seed + 0x6d2b79f5) >>> 0;
    let value = Math.imul(seed ^ (seed >>> 15), seed | 1);
    value ^= value + Math.imul(value ^ (value >>> 7), value | 61);
    return options[Math.floor(((value ^ (value >>> 14)) >>> 0) / 2 ** 32 * options.length)];
  };
}

async function waitFor(page, condition, args = [], timeout = UI_TIMEOUT) {
  const handle = await page.waitForFunction(condition, { timeout, polling: "raf" }, ...args);
  try {
    return await handle.jsonValue();
  } finally {
    await handle.dispose();
  }
}

function readScreen() {
  const text = (selector) => document.querySelector(selector)?.textContent.trim() ?? "";
  return {
    heading: text("#status-heading"),
    result: text("#game-result"),
    reason: text("#termination-reason"),
    plies: Number.parseInt(text("#move-count"), 10) || 0,
    statusErrors: Array.from(document.querySelectorAll("#connection-state.error, #settings-status.error, #app > [role=alert]"),
      (element) => element.textContent.trim()),
    clocks: Object.fromEntries(["black", "white"].map((seat) => [seat, text(`#${seat}-clock`)])),
  };
}

// Each refresh of the visible log rewrites its rolling window. Record the last
// line of every refresh, even when several refreshes occur in a single task.
async function observeConnectionLog(page) {
  return page.mainFrame().isolatedRealm().evaluateHandle(() => {
    const lines = [];
    const observer = new MutationObserver((records) => {
      let lastLine;
      const flush = () => {
        if (lastLine !== undefined) lines.push({ atMs: performance.now(), line: lastLine });
        lastLine = undefined;
      };
      for (const { target, addedNodes, removedNodes } of records) {
        if (!target.matches?.(".log-lines")) continue;
        if (removedNodes.length > 0) flush();
        for (const node of addedNodes) {
          if (node.nodeName === "CODE") lastLine = node.textContent;
        }
      }
      flush();
    });
    observer.observe(document.querySelector("#log-slot"), { childList: true, subtree: true });
    return lines;
  });
}

function collectErrors(screen, log, pageErrors) {
  return {
    status: screen.statusErrors,
    controller: screen.heading === "異常停止" ? [screen.reason] : [],
    usi: log.filter(({ line }) => line.startsWith("← info string error:")).map(({ line }) => line.slice(2)),
    page: pageErrors,
  };
}

const noErrors = (errors) => Object.values(errors).every((lines) => lines.length === 0);

async function waitToStart(page) {
  await waitFor(page, () => document.querySelector("#start-game:enabled, #connection-state.error, #app > [role=alert]") !== null);
  const screen = await page.evaluate(readScreen);
  assert.deepEqual(screen.statusErrors, []);
}

async function fillNumber(page, selector, value) {
  await page.click(selector);
  await page.keyboard.down("Control");
  await page.keyboard.press("a");
  await page.keyboard.up("Control");
  await page.keyboard.type(String(value));
}

async function configure(page, options) {
  if (await page.$("#settings-slot[hidden]")) await page.click("#tab-settings");
  await waitToStart(page);
  const radio = `input[name="human-seat"][value="${options.seat}"]`;
  if (!await page.$eval(radio, (element) => element.checked)) await page.click(radio);
  await waitToStart(page);
  await page.click("#open-settings");
  const engine = `#${opposite(options.seat)}`;
  const evaluation = EVALUATION[options.evaluation];
  if (await page.$eval(`${engine}-engine`, (element) => element.value) !== evaluation) {
    assert.deepEqual(await page.select(`${engine}-engine`, evaluation), [evaluation]);
    await waitToStart(page);
    assert(await page.$("#settings-dialog[open]"), "評価関数を切り替えた後、詳細設定が開いていません。");
  }
  await page.click(`[data-rule-preset="${options.rules}"]`);
  assert.equal(await page.$eval(`[data-rule-preset="${options.rules}"]`, (element) => element.getAttribute("aria-pressed")), "true");
  if (await page.$eval(`${engine}-ponder`, (element) => element.checked) !== options.ponder) {
    await page.click(`${engine}-ponder`);
  }
  await fillNumber(page, `${engine}-multipv`, options.multipv);
  if (options.time === "movetime") {
    await page.click('input[name="timeMode"][value="movetime"]');
    await fillNumber(page, `${engine}-movetime`, options.movetimeMs);
  } else {
    await page.click('input[name="timeMode"][value="clock"]');
    await fillNumber(page, "#main-minutes", Math.floor(options.mainSeconds / 60));
    await fillNumber(page, "#main-seconds", options.mainSeconds % 60);
    await fillNumber(page, "#byoyomi-seconds", options.byoyomiSeconds);
  }
  await page.click("#close-settings");
}

async function waitForHumanTurn(page, seat, afterPly, timeout) {
  return waitFor(page, (seat, afterPly) => {
    if (document.querySelector("#game-termination:not([hidden]), #settings-status.error, #connection-state.error")) {
      return { ended: true };
    }
    const plies = Number.parseInt(document.querySelector("#move-count").textContent, 10);
    return plies > afterPly && document.querySelector(`#${seat}-seat.active`) &&
      document.querySelector(`#${seat}-activity`).textContent.includes("入力待ち") && { plies };
  }, [seat, afterPly], timeout);
}

// Drive pointer events at the centre of the actual square (Shogiground listens
// on the board, not on the individual square nodes).
async function clickSquare(page, key) {
  const point = await page.evaluate((key) => {
    const square = Array.from(document.querySelectorAll("#board sg-squares > sq")).find((sq) => sq.sgKey === key);
    let box = square.getBoundingClientRect();
    if (box.top < 0 || box.bottom > innerHeight || box.left < 0 || box.right > innerWidth) {
      square.scrollIntoView({ block: "center", inline: "nearest" });
      box = square.getBoundingClientRect();
    }
    return [box.x + box.width / 2, box.y + box.height / 2];
  }, key);
  await page.mouse.click(...point);
}

async function waitForBoard(page, seat, plies, timeout) {
  return waitFor(page, (engineColor, plies) => {
    if (document.querySelector("#game-termination:not([hidden])")) return { ended: true };
    if (plies === 0) return { ended: false };
    const move = document.querySelector("#kifu-list button:last-child code").textContent;
    const path = move.match(/(?:1[0-2]|[1-9])[a-l]/g);
    const squares = new Set(path);
    const shown = Array.from(document.querySelectorAll("#board sq.last-dest"), (square) => square.sgKey);
    const arrived = Array.from(document.querySelectorAll("#board sg-pieces > piece:not(.fading)")).some(
      (piece) => piece.sgKey === path.at(-1) && piece.sgColor === engineColor,
    );
    return arrived && shown.length === squares.size && shown.every((key) => squares.has(key)) && { ended: false };
  }, [seat === "black" ? "gote" : "sente", plies], Math.min(UI_TIMEOUT, timeout));
}

async function playHumanTurn(page, seat, plies, pick, timeLeft = () => UI_TIMEOUT, excludedOrigin) {
  // In a two-step animation the intermediate board ignores clicks. On a
  // return move even the intermediate highlights match; check the piece too.
  if ((await waitForBoard(page, seat, plies, timeLeft())).ended) return;
  const origins = await page.evaluate((color, excluded) => Array.from(new Set(Array.from(
    document.querySelectorAll("#board sg-pieces > piece:not(.fading)"),
    (piece) => piece.sgColor === color && piece.sgKey !== excluded ? piece.sgKey : null,
  ).filter(Boolean))).sort(), seat === "black" ? "sente" : "gote", excludedOrigin ?? null);
  while (origins.length > 0) {
    const origin = pick(origins);
    timeLeft();
    await clickSquare(page, origin);
    const choices = await waitFor(page, (key, ply) => {
      if (document.querySelector("#game-termination:not([hidden])") ||
          Number.parseInt(document.querySelector("#move-count").textContent, 10) !== ply) return { ended: true };
      const selected = document.querySelector("#board sq.selected");
      return selected?.sgKey === key && {
        dests: Array.from(document.querySelectorAll("#board sq.dest"), (square) => square.sgKey).sort(),
      };
    }, [origin, plies], Math.min(UI_TIMEOUT, timeLeft()));
    if (choices.ended) return;
    if (choices.dests.length === 0) {
      origins.splice(origins.indexOf(origin), 1);
      continue;
    }

    timeLeft();
    const first = pick(choices.dests);
    await clickSquare(page, first);
    const next = await waitFor(page, (key, ply) => {
      if (document.querySelector("#game-termination:not([hidden])") ||
          Number.parseInt(document.querySelector("#move-count").textContent, 10) !== ply) return { done: true };
      if (document.querySelector("#board sg-promotion").getClientRects().length > 0) return { promotion: true };
      const dests = Array.from(document.querySelectorAll("#board sq.dest"), (square) => square.sgKey).sort();
      return document.querySelector("#board sq.selected")?.sgKey === key && dests.length > 0 && { dests };
    }, [first, plies], Math.min(UI_TIMEOUT, timeLeft()));
    if (next.promotion) {
      timeLeft();
      await page.click(`#board sg-promotion-choices > piece:nth-child(${pick([1, 2])})`);
    } else if (next.dests) {
      timeLeft();
      await clickSquare(page, pick(next.dests));
    }
    return;
  }
  throw new Error(`棋譜${plies}手目で盤に合法な移動先が表示されませんでした。`);
}

function readBarrier(lines) {
  const gameover = lines.findLastIndex(({ line }, i) => /^→ gameover(?: |$)/.test(line) && lines[i + 1]?.line === "→ isready");
  if (gameover === -1) return null;
  const ready = lines.findIndex(({ line }, i) => i > gameover && line === "← readyok");
  return ready === -1 ? null : { gameover, ready };
}

async function waitForDrain(log) {
  const deadline = performance.now() + UI_TIMEOUT;
  while (true) {
    if (await log.evaluate(readBarrier)) return;
    assert(performance.now() < deadline, "gameover の後に isready / readyok の区切りがありません。");
    await delay(20);
  }
}

async function playGame(page, log, pageErrors, options, seed) {
  const pick = picker(seed);
  const mark = pageErrors.length;
  await log.evaluate((lines) => { lines.length = 0; });
  let startedAt = performance.now();
  let endedAt;
  let cutoff = false;
  let failure = null;
  try {
    await configure(page, options);
    startedAt = performance.now();
    await page.click("#start-game");
    const deadline = startedAt + options.limitSeconds * 1_000;
    const timeLeft = () => {
      const remaining = Math.ceil(deadline - performance.now());
      if (remaining <= 0) throw new TimeoutError("対局の上限時間を超えました。");
      return remaining;
    };
    try {
      for (let previous = -1;;) {
        const turn = await waitForHumanTurn(page, options.seat, previous, timeLeft());
        if (turn.ended) break;
        await playHumanTurn(page, options.seat, turn.plies, pick, timeLeft);
        previous = turn.plies;
      }
    } catch (error) {
      if (!(error instanceof TimeoutError) || performance.now() < deadline) throw error;
      cutoff = true;
      const resign = await waitFor(page, () => {
        if (document.querySelector("#resign-game:enabled")) return "playing";
        if (document.querySelector("#game-termination:not([hidden])")) return "finished";
        return false;
      });
      if (resign === "playing") await clickInSameTask(page, "#tab-settings", "#resign-game", "#confirm-accept");
    }
    endedAt = performance.now();
    const screen = await page.evaluate(readScreen);
    if (screen.heading === "対局終了") await waitForDrain(log);
  } catch (error) {
    failure = error.message;
  }
  const screen = await page.evaluate(readScreen);
  const lines = await log.jsonValue();
  const errors = collectErrors(screen, lines, pageErrors.slice(mark));
  const aiTimeout = screen.reason === timeoutLabel(opposite(options.seat));
  const humanTimeout = screen.reason === timeoutLabel(options.seat);
  const completed = !cutoff && screen.heading === "対局終了";
  const kind = cutoff ? "cutoff" : !completed ? "failed" : screen.result === "引き分け" ? "draw"
    : screen.result === winLabel(options.seat) ? "human-win" : "ai-win";
  return {
    pass: completed && noErrors(errors) && failure === null && !aiTimeout && !humanTimeout,
    evaluation: options.evaluation, seed, kind, completed, result: screen.result, reason: screen.reason,
    plies: screen.plies, aiTimeout, humanTimeout, errors, failure, elapsedMs: Math.round((endedAt ?? performance.now()) - startedAt),
    ponderSearches: lines.filter(({ line }) => line.startsWith("→ go ponder ")).length,
    multiPvRanks: [...new Set(lines.flatMap(({ line }) => line.match(/^← info .*\bmultipv (\d+)/)?.[1] ?? []))].map(Number).sort((a, b) => a - b),
    ...(!completed || !noErrors(errors) || failure !== null || aiTimeout || humanTimeout ? { logTail: lines.slice(-30) } : {}),
  };
}

// Activate real buttons without letting a Worker reply task run between them.
// This makes the ordering in the two immediate-cancel cases reproducible.
async function clickInSameTask(page, ...selectors) {
  return page.evaluate((selectors) => selectors.map((selector) => {
    const button = document.querySelector(`${selector}:enabled`);
    if (button === null || button.closest("dialog:not([open])")) throw new Error(`${selector} は押せません。`);
    button.click();
    return document.querySelector("#termination-reason").textContent;
  }), selectors);
}

// A visible UI transition triggers the button click. The observer neither
// delays the Worker nor supplies a synthetic USI response.
async function armActivation(page, selector, expected, buttons) {
  return page.evaluateHandle((selector, expected, buttons) => {
    const element = document.querySelector(selector);
    const result = { triggered: false, reason: null, failure: null, disconnect: () => observer.disconnect() };
    const observer = new MutationObserver(() => {
      if (selector === "#log-slot" ? element.querySelector(".log-lines code:last-child")?.textContent !== expected
        : element.textContent !== expected) return;
      observer.disconnect();
      result.triggered = true;
      result.reason = document.querySelector("#termination-reason").textContent || null;
      for (const selector of buttons) {
        const button = document.querySelector(`${selector}:enabled`);
        if (!button || button.closest("dialog:not([open])")) {
          result.failure = `${selector} は押せません。`;
          return;
        }
        button.click();
        const reason = document.querySelector("#termination-reason").textContent;
        if (reason) result.reason = reason;
      }
    });
    observer.observe(element, { childList: true, subtree: true });
    return result;
  }, selector, expected, buttons);
}

async function verifyRestart(page, log, pageErrors, options, scenario) {
  const mark = pageErrors.length;
  await log.evaluate((lines) => { lines.length = 0; });
  const settings = {
    ...options,
    seat: scenario === "human-timeout" ? "black" : "white",
    time: scenario === "human-timeout" ? "clock" : "movetime",
    mainSeconds: 1, byoyomiSeconds: 0, movetimeMs: 500, ponder: scenario === "ponder-resign",
  };
  const pick = picker(options.seed);
  let reason;
  let aiMove;
  let failure = null;
  let activation;
  try {
    await configure(page, settings);
    if (scenario === "human-timeout") {
      activation = await armActivation(page, "#termination-reason", timeoutLabel(settings.seat), ["#tab-settings", "#start-game"]);
    }
    await page.click("#start-game");
    if (scenario === "ponder-resign") {
      const turn = await waitForHumanTurn(page, settings.seat, 0);
      assert(!turn.ended);
      const lines = await log.jsonValue();
      const prediction = lines.findLast(({ line }) => line.startsWith("← bestmove "))?.line.match(/ ponder ((?:1[0-2]|[1-9])[a-l])/);
      assert(prediction && lines.some(({ line }) => line.startsWith("→ go ponder ")), "投了前に先読みが始まりませんでした。");
      activation = await armActivation(page, "#log-slot", "→ stop", ["#tab-settings", "#resign-game", "#confirm-accept", "#start-game"]);
      await playHumanTurn(page, settings.seat, turn.plies, pick, undefined, prediction[1]);
    } else if (scenario === "search-resign") {
      await waitFor(page, () => document.querySelector("#black-activity").textContent.includes("思考中"));
      [, , reason] = await clickInSameTask(page, "#tab-settings", "#resign-game", "#confirm-accept", "#start-game");
    }

    if (scenario === "human-timeout") {
      await waitFor(page, () => document.querySelectorAll(".log-lines code.sent").length > 0 &&
        [...document.querySelectorAll(".log-lines code.sent")].filter((line) => line.textContent === "→ usinewgame").length === 2);
      const human = await waitForHumanTurn(page, settings.seat, -1);
      assert(!human.ended);
      await playHumanTurn(page, settings.seat, human.plies, pick);
    }
    const next = await waitForHumanTurn(page, settings.seat, settings.seat === "white" ? 0 : 1);
    assert(!next.ended, "再戦でAIの着手後に人間の手番になりませんでした。");
    if (activation !== undefined) {
      const result = await activation.evaluate(({ triggered, reason, failure }) => ({ triggered, reason, failure }));
      assert(result.triggered && !result.failure, result.failure ?? "再戦を開始できませんでした。");
      reason = result.reason;
    }
    aiMove = await page.$eval(settings.seat === "white" ? "#kifu-list button:first-child code" : "#kifu-list button:nth-child(2) code",
      (element) => element.textContent);
  } catch (error) {
    failure = error.message;
  } finally {
    if (activation !== undefined) {
      await activation.evaluate((result) => result.disconnect());
      await activation.dispose();
    }
  }
  const screen = await page.evaluate(readScreen);
  const trace = await log.jsonValue();
  const lines = trace.map(({ line }) => line);
  const errors = collectErrors(screen, trace, pageErrors.slice(mark));
  const end = lines.findIndex((line) => /^→ gameover(?: |$)/.test(line));
  const restart = lines.indexOf("→ usinewgame", end + 1);
  const beforeNewGame = lines.slice(end, restart);
  const readyReplies = beforeNewGame.filter((line) => line === "← readyok").length;
  const newGame = lines.slice(restart);
  const go = newGame.findIndex((line) => /^→ go (?!ponder )/.test(line));
  const legal = newGame.slice(0, go).findLast((line) => line.startsWith("← moves "))?.slice(8).split(" ");
  const bestmoves = newGame.filter((line) => line.startsWith("← bestmove "));
  const lateBestmoves = beforeNewGame.filter((line) => line.startsWith("← bestmove "));
  const pass = failure === null && noErrors(errors) && end >= 0 && restart > end && lines[end + 1] === "→ isready" &&
    readyReplies === 2 &&
    reason === (scenario === "human-timeout" ? timeoutLabel(settings.seat) : resignLabel(settings.seat)) &&
    (scenario !== "ponder-resign" || lateBestmoves.length === 1) &&
    go >= 0 && bestmoves.length === 1 && newGame.indexOf(bestmoves[0]) > go &&
    bestmoves[0].split(" ")[2] === aiMove && legal?.includes(aiMove) === true;
  // Close the replay only after taking the evidence, so its own gameover is not
  // counted as a boundary of the game under test.
  if (screen.heading === "対局中") {
    await clickInSameTask(page, "#tab-settings", "#resign-game", "#confirm-accept");
  }
  return { pass, scenario, reason, aiMove, readyReplies, lateBestmoves, errors, failure, trace };
}

async function verifyBackground(browser, page, log, pageErrors, options) {
  const settings = { ...options, seat: "white", time: "clock", byoyomiSeconds: 0, ponder: true };
  const other = await browser.newPage();
  let hiddenAt;
  let visibleAt;
  let before;
  let whileHidden;
  let failure = null;
  try {
    await page.bringToFront();
    await configure(page, settings);
    await log.evaluate((lines) => { lines.length = 0; });
    await page.click("#start-game");
    const turn = await waitForHumanTurn(page, settings.seat, 0);
    assert(!turn.ended);
    before = await page.evaluate(readScreen);
    assert((await log.jsonValue()).some(({ line }) => line.startsWith("→ go ponder ")), "先読みが始まりませんでした。");
    await other.bringToFront();
    assert(await page.evaluate(() => document.hidden), "対局のタブが背面になりませんでした。");
    hiddenAt = performance.now();
    await delay(options.mainSeconds * 1_000 + 250);
    whileHidden = await page.evaluate(readScreen);
    assert(await page.evaluate(() => document.hidden), "対局のタブが途中で前面に戻りました。");
    await page.bringToFront();
    visibleAt = performance.now();
    assert(await page.evaluate(() => !document.hidden), "対局のタブが前面に戻りませんでした。");
    await waitFor(page, () => document.querySelector("#game-termination:not([hidden])") !== null);
    await waitForDrain(log);
  } catch (error) {
    failure = error.message;
  } finally {
    await other.close();
  }
  const after = await page.evaluate(readScreen);
  const trace = await log.jsonValue();
  const barrier = readBarrier(trace);
  const lateBestmoves = barrier === null ? [] : trace.slice(barrier.gameover + 1)
    .filter(({ line }) => line.startsWith("← bestmove "));
  const errors = collectErrors(after, trace, pageErrors);
  const pass = failure === null && noErrors(errors) && barrier !== null &&
    after.result === winLabel(opposite(settings.seat)) && after.reason === timeoutLabel(settings.seat) &&
    after.clocks[settings.seat] === "00:00 / 秒読み 0" && after.plies === before?.plies &&
    trace.slice(barrier.ready + 1).every(({ line }) => !line.startsWith("← bestmove "));
  return {
    pass, hiddenMs: visibleAt === undefined ? null : Math.round(visibleAt - hiddenAt), before, whileHidden, after, lateBestmoves,
    humanSeat: settings.seat, ponder: settings.ponder,
    // An unhit ponder is normally discarded in the engine on gameover; do not
    // report a GUI discard when no bestmove ever reached the connection log.
    ponderEnd: barrier === null ? null : lateBestmoves.length === 0 ? "discarded-by-engine" : "drained-by-gui",
    errors, failure, trace,
  };
}

async function readServiceWorkers(page) {
  return page.evaluate(async () => {
    const workers = navigator.serviceWorker;
    return {
      registrations: workers === undefined ? null : (await workers.getRegistrations()).map(({ scope }) => scope),
      controlled: Boolean(workers?.controller),
    };
  });
}

const noServiceWorkers = ({ registrations, controlled }) => registrations?.length === 0 && !controlled;

async function checkHttpLink(link) {
  try {
    const url = new URL(link.url);
    assert.equal(url.protocol, "https:");
    const response = await fetch(url, {
      headers: {
        "User-Agent": "minase-chushogi-wasm release E2E (https://github.com/stepney141/minase-chushogi-wasm)",
        Accept: "text/html, application/xhtml+xml, */*;q=0.8",
      },
      signal: AbortSignal.timeout(10_000),
    });
    const mitigation = response.headers.get("cf-mitigated");
    await response.body?.cancel();
    return { ...link, status: response.status, resolvedUrl: response.url, ...(mitigation === null ? {} : { mitigation }) };
  } catch (error) {
    return { ...link, status: null, error: error.cause?.message ?? error.message };
  }
}

async function verifyCredits(page) {
  const panel = "footer.site-credits > details";
  const ccBy4 = "https://creativecommons.org/licenses/by/4.0/";
  const ccBySa4 = "https://creativecommons.org/licenses/by-sa/4.0/";
  await page.click(`${panel} > summary`);
  for (const notice of ["core-notice", "chart-notice", "piece-notice"]) {
    await page.click(`${panel} details:has(> #${notice}) > summary`);
  }
  const credits = await page.$eval(panel, (element, ccBy4, ccBySa4) => {
    const shownText = (node) => node?.checkVisibility() ? node.innerText.trim() : "";
    const notice = (id) => {
      const content = element.querySelector(`#${id}`);
      return { title: shownText(content?.parentElement.querySelector("summary")), text: shownText(content) };
    };
    const network = element.querySelector("#network-source")?.closest("li");
    const pieces = element.querySelector("#piece-notice")?.closest("li");
    const license = (row, label, url) => Array.from(row?.querySelectorAll("a") ?? []).some(
      (link) => shownText(link) === label && link.href === url,
    );
    return {
      title: shownText(element.querySelector(":scope > summary")),
      core: notice("core-notice"),
      chart: notice("chart-notice"),
      pieces: notice("piece-notice"),
      networkText: shownText(network),
      networkRevision: shownText(element.querySelector("#network-revision")),
      networkLicense: license(network, "CC BY 4.0", ccBy4),
      pieceLicense: license(pieces, "CC BY-SA 4.0", ccBySa4),
      links: Array.from(element.querySelectorAll("a")).filter((link) => link.checkVisibility()).map(
        (link) => ({ id: link.id, label: shownText(link), url: link.href }),
      ),
    };
  }, ccBy4, ccBySa4);
  const byId = new Map(credits.links.map((link) => [link.id, link]));
  const appSource = byId.get("app-source");
  const appCommit = appSource?.url.match(/^https:\/\/github\.com\/stepney141\/minase-chushogi-wasm\/tree\/([a-f0-9]{40})$/)?.[1] ?? null;
  const appLicense = byId.get("app-license");
  const minaseSource = byId.get("minase-source");
  const sharedUiSource = byId.get("shared-ui-source");
  const cargo = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
  const minaseVersion = /^minase = \{[^}\n]*\bversion = "=(\d+\.\d+\.\d+)"/m.exec(cargo)?.[1];
  const sharedUiRevision = lock.packages["node_modules/@stepney141/minase-chushogi-ui"]?.resolved?.match(/#([a-f0-9]{40})$/i)?.[1];
  const isMit = ({ title, text }, name) => title.includes(name) && title.includes("MIT") &&
    text.includes("Copyright") && text.includes("Permission is hereby granted");
  const checks = {
    panel: credits.title === "ソースとライセンス",
    appSource: appSource?.label === "この版のソース" && appCommit !== null,
    sharedUiSource: sharedUiRevision !== undefined && sharedUiSource?.label === "この版の共通の画面部品のソース" &&
      sharedUiSource.url === `https://github.com/stepney141/minase-chushogi-ui/tree/${sharedUiRevision}`,
    minaseTag: minaseVersion !== undefined && minaseSource?.label === `minase ${minaseVersion}` &&
      minaseSource.url === `https://github.com/stepney141/minase/tree/v${minaseVersion}`,
    minaseCrate: minaseVersion !== undefined && byId.get("minase-crate")?.url === `https://crates.io/crates/minase/${minaseVersion}`,
    gpl: appCommit !== null && appLicense?.label === "GPL-3.0-or-later" &&
      appLicense.url === `https://github.com/stepney141/minase-chushogi-wasm/blob/${appCommit}/LICENSE`,
    minaseCoreMit: isMit(credits.core, "minase-core"),
    chartJsMit: isMit(credits.chart, "Chart.js"),
    networkAuthor: /\bstepney141\b/.test(credits.networkText),
    networkCcBy4: credits.networkLicense,
    networkOrigin: byId.get("network-source")?.url === net.url &&
      credits.networkRevision === net.url.match(/\/resolve\/([a-f0-9]{40})\//)?.[1],
    networkUnmodified: credits.networkText.includes("改変せずに配布"),
    piecesCcBySa4: credits.pieceLicense && credits.pieces.text.includes("CC BY-SA 4.0"),
  };
  const requiredIds = new Set(["app-source", "minase-source", "minase-crate", "shared-ui-source", "app-license", "network-source"]);
  const links = await Promise.all(credits.links.map((link) => checkHttpLink({
    ...link, required: requiredIds.has(link.id) || link.url === ccBy4 || link.url === ccBySa4,
  })));
  return {
    pass: Object.values(checks).every(Boolean) && links.every(({ required, status }) => !required || status === 200),
    appCommit, networkRevision: credits.networkRevision, checks, links,
  };
}

async function run(browser, url, options) {
  const page = await browser.newPage();
  const pageErrors = [];
  page.on("pageerror", (error) => pageErrors.push(error.message));
  const userAgent = await page.evaluate(() => navigator.userAgent);
  const publicPage = options.mode === "public" ? { gameScreenShown: false, pageErrors } : undefined;
  const report = { options, userAgent, ...(publicPage === undefined ? {} : { publicPage }) };
  let log;
  try {
    const response = await page.goto(url.href, { waitUntil: "domcontentloaded" });
    if (publicPage !== undefined) {
      publicPage.url = page.url();
      publicPage.httpStatus = response?.status() ?? null;
    }
    assert(response?.ok(), `ビルド済みの対局画面を開けません: ${response?.status()} ${url}`);
    await waitToStart(page);
    if (publicPage !== undefined) {
      publicPage.gameScreenShown = true;
      publicPage.serviceWorker = { initial: await readServiceWorkers(page) };
    }
    log = await observeConnectionLog(page);
    if (options.mode === "background") {
      return { ...report, ...await verifyBackground(browser, page, log, pageErrors, options) };
    }
    if (options.mode === "restart") {
      const scenarios = [];
      for (const scenario of ["search-resign", "ponder-resign", "human-timeout"]) {
        // Each case needs a fresh Worker; its two games share that Worker.
        if (scenarios.length === 0) {
          scenarios.push(await verifyRestart(page, log, pageErrors, options, scenario));
          continue;
        }
        const fresh = await browser.newPage();
        const freshErrors = [];
        fresh.on("pageerror", (error) => freshErrors.push(error.message));
        try {
          await fresh.goto(url.href, { waitUntil: "domcontentloaded" });
          await waitToStart(fresh);
          const freshLog = await observeConnectionLog(fresh);
          try {
            scenarios.push(await verifyRestart(fresh, freshLog, freshErrors, options, scenario));
          } finally {
            await freshLog.dispose();
          }
        } finally {
          await fresh.close();
        }
      }
      return { ...report, pass: scenarios.every(({ pass }) => pass), scenarios };
    }
    const games = [];
    for (let i = 0; i < options.games; i++) {
      const evaluation = switchesEvaluation(options.mode) && i === 1 ? (options.evaluation === "nnue" ? "pst" : "nnue") : options.evaluation;
      const game = await playGame(page, log, pageErrors, { ...options, evaluation }, (options.seed + i) >>> 0);
      games.push(game);
      if (game.failure !== null || !noErrors(game.errors) || game.kind === "failed") break;
    }
    let publicPass = true;
    if (publicPage !== undefined) {
      publicPage.credits = await verifyCredits(page).catch((error) => ({ pass: false, error: error.message }));
      publicPage.serviceWorker.final = await readServiceWorkers(page);
      publicPass = publicPage.credits.pass && pageErrors.length === 0 &&
        Object.values(publicPage.serviceWorker).every(noServiceWorkers);
    }
    return {
      ...report, pass: publicPass && games.length === options.games && games.every(({ pass }) => pass),
      completed: games.filter(({ completed }) => completed).length,
      cutoffs: games.filter(({ kind }) => kind === "cutoff").length,
      aiTimeouts: games.filter(({ aiTimeout }) => aiTimeout).length,
      humanTimeouts: games.filter(({ humanTimeout }) => humanTimeout).length,
      games,
    };
  } catch (error) {
    if (publicPage === undefined) throw error;
    return { ...report, pass: false, failure: error.message };
  } finally {
    await log?.dispose();
  }
}

const options = readOptions();
let server;
try {
  let url = options.url;
  if (url === undefined) {
    const { preview } = await import("vite");
    const host = "127.0.0.1";
    server = await preview({ logLevel: "silent", preview: { host, port: 0 } });
    const { port } = server.httpServer.address();
    url = new URL(server.config.base, `http://${host}:${port}`);
  }
  const command = options.browser === "chrome" ? "google-chrome-stable" : "firefox";
  const executablePath = execFileSync("sh", ["-c", 'command -v "$1"', "sh", command], { encoding: "utf8" }).trim();
  // Puppeteer supplies a fresh temporary profile when no userDataDir is set.
  const browser = await puppeteer.launch({
    browser: options.browser,
    protocol: options.browser === "firefox" ? "webDriverBiDi" : "cdp",
    executablePath,
    headless: options.mode !== "background",
    defaultViewport: { width: 1_200, height: 1_000 },
    ignoreDefaultArgs: options.browser === "chrome" && options.mode === "background" ? [
      "--disable-background-timer-throttling", "--disable-backgrounding-occluded-windows", "--disable-renderer-backgrounding",
    ] : [],
  });
  try {
    // The checks read the screen text in Japanese.
    const japaneseUrl = new URL(url);
    japaneseUrl.searchParams.set("lang", "ja");
    const report = await run(browser, japaneseUrl, options);
    console.log(JSON.stringify(report, null, 2));
    process.exitCode = report.pass ? 0 : 1;
  } finally {
    await browser.close();
  }
} finally {
  await server?.close();
}
