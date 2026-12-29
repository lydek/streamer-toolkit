// 計數器: the old file's two counters and one per-viewer count.
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import type { components } from '../../../src/api/schema'
import { grow, name, person, word } from '../../many'

type S = components['schemas']
let counters: S['CounterBody'][] = [
  { id: 'c1', name: '抽獎次數', command: '抽獎', allowed: 'moderator', per_stream: true, value: 12 },
  { id: 'c2', name: '被抓包', command: '抓包', allowed: 'moderator', per_stream: false, value: 3 },
]
const count = (display_name: string, value: number): S['ViewerCountBody'] => ({ display_name, login: display_name, twitch_user_id: display_name, value })
const guesses = [count('小魚', 3), count('莓莓', 2), count('阿凱', 2), count('小雨', 2), count('橘子', 2)]
let viewerCounters: { id: string; name: string; counts: S['ViewerCountBody'][] }[] = [{ id: 'w1', name: '猜中次數', counts: guesses }]
counters = grow(counters, Infinity, (i) => ({ id: `cm${i}`, name: name(i), command: word(i), allowed: 'moderator', per_stream: i % 2 === 0, value: i * 7 }))
guesses.push(...grow<S['ViewerCountBody']>([], Infinity, (i) => count(person(i + 10), Math.max(1, 200 - i))))
viewerCounters = grow(viewerCounters, Infinity, (i) => ({ id: `wm${i}`, name: name(i), counts: Array.from({ length: Math.min(i * 3, 200) }, (_, j) => count(person(j), Math.max(1, 90 - j))) }))
let next = 3

/** What the viewer counters hold for one viewer. */
export const countsOf = (user: string) => viewerCounters.flatMap((c) => c.counts.filter((x) => x.display_name === user).map((x) => ({ name: c.name, count: x.value })))

const missing = () => new Fail('counter.not_found', 404)
// The Host also answers `commands.taken` with the module and label; Fail carries only the code and status.
const taken = (command: string, except?: string) =>
  command !== '' && counters.some((c) => c.id !== except && c.command.toLowerCase() === command.toLowerCase())
// The Host answers `counter.invalid` for a blank name or a command that is not one word of at most 25 characters.
const invalid = (name: string, command = '') => {
  const word = command.trim().replace(/^!/, '')
  return name.trim() === '' || [...word].length > 25 || /[\s!]/.test(word)
}
const values = (): S['CounterValuesPayload'] => ({ counters: counters.map(({ id, name, value }) => ({ id, name, value })) })
const changed = () => publish('counter.values', values())
const body_ = ({ id, name, counts }: (typeof viewerCounters)[number]): S['ViewerCounterBody'] => {
  const sorted = [...counts].sort((a, b) => b.value - a.value)
  return { id, name, total: counts.reduce((sum, c) => sum + c.value, 0) + (id === 'w1' ? 6 : 0), top: sorted.slice(0, 3) }
}
const set = (id: string, value: (before: number) => number) => {
  const c = counters.find((x) => x.id === id)
  if (!c) return missing()
  c.value = value(c.value)
  changed()
}

export const flow = { every: 5, arrive: (i: number) => void set(counters[i % counters.length]?.id ?? '', (n) => n + 1) }

/** For the bot's preview, which leaves a counter it cannot find as typed. */
export const counterNames = () => counters.map((c) => c.name)
export const snapshot = () => ({ 'counter.values': [{ payload: values() }] })

export default {
  '/api/admin/counters': {
    get: () => counters,
    post: (_id, body) => {
      if (invalid(body.name, body.command)) return new Fail('counter.invalid', 400)
      if (taken(body.command)) return new Fail('commands.taken', 409)
      const created = { id: `c${next++}`, value: 0, ...body, name: body.name.trim() }
      counters = [...counters, created]
      changed()
      return created
    },
  },
  '/api/admin/counters/{id}': {
    put: (id, body) => {
      const c = counters.find((x) => x.id === id)
      if (!c) return missing()
      if (invalid(body.name, body.command)) return new Fail('counter.invalid', 400)
      if (taken(body.command, id)) return new Fail('commands.taken', 409)
      Object.assign(c, body, { name: body.name.trim() })
      changed()
      return c
    },
    delete: (id) => {
      counters = counters.filter((c) => c.id !== id)
      changed()
    },
  },
  '/api/admin/counters/{id}/add': { post: (id, body) => set(id, (v) => Math.max(0, v + body.delta)) },
  '/api/admin/counters/{id}/reset': { post: (id) => set(id, () => 0) },
  '/api/admin/counters/viewers': {
    get: () => viewerCounters.map(body_),
    post: (_id, body) => {
      if (invalid(body.name)) return new Fail('counter.invalid', 400)
      const created = { id: `w${next++}`, name: body.name.trim(), counts: [] }
      viewerCounters = [...viewerCounters, created]
      return body_(created)
    },
  },
  '/api/admin/counters/viewers/{id}': {
    put: (id, body) => {
      if (invalid(body.name)) return new Fail('counter.invalid', 400)
      viewerCounters.forEach((c) => c.id === id && (c.name = body.name.trim()))
    },
    delete: (id) => void (viewerCounters = viewerCounters.filter((c) => c.id !== id)),
  },
  '/api/admin/counters/viewers/{id}/counts': { get: (id) => viewerCounters.find((c) => c.id === id)?.counts ?? [] },
  '/api/admin/counters/viewers/{id}/search': {
    get: (id, _body, query) => {
      const q = (query.get('q') ?? '').toLowerCase()
      return (viewerCounters.find((c) => c.id === id)?.counts ?? []).filter((c) => c.display_name.toLowerCase().includes(q))
    },
  },
  '/api/admin/counters/viewers/{id}/add': {
    post: (id, body) => {
      const counter = viewerCounters.find((c) => c.id === id)
      if (!counter) return missing()
      const found = counter.counts.find((c) => c.twitch_user_id === body.twitch_user_id)
      if (!found) return new Fail('counter.viewer_not_found', 404)
      found.value = Math.max(0, found.value + body.delta)
    },
  },
} satisfies Handlers
