// 背景音樂: the library, playlists, scene rules and the player, as the single-file prototype showed them.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { publish } from '../../world'
import { grow, many, name, song } from '../../many'
import { removeYoutube, youtube, youtubeOf } from './youtube'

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
  { id: 'lofi', name: '聊天時段', tracks: ['t4', 'y1', 't1', 't3', 'y2', ...ids(5, 13)] },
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
// One playlist as long as the library is, with songs left to add.
if (many) playlists[0]!.tracks = [...new Set([...playlists[0]!.tracks, ...tracks.filter((_, i) => i % 3).map((t) => t.id)])]
/** The scene rules, which a profile holds. */
export const sceneRules = { get: () => rules, set: (next: typeof rules) => void (rules = next) }
rules = grow(rules, Infinity, (i) => rule(`rm${i}`, name(i + 2), [name(i)], playlists[i % playlists.length]!.id, i % 2 === 0, 20 + i))

const playlistOf = (p: (typeof playlists)[number]): Schemas['MusicPlaylist'] => ({
  ...p,
  tracks: [...p.tracks],
  used_by: rules.filter((r) => r.playlist === p.id).flatMap((r) => r.scenes),
})
// The imported files, then the YouTube videos.
const allTracks = () => [...tracks, ...youtube.map(({ id, title, duration_ms }) => ({ id, title, duration_ms }))]
const trackOf = (t: { id: string; title: string; duration_ms: number | null }): Schemas['Track'] => ({
  ...t,
  missing: false,
  used_by: playlists.filter((p) => p.tracks.includes(t.id)).map((p) => p.name),
})

const player = {
  state: 'playing' as Schemas['PlayStateName'],
  list: 'lofi',
  rule: { id: 'chat-time', name: '聊天時段' } as Schemas['PlayerRule'] | null,
  index: 1,
  // Where the track was at `since`; it goes on from there while playing.
  positionMs: 72_000,
  since: Date.now(),
  shuffle: true,
  volume: 50,
}
const position = () => player.positionMs + (player.state === 'playing' ? Date.now() - player.since : 0)
const seekTo = (positionMs: number) => Object.assign(player, { positionMs, since: Date.now() })
const payload = (): Schemas['BgmPlayerPayload'] => {
  const list = playlists.find((p) => p.id === player.list)
  const track = allTracks().find((t) => t.id === list?.tracks[player.index])
  const on = player.state !== 'stopped' && !!track
  return {
    state: player.state,
    onAir: true,
    playlist: list?.id ?? null,
    rule: player.rule,
    shuffle: player.shuffle,
    volume: player.volume,
    // shortcut: a track that ends stays at its end; the prototype starts the next one only when asked.
    positionMs: Math.min(position(), track?.duration_ms ?? Infinity),
    track: on ? { id: track.id, title: track.title, durationMs: track.duration_ms ?? 0, url: '' } : null,
    trackIndex: on ? player.index : null,
    trackCount: list?.tracks.length ?? null,
  }
}
const playerChanged = () => publish('bgm.player', payload())
const queue = () => playlists.find((p) => p.id === player.list)?.tracks ?? []
/** Starts the track at `index`, or the nearest one `by` steps on that YouTube lets play; stops when there is none. */
const startAt = (index: number, by = 1) => {
  const list = queue()
  seekTo(0)
  for (let i = 0; i < list.length; i++) {
    player.index = (((index + i * by) % list.length) + list.length) % list.length
    const video = youtubeOf(list[player.index]!)
    if (video?.blocked) continue
    // The overlay reports a video's length once it plays.
    if (video) video.duration_ms ??= 200_000
    return
  }
  player.state = 'stopped'
}
/** Changes the playlists; the track playing goes on wherever it now is, and the one after it starts when it is gone. */
const keepPlaying = (change: () => void) => {
  const playing = queue()[player.index]
  change()
  const at = queue().indexOf(playing ?? '')
  if (at >= 0) player.index = at
  // Stopped, nothing goes on to play.
  else if (player.state === 'stopped') player.index = 0
  else startAt(player.index)
  playerChanged()
}


export const snapshot = () => ({ 'bgm.player': [{ payload: payload(), occurredAt: new Date().toISOString() }] })

let nextId = 100
const noName = (name: string) => (!name.trim() ? new Fail('music.invalid', 400) : undefined)

export default {
  '/api/admin/music': {
    get: () => ({ tracks: allTracks().map(trackOf), playlists: playlists.map(playlistOf), scene_rules: rules }),
    // The file's name does not reach the fake.
    post: () => {
      const track = { id: `t${++nextId}`, title: `匯入的音樂 ${nextId - 100}`, duration_ms: 180_000 }
      tracks = [...tracks, track]
      return trackOf(track)
    },
  },
  '/api/admin/music/{id}': {
    put: (id, body) => {
      const track = tracks.find((t) => t.id === id) ?? youtube.find((t) => t.id === id)
      if (!track) return new Fail('music.not_found', 404)
      track.title = body.title
      return trackOf(track)
    },
    delete: (id) => {
      keepPlaying(() => {
        tracks = tracks.filter((t) => t.id !== id)
        removeYoutube(id)
        for (const p of playlists) p.tracks = p.tracks.filter((t) => t !== id)
      })
    },
  },
  '/api/admin/music/{id}/playlists': {
    put: (id, body) => {
      keepPlaying(() => {
        for (const p of playlists) {
          const wanted = body.playlists.includes(p.id)
          if (wanted !== p.tracks.includes(id)) p.tracks = wanted ? [...p.tracks, id] : p.tracks.filter((t) => t !== id)
        }
      })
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
      keepPlaying(() => (playlists = playlists.filter((p) => p.id !== id)))
      rules = rules.map((r) => (r.playlist === id ? { ...r, playlist: null } : r))
    },
  },
  '/api/admin/music/playlists/{id}/tracks': {
    put: (id, body) => {
      if (!playlists.some((p) => p.id === id)) return new Fail('music.not_found', 404)
      keepPlaying(() => (playlists = playlists.map((p) => (p.id === id ? { ...p, tracks: body.tracks } : p))))
    },
  },
  '/api/admin/music/scene-rules': { put: (_id, body) => (rules = body) },
  '/api/admin/music/player': {
    post: (_id, body) => {
      if (body.action === 'play') {
        seekTo(position())
        player.state = 'playing'
        if (body.playlist && body.playlist !== player.list) {
          Object.assign(player, { list: body.playlist, rule: null })
          startAt(0)
        } else if (!queue().length || youtubeOf(queue()[player.index] ?? '')?.blocked) startAt(player.index)
      } else if (body.action === 'pause') {
        seekTo(position())
        player.state = 'paused'
      } else if (body.action === 'stop') Object.assign(player, { state: 'stopped', positionMs: 0 })
      else if (body.action === 'next') startAt(player.index + 1)
      else if (body.action === 'previous') startAt(player.index - 1, -1)
      else if (body.action === 'seek') seekTo(body.position_ms)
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
