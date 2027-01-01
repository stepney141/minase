import { LANGUAGES, type Language } from "@stepney141/minase-chushogi-ui/i18n";

const DEFAULT_LANGUAGE: Language = "en";

/**
 * Picks the display language: the `lang` URL parameter, then the browser's
 * preferred languages in order, then English.
 */
export function detectLanguage(requested: string | null, preferred: readonly string[]): Language {
  for (const tag of requested === null ? preferred : [requested, ...preferred]) {
    const primary = tag.split("-", 1)[0].toLowerCase();
    const match = LANGUAGES.find((language) => language === primary);
    if (match !== undefined) return match;
  }
  return DEFAULT_LANGUAGE;
}

/** The same page shown in `next`. Switching reloads the page. */
export function languageUrl(href: string, next: Language): string {
  const url = new URL(href);
  url.searchParams.set("lang", next);
  return url.href;
}
