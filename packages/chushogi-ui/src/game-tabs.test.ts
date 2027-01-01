// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { queryElement } from "./dom";
import { createGameTabs, gameTabsTemplate, type GameTabId } from "./game-tabs";

const TAB_IDS = ["settings", "kifu", "log"] as const;

function button(id: GameTabId): HTMLButtonElement {
  return queryElement<HTMLButtonElement>(`#tab-${id}`);
}

function panel(id: GameTabId): HTMLDivElement {
  return queryElement<HTMLDivElement>(`#${id}-slot`);
}

function setup() {
  document.body.innerHTML = gameTabsTemplate();
  const onShowKifu = vi.fn(() => expect(panel("kifu").hidden).toBe(false));
  return { tabs: createGameTabs(document, onShowKifu), onShowKifu };
}

function expectSelected(id: GameTabId): void {
  for (const tab of TAB_IDS) {
    const selected = tab === id;
    expect(button(tab).getAttribute("aria-selected")).toBe(String(selected));
    expect(button(tab).tabIndex).toBe(selected ? 0 : -1);
    expect(panel(tab).hidden).toBe(!selected);
  }
}

function pressKey(target: HTMLElement, key: string): KeyboardEvent {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  return event;
}

function click(target: HTMLElement): MouseEvent {
  const event = new MouseEvent("click", { bubbles: true, cancelable: true });
  target.dispatchEvent(event);
  return event;
}

afterEach(() => document.body.replaceChildren());

it("renders the three labeled tabs and their panels with Game selected", () => {
  document.body.innerHTML = gameTabsTemplate();
  const section = queryElement("section.card.game-tabs");
  const tabList = queryElement('.tab-list[role="tablist"]', section);
  expect(section.getAttribute("aria-label")).toBe("対局情報");
  expect(tabList.getAttribute("aria-label")).toBe("対局情報");
  expect(Array.from(tabList.children, (tab) => tab.textContent)).toEqual(["対局", "棋譜・解析", "ログ"]);
  for (const id of TAB_IDS) {
    expect(button(id).getAttribute("role")).toBe("tab");
    expect(button(id).getAttribute("aria-controls")).toBe(panel(id).id);
    expect(panel(id).getAttribute("role")).toBe("tabpanel");
    expect(panel(id).getAttribute("aria-labelledby")).toBe(button(id).id);
    expect(panel(id).tabIndex).toBe(0);
  }
  expect(Array.from(panel("kifu").children)).toEqual([
    queryElement(".kifu-card"), queryElement("#search-slot"), queryElement(".eval-card"),
  ]);
  expect(panel("settings").children).toHaveLength(0);
  expect(panel("log").children).toHaveLength(0);
  expectSelected("settings");
});

it("selects and focuses each clicked tab", () => {
  setup();
  for (const id of ["log", "kifu", "settings"] as const) {
    const target = button(id);
    expect(click(target).defaultPrevented).toBe(true);
    expectSelected(id);
    expect(document.activeElement).toBe(target);
  }
});

it.each([
  ["settings", "ArrowRight", "kifu"],
  ["log", "ArrowRight", "settings"],
  ["kifu", "ArrowLeft", "settings"],
  ["settings", "ArrowLeft", "log"],
  ["log", "Home", "settings"],
  ["settings", "End", "log"],
] as const)("moves from %s to the correct tab on %s (%s)", (from, key, to) => {
  const { tabs } = setup();
  tabs.select(from);
  button(from).focus();

  expect(pressKey(button(from), key).defaultPrevented).toBe(true);
  expectSelected(to);
  expect(document.activeElement).toBe(button(to));
});

it("selects Kifu by default and remembers Log across visits to Game", () => {
  const { tabs } = setup();

  tabs.selectPlayTab();
  expectSelected("kifu");
  button("log").click();
  tabs.select("settings");
  tabs.selectPlayTab();
  expectSelected("log");
});

it("notifies once per transition to the visible Kifu panel", () => {
  const { tabs, onShowKifu } = setup();
  expect(onShowKifu).not.toHaveBeenCalled();

  tabs.select("kifu");
  expect(onShowKifu).toHaveBeenCalledTimes(1);
  tabs.select("kifu");
  button("kifu").click();
  tabs.selectPlayTab();
  tabs.select("log");
  expect(onShowKifu).toHaveBeenCalledTimes(1);

  pressKey(button("log"), "ArrowLeft");
  expect(onShowKifu).toHaveBeenCalledTimes(2);
});

it("moves focus to the newly selected tab only when focus was on the outgoing tab or inside its panel", () => {
  const { tabs } = setup();
  const outside = document.createElement("button");
  const inside = document.createElement("button");
  document.body.prepend(outside);
  panel("settings").append(inside);

  outside.focus();
  tabs.selectPlayTab();
  expectSelected("kifu");
  expect(document.activeElement).toBe(outside);

  tabs.select("settings");
  button("settings").focus();
  tabs.selectPlayTab();
  expectSelected("kifu");
  expect(document.activeElement).toBe(button("kifu"));
  pressKey(button("kifu"), "ArrowRight");
  expectSelected("log");

  tabs.select("settings");
  inside.focus();
  tabs.select("kifu");
  expectSelected("kifu");
  expect(document.activeElement).toBe(button("kifu"));
});

it("leaves sibling and nested tab lists and their events alone", () => {
  document.body.innerHTML = `
    <nav role="tablist">
      <a role="tab" aria-selected="true" tabindex="0">Play</a>
      <a id="watch-link" role="tab" aria-selected="false" tabindex="-1">Watch</a>
    </nav>
    ${gameTabsTemplate()}
  `;
  panel("settings").innerHTML = `
    <div role="tablist">
      <button role="tab" aria-selected="true" tabindex="0">Basic</button>
      <button id="extra-rules" role="tab" aria-selected="false" tabindex="-1">Extra</button>
    </div>
  `;
  createGameTabs(document, vi.fn());
  const otherTabs = [queryElement<HTMLElement>("#watch-link"), queryElement<HTMLElement>("#extra-rules")];
  for (const tab of otherTabs) {
    tab.focus();
    expect(pressKey(tab, "End").defaultPrevented).toBe(false);
    expect(click(tab).defaultPrevented).toBe(false);
    expect(document.activeElement).toBe(tab);
    expectSelected("settings");
  }

  button("log").click();
  expectSelected("log");
  for (const tab of otherTabs) {
    expect(tab.getAttribute("aria-selected")).toBe("false");
    expect(tab.tabIndex).toBe(-1);
    expect(tab.previousElementSibling?.getAttribute("aria-selected")).toBe("true");
  }
});

it("uses English when the language is set after importing the module", async () => {
  vi.resetModules();
  const { gameTabsTemplate } = await import("./game-tabs");
  const { setLanguage } = await import("./i18n");
  setLanguage("en");

  document.body.innerHTML = gameTabsTemplate();
  expect(queryElement(".game-tabs").getAttribute("aria-label")).toBe("Game information");
  expect(queryElement('[role="tablist"]').getAttribute("aria-label")).toBe("Game information");
  expect(TAB_IDS.map((id) => button(id).textContent)).toEqual(["Game", "Moves & Analysis", "Log"]);
  expect(queryElement("#kifu-heading").textContent).toBe("Moves");
  expect(queryElement("#eval-heading").textContent).toBe("Evaluation");
});
