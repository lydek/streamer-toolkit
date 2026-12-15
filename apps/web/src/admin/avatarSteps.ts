// VTuber Plus interaction steps: the dialog's form for one step, and the step the Host takes and stores.
import type { Schemas } from './api'

export type Step = Schemas['AvatarStep']
type Face = Schemas['AvatarFace']
type Fx = Schemas['AvatarFx']
type Timed = Schemas['AvatarTimedEffect']
type Action = Schemas['AvatarAction']
type ItemKind = 'throw' | 'drop' | 'food'
export type Act = ItemKind | 'expression' | Action | Timed | 'camera' | 'fx'

/** Built-in items in VTuber Plus's order: the position is the number it takes (Steam build, 2026-12-10). */
export const ITEMS: Record<ItemKind, string[]> = {
  throw: ['tennis_ball', 'beach_ball', 'slipper', 'banana', 'toy_duck', 'toy_bone'],
  drop: ['crate', 'pie', 'sombrero', 'anvil'],
  food: ['apple', 'banana', 'cookie', 'pizza', 'hot_dog'],
}
const TIMED: Timed[] = ['big_head', 'fire', 'freeze', 'stink', 'glasses']
const ACTIONS: Action[] = ['confetti', 'bucket', 'splash', 'goo', 'yeet', 'bonk', 'alien', 'spin', 'head_pat', 'light', 'bloom']
export const FACES: Face[] = ['joy', 'angry', 'sorrow', 'fun', 'surprised', 'neutral']
export const FX: Fx[] = ['blur', 'glitch', 'grayscale', 'pixelate', 'rainbow', 'shake', 'wave']
export const CAMERAS = ['1', '2', '3', '4', '5', '6', '7', '8', '9']
/** The prototype's order. */
export const ACTS: Act[] = ['throw', 'drop', 'food', 'expression', ...ACTIONS, ...TIMED, 'camera', 'fx']
export const RANDOM = 'random'
export const CUSTOM = 'custom'
/** The Host's limits, checked again there. */
export const MAX_STEPS = 5
export const NAME_MAX = 40
export const DAMAGE_MAX = 100
export const ITEM_MAX = 99
const COUNT_MAX = 50
const SECONDS_MAX = 30
/** The most items per second of a "for N seconds" step: a throw carries its count, a drop or food is sent one by one. */
const PER_SECOND_MAX: Record<ItemKind, number> = { throw: 20, drop: 5, food: 5 }
/** Seconds times items per second, over one step. */
const TOTAL_MAX = 300

/** One step as the dialog edits it. `what` is an item name, `random`, `custom`, a face, a camera or an effect. */
export interface StepForm {
  act: Act
  what: string
  /** The item number typed in, for `custom`. */
  idx: number
  mode: 'once' | 'for_seconds'
  /** Items at once, or seconds. */
  n: number
  /** Items per second, for `for_seconds`. */
  perSecond: number
  damage: number
}

export const isItems = (act: Act): act is ItemKind => act in ITEMS
export const isTimed = (act: Act): act is Timed => (TIMED as Act[]).includes(act)

/** What `what` can be for `act`; none when the step has nothing to pick. */
export function choices(act: Act): string[] {
  if (isItems(act)) return [...ITEMS[act], RANDOM, CUSTOM]
  if (act === 'expression') return FACES
  if (act === 'camera') return CAMERAS
  if (act === 'fx') return FX
  return []
}

/** The most `n` can be: seconds for a timed effect or a "for N seconds" step, otherwise items at once. */
export const nMax = (f: StepForm) =>
  isTimed(f.act) ? SECONDS_MAX : f.mode === 'for_seconds' ? Math.min(SECONDS_MAX, Math.floor(TOTAL_MAX / f.perSecond)) : COUNT_MAX

/** The most `perSecond` can be for an item action, by its kind and the seconds. */
export const perSecondMax = (f: StepForm) => Math.min(PER_SECOND_MAX[f.act as ItemKind], Math.floor(TOTAL_MAX / f.n))

/** `f` with another action: the first choice, items at once (a timed effect keeps its seconds), `n` in range. */
export function withAct(f: StepForm, act: Act): StepForm {
  const next = { ...f, act, mode: 'once' as const, perSecond: 1, what: choices(act).includes(f.what) ? f.what : (choices(act)[0] ?? '') }
  return { ...next, n: Math.min(next.n, nMax(next)) }
}

export const blankStep = (act: Act = 'throw'): StepForm => ({ act, what: choices(act)[0] ?? '', idx: 0, mode: 'once', n: 1, perSecond: 1, damage: 0 })

export function toStep(f: StepForm): Step {
  if (isItems(f.act)) {
    const item = f.what === RANDOM ? -1 : f.what === CUSTOM ? f.idx : ITEMS[f.act].indexOf(f.what)
    const amount = f.mode === 'once' ? { mode: 'once' as const, count: f.n } : { mode: 'for_seconds' as const, seconds: f.n, per_second: f.perSecond }
    return { kind: f.act, item, amount, damage: f.damage }
  }
  if (isTimed(f.act)) return { kind: 'timed', effect: f.act, seconds: f.n }
  if (f.act === 'expression') return { kind: 'expression', face: f.what as Face }
  if (f.act === 'camera') return { kind: 'camera', camera: Number(f.what) }
  if (f.act === 'fx') return { kind: 'fx', fx: f.what as Fx }
  return { kind: 'action', action: f.act }
}

export function toForm(s: Step): StepForm {
  switch (s.kind) {
    case 'throw':
    case 'drop':
    case 'food': {
      const name = ITEMS[s.kind][s.item]
      const what = s.item === -1 ? RANDOM : (name ?? CUSTOM)
      const { amount } = s
      const form = { act: s.kind, what, idx: name ? 0 : s.item, damage: s.damage }
      // Saved before the rate existed: 1.
      return amount.mode === 'once'
        ? { ...form, mode: 'once', n: amount.count, perSecond: 1 }
        : { ...form, mode: 'for_seconds', n: amount.seconds, perSecond: amount.per_second ?? 1 }
    }
    case 'timed':
      return { ...blankStep(s.effect), n: s.seconds }
    case 'expression':
      return { ...blankStep('expression'), what: s.face }
    case 'camera':
      return { ...blankStep('camera'), what: String(s.camera) }
    case 'fx':
      return { ...blankStep('fx'), what: s.fx }
    case 'action':
      return blankStep(s.action)
  }
}

/** The seconds an interaction keeps sending ("for N seconds" steps); 0 when it is over at once. */
export const runSeconds = (steps: Step[]) =>
  steps.reduce((sum, s) => sum + ('amount' in s && s.amount.mode === 'for_seconds' ? s.amount.seconds : 0), 0)

export type Trigger = Schemas['AvatarTrigger']
export type Event = Exclude<Trigger['kind'], 'reward'>
/** The toolkit events an interaction can start on, in the dialog's order. */
export const EVENTS: Event[] = ['checkin', 'song_request', 'follow', 'subscribe', 'cheer', 'raid', 'health_zero']

/** Whether a step does damage: an interaction health falling to 0 starts must not, or it would start itself again. */
export const hurts = (forms: StepForm[]) => forms.some((f) => isItems(f.act) && f.damage > 0)
