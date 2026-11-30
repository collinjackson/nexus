/**
 * The Assistant's personality (board A17): four presets and the controls they set. A preset is only a value
 * for each control. The profile keeps the tone the person picked, and each control they moved away from it; a control
 * that matches the tone's value is stored as `null`, so it follows the preset. Tone only: it never changes facts,
 * numbers or what needs the person's approval.
 *
 * The agents core reads it for the system prompt, and Nexus UI's Account › Assistant page for its controls.
 */
import type { AgentProfile, AgentTone } from "./api";

/** A tone that is a preset: every tone but `custom`, which leaves the tone to the instructions. */
export type PresetTone = Exclude<AgentTone, "custom">;

/** The controls, each set. */
export interface Personality {
  /** 0 brief to 100 detailed. */
  length: number;
  /** 0 casual to 100 formal. */
  formality: number;
  /** 0 none to 100 some. */
  humour: number;
  /** Emoji in its answers. Off in every preset. */
  emoji: boolean;
  /** Shorter by text and push than in the app. On in every preset. */
  shortTexts: boolean;
}

export type PersonalityControl = keyof Personality;

export const PERSONALITY_CONTROLS: readonly PersonalityControl[] = ["length", "formality", "humour", "emoji", "shortTexts"];

/** The presets, in A17's order. Calm is the default. */
export const PRESET_TONES: readonly PresetTone[] = ["calm", "warm", "direct", "lively"];

export const DEFAULT_TONE: PresetTone = "calm";

/** Each preset's controls. Calm's are A17·a's sliders; the others follow each preset's line. */
export const PRESETS: Readonly<Record<PresetTone, Readonly<Personality>>> = {
  // Even and brief.
  calm: { length: 30, formality: 45, humour: 20, emoji: false, shortTexts: true },
  // Friendly, a little more said.
  warm: { length: 55, formality: 35, humour: 35, emoji: false, shortTexts: true },
  // Just the facts, shortest.
  direct: { length: 10, formality: 55, humour: 0, emoji: false, shortTexts: true },
  // Lighter, with some humour.
  lively: { length: 45, formality: 20, humour: 70, emoji: false, shortTexts: true },
};

/** The part of a profile the personality reads. */
export type PersonalityFields = Partial<Pick<AgentProfile, "tone" | PersonalityControl>>;

export function isPresetTone(tone: AgentTone | null | undefined): tone is PresetTone {
  return tone !== null && tone !== undefined && tone !== "custom" && tone in PRESETS;
}

/** A control's value on the 0 to 100 scale: a whole number, clamped. */
export function controlValue(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, Math.round(value)));
}

/**
 * Each control the profile sets, else its tone's. A profile with no tone, or `custom`, fills only the controls it
 * sets: the rest are the agent's own.
 */
export function personalityOf(profile: PersonalityFields | undefined): Partial<Personality> {
  const preset = isPresetTone(profile?.tone) ? PRESETS[profile.tone] : undefined;
  const out: Partial<Personality> = {};
  for (const key of ["length", "formality", "humour"] as const) {
    const value = profile?.[key];
    if (typeof value === "number") out[key] = controlValue(value);
    else if (preset) out[key] = preset[key];
  }
  for (const key of ["emoji", "shortTexts"] as const) {
    const value = profile?.[key];
    if (typeof value === "boolean") out[key] = value;
    else if (preset) out[key] = preset[key];
  }
  return out;
}

/** Every control, for a page that shows them all: the profile's, else its tone's, else Calm's. */
export function fullPersonality(profile: PersonalityFields | undefined): Personality {
  return { ...PRESETS[DEFAULT_TONE], ...personalityOf(profile) };
}

/** The preset whose controls are exactly these, if any. */
export function presetOf(personality: Personality): PresetTone | undefined {
  return PRESET_TONES.find((tone) => PERSONALITY_CONTROLS.every((key) => PRESETS[tone][key] === personality[key]));
}

/** What a profile stores for `tone` and `personality`: each control that matches the tone's value is `null`. */
export function personalityFields(tone: PresetTone, personality: Personality): Required<PersonalityFields> {
  const preset = PRESETS[tone];
  const kept = <K extends PersonalityControl>(key: K): Personality[K] | null => {
    const value = key === "emoji" || key === "shortTexts" ? personality[key] : controlValue(personality[key] as number);
    return value === preset[key] ? null : (value as Personality[K]);
  };
  return { tone, length: kept("length"), formality: kept("formality"), humour: kept("humour"), emoji: kept("emoji"), shortTexts: kept("shortTexts") };
}
