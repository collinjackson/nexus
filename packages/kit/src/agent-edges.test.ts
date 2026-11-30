import { describe, expect, it } from "vitest";
import type { AgentErrand } from "./agent-errands";
import { approvalExpired, caughtUp, offlineLine, OFFLINE_CATCH_UP_LINE, OFFLINE_SEND_LINE, untilExpiry } from "./agent-edges";

const errand = (more: Partial<AgentErrand>): AgentErrand => ({ id: "i1", goal: "Dinner Friday", status: "done", steps: 2, at: "2026-11-17T15:00:00", ...more });

describe("the edge lines (A5, A19)", () => {
  it("says offline sends wait, or that Nexus catches up when nothing waits", () => {
    expect(offlineLine(true)).toBe(OFFLINE_SEND_LINE);
    expect(offlineLine(false)).toBe(OFFLINE_CATCH_UP_LINE);
    expect(OFFLINE_CATCH_UP_LINE).toBe("You’re offline. Nexus will catch up when you’re back.");
  });

  it("is all caught up with nothing that needs the person, counting the errands done today", () => {
    const now = new Date("2026-11-17T18:00:00");
    expect(caughtUp([], now)).toEqual({ lead: "Nothing needs you.", title: "All caught up" });
    const done = [errand({}), errand({ id: "i2" }), errand({ id: "i3", at: "2026-11-15T10:00:00" }), errand({ id: "i4", status: "running" })];
    expect(caughtUp(done, now)).toEqual({ lead: "Nothing needs you.", title: "All caught up", done: "2 errands done today" });
    expect(caughtUp([errand({})], now)?.done).toBe("1 errand done today");
    expect(caughtUp([...done, errand({ id: "i5", status: "needs-you" })], now)).toBeUndefined();
  });

  it("says what did not happen once a write card expired, and nothing before", () => {
    const shown = Date.parse("2026-11-17T08:00:00.000Z");
    const card = { write: { summary: "Comment on an issue" }, expiresAt: "2026-11-17T08:30:00.000Z" };
    expect(approvalExpired(card, shown + 29 * 60_000, shown)).toBeUndefined();
    expect(untilExpiry(card.expiresAt, shown)).toBe(30 * 60_000);
    expect(approvalExpired(card, shown + 30 * 60_000, shown)).toEqual({ line: "No answer in 30 minutes, so I didn’t comment on an issue.", detail: "Nothing was written." });
    expect(approvalExpired({ ...card, write: { summary: "GitHub: push 2 commits." } }, shown + 31 * 60_000)?.line).toBe("No answer in time, so I didn’t GitHub: push 2 commits.");
    expect(approvalExpired({ write: { summary: "Push" } }, shown)).toBeUndefined();
    expect(untilExpiry(card.expiresAt, shown + 31 * 60_000)).toBeUndefined();
  });
});
