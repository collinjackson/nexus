import type { AgentClient } from "@nexus/kit";
import type { AgentWatchesRead, AgentWatchList } from "@nexus/kit/agent-watches";
import { useEffect, useState } from "react";
import { activeLine, watchesProblem, watchRowLine, watchTitle, WATCHES_FOOTER } from "@/assistant-watches";
import { useAuth } from "@/auth";
import { Blank, Footnote, Loading, Page, Row, Section } from "@/list";

/**
 * Watches (A3, AIPDWatches's phone board), from the Assistant's menu: the person's standing instructions, each with
 * what it waits for, Paused or Ended. A row opens the watch (`assistant-watch.tsx`). New ones start by asking in the
 * thread ("tell me when…"), so the page has no Add. It reads the agent API's `GET /agent/watches` through
 * `@nexus/kit`; with watches off there, it says so.
 */
export default function Watches() {
  const { agent, orgName } = useAuth();
  if (!agent) return <Blank title="Nexus is not available here" body="This build of the app is not connected to the agent service." />;
  return <WatchesPage agent={agent} org={orgName} />;
}

function WatchesPage({ agent, org }: { agent: AgentClient; org?: string }) {
  const [read, setRead] = useState<AgentWatchesRead<AgentWatchList> | "unreachable">();
  const [reads, setReads] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    agent.watches(controller.signal).then(
      (result) => !controller.signal.aborted && setRead(result),
      () => !controller.signal.aborted && setRead("unreachable"),
    );
    return () => controller.abort();
  }, [agent, reads]);

  if (read === undefined) return <Loading alone />;
  if (read === "unreachable") return <Blank title="Your watches did not open" body="Nexus could not reach the Assistant. Try again in a moment." tone="danger" action={{ label: "Try again", onPress: () => setReads((n) => n + 1) }} />;
  if (read.kind === "off") return <Blank title="Watches are not on here" body="Watches are not on for Nexus here yet." />;
  if (read.kind === "failed") return <Blank title="Your watches did not open" body={watchesProblem(read)} tone="danger" action={{ label: "Try again", onPress: () => setReads((n) => n + 1) }} />;
  const { watches } = read.value;
  const title = [org, activeLine(watches)].filter(Boolean).join(" · ");

  return (
    <Page onRefresh={() => setReads((n) => n + 1)}>
      {watches.length ? (
        <Section title={title} footer={WATCHES_FOOTER}>
          {watches.map((watch) => (
            <Row key={watch.id} label={watchTitle(watch)} detail={watchRowLine(watch)} detailTone="tertiary" href={{ pathname: "/assistant-watch", params: { id: watch.id } }} />
          ))}
        </Section>
      ) : (
        <Footnote>No watches yet. {WATCHES_FOOTER}</Footnote>
      )}
    </Page>
  );
}
