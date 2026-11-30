import { useRef, useState } from "react";
import { StyleSheet, Text, View, type GestureResponderEvent } from "react-native";
import { sliderValue, stepped } from "@/assistant-personality";
import { haptic } from "@/haptics";
import { font, useTheme } from "@/theme";

/**
 * One of A17·a's sliders, 0 to 100: its label, a track with a thumb, and the two end labels under it. Touch or drag
 * the track to set it; the value settles on release (`onChange`). VoiceOver and TalkBack read it as adjustable and
 * move it in steps of 10. It is drawn with the responder system, so it needs no native module.
 */
export function LevelSlider({ label, low, high, value, disabled, onChange }: { label: string; low: string; high: string; value: number; disabled?: boolean; onChange: (value: number) => void }) {
  const theme = useTheme();
  const width = useRef(0);
  const [dragging, setDragging] = useState<number>();
  const shown = dragging ?? value;
  const at = (event: GestureResponderEvent) => (width.current > 0 ? sliderValue(event.nativeEvent.locationX / width.current) : shown);
  return (
    <View style={styles.wrap}>
      <Text style={[styles.label, { color: theme.foreground }]}>{label}</Text>
      <View
        style={styles.hit}
        onLayout={(event) => (width.current = event.nativeEvent.layout.width)}
        onStartShouldSetResponder={() => !disabled}
        onMoveShouldSetResponder={() => !disabled}
        onResponderTerminationRequest={() => false}
        onResponderGrant={(event) => setDragging(at(event))}
        onResponderMove={(event) => setDragging(at(event))}
        onResponderRelease={(event) => {
          const next = at(event);
          setDragging(undefined);
          if (next !== value) {
            haptic("selection");
            onChange(next);
          }
        }}
        onResponderTerminate={() => setDragging(undefined)}
        accessible
        accessibilityRole="adjustable"
        accessibilityLabel={label}
        accessibilityValue={{ min: 0, max: 100, now: shown, text: `${shown} of 100, ${low} to ${high}` }}
        accessibilityState={{ disabled: !!disabled }}
        accessibilityActions={[{ name: "increment" }, { name: "decrement" }]}
        onAccessibilityAction={(event) => {
          if (disabled) return;
          onChange(stepped(value, event.nativeEvent.actionName === "increment" ? 1 : -1));
        }}
      >
        <View style={[styles.track, { backgroundColor: theme.fill }]}>
          <View style={[styles.filled, { width: `${shown}%`, backgroundColor: theme.foreground }]} />
        </View>
        <View pointerEvents="none" style={[styles.thumb, { left: `${shown}%`, backgroundColor: theme.card, borderColor: theme.border }]} />
      </View>
      <View style={styles.ends}>
        <Text style={[styles.end, { color: theme.tertiary }]}>{low}</Text>
        <Text style={[styles.end, { color: theme.tertiary }]}>{high}</Text>
      </View>
    </View>
  );
}

const THUMB = 24;

const styles = StyleSheet.create({
  wrap: { paddingVertical: 10, gap: 4 },
  label: { fontSize: 15, lineHeight: 20, fontFamily: font.regular },
  // A 44 pt touch target around a 4 pt track.
  hit: { height: 44, justifyContent: "center", marginHorizontal: THUMB / 2 },
  track: { height: 4, borderRadius: 2, overflow: "hidden" },
  filled: { height: 4 },
  thumb: { position: "absolute", top: (44 - THUMB) / 2, width: THUMB, height: THUMB, marginLeft: -THUMB / 2, borderRadius: THUMB / 2, borderWidth: StyleSheet.hairlineWidth },
  ends: { flexDirection: "row", justifyContent: "space-between" },
  end: { fontSize: 12, lineHeight: 16, fontFamily: font.regular },
});
