import type { Seat } from "./seat";

export const LANGUAGES = ["ja", "en"] as const;
export type Language = (typeof LANGUAGES)[number];
export type Localized = Readonly<Record<Language, string>>;

let current: Language | undefined;

/**
 * Returns the configured display language.
 * @throws If setLanguage has not been called.
 */
export function language(): Language {
  if (current === undefined) throw new Error("The display language has not been set.");
  return current;
}

/**
 * Sets the display language once, before any text is requested.
 * @throws If the language is already set, even when next is the same language.
 */
export function setLanguage(next: Language): void {
  if (current !== undefined) throw new Error("The display language is already set.");
  current = next;
}

export function tr(text: Localized): string {
  return text[language()];
}

export function seatName(seat: Seat): string {
  return seat === "black" ? tr({ ja: "先手", en: "Black" }) : tr({ ja: "後手", en: "White" });
}
