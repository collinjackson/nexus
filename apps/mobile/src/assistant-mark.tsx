import { useEffect } from "react";
import { View } from "react-native";
import Reanimated, { cancelAnimation, Easing, useAnimatedStyle, useReducedMotion, useSharedValue, withRepeat, withSequence, withTiming } from "react-native-reanimated";
import { markOpacityOf, PING_MS, PULSE_SCALE, TYPING_MS, type MarkState } from "@/assistant-mark-state";
import { NexusMark } from "@/nexus-mark";
import { useTheme } from "@/theme";
import { VoiceMark } from "@/voice-mark";

export type { MarkState } from "@/assistant-mark-state";

/** The voice mark keeps room for its ring, 1.7 times the mark (`voice-mark.tsx`); here the ring never shows. */
const RING = 1.7;

/**
 * The Assistant's mark at `size` points, in one of A13's five states (`assistant-mark-state.ts`), as Nexus UI's
 * `agent-avatar.tsx` draws them. Thinking is the voice mark's (A13, A25): a slow breath from the eye out and one turn
 * in 14 s. Typing pulses 4 % on a 1.2 s loop. Needs you pings once, up 4 % and back. Offline dims to 38 %. Reduce
 * Motion holds every state still. The drawer's row draws it at 16 (A21·c), the profile header at 56, an errand's bar
 * and the overview at 28. It only decorates: the words beside it carry the state.
 *
 * `thinking` is the older switch, kept for callers that know only whether an answer streams.
 */
export function AssistantMark({ size, state, thinking }: { size: number; state?: MarkState; thinking?: boolean }) {
  const now: MarkState = state ?? (thinking ? "thinking" : "idle");
  return (
    <View style={{ width: size, height: size }} accessibilityElementsHidden importantForAccessibility="no-hide-descendants" pointerEvents="none">
      {now === "thinking" ? <Thinking size={size} /> : <Still size={size} state={now} />}
    </View>
  );
}

/** Every state but thinking: the mark, scaled for typing's pulse and the ping, dimmed offline. */
function Still({ size, state }: { size: number; state: MarkState }) {
  const reduce = useReducedMotion();
  const scale = useSharedValue(1);
  const opacity = useSharedValue(markOpacityOf(state));
  useEffect(() => {
    cancelAnimation(scale);
    opacity.value = withTiming(markOpacityOf(state), { duration: 200 });
    const ease = { duration: PING_MS, easing: Easing.inOut(Easing.quad) };
    if (reduce || state === "idle" || state === "offline") scale.value = withTiming(1, ease);
    else if (state === "typing")
      scale.value = withRepeat(withSequence(withTiming(PULSE_SCALE, { duration: TYPING_MS / 2 }), withTiming(1, { duration: TYPING_MS / 2 })), -1, false);
    else scale.value = withSequence(withTiming(PULSE_SCALE, ease), withTiming(1, ease));
  }, [state, reduce]);
  const style = useAnimatedStyle(() => ({ opacity: opacity.value, transform: [{ scale: scale.value }] }));
  return (
    <Reanimated.View style={style}>
      <NexusMark size={size} />
    </Reanimated.View>
  );
}

function Thinking({ size }: { size: number }) {
  const theme = useTheme();
  const level = useSharedValue(0);
  const offset = (size - size * RING) / 2;
  return (
    <View style={{ position: "absolute", left: offset, top: offset }}>
      <VoiceMark state="thinking" level={level} size={size} theme={theme} />
    </View>
  );
}
