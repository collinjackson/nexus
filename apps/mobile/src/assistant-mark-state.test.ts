import { describe, expect, it } from "vitest";
import { MARK_STATES, markOpacityOf, markState, OFFLINE_OPACITY } from "./assistant-mark-state";

// A13's five mark states, as Nexus UI's avatar has them (`ui/src/lib/agent-avatar.ts`).

describe("the Assistant's mark", () => {
  it("has the five states the board and the web draw", () => {
    expect(MARK_STATES).toEqual(["idle", "thinking", "typing", "needs-you", "offline"]);
  });

  it("is offline first, then thinking before the first word, typing after it, then needs you, else idle", () => {
    expect(markState({})).toBe("idle");
    expect(markState({ needsYou: true })).toBe("needs-you");
    expect(markState({ draft: { text: "" }, needsYou: true })).toBe("thinking");
    expect(markState({ draft: { text: "Nopa" } })).toBe("typing");
    expect(markState({ offline: true, draft: { text: "Nopa" }, needsYou: true })).toBe("offline");
  });

  it("dims to 38 % offline and only offline", () => {
    expect(MARK_STATES.map(markOpacityOf)).toEqual([1, 1, 1, 1, OFFLINE_OPACITY]);
    expect(OFFLINE_OPACITY).toBe(0.38);
  });
});
