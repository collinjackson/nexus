import { CoreError, type AgentProfile } from "@nexus/kit";
import { PRESETS } from "@nexus/kit/personality";
import { describe, expect, it } from "vitest";
import { changed, initialState, ownProfile, PRESET_CARDS, previewOf, saveProblem, saveRequest, SLIDERS, sliderValue, stepped, toneLabel } from "./assistant-personality";

// Account › Assistant › Personality on the phone (A17·a): four presets, the controls, a preview, and Save.

const profile = (more: Partial<AgentProfile> = {}): AgentProfile => ({
  id: "ap_1",
  owner: "person",
  ownerId: "u_1",
  name: "Nexus",
  avatar: null,
  tone: "warm",
  greeting: "Hi Ada",
  language: "en",
  labels: ["home"],
  instructions: "Call me Ada.",
  tools: null,
  proactivity: "ask_first",
  createdBy: "u_1",
  createdAt: "2026-11-01T00:00:00Z",
  updatedAt: "2026-11-01T00:00:00Z",
  ...more,
});

describe("Personality", () => {
  it("offers A17·a's four presets and its five controls", () => {
    expect(PRESET_CARDS.map((card) => card.label)).toEqual(["Calm", "Warm", "Direct", "Lively"]);
    expect(SLIDERS.map((slider) => [slider.label, slider.low, slider.high])).toEqual([
      ["Length", "Brief", "Detailed"],
      ["Formality", "Casual", "Formal"],
      ["Humour", "None", "Some"],
    ]);
  });

  it("starts from the person's own profile, else Calm", () => {
    expect(ownProfile([profile({ owner: "team" }), profile({ id: "ap_2" })])?.id).toBe("ap_2");
    expect(initialState(undefined)).toEqual({ tone: "calm", personality: PRESETS.calm });
    expect(initialState(profile({ humour: 90 }))).toEqual({ tone: "warm", personality: { ...PRESETS.warm, humour: 90 } });
    expect(toneLabel(initialState(profile({ tone: "custom" })).tone)).toBe("Custom");
  });

  it("writes A17·b's line for each preset, and a shorter one by text", () => {
    expect(previewOf(PRESETS.calm, "Maya")).toEqual({ app: "Morning, Maya. PR #482’s checks failed overnight: two decoder tests. Want me to fix them?", text: "PR #482 failed overnight. Fix it?" });
    expect(previewOf(PRESETS.direct).app).toBe("PR #482: 2 decoder tests failed overnight. Fix them?");
    expect(previewOf({ ...PRESETS.calm, shortTexts: false }).text).toBe(previewOf(PRESETS.calm).app);
  });

  it("keeps every other field on Save, and stores a control on its preset's value as null", () => {
    const own = profile();
    const request = saveRequest(own, "warm", { ...PRESETS.warm, humour: 90 });
    expect(request).toEqual({
      kind: "set",
      id: "ap_1",
      body: { name: "Nexus", avatar: null, greeting: "Hi Ada", language: "en", labels: ["home"], instructions: "Call me Ada.", tools: null, proactivity: "ask_first", tone: "warm", length: null, formality: null, humour: 90, emoji: null, shortTexts: null },
    });
    expect(saveRequest(undefined, "direct", PRESETS.direct)).toMatchObject({ kind: "create", body: { name: "Nexus", tone: "direct" } });
  });

  it("knows a change, moves a slider in whole steps, and says why a save failed", () => {
    const saved = initialState(undefined);
    expect(changed(saved, "calm", PRESETS.calm)).toBe(false);
    expect(changed(saved, "warm", PRESETS.calm)).toBe(true);
    expect([sliderValue(0.333), sliderValue(-1), sliderValue(2), stepped(95, 1), stepped(3, -1)]).toEqual([33, 0, 100, 100, 0]);
    expect(saveProblem(new CoreError(403, "no"))).toBe("You may not change the Assistant's settings here.");
    expect(saveProblem(new Error("boom"))).toBe("Your settings were not saved. Try again.");
  });
});
