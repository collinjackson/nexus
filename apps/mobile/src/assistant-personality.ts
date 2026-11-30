/**
 * Account › Assistant › Personality on the phone (A17·a, AIPDAsstPersona), without React Native: the person's own
 * profile, the preview that rewrites as the controls move, what Save sends, and what a failed save says. It follows
 * Nexus UI's page (`ui/src/components/nexus-ui/assistant-personality.ts`). The presets and the controls are the kit's
 * (`@nexus/kit/personality`); the agents core reads the same values for its prompt. Tone only: it never changes
 * facts, numbers or what needs the person's approval.
 */
import { CoreError, type AgentProfile, type CreateAgentProfileRequest, type SetAgentProfileRequest } from "@nexus/kit";
import { controlValue, DEFAULT_TONE, fullPersonality, isPresetTone, personalityFields, type Personality, type PresetTone } from "@nexus/kit/personality";

/** The preset cards, in A17·a's order and words. */
export const PRESET_CARDS: readonly { tone: PresetTone; label: string; line: string }[] = [
  { tone: "calm", label: "Calm", line: "Even and brief. The default." },
  { tone: "warm", label: "Warm", line: "Friendly, a little more said." },
  { tone: "direct", label: "Direct", line: "Just the facts, shortest." },
  { tone: "lively", label: "Lively", line: "Lighter, with some humour." },
];

/** The three sliders, each 0 to 100, with A17·a's end labels. Emoji and Texts are the other two controls. */
export const SLIDERS: readonly { key: "length" | "formality" | "humour"; label: string; low: string; high: string }[] = [
  { key: "length", label: "Length", low: "Brief", high: "Detailed" },
  { key: "formality", label: "Formality", low: "Casual", high: "Formal" },
  { key: "humour", label: "Humour", low: "None", high: "Some" },
];

/** What one slider step moves: VoiceOver's and TalkBack's swipe up and down. */
export const SLIDER_STEP = 10;

/** The tone the page saves: a preset, or `custom` when the profile's tone is left to its instructions. */
export type PageTone = PresetTone | "custom";

/** The person's own personal agent: the list holds only theirs among personal agents. */
export function ownProfile(profiles: readonly AgentProfile[] | null | undefined): AgentProfile | undefined {
  return profiles?.find((profile) => profile.owner === "person");
}

/** What the page starts from: the profile's tone and controls, else Calm. */
export function initialState(own: AgentProfile | undefined): { tone: PageTone; personality: Personality } {
  const tone: PageTone = own?.tone === "custom" ? "custom" : isPresetTone(own?.tone) ? own.tone : DEFAULT_TONE;
  return { tone, personality: fullPersonality(own) };
}

/** The tone's label: the preset's, or "Custom". Account › Assistant shows it beside Personality. */
export function toneLabel(tone: PageTone): string {
  return PRESET_CARDS.find((card) => card.tone === tone)?.label ?? "Custom";
}

/** A slider's value after a drag to `fraction` of its track (0 to 1), or a step up or down. */
export function sliderValue(fraction: number): number {
  return controlValue(fraction * 100);
}
export const stepped = (value: number, direction: 1 | -1): number => controlValue(value + direction * SLIDER_STEP);

const lengthBand = (value: number) => (value < 25 ? "brief" : value < 50 ? "short" : value < 75 ? "more" : "detailed");
const formalityBand = (value: number) => (value < 40 ? "casual" : value <= 66 ? "neutral" : "formal");
const EMOJI = " 🛠️";

/**
 * A17·b's message in this personality: the in-app line, and the one a text or a push carries. Each preset gives its
 * own line of A17·b (`firstName` in place of Maya). Every version says the same facts and asks the same question.
 */
export function previewOf(personality: Personality, firstName?: string): { app: string; text: string } {
  const length = lengthBand(personality.length);
  const formality = formalityBand(personality.formality);
  const humour = personality.humour >= 50 && formality !== "formal";
  const named = firstName ? `, ${firstName}` : "";

  let greeting = "";
  if (length !== "brief") {
    if (formality === "formal") greeting = `Good morning${named}.`;
    else if (formality === "casual") greeting = humour ? "Morning!" : `Morning${named}!`;
    else greeting = `Morning${named}.`;
  }

  let body: string;
  if (length === "brief") body = "PR #482: 2 decoder tests failed overnight.";
  else if (humour) body = "PR #482 tripped on two decoder tests overnight.";
  else if (length === "short") body = "PR #482’s checks failed overnight: two decoder tests.";
  else if (formality === "formal") body = "Two decoder tests failed overnight on PR #482.";
  else body = "Small bump overnight: two decoder tests failed on PR #482.";
  if (length === "detailed" && !humour) body = body.replace(/\.$/, ", and the other checks passed.");

  let ask: string;
  if (length === "brief") ask = formality === "formal" ? "Shall I fix them?" : "Fix them?";
  else if (humour) ask = "Want me to sort it before your coffee’s cold?";
  else if (length === "short") ask = formality === "formal" ? "Would you like me to fix them?" : "Want me to fix them?";
  else if (length === "more") ask = "I can fix them before your 10:30 if you like.";
  else ask = "I can fix them before your 10:30 if you like, and show you the change first.";

  const emoji = personality.emoji ? EMOJI : "";
  const app = [greeting, body, ask].filter(Boolean).join(" ") + emoji;
  const text = personality.shortTexts ? `PR #482 failed overnight. ${formality === "formal" ? "Shall I fix it?" : "Fix it?"}${emoji}` : app;
  return { app, text };
}

export type SaveRequest = { kind: "create"; body: CreateAgentProfileRequest } | { kind: "set"; id: string; body: SetAgentProfileRequest };

/**
 * What Save sends. With a profile, a PUT that keeps every other field as it is. Without one, a new personal agent named
 * Nexus with the personality, and nothing else. A control on its preset's value is `null`, so it follows the preset.
 */
export function saveRequest(own: AgentProfile | undefined, tone: PageTone, personality: Personality): SaveRequest {
  const fields = tone === "custom" ? { tone, ...personality } : personalityFields(tone, personality);
  if (!own) return { kind: "create", body: { name: "Nexus", ...fields } };
  const { name, avatar, greeting, language, labels, instructions, tools, proactivity } = own;
  return { kind: "set", id: own.id, body: { name, avatar, greeting, language, labels, instructions, tools, proactivity, ...fields } };
}

/** Whether the controls differ from what was saved. */
export function changed(saved: { tone: PageTone; personality: Personality }, tone: PageTone, personality: Personality): boolean {
  if (saved.tone !== tone) return true;
  return (Object.keys(personality) as (keyof Personality)[]).some((key) => saved.personality[key] !== personality[key]);
}

/** A failed save, in a plain sentence. */
export function saveProblem(error: unknown): string {
  if (error instanceof CoreError) {
    if (error.code === "agent_profile_exists") return "These settings changed somewhere else. Open the page again and save.";
    if (error.code === "agent_profile_not_found" || error.status === 404) return "The Assistant's profile is gone. Open the page again and save.";
    if (error.status === 400) return `This Gateway did not take these settings: ${error.message}`;
    if (error.status === 403) return "You may not change the Assistant's settings here.";
  }
  return "Your settings were not saved. Try again.";
}
