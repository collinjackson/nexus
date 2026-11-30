/**
 * The Assistant's edge lines (A5, A19), for every app: one line for what happened, what it did instead, and
 * one way on. Each one here needs only what an app already knows: its network, the person's errands, and a write card's
 * expiry. The edges that need channels or watches wait for those backends.
 *
 * - Offline (A1·i, A19·f): with a message waiting, it sends when the app is back; with none, Nexus catches up then.
 * - All caught up (A19·e): on return, with nothing that needs the person, the errands done today and History.
 * - An approval times out (A5·c): nothing happened, and it says what did not, with Ask again.
 */
import type { AgentErrand } from "./agent-errands";

/** Offline with a message of the person's waiting to go. */
export const OFFLINE_SEND_LINE = "You’re offline. Messages send when you’re back.";
/** Offline with nothing waiting: the thread reads again once the app is back (A19·f). */
export const OFFLINE_CATCH_UP_LINE = "You’re offline. Nexus will catch up when you’re back.";

/** The offline line: `waiting` when a message of the person's waits to go. */
export function offlineLine(waiting: boolean): string {
  return waiting ? OFFLINE_SEND_LINE : OFFLINE_CATCH_UP_LINE;
}

/** All caught up (A19·e): what the empty thread says on return. `done`: the errands done today, when any. */
export interface CaughtUp {
  lead: string;
  title: string;
  done?: string;
}

/** The local day of `at`, `YYYY-MM-DD`, in the app's own time zone. */
function localDay(at: Date): string {
  return `${at.getFullYear()}-${String(at.getMonth() + 1).padStart(2, "0")}-${String(at.getDate()).padStart(2, "0")}`;
}

/** All caught up, from the person's errands; undefined while one needs them, since then something is new. */
export function caughtUp(errands: readonly AgentErrand[], now: Date): CaughtUp | undefined {
  if (errands.some((errand) => errand.status === "needs-you")) return undefined;
  const today = localDay(now);
  const done = errands.filter((errand) => {
    const at = new Date(errand.at);
    return errand.status === "done" && !Number.isNaN(at.getTime()) && localDay(at) === today;
  }).length;
  return { lead: "Nothing needs you.", title: "All caught up", ...(done ? { done: `${done} ${done === 1 ? "errand" : "errands"} done today` } : {}) };
}

/** A write card that timed out (A5·c): what did not happen, and that nothing was written. */
export interface ApprovalExpired {
  line: string;
  detail: string;
}

/** The parts of a `pending_action` the expiry reads. */
interface ExpiringWrite {
  write: { summary: string };
  expiresAt?: string;
}

/**
 * The expired card's words once `now` (epoch ms) is past its `expiresAt`; undefined before, or with no expiry. `shownAt`
 * (epoch ms), when the card came, names the wait: "No answer in 30 minutes, so I didn't comment on an issue."
 */
export function approvalExpired(message: ExpiringWrite, now: number, shownAt?: number): ApprovalExpired | undefined {
  const expires = message.expiresAt ? Date.parse(message.expiresAt) : Number.NaN;
  if (Number.isNaN(expires) || now < expires) return undefined;
  const minutes = shownAt !== undefined && expires > shownAt ? Math.round((expires - shownAt) / 60_000) : 0;
  const wait = minutes >= 1 ? `in ${minutes} ${minutes === 1 ? "minute" : "minutes"}` : "in time";
  return { line: `No answer ${wait}, so I didn’t ${action(message.write.summary)}.`, detail: "Nothing was written." };
}

/** A write's summary as the end of a sentence: `Comment on an issue.` reads `comment on an issue`. A name keeps its capital. */
function action(summary: string): string {
  const flat = summary.trim().replace(/[.!\s]+$/, "") || "do it";
  return /^[A-Z][a-z]*(?=\s|$)/.test(flat) ? `${flat[0]!.toLowerCase()}${flat.slice(1)}` : flat;
}

/** The time until `expiresAt` from `now` (epoch ms), for an app's timer; undefined with none or once it passed. */
export function untilExpiry(expiresAt: string | undefined, now: number): number | undefined {
  const at = expiresAt ? Date.parse(expiresAt) : Number.NaN;
  return Number.isNaN(at) || at <= now ? undefined : at - now;
}
