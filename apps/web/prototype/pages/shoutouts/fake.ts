// 推薦頻道: the clip playing (paused by a mode), the queue and this stream's shoutouts, as in the old file.
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import type { components } from '../../../src/api/schema'
import { before, grow, login, name, person } from '../../many'

type S = components['schemas']
const clip = (id: string, title: string, broadcasterName: string, seconds: number, labels: string[] = []): S['ClipInfo'] =>
  ({ id, title, broadcasterName, durationMs: seconds * 1000, labels })
const at = (h: number, m: number) => new Date(new Date().setHours(h, m, 0, 0)).toISOString()

let player: S['ClipQueue'] = {
  state: 'stopped', sessionId: 's1', elapsedMs: null, held: true,
  current: clip('k1', '神操作', 'nightowl_tw', 30),
  queue: [
    { entry: 'q1', ...clip('k2', '差一格血翻盤', 'pianocat', 28) },
    { entry: 'q2', ...clip('k3', '跳錯坑', 'orange_lab', 17, ['labeled']) },
  ],
}
const shoutout = (id: string, channelName: string, time: string, raid: boolean, title?: string): S['ShoutoutInfo'] => ({
  id, channelName, channelLogin: channelName, at: time, raid, shoutoutError: null,
  clip: title ? { id: `${id}-clip`, title, durationMs: 30_000 } : null,
})
let history = [shoutout('h1', 'nightowl_tw', at(21, 37), true, '神操作'), shoutout('h2', 'pianocat', at(20, 15), false)]
player.queue.push(...grow<(typeof player.queue)[number]>([], Infinity, (i) => ({ entry: `qm${i}`, ...clip(`km${i}`, name(i), login(i), 15 + i) })))
history = grow(history, Infinity, (i) => shoutout(`hm${i}`, login(i), before(i, 4), i % 3 === 0, i % 2 ? name(i) : undefined))
let clipSettings: S['ClipSettings'] = { bufferSecs: 2, skipLabeled: true }
let settings: S['ShoutoutSettings'] = { autoOnRaid: true, clipDays: 90, maxClipSecs: 60 }
let next = 3

const change = (patch: Partial<typeof player>) => {
  player = { ...player, held: false, ...patch }
  publish('clip.state', snapshot()['clip.state'][0]!.payload)
}
/** The list the admin socket's first message carries, read from the player at call time (a reconnect agrees with GET /clips). */
export const snapshot = () => ({
  'clip.state': [{
    payload: {
      state: player.state,
      sessionId: player.sessionId,
      clip: player.current && { id: player.current.id, title: player.current.title, broadcasterName: player.current.broadcasterName, durationMs: player.current.durationMs },
    } satisfies S['ClipStatePayload'],
  }],
})
const advance = () => {
  const [head, ...queue] = player.queue
  change(head ? { current: head, queue, state: 'estimated_playing' } : { current: null, queue: [], state: 'idle' })
}

export default {
  '/api/admin/clips': {
    get: () => player,
    post: (_id, body) => {
      const entry = { entry: `q${next++}`, ...clip(`k${next}`, body.input, 'nightowl_tw', 30) }
      change({ queue: [...player.queue, entry] })
      return entry
    },
    delete: () => change({ queue: [] }),
  },
  '/api/admin/clips/{entry}': { delete: (id) => change({ queue: player.queue.filter((q) => q.entry !== id) }) },
  '/api/admin/clips/play': { post: () => (player.current ? change({ state: 'estimated_playing' }) : advance()) },
  '/api/admin/clips/replay': { post: () => change({ state: 'estimated_playing' }) },
  '/api/admin/clips/skip': { post: () => advance() },
  '/api/admin/clips/settings': { get: () => clipSettings, put: (_id, body) => void (clipSettings = body) },
  '/api/admin/shoutouts/settings': { get: () => settings, put: (_id, body) => void (settings = body) },
  '/api/admin/shoutouts': {
    get: () => history,
    post: (_id, body) => {
      const sent = shoutout(`h${next++}`, body.channel, new Date().toISOString(), false)
      history = [sent, ...history]
      publish('clips.shoutouts', {})
      return { shoutout: sent, clipError: null, notRecorded: false }
    },
  },
  '/api/admin/shoutouts/{id}/replay': {
    post: (id) => {
      const found = history.find((s) => s.id === id)
      if (!found) return new Fail('shoutout.not_found', 404)
      return found.clip ? undefined : new Fail('shoutout.no_clip', 409)
    },
  },
  '/api/admin/shoutouts/suggestions': {
    get: () => ({
      raiders: grow([{ login: 'momo_0802', name: 'momo_0802', viewers: 12 }], Infinity, (i) => ({ login: login(i), name: person(i), viewers: 40 - i })),
      past: grow([{ login: 'pianocat', name: 'pianocat', count: 2, lastAt: at(20, 15) }], Infinity, (i) => ({ login: login(i + 20), name: person(i + 20), count: 1 + (i % 5), lastAt: before(i, 60) })),
    }),
  },
} satisfies Handlers
