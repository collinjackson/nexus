/**
 * The Assistant's watches (A3), for every app: the agent API's `/agent/watches` routes, read strictly, the
 * proposal card the chat shows, and the words board A3 uses (`brand/v5.0/product-design/boards/AIPDWatches.dc.html`).
 *
 * - A watch is a standing instruction: a condition, how often it is checked, a limit, and where it tells you. It tells
 *   and asks; it never acts on its own.
 * - `GET /agent/watches` answers `AgentWatchList`. `GET /agent/watches/{id}` answers `AgentWatchDetail`: the watch and
 *   every time it fired, newest first.
 * - A watch starts by asking ("tell me when…"). The chat answers a `notice` with `topic: "watches"` and
 *   `state: "proposed"`, which carries the proposal (`noticeWatchProposal`). Nothing is kept and nothing runs until the
 *   person presses Keep: `POST /agent/watches` with the proposal's body (`keepBody`) answers 201 `{ watch }`.
 * - `PATCH /agent/watches/{id}` with any of `AgentWatchChange` answers `{ watch }`. `DELETE` answers `{ deleted }`.
 * - Only the person's own, with their own key. With watches off, every route is 503 `watches_off`; an older API is
 *   404. Both read as `off`, and the app shows no Watches view.
 */

export const WATCHES_PATH = "/agent/watches";
export const WATCH_PREFIX = "/agent/watches/";
/** A watch's id: `w` and its number, as `stop watching <n>` takes it. */
export const WATCH_ID = /^w[1-9]\d{0,3}$/;
/** The most watches one person keeps. */
export const MAX_WATCHES = 10;
/** The longest a watch lasts, in days, and the default. */
export const MAX_WATCH_DAYS = 30;
export const DEFAULT_WATCH_DAYS = 14;

/** What a watch checks: a GitHub pull request or issue, or the person's AI spend today over an amount (a decimal string). */
export type AgentWatchTarget = { kind: "pull" | "issue"; repo: string; number: number } | { kind: "spend"; over: string };

/** How often it is checked: every 10 minutes ("as it happens"), every hour, or once a day. */
export type WatchCadence = "often" | "hourly" | "daily";
export const WATCH_CADENCES: readonly WatchCadence[] = ["often", "hourly", "daily"];

/** Where it tells you: a push (a direct message where you linked Nexus), and the Assistant's thread. */
export type WatchChannel = "push" | "thread";
export const WATCH_CHANNELS: readonly WatchChannel[] = ["push", "thread"];

/** One time a watch fired: when, the state it saw before and after (for spend, today's spend), and where it told you. */
export interface AgentWatchFiring {
  at: string;
  from?: string;
  to: string;
  told: WatchChannel[];
}

/** A watch as the person reads it. */
export interface AgentWatch {
  id: string;
  target: AgentWatchTarget;
  /** The pull request's or the issue's title, as the first check read it. */
  title?: string;
  /** Fire on each change, not only the first. */
  every: boolean;
  cadence: WatchCadence;
  /** When it ends (ISO 8601). */
  until: string;
  tells: WatchChannel[];
  /** It waits through the person's quiet hours (A10). */
  quietHours: boolean;
  paused: boolean;
  /** When it was kept (ISO 8601), and the words that made it. */
  since: string;
  said: string;
  /** The pull request or the issue on GitHub, or the person's usage in Nexus. */
  link: string;
  lastFired: AgentWatchFiring | null;
  /** When it ended by firing (ISO 8601): it no longer checks, and its history stays to read. */
  ended?: string;
}

export interface AgentWatchList {
  watches: AgentWatch[];
  max: number;
}

export interface AgentWatchDetail {
  watch: AgentWatch;
  /** Newest first. */
  history: AgentWatchFiring[];
}

/** What the chat proposes (A3·b): the watch Keep would keep. Nothing runs before Keep. */
export interface AgentWatchProposal {
  target: AgentWatchTarget;
  title?: string;
  every: boolean;
  said: string;
  cadence: WatchCadence;
  days: number;
  tells: WatchChannel[];
  quietHours: boolean;
}

/** `POST /agent/watches`'s body: the proposal, as the person kept it. */
export type AgentWatchKeep = Omit<AgentWatchProposal, "title">;

/** `PATCH /agent/watches/{id}`'s body: each field present is set. `days` counts from when it was kept. */
export interface AgentWatchChange {
  cadence?: WatchCadence;
  days?: number;
  every?: boolean;
  tells?: WatchChannel[];
  quietHours?: boolean;
  paused?: boolean;
}

const ISO = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d{1,3})?Z$/;
const REPO = /^[A-Za-z0-9_.-]{1,100}\/[A-Za-z0-9_.-]{1,100}$/;
const DECIMAL = /^\d{1,9}(\.\d{1,6})?$/;
const isCadence = (value: unknown): value is WatchCadence => WATCH_CADENCES.includes(value as WatchCadence);
const text = (value: unknown, max: number): value is string => typeof value === "string" && value.trim().length > 0 && value.length <= max;
const iso = (value: unknown): value is string => typeof value === "string" && ISO.test(value);

/** A target, read strictly. */
export function watchTargetOf(value: unknown): AgentWatchTarget | undefined {
  if (!value || typeof value !== "object") return undefined;
  const { kind, repo, number, over } = value as Record<string, unknown>;
  if (kind === "spend") return typeof over === "string" && DECIMAL.test(over) && !/^0+(\.0+)?$/.test(over) ? { kind, over } : undefined;
  if (kind !== "pull" && kind !== "issue") return undefined;
  if (typeof repo !== "string" || !REPO.test(repo) || repo.split("/").some((part) => part === "." || part === "..")) return undefined;
  if (typeof number !== "number" || !Number.isInteger(number) || number < 1 || number > 9_999_999_999) return undefined;
  return { kind, repo, number };
}

/** The channels, read strictly: a non-empty list of known ones, in their order, each once. */
export function watchChannelsOf(value: unknown): WatchChannel[] | undefined {
  if (!Array.isArray(value) || !value.length || value.some((each) => !WATCH_CHANNELS.includes(each as WatchChannel))) return undefined;
  return WATCH_CHANNELS.filter((channel) => value.includes(channel));
}

/** A firing, read strictly. */
export function watchFiringOf(value: unknown): AgentWatchFiring | undefined {
  if (!value || typeof value !== "object") return undefined;
  const { at, from, to, told } = value as Record<string, unknown>;
  const channels = Array.isArray(told) && !told.length ? [] : watchChannelsOf(told);
  if (!iso(at) || !text(to, 40) || (from !== undefined && !text(from, 40)) || !channels) return undefined;
  return { at, ...(from !== undefined ? { from: from as string } : {}), to, told: channels };
}

/** A watch, read strictly; undefined when it is not one. */
export function agentWatchOf(value: unknown): AgentWatch | undefined {
  if (!value || typeof value !== "object") return undefined;
  const w = value as Record<string, unknown>;
  const target = watchTargetOf(w.target);
  const tells = watchChannelsOf(w.tells);
  if (typeof w.id !== "string" || !WATCH_ID.test(w.id) || !target || !tells || !isCadence(w.cadence)) return undefined;
  if (typeof w.every !== "boolean" || typeof w.quietHours !== "boolean" || typeof w.paused !== "boolean") return undefined;
  if (!iso(w.until) || !iso(w.since) || !text(w.said, 8_000) || typeof w.link !== "string" || !/^https:\/\//.test(w.link)) return undefined;
  if (w.title !== undefined && !text(w.title, 200)) return undefined;
  if (w.ended !== undefined && !iso(w.ended)) return undefined;
  const lastFired = w.lastFired === null ? null : watchFiringOf(w.lastFired);
  if (lastFired === undefined) return undefined;
  return {
    id: w.id,
    target,
    ...(w.title !== undefined ? { title: (w.title as string).trim() } : {}),
    every: w.every,
    cadence: w.cadence,
    until: w.until,
    tells,
    quietHours: w.quietHours,
    paused: w.paused,
    since: w.since,
    said: w.said,
    link: w.link,
    lastFired,
    ...(w.ended !== undefined ? { ended: w.ended as string } : {}),
  };
}

/** `GET /agent/watches`' body, read strictly. A watch that does not read is left out. */
export function watchListOf(body: unknown): AgentWatchList | undefined {
  if (!body || typeof body !== "object") return undefined;
  const { watches, max } = body as Record<string, unknown>;
  if (!Array.isArray(watches) || typeof max !== "number" || !Number.isInteger(max) || max < 0) return undefined;
  return { watches: watches.map(agentWatchOf).filter((watch): watch is AgentWatch => watch !== undefined), max };
}

/** `GET /agent/watches/{id}`'s body, read strictly. A firing that does not read is left out. */
export function watchDetailOf(body: unknown): AgentWatchDetail | undefined {
  if (!body || typeof body !== "object") return undefined;
  const { watch, history } = body as Record<string, unknown>;
  const read = agentWatchOf(watch);
  if (!read || !Array.isArray(history)) return undefined;
  return { watch: read, history: history.map(watchFiringOf).filter((firing): firing is AgentWatchFiring => firing !== undefined) };
}

/** A proposal, read strictly. */
export function watchProposalOf(value: unknown): AgentWatchProposal | undefined {
  if (!value || typeof value !== "object") return undefined;
  const p = value as Record<string, unknown>;
  const target = watchTargetOf(p.target);
  const tells = watchChannelsOf(p.tells);
  if (!target || !tells || !tells.includes("push") || !isCadence(p.cadence) || typeof p.every !== "boolean" || typeof p.quietHours !== "boolean" || !text(p.said, 8_000)) return undefined;
  if (typeof p.days !== "number" || !Number.isInteger(p.days) || p.days < 1 || p.days > MAX_WATCH_DAYS) return undefined;
  if (p.title !== undefined && !text(p.title, 200)) return undefined;
  return {
    target,
    ...(p.title !== undefined ? { title: (p.title as string).trim() } : {}),
    every: p.every,
    said: p.said,
    cadence: p.cadence,
    days: p.days,
    tells,
    quietHours: p.quietHours,
  };
}

/** The proposal a chat message carries: a `notice` about watches in the `proposed` state. */
export function noticeWatchProposal(message: { kind: string; topic?: unknown; state?: unknown; watch?: unknown }): AgentWatchProposal | undefined {
  if (message.kind !== "notice" || message.topic !== "watches" || message.state !== "proposed") return undefined;
  return watchProposalOf(message.watch);
}

/** Keep's body: the proposal as the person may have changed it on the card. */
export function keepBody(proposal: AgentWatchProposal): AgentWatchKeep {
  const { title: _title, ...keep } = proposal;
  return keep;
}

/** A change, read strictly (the agent API reads a PATCH with it); an error's detail when it is none. */
export function watchChangeOf(value: unknown): AgentWatchChange | { error: string } {
  const bad = { error: 'Send any of { "cadence": "often" | "hourly" | "daily", "days": 1-30, "every": boolean, "tells": ["push"] or ["push", "thread"], "quietHours": boolean, "paused": boolean }.' };
  if (!value || typeof value !== "object" || Array.isArray(value)) return bad;
  const fields = value as Record<string, unknown>;
  const known = ["cadence", "days", "every", "tells", "quietHours", "paused"];
  if (!Object.keys(fields).length || Object.keys(fields).some((key) => !known.includes(key))) return bad;
  const change: AgentWatchChange = {};
  if (Object.hasOwn(fields, "cadence")) {
    if (!isCadence(fields.cadence)) return bad;
    change.cadence = fields.cadence;
  }
  if (Object.hasOwn(fields, "days")) {
    const days = fields.days;
    if (typeof days !== "number" || !Number.isInteger(days) || days < 1 || days > MAX_WATCH_DAYS) return bad;
    change.days = days;
  }
  if (Object.hasOwn(fields, "tells")) {
    const tells = watchChannelsOf(fields.tells);
    if (!tells || !tells.includes("push")) return bad;
    change.tells = tells;
  }
  for (const flag of ["every", "quietHours", "paused"] as const) {
    if (!Object.hasOwn(fields, flag)) continue;
    if (typeof fields[flag] !== "boolean") return bad;
    change[flag] = fields[flag] as boolean;
  }
  return change;
}

/** How a call to the watches ended. `off`: the API keeps no watches. */
export type AgentWatchesRead<T> = { kind: "ok"; value: T } | { kind: "off" } | { kind: "failed"; status: number; error?: string; detail?: string };

/** A read from its status and body: a 404 with no error code, or 503 `watches_off`, is `off`. */
export function watchesRead<T>(status: number, body: unknown, read: (body: unknown) => T | undefined): AgentWatchesRead<T> {
  const fields = body && typeof body === "object" ? (body as { error?: unknown; detail?: unknown }) : {};
  const error = typeof fields.error === "string" ? fields.error : undefined;
  if ((status === 404 && (error === undefined || error === "not_found")) || (status === 503 && error === "watches_off")) return { kind: "off" };
  if (status < 200 || status >= 300) return { kind: "failed", status, ...(error ? { error } : {}), ...(typeof fields.detail === "string" ? { detail: fields.detail } : {}) };
  const value = read(body);
  return value === undefined ? { kind: "failed", status: 502 } : { kind: "ok", value };
}

/** `POST`'s and `PATCH`'s body: `{ watch }`. */
export function watchOfBody(body: unknown): AgentWatch | undefined {
  return body && typeof body === "object" ? agentWatchOf((body as { watch?: unknown }).watch) : undefined;
}

// The board's words (A3).

/** The list's title line: "PR #482", "Issue #12", or "Spend over $50". */
export function watchName(target: AgentWatchTarget): string {
  if (target.kind === "spend") return `Spend over $${target.over}`;
  return `${target.kind === "pull" ? "PR" : "Issue"} #${target.number}`;
}

/** The repository's short name, as "· cortex-sim" after the name; none for spend. */
export function watchPlace(target: AgentWatchTarget): string | undefined {
  return target.kind === "spend" ? undefined : target.repo.split("/").pop();
}

/** "When": the condition it waits for. */
export function watchWhen(watch: Pick<AgentWatch, "target" | "every">): string {
  const { target, every } = watch;
  if (target.kind === "spend") return `Your AI spend today passes $${target.over}${every ? ", once a day" : ""}`;
  if (target.kind === "pull") return every ? "Each change, until it merges" : "It merges or closes";
  return every ? "Each change of state" : "It changes state";
}

/** "Checks": how often, and what it reads. */
export function watchChecks(watch: Pick<AgentWatch, "target" | "cadence">): string {
  const how = { often: "As it happens", hourly: "Every hour", daily: "Once a day" }[watch.cadence];
  return `${how} · ${watch.target.kind === "spend" ? "Nexus usage" : "GitHub"}`;
}

/** "Until": it fires once, or its end date. */
export function watchUntilText(watch: Pick<AgentWatch, "every" | "until" | "target">, now: number = Date.now()): string {
  const days = Math.max(0, Math.ceil((Date.parse(watch.until) - now) / 86_400_000));
  const left = `${days} ${days === 1 ? "day" : "days"}`;
  if (watch.every) return watch.target.kind === "pull" ? `It merges, or ${left}` : `${left}`;
  return `It fires once, or ${left}`;
}

/** "Tells you": "Push and the Assistant's thread". */
export function watchTellsText(tells: readonly WatchChannel[]): string {
  const names = tells.map((channel) => (channel === "push" ? "Push" : "the Assistant’s thread"));
  const line = names.join(" and ");
  return line.charAt(0).toUpperCase() + line.slice(1);
}

/** The line under a watch in the list: its condition, short; "Ended" once it fired for the last time, "Paused" when paused. */
export function watchListLine(watch: AgentWatch): string {
  if (watch.ended) return "Ended";
  if (watch.paused) return "Paused";
  return watchWhen(watch);
}

/** What a firing saw, as the history says it: "Merged", "Closed", "Reopened", or "Spend reached $52.10". */
export function firingWhat(target: AgentWatchTarget, firing: Pick<AgentWatchFiring, "to">): string {
  if (target.kind === "spend") return `Spend reached $${firing.to}`;
  return { merged: "Merged", closed: "Closed", open: "Reopened" }[firing.to] ?? firing.to;
}

/** Where a firing told you: "Told you · push" or "Kept in the thread". */
export function firingTold(firing: Pick<AgentWatchFiring, "told">): string {
  if (!firing.told.length) return "Held: nothing was sent";
  return `Told you · ${firing.told.map((channel) => (channel === "push" ? "push" : "thread")).join(", ")}`;
}

/** The status the API's error codes say, in the app's words. */
export function watchErrorText(error: string | undefined): string {
  switch (error) {
    case "watch_already":
      return "That already happened, so there is nothing to watch.";
    case "watches_full":
      return `You keep ${MAX_WATCHES} watches already. Delete one first.`;
    case "link_needed":
      return "Link Nexus in Slack first: a watch checks and tells you through that link.";
    case "tools_needed":
      return "Turn on Nexus's tools where you linked it, so it can read GitHub as you.";
    case "insights_needed":
      return "Turn on spend answers where you linked Nexus, so it can read your usage.";
    case "watch_unreadable":
      return "Nexus could not read that now. Try again in a moment.";
    case "push_needed":
      return "Push is how Nexus tells you, so it stays on. The thread can be added to it.";
    case "watch_gone":
      return "That watch is gone.";
    default:
      return "Nexus could not do that now. Try again in a moment.";
  }
}
