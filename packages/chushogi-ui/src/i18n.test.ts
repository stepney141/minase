import { expect, it, vi } from "vitest";

const TEXT = { ja: "対局", en: "Game" };

// Dynamic imports load a fresh module after resetModules, without the test setup's language.
it("throws when translating before the language is set", async () => {
  vi.resetModules();
  const { tr } = await import("./i18n");

  expect(() => tr(TEXT)).toThrow();
});

it.each([
  ["en", "Game", "Black", "White"],
  ["ja", "対局", "先手", "後手"],
] as const)("uses %s for text and seat names", async (lang, text, black, white) => {
  vi.resetModules();
  const { setLanguage, tr, seatName } = await import("./i18n");

  setLanguage(lang);
  expect(tr(TEXT)).toBe(text);
  expect(seatName("black")).toBe(black);
  expect(seatName("white")).toBe(white);
});

it("rejects a second initialization even with the same language", async () => {
  vi.resetModules();
  const { setLanguage } = await import("./i18n");

  setLanguage("en");
  expect(() => setLanguage("en")).toThrow();
});
