// How a sound combo's steps expand into a timeline, and the limits the Host checks (crates/modules/sound).
import type { components } from '../api/schema'
import type { TimelinePoint } from '../overlay/sound'

export type Step = components['schemas']['ComboStep']
/** A library entry: a file, or a combo (no file, `steps` instead). */
export type Entry = components['schemas']['Sound']
export type Combo = Entry & { kind: 'combo' }

export const isCombo = (s: Entry): s is Combo => s.kind === 'combo'

/** A sound's name in a list to pick from: a combo is marked, so it is not taken for a file. */
export const soundLabel = (s: Entry, t: (key: string, values?: Record<string, unknown>) => string) => (isCombo(s) ? t('app.parenthesized', { name: s.label, note: t('sound.combo.tag') }) : s.label)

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
      cursor += s.ms > 0 ? s.ms : 0
      continue
    }
    const length = lengthOf(s.sound_id) ?? UNMEASURED_MS
    // A number field being retyped is empty (null): it counts as nothing, never moves the cursor back.
    const repeat = s.repeat > 0 ? s.repeat : 0
    const gap = s.gap_ms > 0 ? s.gap_ms : 0
    for (let i = 0; i < repeat; i++) {
      const atMs = cursor + i * gap
      points.push({ sound_id: s.sound_id, atMs, volume: s.volume })
      end = Math.max(end, atMs + length)
    }
    cursor += Math.max(repeat - 1, 0) * gap
  }
  return { points, durationMs: end }
}

/** What a preview plays: each point's file at its start, at the step's volume times the combo's (the master is OBS's). */
export const previewTimeline = (steps: Step[], comboVolume: number): TimelinePoint[] =>
  expand(steps, () => undefined).points.map((p) => ({ url: `/sounds/${p.sound_id}`, atMs: p.atMs, volume: Math.round((p.volume * comboVolume) / 100) }))

/** The preview key of a combo; `undefined` is one not saved yet. */
export const previewKey = (id?: string) => `combo:${id ?? 'new'}`

const within = (n: unknown, min: number, max: number) => typeof n === 'number' && Number.isInteger(n) && n >= min && n <= max

/** Whether a step's numbers are filled in and in range (an emptied field is `null` while it is retyped). */
const numbersFit = (s: Step) =>
  s.type === 'wait' ? within(s.ms, 0, MAX_WAIT_MS) : within(s.repeat, 1, MAX_REPEAT) && within(s.gap_ms, 0, MAX_GAP_MS)

/** The first thing wrong with `steps`, as a message key under `sound.combo.error`; undefined when it can be saved. */
export function problem(steps: Step[], lengthOf: (id: string) => number | null | undefined) {
  if (steps.length > MAX_STEPS) return 'tooManySteps'
  if (steps.some((s) => !numbersFit(s))) return 'badNumber'
  if (!steps.some((s) => s.type === 'sound')) return 'noSound'
  const { points, durationMs } = expand(steps, lengthOf)
  if (points.length > MAX_POINTS) return 'tooManyPoints'
  if (durationMs > MAX_MS) return 'tooLong'
  return undefined
}
