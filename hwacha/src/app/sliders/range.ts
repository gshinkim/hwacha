import type { VariableSliderState } from "@/globals/slider";

/** Iridium-style track: ÷10 … ×10 around the value (0 gets 0 … 1). */
export const rangeAround = (value: number): VariableSliderState => {
  if (value === 0) return { value, min: 0, max: 1 };
  const a = value / 10;
  const b = value * 10;
  return { value, min: Math.min(a, b), max: Math.max(a, b) };
};

/** Re-centre instead of clamping once the value reaches either end of the track. */
export const recentred = (s: VariableSliderState): VariableSliderState => {
  const edge = (s.max - s.min) / 100;
  const atEnd = s.value <= s.min + edge || s.value >= s.max - edge;
  // a value sitting at 0 on a [0, x] track has nowhere better to go
  if (!atEnd || (s.value === 0 && s.min === 0)) return s;
  return rangeAround(s.value);
};

/** Short "k1 = 0.35"-style number. */
export const fmt = (v: number) =>
  Number.isInteger(v) ? String(v) : String(Number(v.toPrecision(4)));
