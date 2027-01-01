// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { queryElement } from "./dom";
import { seatName } from "./i18n";
import type { Seat } from "./seat";
import { createTimeSettings, quickTimeTemplate, timeSettingsTemplate, type ClockDraft } from "./time-settings";

const QUICK_TIMES = [500, 1000, 3000, "clock"] as const;
type QuickTime = (typeof QUICK_TIMES)[number];

function quick(value: QuickTime): HTMLButtonElement {
  return queryElement<HTMLButtonElement>(`[data-quick-time="${value}"]`);
}

function mode(value: "movetime" | "clock"): HTMLInputElement {
  return queryElement<HTMLInputElement>(`input[name="timeMode"][value="${value}"]`);
}

function input(id: string): HTMLInputElement {
  return queryElement<HTMLInputElement>(`#${id}`);
}

function edit(id: string, value: string): void {
  const field = input(id);
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
}

function expectPressed(active?: QuickTime): void {
  for (const value of QUICK_TIMES) {
    expect(quick(value).getAttribute("aria-pressed")).toBe(String(value === active));
  }
}

function expectFields(active: "movetime" | "clock"): void {
  const clock = active === "clock";
  expect(mode("movetime").checked).toBe(!clock);
  expect(mode("clock").checked).toBe(clock);
  expect(queryElement<HTMLElement>("#clock-fields").hidden).toBe(!clock);
  expect(queryElement<HTMLElement>(".movetime-fields").hidden).toBe(clock);
  for (const field of document.querySelectorAll<HTMLElement>(".movetime-field")) {
    expect(field.hidden).toBe(clock);
  }
}

function setup(engineSeats: readonly Seat[]) {
  document.body.innerHTML = `
    <form class="settings-form">${quickTimeTemplate("思考時間")}</form>
    <dialog id="settings-dialog" class="settings-dialog">${timeSettingsTemplate(engineSeats, seatName)}</dialog>
  `;
  const dialog = queryElement<HTMLDialogElement>("#settings-dialog");
  const onChange = vi.fn();
  const view = createTimeSettings(document, engineSeats, { onChange });
  return { view, onChange, dialog };
}

afterEach(() => document.body.replaceChildren());

it("renders a labeled preset group and errors for the detailed fields", () => {
  document.body.innerHTML = quickTimeTemplate("思考時間") + timeSettingsTemplate(["white"], () => "エンジン");
  const group = queryElement('.quick-settings [role="group"]');
  expect(group.getAttribute("aria-labelledby")).toBe("quick-time-label");
  expect(queryElement("#quick-time-label").textContent).toBe("思考時間");
  expect(Array.from(group.children, (button) => button.textContent)).toEqual(["0.5秒", "1秒", "3秒", "持ち時間制"]);
  expectPressed();
  expectFields("movetime");
  expect(queryElement(".time-settings legend").textContent).toBe("時間方式");
  expect(queryElement(".movetime-field span").textContent).toBe("エンジン ms");
  expect(document.querySelector("#black-movetime")).toBeNull();
  expect(input("white-movetime").value).toBe("1000");
  expect(queryElement("#white-movetime-error").classList.contains("field-error")).toBe(true);
  expect(queryElement("#main-time-error").classList.contains("field-error")).toBe(true);
  expect(queryElement("#byoyomi-error").classList.contains("field-error")).toBe(true);
});

it.each([
  { name: "one engine seat", seats: ["white"] },
  { name: "two engine seats", seats: ["black", "white"] },
] satisfies { name: string; seats: Seat[] }[])("applies each preset with $name", ({ seats }) => {
  const { view, dialog } = setup(seats);
  expectPressed(1000);
  expectFields("movetime");
  expect(view.readClockDraft()).toEqual(["5", "0", "10"]);

  for (const preset of [500, 1000, 3000] as const) {
    quick(preset).click();
    for (const seat of seats) expect(input(`${seat}-movetime`).value).toBe(String(preset));
    expect(view.read()).toEqual({
      kind: "movetime",
      movetimeMs: { black: seats.includes("black") ? preset : 1000, white: preset },
    });
    expectPressed(preset);
    expect(view.formatSummary()).toBe(`${preset}ms`);
  }

  const draft = ["1", "5", "9"] as const;
  view.restoreClockDraft(draft);
  quick("clock").click();
  expect(dialog.open).toBe(false);
  expectFields("clock");
  expectPressed("clock");
  expect(view.readClockDraft()).toEqual(draft);
  expect(view.read()).toEqual({ kind: "clock", mainTimeMs: 65_000, byoyomiMs: 9_000 });
  expect(view.formatSummary()).toBe("持ち時間制 65秒 / 秒読み 9秒");

  quick(500).click();
  expectFields("movetime");
  expectPressed(500);
  expect(view.formatSummary()).toBe("500ms");
  expect(view.readClockDraft()).toEqual(draft);
});

it("clears the preset and summarizes differing, non-preset, and blank fixed times", () => {
  const { view } = setup(["black", "white"]);
  quick(500).click();
  edit("white-movetime", "2000");
  expectPressed();
  expect(view.formatSummary()).toBe("先手 500ms / 後手 2000ms");

  edit("black-movetime", "2000");
  expectPressed();
  expect(view.formatSummary()).toBe("2000ms");

  edit("black-movetime", "500");
  edit("white-movetime", "");
  expectPressed();
  expect(view.read()).toEqual({ kind: "movetime", movetimeMs: { black: 500, white: Number.NaN } });
  expect(view.formatSummary()).toBe("先手 500ms / 後手 未入力");

  edit("black-movetime", "");
  expectPressed();
  expect(view.formatSummary()).toBe("思考時間未入力");

  edit("black-movetime", "3000");
  edit("white-movetime", "3000");
  expectPressed(3000);
  expect(view.formatSummary()).toBe("3000ms");
});

it("reports a blank fixed time for one engine seat", () => {
  const { view } = setup(["black"]);
  edit("black-movetime", "");
  expectPressed();
  expect(view.read()).toEqual({ kind: "movetime", movetimeMs: { black: Number.NaN, white: 1000 } });
  expect(view.formatSummary()).toBe("思考時間未入力");
});

it.each([
  { draft: ["1", "-1", "10"], mainTimeMs: NaN, byoyomiMs: 10_000 },
  { draft: ["1.5", "0", "10"], mainTimeMs: NaN, byoyomiMs: 10_000 },
  { draft: ["0", "1.5", "10"], mainTimeMs: NaN, byoyomiMs: 10_000 },
  { draft: ["", "0", "10"], mainTimeMs: NaN, byoyomiMs: 10_000 },
  { draft: ["1", "0", "-1"], mainTimeMs: 60_000, byoyomiMs: NaN },
  { draft: ["1", "0", "1.5"], mainTimeMs: 60_000, byoyomiMs: NaN },
] satisfies { draft: ClockDraft; mainTimeMs: number; byoyomiMs: number }[])("rejects invalid clock fields in $draft", ({ draft, mainTimeMs, byoyomiMs }) => {
  const { view } = setup(["white"]);
  quick("clock").click();
  view.restoreClockDraft(draft);

  expect(view.read()).toEqual({ kind: "clock", mainTimeMs, byoyomiMs });
  expect(view.formatSummary()).toBe("持ち時間制（時間未入力）");
  expectPressed("clock");
});

it("notifies once per change after syncing the fields and pressed preset", () => {
  const { view, onChange } = setup(["white"]);
  expect(onChange).not.toHaveBeenCalled();
  const observed: Array<[string, string | null, boolean]> = [];
  onChange.mockImplementation(() => {
    const pressed = document.querySelector('[data-quick-time][aria-pressed="true"]');
    observed.push([
      view.formatSummary(), pressed?.getAttribute("data-quick-time") ?? null,
      queryElement("#clock-fields").hasAttribute("hidden"),
    ]);
  });

  edit("white-movetime", "1400");
  quick(500).click();
  mode("clock").click();
  edit("main-minutes", "2");
  edit("main-seconds", "15");
  edit("byoyomi-seconds", "12");
  view.restoreClockDraft(["0", "0", "0"]);
  view.initialize({ kind: "movetime", movetimeMs: { black: 1000, white: 3000 } });

  expect(observed).toEqual([
    ["1400ms", null, true],
    ["500ms", "500", true],
    ["持ち時間制 300秒 / 秒読み 10秒", "clock", false],
    ["持ち時間制 120秒 / 秒読み 10秒", "clock", false],
    ["持ち時間制 135秒 / 秒読み 10秒", "clock", false],
    ["持ち時間制 135秒 / 秒読み 12秒", "clock", false],
    ["持ち時間制 0秒 / 秒読み 0秒", "clock", false],
    ["3000ms", "3000", true],
  ]);
});

it.each([
  {
    method: "manual input",
    enter: () => edit("white-movetime", "1750"),
    expected: { kind: "movetime" as const, movetimeMs: { black: 3000, white: 1750 } },
    summary: "先手 3000ms / 後手 1750ms",
    pressed: undefined,
  },
  {
    method: "a quick button",
    enter: () => quick(500).click(),
    expected: { kind: "movetime" as const, movetimeMs: { black: 500, white: 500 } },
    summary: "500ms",
    pressed: 500 as const,
  },
])("preserves fixed times edited via $method per seat during initialization", ({ enter, expected, summary, pressed }) => {
  const { view, onChange } = setup(["black", "white"]);
  enter();
  onChange.mockClear();

  view.initialize({ kind: "movetime", movetimeMs: { black: 3000, white: 3000 } }, true);
  expect(view.read()).toEqual(expected);
  expect(view.formatSummary()).toBe(summary);
  expectPressed(pressed);
  expect(onChange).toHaveBeenCalledTimes(1);
});

it("escapes caller-supplied quick and movetime labels as text", () => {
  document.body.innerHTML =
    quickTimeTemplate("Time <local> & \"quoted\"") +
    timeSettingsTemplate(["white"], () => "Engine <local>");
  expect(queryElement("#quick-time-label").textContent).toBe("Time <local> & \"quoted\"");
  expect(queryElement(".movetime-field span").textContent).toBe("Engine <local> ms");
});

it("initializes unedited fixed times while preserving the selected clock mode", () => {
  const { view } = setup(["black", "white"]);
  quick("clock").click();
  const declared = { kind: "movetime", movetimeMs: { black: 500, white: 1000 } } as const;

  view.initialize(declared, true);
  expectFields("clock");
  expectPressed("clock");

  mode("movetime").click();
  expectFields("movetime");
  expectPressed();
  expect(view.read()).toEqual(declared);
});

it("initializes a clock from milliseconds and round-trips the whole seconds", () => {
  const { view, onChange } = setup(["white"]);
  const clock = { kind: "clock", mainTimeMs: 125_000, byoyomiMs: 7_000 } as const;
  view.initialize(clock);

  expectFields("clock");
  expectPressed("clock");
  expect(view.readClockDraft()).toEqual(["2", "5", "7"]);
  expect(view.read()).toEqual(clock);
  expect(onChange).toHaveBeenCalledTimes(1);
});

it("keeps fractional seconds from initialization available for validation", () => {
  const { view } = setup(["white"]);
  view.initialize({ kind: "clock", mainTimeMs: 125_500, byoyomiMs: 7_500 });

  expect(view.readClockDraft()).toEqual(["2", "5.5", "7.5"]);
  expect(view.read()).toEqual({ kind: "clock", mainTimeMs: NaN, byoyomiMs: NaN });
});

it("restores the raw clock draft, including an empty field, while keeping the time mode", () => {
  const { view } = setup(["white"]);
  view.restoreClockDraft(["04", "", "009"]);
  expectFields("movetime");
  expect(view.readClockDraft()).toEqual(["04", "", "009"]);

  quick("clock").click();
  expect(view.read()).toEqual({ kind: "clock", mainTimeMs: NaN, byoyomiMs: 9000 });
});

it("locks and unlocks all time controls, including the inactive clock inputs", () => {
  const { view, onChange } = setup(["black", "white"]);
  const controls = [
    ...QUICK_TIMES.map(quick), mode("movetime"), mode("clock"),
    input("black-movetime"), input("white-movetime"),
    input("main-minutes"), input("main-seconds"), input("byoyomi-seconds"),
  ];
  view.setLocked(true);
  for (const control of controls) expect(control.disabled).toBe(true);
  view.setLocked(false);
  for (const control of controls) expect(control.disabled).toBe(false);
  expect(onChange).not.toHaveBeenCalled();
});

it("requires at least one engine seat and a known selected time mode", () => {
  const { view, onChange } = setup(["white"]);
  expect(() => timeSettingsTemplate([], seatName)).toThrow();
  expect(() => createTimeSettings(document, [], { onChange })).toThrow();
  const radio = mode("movetime");
  radio.checked = false;
  expect(() => view.read()).toThrow();
  radio.value = "invalid";
  radio.checked = true;
  expect(() => view.read()).toThrow();
});

it("uses English for templates and summaries when the language is set after import", async () => {
  vi.resetModules();
  const { createTimeSettings, quickTimeTemplate, timeSettingsTemplate } = await import("./time-settings");
  const { setLanguage, seatName } = await import("./i18n");
  setLanguage("en");
  document.body.innerHTML = quickTimeTemplate("Thinking time") + timeSettingsTemplate(["black", "white"], seatName);
  const view = createTimeSettings(document, ["black", "white"], { onChange: vi.fn() });

  expect(queryElement("#quick-time-label").textContent).toBe("Thinking time");
  expect(QUICK_TIMES.map((value) => quick(value).textContent)).toEqual(["0.5 s", "1 s", "3 s", "Clock"]);
  expect(queryElement(".time-settings legend").textContent).toBe("Time control");
  expect(mode("movetime").nextElementSibling?.textContent).toBe("Fixed time per move");
  expect(mode("clock").nextElementSibling?.textContent).toBe("Clock");
  expect(Array.from(document.querySelectorAll("#clock-fields label span"), (span) => span.textContent))
    .toEqual(["Main time minutes", "Main time seconds", "Byoyomi seconds"]);
  expect(queryElement(".movetime-field span").textContent).toBe("Black ms");

  quick(500).click();
  edit("white-movetime", "2000");
  expect(view.formatSummary()).toBe("Black 500ms / White 2000ms");
  edit("white-movetime", "");
  expect(view.formatSummary()).toBe("Black 500ms / White not entered");
  edit("black-movetime", "");
  expect(view.formatSummary()).toBe("Thinking time not entered");

  quick("clock").click();
  expect(view.formatSummary()).toBe("Clock 300s / byoyomi 10s");
  edit("main-seconds", "");
  expect(view.formatSummary()).toBe("Clock (time not entered)");
});
