import { describe, expect, it } from "vitest";
import { createSearchInfoBySeat, updateSearchInfo } from "./search-display";

describe("search information", () => {
  it("retains the latest value of each field independently for each seat", () => {
    const initial = createSearchInfoBySeat();
    const withBlackDepth = updateSearchInfo(initial, "black", {
      depth: 8,
      nodes: 1_000,
    });
    const updated = updateSearchInfo(withBlackDepth, "black", {
      score: "+125",
      nodes: 2_000,
    });

    expect(updated.black).toEqual({ depth: 8, score: "+125", nodes: 2_000, variations: [] });
    expect(updated.white).toEqual({ variations: [] });
    expect(initial).toEqual({ black: { variations: [] }, white: { variations: [] } });
  });

  it("keeps ranked variations until a new first PV starts a shorter list", () => {
    let info = createSearchInfoBySeat();
    info = updateSearchInfo(info, "black", { depth: 2, multipv: 1, score: "cp 39", pv: "11l11k" });
    info = updateSearchInfo(info, "black", { multipv: 3, score: "cp 2", pv: "3i3h" });
    info = updateSearchInfo(info, "black", { multipv: 2, score: "cp 36", pv: "2l2k" });
    info = updateSearchInfo(info, "black", { multipv: 2, pv: "5l4k" });
    info = updateSearchInfo(info, "black", { multipv: 1, score: "cp 41" });
    info = updateSearchInfo(info, "black", { multipv: 3, score: "cp 0", nodes: 982, nps: 393563 });
    expect(info.black).toEqual({
      depth: 2, score: "cp 41", nodes: 982, nps: 393563,
      variations: [
        { rank: 1, score: "cp 39", pv: "11l11k" },
        { rank: 2, pv: "5l4k" },
        { rank: 3, score: "cp 2", pv: "3i3h" },
      ],
    });
    info = updateSearchInfo(info, "black", { depth: 3, multipv: 1, score: "cp 1", pv: "11l11k 2a2b" });
    expect(info.black.variations).toEqual([{ rank: 1, score: "cp 1", pv: "11l11k 2a2b" }]);
    info = updateSearchInfo(info, "black", { pv: "1i1h" });
    expect(info.black.variations).toEqual([{ rank: 1, pv: "1i1h" }]);
  });
});
