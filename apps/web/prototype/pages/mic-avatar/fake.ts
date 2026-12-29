// 跳跳: the image sets, the mic it listens to and how it moves. Plain colors stand in for the pictures.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { grow, name } from '../../many'

type S = components['schemas']

const swatch = (file: string, color: string): S['MicPicture'] => ({
  name: `${file}.png`,
  url: `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 4 3" preserveAspectRatio="none"><rect width="4" height="3" fill="${color}"/></svg>`)}`,
})
const set = (n: number, name: string, idle: string, talk?: string, afk?: string): S['MicSet'] => ({
  id: `set${n}`, name, idle: swatch(`idle-${n}`, idle), talk: talk ? swatch(`talk-${n}`, talk) : null, afk: afk ? swatch(`afk-${n}`, afk) : null,
})
let sets = grow<S['MicSet']>([
  set(1, '平常', '#2f3a5a', '#3a2f5a', '#33384f'),
  set(2, '聖誕節', '#2f5a3a', '#5a2f35', '#4b4a2f'),
  // Enough to overflow the card, to show the list scrolling.
  ...['萬聖節', '新年', '睡衣', '夏天', '遊戲夜', '生日'].map((name, i) => set(i + 3, name, `hsl(${i * 60} 30% 27%)`, `hsl(${i * 60 + 20} 30% 27%)`, `hsl(${i * 60 + 40} 20% 25%)`)),
], Infinity, (i) => set(i + 1, name(i), `hsl(${i * 37} 30% 27%)`))
let next = sets.length + 1
let active: string | null = 'set1'
let animation: S['MicAnimation'] = 'bounce'
let detect: S['MicDetect'] = { input: '麥克風', threshold: 35, smoothing: 40, afkMinutes: 5 }

/** Pictures sent here since the page loaded, by the name they were stored under. */
const uploaded = new Map<string, S['MicPicture']>()
const picture = (stored: string | null | undefined) =>
  stored ? (uploaded.get(stored) ?? sets.flatMap((s) => [s.idle, s.talk, s.afk]).find((p) => p?.name === stored) ?? null) : null
const setOf = (id: string, body: S['MicSetBody']): S['MicSet'] | Fail => {
  const idle = picture(body.idle)
  return idle ? { id, name: body.name, idle, talk: picture(body.talk), afk: picture(body.afk) } : new Fail('mic_avatar.invalid_picture', 400)
}
const missing = () => new Fail('mic_avatar.set_not_found', 404)

export const snapshot = () => ({ 'mic-avatar.state': [{ payload: { state: 'talking' } satisfies S['MicState'] }] })
export default {
  '/api/admin/mic-avatar/detect': { get: () => detect, put: (_, body) => void (detect = body) },
  '/api/admin/mic-avatar/animation': { get: () => ({ animation }), put: (_, body) => void (animation = body.animation) },
  '/api/admin/mic-avatar/pictures': {
    post: (_, body, query) => {
      const stored = { name: `${uploaded.size + 1}-${query.get('name')}`, url: URL.createObjectURL(body as unknown as Blob) }
      uploaded.set(stored.name, stored)
      return stored
    },
  },
  '/api/admin/mic-avatar/sets': {
    get: () => ({ active, sets }),
    post: (_, body) => {
      const made = setOf(`set${next++}`, body)
      if (!(made instanceof Fail)) sets = [...sets, made]
      return made
    },
  },
  '/api/admin/mic-avatar/sets/{id}': {
    put: (id, body) => {
      if (!sets.some((s) => s.id === id)) return missing()
      const made = setOf(id, body)
      if (!(made instanceof Fail)) sets = sets.map((s) => (s.id === id ? made : s))
      return made
    },
    delete: (id) => {
      if (!sets.some((s) => s.id === id)) return missing()
      sets = sets.filter((s) => s.id !== id)
      if (active === id) active = null
    },
  },
  '/api/admin/mic-avatar/sets/{id}/use': { post: (id) => (sets.some((s) => s.id === id) ? void (active = id) : missing()) },
} satisfies Handlers
