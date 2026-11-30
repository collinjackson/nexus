import type { AgentClient } from "@nexus/kit";
import type { AgentWatchDetail, AgentWatchesRead } from "@nexus/kit/agent-watches";
import { router, Stack, useLocalSearchParams } from "expo-router";
import { useEffect, useState } from "react";
import { Alert } from "react-native";
import { ago } from "@/ago";
import { firingLine, watchesProblem, watchFacts, watchTitle } from "@/assistant-watches";
import { useAuth } from "@/auth";
import { Blank, Empty, Footnote, Loading, Page, Row, Section } from "@/list";
import { open } from "@/markdown";
import { useToast } from "@/toast";

/**
 * One watch (A3·a, d): what it waits for, how it checks, until when, where it tells you, and that it never acts on its
 * own; then every time it fired. Pause and Resume, Open (the pull request, the issue or the usage page) and Delete,
 * which asks first. Changing when or how it checks waits for a later slice: the person asks in the thread.
 */
export default function Watch() {
  const { agent } = useAuth();
  if (!agent) return <Blank title="Nexus is not available here" body="This build of the app is not connected to the agent service." />;
  return <WatchPage agent={agent} />;
}

function WatchPage({ agent }: { agent: AgentClient }) {
  const { id } = useLocalSearchParams<{ id?: string }>();
  const toast = useToast();
  const [read, setRead] = useState<AgentWatchesRead<AgentWatchDetail> | "unreachable">();
  const [working, setWorking] = useState(false);

  useEffect(() => {
    if (!id) return;
    const controller = new AbortController();
    agent.watch(id, controller.signal).then(
      (result) => !controller.signal.aborted && setRead(result),
      () => !controller.signal.aborted && setRead("unreachable"),
    );
    return () => controller.abort();
  }, [agent, id]);

  if (!id) return <Blank title="This watch is gone" />;
  if (read === undefined) return <Loading alone />;
  if (read === "unreachable") return <Blank title="This watch did not open" body="Nexus could not reach the Assistant. Try again in a moment." tone="danger" />;
  if (read.kind === "off") return <Blank title="Watches are not on here" body="Watches are not on for Nexus here yet." />;
  if (read.kind === "failed") return <Blank title={read.status === 404 ? "This watch is gone" : "This watch did not open"} body={watchesProblem(read)} tone="danger" />;
  const { watch, history } = read.value;

  const pause = async () => {
    if (working) return;
    setWorking(true);
    const next = await agent.changeWatch(watch.id, { paused: !watch.paused }).catch(() => undefined);
    setWorking(false);
    if (next?.kind !== "ok") return Alert.alert("That was not saved", next?.kind === "failed" ? watchesProblem(next) : "Try again in a moment.");
    setRead({ kind: "ok", value: { watch: next.value, history } });
    toast({ text: next.value.paused ? "Paused. It checks nothing until you resume it." : "Resumed.", haptic: "success" });
  };
  const remove = () =>
    Alert.alert("Delete this watch?", "It stops checking. Its history goes with it.", [
      { text: "Cancel", style: "cancel" },
      {
        text: "Delete",
        style: "destructive",
        onPress: async () => {
          setWorking(true);
          const done = await agent.deleteWatch(watch.id).catch(() => undefined);
          setWorking(false);
          if (done?.kind !== "ok") return Alert.alert("It was not deleted", done?.kind === "failed" ? watchesProblem(done) : "Try again in a moment.");
          toast({ text: "Watch deleted.", haptic: "success" });
          router.back();
        },
      },
    ]);

  return (
    <Page>
      <Stack.Screen options={{ title: watchTitle(watch) }} />
      <Section title={watch.paused ? "Paused" : watch.ended ? "Ended" : undefined} footer={`“${watch.said}”`}>
        {watchFacts(watch).map((fact) => (
          <Row key={fact.label} label={fact.label} detail={fact.value} detailTone="tertiary" />
        ))}
      </Section>
      <Section title="History">
        {history.length ? (
          history.map((firing) => <Row key={firing.at} label={firingLine(watch, firing)} value={ago(firing.at)} valueTone="tertiary" />)
        ) : (
          <Empty>It has not fired yet.</Empty>
        )}
      </Section>
      <Section>
        {watch.ended ? null : <Row label={watch.paused ? "Resume" : "Pause"} tone="primary" disabled={working} onPress={() => void pause()} />}
        <Row label="Open" chevron onPress={() => open(watch.link)} accessibilityRole="link" />
        <Row label="Delete" tone="danger" disabled={working} onPress={remove} />
      </Section>
      <Footnote>To change when or how it checks, ask Nexus in the thread.</Footnote>
    </Page>
  );
}
