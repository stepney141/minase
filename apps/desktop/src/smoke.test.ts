import { describe, expect, it } from "vitest";
import { APP_DISPLAY_NAME } from "./main";

describe("desktop frontend shell", () => {
  it("exports the canonical display name", () => {
    expect(APP_DISPLAY_NAME).toBe("Minase");
  });
});
