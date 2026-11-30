/**
 * The Assistant's watches on the phone (A3, AIPDWatches's phone boards), without React Native: the words of the list
 * and of one watch. The words themselves are the kit's (`@nexus/kit/agent-watches`), so the phone says what the web
 * says. A watch tells and asks; it never acts on its own. New ones start by asking in the thread ("tell me when…").
 */
import {
  firingTold,
  firingWhat,
  watchChecks,
  watchErrorText,
  watchListLine,
  watchName,
  watchPlace,
  watchTellsText,
  watchUntilText,
  watchWhen,
  type AgentWatch,
  type AgentWatchFiring,
  type AgentWatchesRead,
} from "@nexus/kit/agent-watches";

/** Under the list: how a watch starts. */
export const WATCHES_FOOTER = "New ones start by asking: “tell me when…”.";
/** What a watch does when it fires, on every watch (A3·a). */
export const ACTS = "Never on its own: it tells you, then asks";

/** The list's header: "3 active", counting neither a paused nor an ended watch. */
export function activeLine(watches: readonly AgentWatch[]): string {
  return `${watches.filter((watch) => !watch.paused && !watch.ended).length} active`;
}

/** A watch's row: its name, and the repository after it. */
export function watchTitle(watch: Pick<AgentWatch, "target">): string {
  const place = watchPlace(watch.target);
  return place ? `${watchName(watch.target)} · ${place}` : watchName(watch.target);
}

/** The row's line: what it waits for, or Paused, or Ended. */
export const watchRowLine = watchListLine;

/** One watch's facts, in A3·a's order. */
export function watchFacts(watch: AgentWatch, now: number = Date.now()): { label: string; value: string }[] {
  return [
    { label: "When", value: watchWhen(watch) },
    { label: "Checks", value: watchChecks(watch) },
    { label: "Until", value: watch.ended ? "Ended" : watchUntilText(watch, now) },
    { label: "Tells you", value: watchTellsText(watch.tells) },
    { label: "Acts", value: ACTS },
  ];
}

/** A line of its history: what it saw, and where it told you. */
export function firingLine(watch: Pick<AgentWatch, "target">, firing: AgentWatchFiring): string {
  return `${firingWhat(watch.target, firing)} · ${firingTold(firing)}`;
}

/** What a failed call says. */
export function watchesProblem(read: Extract<AgentWatchesRead<unknown>, { kind: "failed" }>): string {
  return read.detail || watchErrorText(read.error);
}
