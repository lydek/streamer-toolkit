// Effects: named movements a part of any template can use. A pack is plain data (basicEffects.json has the built-in
// one in the format an imported pack would have), with no CSS and no scripts, and no effect knows which part it is on.
import basic from './basicEffects.json'
import type { Kind } from './model'
import { imported, packEffects } from './packs'

/** When an effect plays; also the order they apply in, so leaving wins over a loop. */
export const MOMENTS = ['enter', 'loop', 'stamp', 'leave'] as const
export type Moment = (typeof MOMENTS)[number]

interface Step {
  /** Percent of the effect's time. */
  at: number
  /** Percent of the part's own size, so one effect fits a small icon and a whole card. */
  x?: number
  y?: number
  scale?: number
  rotate?: number
  opacity?: number
  blur?: number
  brightness?: number
}
export interface Effect {
  id: string
  name: string
  for: Moment[]
  ms: number
  ease: string
  frames: Step[]
}
/** One effect as a part uses it. */
export interface Used {
  use: string
  ms: number
  delay: number
}
/** By `keyOf` the part or layer, WHOLE for the whole template: one effect for each moment. */
export type Effects = Record<string, Partial<Record<Moment, Used>>>
export const WHOLE = 'whole'
export const MS: [number, number] = [100, 10000]
export const DELAY: [number, number] = [0, 5000]

export const EFFECTS = basic.effects as Effect[]
export const effectOf = (id: string): Effect | undefined => EFFECTS.find((e) => e.id === id) ?? packEffects.find((e) => e.id === id)
/** The built-in effects, those of the imported packs, and the one in use even after its pack was removed. */
export const effectsFor = (moment: Moment, now?: string): Effect[] => [...EFFECTS, ...packEffects.filter((e) => imported.includes(e.pack) || e.id === now)].filter((e) => e.for.includes(moment))
/** The effect with its own timing. */
export const used = (id: string, delay = 0): Used => ({ use: id, ms: effectOf(id)!.ms, delay })

/** The moments the selected thing has; `key` as in Effects. */
export function momentsOf(kind: Kind, key: string): Moment[] {
  // The chat never leaves the screen: a message or an event only comes in, and a layer is always there.
  if (kind === 'chat') return key === 'p:msg' || key === 'p:event' ? ['enter'] : key.startsWith('l:') ? ['loop'] : []
  // An alert has no whole of its own: its card is a part.
  if (kind === 'alerts' && key === WHOLE) return []
  // The slots come with their card; what comes in on its own is the new stamp.
  if (key === 'p:stamps') return ['loop', 'stamp']
  // What is on the card goes with it: leaving alone would only leave a hole. An alert's layers are not on its card.
  const outermost = kind === 'alerts' ? key === 'p:card' || key.startsWith('l:') : key === WHOLE
  return outermost ? ['enter', 'loop', 'leave'] : ['enter', 'loop']
}

/** The frames as the Web Animations API takes them. `transform` leaves `translate` and `rotate`, which hold the part's
 *  place and its 進階樣式, alone; a property left out of the last frame returns to the part's own value. */
export const webFrames = (e: Effect) =>
  e.frames.map(({ at, x = 0, y = 0, scale = 1, rotate = 0, opacity, blur = 0, brightness = 1 }) => ({
    offset: at / 100,
    transform: `translate(${x}%, ${y}%) rotate(${rotate}deg) scale(${scale})`,
    ...(e.frames.some((f) => f.blur != null || f.brightness != null) && { filter: `blur(${blur}px) brightness(${brightness})` }),
    ...(opacity != null && { opacity }),
  }))

/** What the canvas plays: the entrance, everything from entrance to exit, or one effect just picked. */
export interface Play {
  all?: boolean
  only?: { key: string; moment: Moment }
}
