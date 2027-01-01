import "./language";
import "@stepney141/minase-chushogi-ui/styles.css";
import "./shared/styles.css";
import net, { netSourceUrl } from "../standard-net";
import coreLicense from "../../../crates/minase-core/LICENSE-MIT?raw";
import pieceLicense from "@stepney141/minase-chushogi-ui/pieces/ryoko_1kanji/LICENSE.md?raw";

import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { language, tr } from "@stepney141/minase-chushogi-ui/i18n";
import { fetchEngines } from "./shared/engines";

const INITIAL_RULE_SET = "lion-counter:protected+promotion:standard+repetition:fourfold-draw+exhaustion:standard";
declare const __APP_REVISION__: string;
declare const __MINASE_VERSION__: string;
declare const __CHART_LICENSE__: string;
declare const __COLOR_LICENSE__: string;

document.documentElement.lang = language();
document.title = tr({ ja: "minase 中将棋", en: "minase Chu Shogi" });

const root = queryElement<HTMLDivElement>("#app");
const credits = queryElement<HTMLElement>("#site-credits");
credits.innerHTML = `
  <p>${tr({ ja: "Edge と Safari での対局の動作は未検証です。", en: "Playing on Edge and Safari is untested." })}</p>
  <details>
    <summary>${tr({ ja: "ソースとライセンス", en: "Source and licenses" })}</summary>
    <p>${tr({
      ja: `<a id="app-source">この版のソース</a>、<a id="minase-source">minase</a>、<a id="shared-ui-source">この版の共通の画面部品のソース</a>、<a id="minase-core-source">minase-core</a>`,
      en: `<a id="app-source">Source of this version</a>, <a id="minase-source">minase</a>, <a id="shared-ui-source">Source of the shared UI components in this version</a>, <a id="minase-core-source">minase-core</a>`,
    })}</p>
    <ul>
      <li>${tr({ ja: "アプリ、minase エンジン、共通の画面部品、", en: "App, minase engine, shared UI components, " })}<a href="https://www.npmjs.com/package/shogiground/v/0.10.3">shogiground</a>${tr({ ja: "：", en: ": " })}<a id="app-license">GPL-3.0-or-later</a></li>
      <li><details><summary>${tr({ ja: "minase-core：MIT", en: "minase-core: MIT" })}</summary><pre id="core-notice"></pre></details></li>
      <li><details><summary>${tr({ ja: "Chart.js：MIT", en: "Chart.js: MIT" })}</summary><pre id="chart-notice"></pre></details></li>
      <li><details><summary>${tr({ ja: "@kurkle/color：MIT", en: "@kurkle/color: MIT" })}</summary><pre id="color-notice"></pre></details></li>
      <li>${tr({
        ja: `A型 NNUE 評価ネット：stepney141、<a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>。
        <a id="network-source">取得元（Hugging Face）</a>のリビジョン <code id="network-revision"></code> を、改変せずに配布しています。`,
        en: `Type-A NNUE evaluation network: stepney141, <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>.
        Revision <code id="network-revision"></code> from <a id="network-source">the original (Hugging Face)</a> is distributed unmodified.`,
      })}</li>
      <li>${tr({
        ja: `駒画像「Ryoko 1-Kanji」：<a href="https://github.com/nexxogen">nexxogen</a>、<a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>。
        <a href="https://github.com/WandererXII/lishogi/blob/master/COPYING.md">Lishogi</a> から取得し、ファイル名を変更しています。
        このライセンスは画像だけに適用されます。`,
        en: `Piece images “Ryoko 1-Kanji”: <a href="https://github.com/nexxogen">nexxogen</a>, <a href="https://creativecommons.org/licenses/by-sa/4.0/">CC BY-SA 4.0</a>.
        Taken from <a href="https://github.com/WandererXII/lishogi/blob/master/COPYING.md">Lishogi</a> with the file names changed.
        This license applies only to the images.`,
      })}
        <details><summary>${tr({ ja: "駒画像のライセンス表示", en: "Piece image license notice" })}</summary><pre id="piece-notice"></pre></details></li>
    </ul>
  </details>`;

const repository = "https://github.com/stepney141/minase";
const sourceTree = `${repository}/tree/${__APP_REVISION__}`;
queryElement<HTMLAnchorElement>("#app-source").href = `${sourceTree}/apps/wasm`;
queryElement<HTMLAnchorElement>("#app-license").href = `${repository}/blob/${__APP_REVISION__}/crates/minase/COPYING`;
const minaseSource = queryElement<HTMLAnchorElement>("#minase-source");
minaseSource.href = `${sourceTree}/crates/minase`;
minaseSource.textContent = `minase ${__MINASE_VERSION__}`;
queryElement<HTMLAnchorElement>("#shared-ui-source").href = `${sourceTree}/packages/chushogi-ui`;
queryElement<HTMLAnchorElement>("#minase-core-source").href = `${sourceTree}/crates/minase-core`;
queryElement<HTMLAnchorElement>("#network-source").href = netSourceUrl;
queryElement("#network-revision").textContent = net.hf_revision;
queryElement("#piece-notice").textContent = pieceLicense;
queryElement("#core-notice").textContent = coreLicense;
queryElement("#chart-notice").textContent = __CHART_LICENSE__;
queryElement("#color-notice").textContent = __COLOR_LICENSE__;

const wasm = globalThis.WebAssembly as typeof WebAssembly & { Suspending?: unknown; promising?: unknown };
if (typeof wasm?.Suspending !== "function" || typeof wasm?.promising !== "function") {
  root.innerHTML = tr({
    ja: `
    <main id="unsupported-browser" class="app-shell">
      <h1>このブラウザでは対局できません</h1>
      <p>このブラウザは WebAssembly の JSPI に対応していません。</p>
      <p>Chrome（Android 版を含む）137 以降、Firefox 153 以降で開いてください。</p>
      <p>Edge 137 以降、Safari 27 以降（iOS 27 以降）も JSPI に対応していますが、対局の動作は未検証です。</p>
    </main>`,
    en: `
    <main id="unsupported-browser" class="app-shell">
      <h1>This browser cannot run the game</h1>
      <p>This browser does not support WebAssembly JSPI.</p>
      <p>Open this page in Chrome 137 or later (including Android) or Firefox 153 or later.</p>
      <p>Edge 137 or later and Safari 27 or later (iOS 27 or later) also support JSPI, but playing on them is untested.</p>
    </main>`,
  });
  credits.hidden = false;
} else {
  void Promise.all([import("./human-vs-ai/page"), fetchEngines()]).then(([{ mountHumanVsAiPage }, engines]) => {
    mountHumanVsAiPage(root, engines, INITIAL_RULE_SET);
    credits.hidden = false;
  }).catch((error: unknown) => {
    const message = error instanceof Error ? error.message : String(error);
    const status = document.createElement("p");
    status.className = "app-shell";
    status.setAttribute("role", "alert");
    status.textContent = tr({ ja: `対局画面を開けません: ${message}`, en: `Cannot open the game screen: ${message}` });
    root.replaceChildren(status);
    credits.hidden = false;
  });
}
