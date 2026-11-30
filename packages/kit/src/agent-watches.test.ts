import { describe, expect, it } from "vitest";
import {
  agentWatchOf,
  firingTold,
  firingWhat,
  keepBody,
  noticeWatchProposal,
  watchChangeOf,
  watchChecks,
  watchDetailOf,
  watchesRead,
  watchListLine,
  watchListOf,
  watchProposalOf,
  watchName,
  watchPlace,
  watchTellsText,
  watchUntilText,
  watchWhen,
  type AgentWatch,
  type AgentWatchProposal,
} from "./agent-watches";

const WATCH: AgentWatch = {
  id: "w1",
  target: { kind: "pull", repo: "nexus-xyz/cortex-sim", number: 482 },
  title: "Decoder: GRU head",
  every: true,
  cadence: "often",
  until: "2026-11-17T09:12:00.000Z",
  tells: ["push", "thread"],
  quietHours: true,
  paused: false,
  since: "2026-11-03T09:12:00.000Z",
  said: "tell me when PR #482 passes or Ana comments",
  link: "https://github.com/nexus-xyz/cortex-sim/pull/482",
  lastFired: { at: "2026-11-04T12:38:00.000Z", from: "open", to: "merged", told: ["push"] },
};

const PROPOSAL: AgentWatchProposal = {
  target: { kind: "pull", repo: "nexus-xyz/cortex-sim", number: 482 },
  title: "Decoder: GRU head",
  every: false,
  said: "tell me when https://github.com/nexus-xyz/cortex-sim/pull/482 merges",
  cadence: "often",
  days: 14,
  tells: ["push", "thread"],
  quietHours: true,
};

describe("watches (A3)", () => {
  it("reads a watch strictly", () => {
    expect(agentWatchOf(WATCH)).toEqual(WATCH);
    expect(agentWatchOf({ ...WATCH, lastFired: null })).toEqual({ ...WATCH, lastFired: null });
    expect(agentWatchOf({ ...WATCH, target: { kind: "spend", over: "50" } })?.target).toEqual({ kind: "spend", over: "50" });
    for (const bad of [
      { ...WATCH, id: "x1" },
      { ...WATCH, cadence: "always" },
      { ...WATCH, tells: [] },
      { ...WATCH, tells: ["sms"] },
      { ...WATCH, target: { kind: "pull", repo: "../x", number: 1 } },
      { ...WATCH, target: { kind: "spend", over: "0" } },
      { ...WATCH, target: { kind: "spend", over: "$5" } },
      { ...WATCH, link: "javascript:alert(1)" },
      { ...WATCH, until: "tomorrow" },
      { ...WATCH, paused: "no" },
      { ...WATCH, lastFired: { at: "x", to: "merged", told: [] } },
    ]) {
      expect(agentWatchOf(bad)).toBeUndefined();
    }
  });

  it("reads the list and the detail, and leaves out a part that does not read", () => {
    expect(watchListOf({ watches: [WATCH, { id: "bad" }], max: 10 })).toEqual({ watches: [WATCH], max: 10 });
    expect(watchListOf({ watches: "no", max: 10 })).toBeUndefined();
    const firing = { at: "2026-11-04T08:02:00.000Z", to: "open", told: [] };
    expect(watchDetailOf({ watch: WATCH, history: [firing, { at: 1 }] })).toEqual({ watch: WATCH, history: [firing] });
    expect(watchDetailOf({ watch: {}, history: [] })).toBeUndefined();
  });

  it("reads off for a 404 or 503 watches_off, and a failure with its code otherwise", () => {
    expect(watchesRead(200, { watches: [], max: 10 }, watchListOf)).toEqual({ kind: "ok", value: { watches: [], max: 10 } });
    expect(watchesRead(404, {}, watchListOf)).toEqual({ kind: "off" });
    expect(watchesRead(503, { error: "watches_off" }, watchListOf)).toEqual({ kind: "off" });
    expect(watchesRead(404, { error: "watch_gone", detail: "gone" }, watchListOf)).toEqual({ kind: "failed", status: 404, error: "watch_gone", detail: "gone" });
    expect(watchesRead(409, { error: "link_needed" }, watchListOf)).toEqual({ kind: "failed", status: 409, error: "link_needed" });
    expect(watchesRead(200, { watches: 1 }, watchListOf)).toEqual({ kind: "failed", status: 502 });
  });

  it("reads the chat's proposal, and Keep sends it without its title", () => {
    const message = { kind: "notice", topic: "watches", state: "proposed", text: "Sure. Here’s the watch.", watch: PROPOSAL };
    expect(noticeWatchProposal(message)).toEqual(PROPOSAL);
    expect(noticeWatchProposal({ ...message, state: "on" })).toBeUndefined();
    expect(noticeWatchProposal({ kind: "answer" })).toBeUndefined();
    expect(noticeWatchProposal({ ...message, watch: { ...PROPOSAL, days: 31 } })).toBeUndefined();
    const { title: _title, ...rest } = PROPOSAL;
    expect(keepBody(PROPOSAL)).toEqual(rest);
  });

  it("reads a change strictly", () => {
    expect(watchChangeOf({ paused: true })).toEqual({ paused: true });
    expect(watchChangeOf({ cadence: "daily", days: 7, tells: ["thread", "push"], quietHours: false, every: true })).toEqual({ cadence: "daily", days: 7, tells: ["push", "thread"], quietHours: false, every: true });
    for (const bad of [{}, [], { cadence: "weekly" }, { days: 0 }, { days: 31 }, { tells: [] }, { paused: "yes" }, { other: 1 }]) {
      expect("error" in watchChangeOf(bad)).toBe(true);
    }
  });

  it("says each row as the board does", () => {
    expect(watchName(WATCH.target)).toBe("PR #482");
    expect(watchPlace(WATCH.target)).toBe("cortex-sim");
    expect(watchName({ kind: "spend", over: "15000" })).toBe("Spend over $15000");
    expect(watchWhen(WATCH)).toBe("Each change, until it merges");
    expect(watchWhen({ ...WATCH, every: false })).toBe("It merges or closes");
    expect(watchChecks(WATCH)).toBe("As it happens · GitHub");
    expect(watchUntilText(WATCH, Date.parse("2026-11-03T09:12:00.000Z"))).toBe("It merges, or 14 days");
    expect(watchTellsText(["push", "thread"])).toBe("Push and the Assistant’s thread");
    expect(watchTellsText(["thread"])).toBe("The Assistant’s thread");
    expect(firingWhat(WATCH.target, { to: "merged" })).toBe("Merged");
    expect(firingWhat({ kind: "spend", over: "50" }, { to: "52.10" })).toBe("Spend reached $52.10");
    expect(firingTold({ told: ["push", "thread"] })).toBe("Told you · push, thread");
  });

  it("needs push in what the person keeps or sets, since the thread alone tells no one", () => {
    expect(watchProposalOf({ ...PROPOSAL, tells: ["thread"] })).toBeUndefined();
    expect(watchProposalOf({ ...PROPOSAL, tells: ["push", "thread"] })).toBeDefined();
    expect(watchChangeOf({ tells: ["thread"] })).toHaveProperty("error");
    expect(watchChangeOf({ tells: ["push"] })).toEqual({ tells: ["push"] });
  });

  it("reads an ended watch, and the list says Ended", () => {
    const ended = agentWatchOf({ ...WATCH, ended: "2026-11-12T10:00:00.000Z" });
    expect(ended?.ended).toBe("2026-11-12T10:00:00.000Z");
    expect(watchListLine(ended!)).toBe("Ended");
    expect(agentWatchOf({ ...WATCH, ended: "soon" })).toBeUndefined();
  });
});
