// 背景音樂: the library, playlists, scene rules and the player, as the single-file prototype showed them.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import { grow, name, song } from '../../many'

type Schemas = components['schemas']

const named = [
  ['t1', 'Lo-fi Morning', 188],
  ['t2', 'Opening Theme', 135],
  ['t3', 'Pixel Quest', 241],
] as const
let tracks = [
  ...named,
  ...Array.from({ length: 20 }, (_, i) => [`t${i + 4}`, `BGM ${String(i + 4).padStart(2, '0')}`, 150 + ((i * 17) % 90)] as const),
].map(([id, title, seconds]) => ({ id: id as string, title: title as string, duration_ms: seconds * 1000 }))

tracks = grow(tracks, Infinity, (i) => ({ id: `tm${i}`, title: `${song(i).title} - ${song(i).artist}`, duration_ms: 150_000 + i * 1000 }))

const ids = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => `t${from + i}`)
let playlists: { id: string; name: string; tracks: string[] }[] = [
  { id: 'lofi', name: '聊天時段', tracks: ['t4', 't1', 't3', ...ids(5, 13)] },
  { id: 'opening', name: '開場音樂', tracks: ['t2', ...ids(14, 15)] },
  { id: 'game', name: '遊戲 BGM', tracks: ['t3', ...ids(16, 22)] },
  { id: 'night', name: '深夜', tracks: ids(19, 23) },
]

const rule = (id: string, name: string, scenes: string[], playlist: string, shuffle: boolean, volume: number, stop = true) => ({
  id, name, scenes, playlist: playlist as string | null, shuffle, volume, autoplay: true, stop_on_leave: stop, enabled: true,
})
let rules: Schemas['SceneRuleBody'][] = [
  rule('chat-time', '聊天時段', ['聊天', '休息中'], 'lofi', true, 60, false),
  rule('opening', '開場音樂', ['開場', '結尾'], 'opening', false, 80),
  rule('game', '遊戲 BGM', ['遊戲畫面'], 'game', true, 35),
]

playlists = grow(playlists, Infinity, (i) => ({ id: `pm${i}`, name: name(i), tracks: ids(4, 4 + (i % 18)) }))
rules = grow(rules, Infinity, (i) => rule(`rm${i}`, name(i + 2), [name(i)], playlists[i % playlists.length]!.id, i % 2 === 0, 20 + i))

const playlistOf = (p: (typeof playlists)[number]): Schemas['MusicPlaylist'] => ({
  ...p,
  tracks: [...p.tracks],
  used_by: rules.filter((r) => r.playlist === p.id).flatMap((r) => r.scenes),
})
const trackOf = (t: (typeof tracks)[number]): Schemas['Track'] => ({
  ...t,
  missing: false,
  used_by: playlists.filter((p) => p.tracks.includes(t.id)).map((p) => p.name),
})

const player = {
  state: 'playing' as Schemas['PlayStateName'],
  list: 'lofi',
  rule: { id: 'chat-time', name: '聊天時段' } as Schemas['PlayerRule'] | null,
  index: 1,
  positionMs: 72_000,
  shuffle: true,
  volume: 50,
}
const payload = (): Schemas['BgmPlayerPayload'] => {
  const list = playlists.find((p) => p.id === player.list)
  const track = tracks.find((t) => t.id === list?.tracks[player.index])
  const on = player.state !== 'stopped' && !!track
  return {
    state: player.state,
    onAir: true,
    playlist: list?.id ?? null,
    rule: player.rule,
    shuffle: player.shuffle,
    volume: player.volume,
    positionMs: player.positionMs,
    track: on ? { id: track.id, title: track.title, durationMs: track.duration_ms, url: '' } : null,
    trackIndex: on ? player.index : null,
    trackCount: list?.tracks.length ?? null,
  }
}
const playerChanged = () => publish('bgm.player', payload())
const step = (by: number) => {
  const n = playlists.find((p) => p.id === player.list)?.tracks.length ?? 0
  if (!n) return
  player.index = (player.index + by + n) % n
  player.positionMs = 0
}

export const snapshot = () => ({ 'bgm.player': [{ payload: payload(), occurredAt: new Date().toISOString() }] })

let nextId = 100
const noName = (name: string) => (!name.trim() ? new Fail('music.invalid', 400) : undefined)

export default {
  '/api/admin/music': {
    get: () => ({ tracks: tracks.map(trackOf), playlists: playlists.map(playlistOf), scene_rules: rules }),
    // The file's name does not reach the fake.
    post: () => {
      const track = { id: `t${++nextId}`, title: `匯入的音樂 ${nextId - 100}`, duration_ms: 180_000 }
      tracks = [...tracks, track]
      return trackOf(track)
    },
  },
  '/api/admin/music/{id}': {
    put: (id, body) => {
      const track = tracks.find((t) => t.id === id)
      if (!track) return new Fail('music.not_found', 404)
      track.title = body.title
      return trackOf(track)
    },
    delete: (id) => {
      tracks = tracks.filter((t) => t.id !== id)
      for (const p of playlists) p.tracks = p.tracks.filter((t) => t !== id)
    },
  },
  '/api/admin/music/{id}/playlists': {
    put: (id, body) => {
      for (const p of playlists) {
        const wanted = body.playlists.includes(p.id)
        if (wanted !== p.tracks.includes(id)) p.tracks = wanted ? [...p.tracks, id] : p.tracks.filter((t) => t !== id)
      }
    },
  },
  '/api/admin/music/playlists': {
    post: (_id, body) => {
      const bad = noName(body.name)
      if (bad) return bad
      const list = { id: `p${++nextId}`, name: body.name.trim(), tracks: [] }
      playlists = [...playlists, list]
      return playlistOf(list)
    },
  },
  '/api/admin/music/playlists/{id}': {
    put: (id, body) => {
      const list = playlists.find((p) => p.id === id)
      if (!list) return new Fail('music.not_found', 404)
      const bad = noName(body.name)
      if (bad) return bad
      list.name = body.name.trim()
      return playlistOf(list)
    },
    delete: (id) => {
      playlists = playlists.filter((p) => p.id !== id)
      rules = rules.map((r) => (r.playlist === id ? { ...r, playlist: null } : r))
    },
  },
  '/api/admin/music/scene-rules': { put: (_id, body) => (rules = body) },
  '/api/admin/music/player': {
    post: (_id, body) => {
      if (body.action === 'play') {
        if (body.playlist && body.playlist !== player.list) Object.assign(player, { list: body.playlist, index: 0, positionMs: 0, rule: null })
        player.state = 'playing'
      } else if (body.action === 'pause') player.state = 'paused'
      else if (body.action === 'stop') Object.assign(player, { state: 'stopped', positionMs: 0 })
      else if (body.action === 'next') step(1)
      else if (body.action === 'previous') step(-1)
      else if (body.action === 'seek') player.positionMs = body.position_ms
      playerChanged()
    },
  },
  '/api/admin/music/player/options': {
    put: (_id, body) => {
      Object.assign(player, { shuffle: body.shuffle, volume: body.volume })
      playerChanged()
    },
  },
  '/api/admin/music/player/test': { post: () => {} },
} satisfies Handlers
