import { expect, it } from "vitest";
import { detectLanguage, languageUrl } from "./i18n";

it("prefers the lang URL parameter over the browser languages", () => {
  expect(detectLanguage("en", ["ja-JP"])).toBe("en");
  expect(detectLanguage("ja", ["en-US"])).toBe("ja");
});

it("takes the first supported browser language by its primary subtag", () => {
  expect(detectLanguage(null, ["fr-FR", "ja-JP", "en-US"])).toBe("ja");
  expect(detectLanguage(null, ["EN-gb", "ja"])).toBe("en");
});

it("skips an unsupported lang parameter and uses English when nothing matches", () => {
  expect(detectLanguage("de", ["ja"])).toBe("ja");
  expect(detectLanguage(null, ["fr-FR", "de"])).toBe("en");
  expect(detectLanguage(null, [])).toBe("en");
});

it("switches the language without dropping the rest of the URL", () => {
  expect(languageUrl("https://example.test/minase-chushogi-wasm/?lang=ja&x=1#top", "en"))
    .toBe("https://example.test/minase-chushogi-wasm/?lang=en&x=1#top");
  expect(languageUrl("https://example.test/minase-chushogi-wasm/", "ja"))
    .toBe("https://example.test/minase-chushogi-wasm/?lang=ja");
});
