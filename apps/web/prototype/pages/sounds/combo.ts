// Prototype-only: what a sound combo is and how its steps expand into a timeline. The Host's contract has no combos
// yet (the data and API issue adds them), so the types are written by hand here and the fake answers them.
import type { components } from '../../../src/api/schema'

export type Step =
  | { type: 'sound'; sound_id: string; volume: number; repeat: number; gap_ms: number }
  | { type: 'wait'; ms: number }

export type Sound = components['schemas']['Sound']
/** A library entry: a file, or a combo (no file, `steps` instead). */
export type Entry = Sound & { kind?: 'file' | 'combo'; steps?: Step[]; used_by_combos?: { id: string; label: string }[] }
export type Combo = Entry & { kind: 'combo'; steps: Step[] }

export const isCombo = (s: Entry): s is Combo => s.kind === 'combo'

export const MAX_STEPS = 20
export const MAX_POINTS = 100
export const MAX_MS = 60_000
export const MAX_REPEAT = 20
export const MAX_GAP_MS = 5000
export const MAX_WAIT_MS = 10_000
/** A member whose length has not been measured counts as this long. */
export const UNMEASURED_MS = 5000

/** Where each sound step starts: the cursor begins at 0, a sound starts there without blocking, a wait moves it on. */
export function expand(steps: Step[], lengthOf: (id: string) => number | null | undefined) {
  let cursor = 0
  const points: { sound_id: string; atMs: number; volume: number }[] = []
  let end = 0
  for (const s of steps) {
    if (s.type === 'wait') {
      cursor += s.ms
      continue
    }
    const length = lengthOf(s.sound_id) ?? UNMEASURED_MS
    for (let i = 0; i < s.repeat; i++) {
      const atMs = cursor + i * s.gap_ms
      points.push({ sound_id: s.sound_id, atMs, volume: s.volume })
      end = Math.max(end, atMs + length)
    }
    cursor += (s.repeat - 1) * s.gap_ms
  }
  return { points, durationMs: end }
}

/** The first thing wrong with `steps`, as a message key under `sound.combo.error`; undefined when it can be saved. */
export function problem(steps: Step[], lengthOf: (id: string) => number | null | undefined) {
  if (steps.length > MAX_STEPS) return 'tooManySteps'
  if (!steps.some((s) => s.type === 'sound')) return 'noSound'
  const { points, durationMs } = expand(steps, lengthOf)
  if (points.length > MAX_POINTS) return 'tooManyPoints'
  if (durationMs > MAX_MS) return 'tooLong'
  return undefined
}
