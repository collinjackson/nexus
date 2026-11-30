import type { AgentWatch } from "@nexus/kit/agent-watches";
import { describe, expect, it } from "vitest";
import { ACTS, activeLine, firingLine, watchesProblem, watchFacts, watchTitle } from "./assistant-watches";

// The Assistant's watches on the phone (A3): the list and one watch, in the kit's words.

const WATCH: AgentWatch = {
  id: "w1",
  target: { kind: "pull", repo: "nexus-xyz/cortex-sim", number: 482 },
  every: true,
  cadence: "often",
  until: "2026-11-17T09:12:00.000Z",
  tells: ["push", "thread"],
  quietHours: true,
  paused: false,
  since: "2026-11-03T09:12:00.000Z",
  said: "tell me when PR #482 passes",
  link: "https://github.com/nexus-xyz/cortex-sim/pull/482",
  lastFired: null,
};

describe("Watches", () => {
  it("counts the active ones, and names each by its target and repository", () => {
    expect(activeLine([WATCH, { ...WATCH, id: "w2", paused: true }, { ...WATCH, id: "w3", ended: "2026-11-04T00:00:00.000Z" }])).toBe("1 active");
    expect(watchTitle(WATCH)).toBe("PR #482 · cortex-sim");
    expect(watchTitle({ target: { kind: "spend", over: "50" } })).toBe("Spend over $50");
  });

  it("lists A3·a's facts, ending with what it acts on", () => {
    const facts = watchFacts(WATCH, Date.parse("2026-11-03T09:12:00.000Z"));
    expect(facts.map((fact) => fact.label)).toEqual(["When", "Checks", "Until", "Tells you", "Acts"]);
    expect(facts.map((fact) => fact.value)).toEqual(["Each change, until it merges", "As it happens · GitHub", "It merges, or 14 days", "Push and the Assistant’s thread", ACTS]);
  });

  it("says what a firing saw and where it told you, and why a call failed", () => {
    expect(firingLine(WATCH, { at: "2026-11-04T12:38:00.000Z", from: "open", to: "merged", told: ["push"] })).toBe("Merged · Told you · push");
    expect(watchesProblem({ kind: "failed", status: 409, error: "watches_full" })).toBe("You keep 10 watches already. Delete one first.");
  });
});
