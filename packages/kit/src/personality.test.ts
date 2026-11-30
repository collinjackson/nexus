import { describe, expect, it } from "vitest";
import { controlValue, fullPersonality, personalityFields, personalityOf, PRESET_TONES, PRESETS, presetOf } from "./personality";

describe("the Assistant's personality (A17)", () => {
  it("has four presets that differ, Calm the default with A17·a's sliders, emoji off and shorter texts on", () => {
    expect(PRESET_TONES).toEqual(["calm", "warm", "direct", "lively"]);
    expect(PRESETS.calm).toEqual({ length: 30, formality: 45, humour: 20, emoji: false, shortTexts: true });
    for (const tone of PRESET_TONES) {
      expect(PRESETS[tone].emoji).toBe(false);
      expect(PRESETS[tone].shortTexts).toBe(true);
      expect(presetOf(PRESETS[tone])).toBe(tone);
    }
    expect(PRESETS.direct.length).toBeLessThan(PRESETS.calm.length);
    expect(PRESETS.lively.humour).toBeGreaterThan(PRESETS.warm.humour);
  });

  it("reads each control the profile sets, else its tone's", () => {
    expect(personalityOf({ tone: "warm" })).toEqual(PRESETS.warm);
    expect(personalityOf({ tone: "warm", length: 80, emoji: true })).toEqual({ ...PRESETS.warm, length: 80, emoji: true });
    expect(personalityOf({ tone: "direct", length: null, shortTexts: false })).toEqual({ ...PRESETS.direct, shortTexts: false });
  });

  it("fills nothing for no tone or custom, beyond what the profile sets", () => {
    expect(personalityOf(undefined)).toEqual({});
    expect(personalityOf({ tone: null })).toEqual({});
    expect(personalityOf({ tone: "custom", humour: 0 })).toEqual({ humour: 0 });
    expect(fullPersonality({ tone: "custom", humour: 90 })).toEqual({ ...PRESETS.calm, humour: 90 });
  });

  it("keeps a control on the 0 to 100 scale, as a whole number", () => {
    expect([controlValue(-5), controlValue(42.4), controlValue(130), controlValue(Number.NaN)]).toEqual([0, 42, 100, 0]);
    expect(personalityOf({ length: 101.7 })).toEqual({ length: 100 });
  });

  it("stores a control that matches the tone as null, so it follows the preset", () => {
    expect(personalityFields("calm", PRESETS.calm)).toEqual({ tone: "calm", length: null, formality: null, humour: null, emoji: null, shortTexts: null });
    expect(personalityFields("lively", { ...PRESETS.lively, length: 61, emoji: true })).toEqual({ tone: "lively", length: 61, formality: null, humour: null, emoji: true, shortTexts: null });
    expect(presetOf({ ...PRESETS.calm, humour: 21 })).toBeUndefined();
  });
});
