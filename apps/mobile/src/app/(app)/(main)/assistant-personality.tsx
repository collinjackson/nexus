import { firstNameOf, type AgentProfile } from "@nexus/kit";
import { PRESETS, type Personality } from "@nexus/kit/personality";
import { useEffect, useState } from "react";
import { StyleSheet, Text, View } from "react-native";
import { changed, initialState, ownProfile, PRESET_CARDS, previewOf, saveProblem, saveRequest, SLIDERS, type PageTone } from "@/assistant-personality";
import { useAuth, useCore } from "@/auth";
import { LevelSlider } from "@/level-slider";
import { Blank, Footnote, Inset, Loading, Page, Row, Section } from "@/list";
import { Switch } from "@/switch";
import { font, useTheme } from "@/theme";
import { useToast } from "@/toast";

/**
 * Account › Assistant › Personality (A17·a): how Nexus sounds. Four presets, then the controls a preset sets (Length,
 * Formality and Humour, Emoji, and shorter Texts), and a preview that rewrites as they move, in the app and by text.
 * Moving a control after a preset keeps the preset and saves only what differs (`assistant-personality.ts`). Save
 * writes the person's own agent profile on Gateway (`PUT /v1/agents/profiles/{id}`), as Nexus UI's page does. Tone
 * only: it never changes facts, numbers or what needs the person's approval. A Gateway without profiles says so.
 */
export default function AssistantPersonality() {
  const core = useCore();
  const [read, setRead] = useState<{ own: AgentProfile | undefined } | "unavailable">();
  const [reads, setReads] = useState(0);

  useEffect(() => {
    let alive = true;
    core.listAgentProfiles().then(
      (list) => alive && setRead({ own: ownProfile(list.data) }),
      () => alive && setRead("unavailable"),
    );
    return () => {
      alive = false;
    };
  }, [core, reads]);

  if (read === undefined) return <Loading alone />;
  if (read === "unavailable") return <Blank title="Personality is not available here" body="This Gateway keeps no Assistant profile yet. Try again later." action={{ label: "Try again", onPress: () => setReads((n) => n + 1) }} />;
  return <PersonalityForm key={read.own ? `${read.own.id}:${read.own.updatedAt}` : "new"} own={read.own} onSaved={(own) => setRead({ own })} />;
}

function PersonalityForm({ own, onSaved }: { own: AgentProfile | undefined; onSaved: (own: AgentProfile) => void }) {
  const core = useCore();
  const { name } = useAuth();
  const theme = useTheme();
  const toast = useToast();
  const [saved] = useState(() => initialState(own));
  const [tone, setTone] = useState<PageTone>(saved.tone);
  const [personality, setPersonality] = useState<Personality>(saved.personality);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string>();
  const preview = previewOf(personality, firstNameOf(name));
  const dirty = changed(saved, tone, personality);

  const pick = (next: PageTone) => {
    setTone(next);
    if (next !== "custom") setPersonality({ ...PRESETS[next] });
    setProblem(undefined);
  };
  const set = <K extends keyof Personality>(key: K, value: Personality[K]) => {
    setPersonality((now) => ({ ...now, [key]: value }));
    setProblem(undefined);
  };
  const save = async () => {
    if (saving || !dirty) return;
    setSaving(true);
    setProblem(undefined);
    const request = saveRequest(own, tone, personality);
    try {
      const next = request.kind === "create" ? await core.createAgentProfile(request.body) : await core.setAgentProfile(request.id, request.body);
      toast({ text: "Personality saved.", haptic: "success" });
      onSaved(next);
    } catch (error) {
      setProblem(saveProblem(error));
      setSaving(false);
    }
  };

  return (
    <Page>
      <Footnote>How Nexus sounds. The preview rewrites as you change it.</Footnote>
      <Section title="Presets">
        {PRESET_CARDS.map((card) => (
          <Row
            key={card.tone}
            label={card.label}
            detail={card.line}
            detailTone="tertiary"
            selected={tone === card.tone}
            disabled={saving}
            onPress={() => pick(card.tone)}
            accessibilityRole="radio"
            accessibilityState={{ checked: tone === card.tone, disabled: saving }}
          />
        ))}
      </Section>
      <Section title="Controls" footer="Tone only. It never changes facts, numbers or what needs your approval.">
        <Inset>
          {SLIDERS.map((slider) => (
            <LevelSlider key={slider.key} label={slider.label} low={slider.low} high={slider.high} value={personality[slider.key]} disabled={saving} onChange={(value) => set(slider.key, value)} />
          ))}
        </Inset>
        <Row label="Emoji" accessory={<Switch value={personality.emoji} disabled={saving} accessibilityLabel="Emoji" onValueChange={(on) => set("emoji", on)} />} />
        <Row
          label="Texts"
          detail="Shorter by text and push than in the app"
          detailTone="tertiary"
          accessory={<Switch value={personality.shortTexts} disabled={saving} accessibilityLabel="Shorter by text and push" onValueChange={(on) => set("shortTexts", on)} />}
        />
      </Section>
      <Section title="Preview">
        <Inset>
          <View style={styles.preview} accessibilityLiveRegion="polite">
            <Text style={[styles.line, { color: theme.foreground }]}>{preview.app}</Text>
            <Text style={[styles.line, { color: theme.muted }]}>
              <Text style={{ color: theme.tertiary }}>By text: </Text>
              {preview.text}
            </Text>
          </View>
        </Inset>
      </Section>
      {problem ? <Footnote tone="danger">{problem}</Footnote> : null}
      <Section>
        <Row label={saving ? "Saving…" : "Save"} tone="primary" center disabled={saving || !dirty} onPress={() => void save()} />
      </Section>
    </Page>
  );
}

const styles = StyleSheet.create({
  preview: { gap: 8, paddingVertical: 12 },
  line: { fontSize: 15, lineHeight: 21, fontFamily: font.regular },
});
