// 音效: the single-file prototype's four sounds and where each is used.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import type { Combo, Entry, Step } from './combo'

type Schemas = components['schemas']

let sounds: (Pick<Schemas['Sound'], 'id' | 'label' | 'volume' | 'duration_ms'> & { kind?: 'combo'; steps?: Step[] })[] = [
  { id: 'ding', label: '叮咚', volume: 80, duration_ms: 1200 },
  { id: 'cheer', label: '歡呼', volume: 65, duration_ms: 3000 },
  { id: 'water', label: '喝水', volume: 100, duration_ms: 2000 },
  { id: 'clap', label: '拍手', volume: 70, duration_ms: 2500 },
  {
    id: 'combo-clap',
    kind: 'combo',
    label: '連拍三下',
    volume: 90,
    duration_ms: 2900,
    steps: [{ type: 'sound', sound_id: 'clap', volume: 100, repeat: 3, gap_ms: 200 }],
  },
]
let slots: Record<string, string | string[]> = {
  checkin: 'ding',
  'alert.subscribe': 'ding',
  'alert.raid': 'cheer',
  'alert.cheer': 'silent',
  'checkin.full': 'silent',
  'reward.r-water': 'water',
  'reward.r-cat': ['cheer', 'clap'],
  'reward.r-hydrate': 'ding',
}
let volume = 80
// What each built-in sound plays at; the alert and check-in pages show it.
const builtInVolumes = Object.fromEntries(['follow', 'subscribe', 'resubscribe', 'gift', 'cheer', 'raid', 'hypetrain', 'shared', 'charity'].map((k) => [`alert.${k}`, 60]).concat([['checkin', 60], ['checkin.full', 60]]))
let nextId = 0
let nextCombo = 0

// The library's own demo lists where a sound is used; random picks of a reward are shown on 兌換時播放 only.
const usedBy = (id: string) => Object.entries(slots).flatMap(([slot, chosen]) => (chosen === id && slot !== 'reward.r-hydrate' ? [slot] : []))
// Combos that play a sound, kept apart from `used_by` (which holds slot keys).
const combosUsing = (id: string) =>
  sounds.flatMap((c) => (c.steps?.some((st) => st.type === 'sound' && st.sound_id === id) ? [{ id: c.id, label: c.label }] : []))
// The contract has no combos yet, so what they add to a sound is typed by hand (combo.ts) and cast to the contract's.
const soundOf = (s: (typeof sounds)[number]): Schemas['Sound'] =>
  ({ ...s, used_by: usedBy(s.id), used_by_combos: combosUsing(s.id) }) satisfies Entry as Schemas['Sound']

/** As the Host: a combo's length is where its last sound ends; a member not measured yet counts as 5 s. */
function lengthOfCombo(steps: Step[]) {
  let cursor = 0
  let end = 0
  for (const s of steps) {
    if (s.type === 'wait') cursor += s.ms
    else {
      const own = sounds.find((m) => m.id === s.sound_id)?.duration_ms ?? 5000
      end = Math.max(end, cursor + (s.repeat - 1) * s.gap_ms + own)
      cursor += (s.repeat - 1) * s.gap_ms
    }
  }
  return end
}

type ComboBody = { label: string; volume: number; steps: Step[] }
// Not in the contract yet, so typed here; the spread below casts them in. Listed first: `/combos` must be tried before `/{id}`.
const comboHandlers = {
  '/api/admin/sounds/combos': {
    post: (_id: string, body: ComboBody): Entry => {
      const combo: Combo = { id: `c${++nextCombo}`, kind: 'combo', label: body.label.trim(), volume: body.volume, duration_ms: lengthOfCombo(body.steps), steps: body.steps, used_by: [] }
      sounds = [...sounds, combo]
      return combo
    },
  },
  '/api/admin/sounds/combos/{id}': {
    put: (id: string, body: ComboBody): Entry | Fail => {
      const combo = sounds.find((s) => s.id === id && s.kind === 'combo')
      if (!combo) return new Fail('sound.not_found', 404)
      Object.assign(combo, { label: body.label.trim(), volume: body.volume, steps: body.steps, duration_ms: lengthOfCombo(body.steps) })
      return soundOf(combo)
    },
  },
}

export default {
  ...(comboHandlers as unknown as Handlers),
  '/api/admin/sounds': {
    get: () => ({ sounds: sounds.map(soundOf), slots: slots as Record<string, never>, built_in_volumes: builtInVolumes, volume }),
    // The file's name does not reach the fake.
    post: () => {
      const sound = { id: `s${++nextId}`, label: `匯入的音效 ${nextId}`, volume: 100, duration_ms: 1500 }
      sounds = [...sounds, sound]
      return soundOf(sound)
    },
  },
  '/api/admin/sounds/{id}': {
    put: (id, body) => {
      const sound = sounds.find((s) => s.id === id)
      if (!sound) return new Fail('sound.not_found', 404)
      // As the Host: an empty name or a volume over 100 is refused, and the page puts the saved value back.
      if (!body.label.trim() || body.volume < 0 || body.volume > 100) return new Fail('sound.invalid', 400)
      // The Host stores the name trimmed.
      Object.assign(sound, { label: body.label.trim(), volume: body.volume })
      return soundOf(sound)
    },
    delete: (id) => {
      // Deleting a sound a combo plays is refused; the page lists the combos from the library.
      if (combosUsing(id).length) return new Fail('sound.in_use_by_combo', 409)
      sounds = sounds.filter((s) => s.id !== id)
      slots = Object.fromEntries(
        Object.entries(slots).flatMap(([slot, chosen]) => {
          const left = [chosen].flat().filter((s) => s !== id)
          return left.length ? [[slot, Array.isArray(chosen) ? left : left[0]]] : []
        }),
      )
    },
  },
  '/api/admin/sounds/{id}/play': { post: () => {} },
  '/api/admin/sounds/stop': { post: () => {} },
  '/api/admin/sounds/volume': { put: (_id, body) => void (volume = body.volume) },
  '/api/admin/sounds/slots/{slot}': {
    put: (slot, body) => {
      const chosen = body.sounds?.length ? body.sounds : body.sound
      if (chosen) slots[slot] = chosen
      else delete slots[slot]
    },
  },
} satisfies Handlers
