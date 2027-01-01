import { queryElement } from "@stepney141/minase-chushogi-ui/dom";
import { LANGUAGES, language, tr, type Language } from "@stepney141/minase-chushogi-ui/i18n";
import { languageUrl } from "./i18n";

export interface HeaderView {
  render(connectionState: string, error: boolean): void;
  /** Switching reloads the page, so it is locked while a game is in progress. */
  setLanguageSwitchEnabled(enabled: boolean): void;
}

const LANGUAGE_NAMES: Readonly<Record<Language, string>> = { ja: "日本語", en: "English" };

export function headerTemplate(): string {
  return `
    <header class="app-header">
      <h1>${tr({ ja: "minase 中将棋", en: "minase Chu Shogi" })}</h1>
      <div class="header-status">
        <div class="segment-control language-switch" role="group" aria-label="${tr({ ja: "表示言語", en: "Display language" })}">
          ${LANGUAGES.map((code) => `
          <button id="language-${code}" type="button" lang="${code}"
            aria-pressed="${code === language()}">${LANGUAGE_NAMES[code]}</button>`).join("")}
        </div>
        <p id="connection-state" class="connection-state pill" role="status">${tr({ ja: "エンジンを読み込み中…", en: "Loading engine…" })}</p>
      </div>
    </header>
  `;
}

export function createHeader(root: ParentNode): HeaderView {
  const connectionState = queryElement<HTMLElement>("#connection-state", root);
  const languageButtons = LANGUAGES.map((code) => {
    const button = queryElement<HTMLButtonElement>(`#language-${code}`, root);
    button.addEventListener("click", () => {
      if (code !== language()) location.assign(languageUrl(location.href, code));
    });
    return button;
  });
  return {
    render(value: string, error: boolean): void {
      connectionState.textContent = value;
      connectionState.classList.toggle("error", error);
    },
    setLanguageSwitchEnabled(enabled: boolean): void {
      for (const button of languageButtons) {
        button.disabled = !enabled;
        button.title = enabled ? "" : tr({
          ja: "言語を切り替えるとページを読み込み直すため、対局中は切り替えられません。",
          en: "Switching languages reloads the page, so it is unavailable during a game.",
        });
      }
    },
  };
}
