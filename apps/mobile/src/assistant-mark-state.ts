/**
 * The Assistant's mark states (A13, AIPDAsstAvatar), without React Native, as Nexus UI's `lib/agent-avatar.ts` has them:
 *
 * - `idle`: still. Nothing moves at rest, because motion at rest reads as loading.
 * - `thinking`: working before the first word. Each layer breathes, eye to rim, and the mark turns once in 14 s.
 * - `typing`: writing a reply. One 4 % pulse on a 1.2 s loop, in step with typing dots.
 * - `needs-you`: an approval or a question arrived. One soft ping, up 4 % and back, then still.
 * - `offline`: no connection. Dimmed to 38 %, with no motion.
 *
 * Under Reduce Motion nothing pulses or turns. `assistant-mark.tsx` draws them; vitest runs this file.
 */

export type MarkState = "idle" | "thinking" | "typing" | "needs-you" | "offline";

export const MARK_STATES: readonly MarkState[] = ["idle", "thinking", "typing", "needs-you", "offline"];

/** The pulse and the ping grow the mark by 4 %. */
export const PULSE_SCALE = 1.04;
/** Typing's pulse loop, the typing dots' 1.2 s. */
export const TYPING_MS = 1200;
/** The ping: up and back once, 300 ms each way. */
export const PING_MS = 300;
/** Offline's opacity. */
export const OFFLINE_OPACITY = 0.38;

/**
 * Which state the mark is in. As the web's row (`lib/assistant-row.ts`): offline first, then the answer being written
 * (no words yet is thinking, some words is typing), then something waiting on the person.
 */
export function markState({ offline, draft, needsYou }: { offline?: boolean; draft?: { text: string }; needsYou?: boolean }): MarkState {
  if (offline) return "offline";
  if (draft) return draft.text ? "typing" : "thinking";
  return needsYou ? "needs-you" : "idle";
}

/** The mark's opacity in a state. */
export const markOpacityOf = (state: MarkState): number => (state === "offline" ? OFFLINE_OPACITY : 1);
