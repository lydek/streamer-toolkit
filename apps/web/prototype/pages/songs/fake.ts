// 點歌, 歌單, 點歌規則 and 練唱台: one file, since they share the songs. The old prototype's demo data.
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import type { Board, Found, Request, Song } from './extra'
import { publish } from '../../world'
import { FLOW_KEPT, at as pick, grow, login, name, person, song as made } from '../../many'

type Schemas = components['schemas']

const ago = (days: number) => new Date(Date.now() - days * 86_400_000 - 3_600_000).toISOString()
const today = (hm: string) => new Date(`${new Date().toDateString()} ${hm}`).toISOString()
let next = 1
const id = () => `new-${next++}`

const category = (cid: string, name: string, songs: number, requestable = true): Schemas['CategoryView'] => ({ id: cid, name, songs, requestable })
let categories = [category('c-zh', '華語', 62), category('c-ja', '日語', 41), category('c-en', '英文', 15), category('c-no', '待練勿點', 10, false)]

const song = (sid: string, title: string, artist: string, category_id: string | null, last_sung_at: string | null, request_count: number, extra: Partial<Song> = {}): Song => ({
  id: sid, title, artist, category_id, last_sung_at, request_count, youtube_url: null, ...extra,
})
let songs = [
  song('s1', '晴天', '周杰倫', 'c-zh', ago(0), 14, { youtube_url: 'https://youtu.be/sunny' }),
  song('s2', 'Lemon', '米津玄師', 'c-ja', ago(3), 9, { youtube_url: 'https://youtu.be/lemon', cooling_down: true }),
  song('s3', '修煉愛情', '林俊傑', 'c-zh', ago(41), 3),
  song('s4', '新歌練習中', '', 'c-no', null, 0),
]
let more = [
  song('s5', '晴天娃娃', 'Aimer', 'c-ja', ago(41), 2, { booth: 'ready' }),
  song('s6', '晴天（Live）', '周杰倫', 'c-zh', null, 0, { booth: 'missing' }),
]
categories = grow(categories, Infinity, (i) => category(`c-many${i}`, name(i), i * 3, i % 6 !== 5))
songs = grow(songs, Infinity, (i) => song(`sm${i}`, made(i).title, made(i).artist, pick(categories, i).id, i % 4 ? ago(i) : null, i % 17))
const everySong = () => [...songs, ...more]
/** The demo library says 128 songs, 96 with a link; changes to the listed ones count from there. */
const totals = () => ({ total: 128 + songs.length - 4, linked: 96 + songs.filter((s) => s.youtube_url).length - 2 })

const video = (title: string, channel: string, slug: string) => ({ title, channel, url: `https://youtu.be/${slug}` })
const candidates: Record<string, Omit<Found, 'id'>> = {
  s3: { sure: true, video: video('林俊傑 修煉愛情 官方 MV', '林俊傑', 'practice-love'), videos: [video('林俊傑 修煉愛情 官方 MV', '林俊傑', 'practice-love'), video('修煉愛情 伴奏版', '伴奏頻道', 'practice-inst'), video('修煉愛情 Live', '演唱會剪輯', 'practice-live')] },
  s4: { sure: false, video: null, videos: [video('新歌練習 翻唱', '某翻唱頻道', 'newsong-cover'), video('新歌練習 伴奏', '伴奏頻道', 'newsong-inst')] },
}
const found = (sid: string): Found => ({ id: sid, ...(candidates[sid] ?? { sure: false, video: null }) })

const request = (rid: string, title: string, artist: string, viewer: string | null, at: string, extra: Partial<Request> = {}): Request => ({
  id: rid, title, artist, viewer, requested_at: today(at), by_hand: false, points: false, cost: null, random: false, key_shift: 0, started_at: null, finished_at: null, song_id: null, ...extra,
})
/** Minutes each queued song takes, and what is left of the one being sung. */
const length: Record<string, number> = { q1: 4, q2: 5, q3: 5, q4: 4, q5: 4 }
const REMAINING = 4

let singing: Request | null = request('r0', '晴天', '周杰倫', '小魚', '21:00', {
  song_id: 's1', points: true, cost: 500, key_shift: 2, started_at: new Date(Date.now() - 151_000).toISOString(), viewer_initial: '魚', viewer_color: '#3a3f6b',
})
let queued: Request[] = [
  request('q1', '小幸運', '田馥甄', '橘子', '21:10'),
  request('q2', '告白氣球', '周杰倫', '阿凱', '21:14', { points: true }),
  request('q3', '突然好想你', '五月天', '莓莓', '21:16'),
  request('q4', '天后', '陳勢安', null, '21:20', { random: true }),
  request('q5', '倒數', '鄧紫棋', '小魚', '21:22'),
]
let sung: Request[] = [
  request('d1', '演員', '薛之謙', '阿凱', '21:20', { finished_at: today('21:32') }),
  request('d2', '稻香', '周杰倫', '小魚', '21:05', { finished_at: today('21:18') }),
  request('d3', '修煉愛情', '林俊傑', '莓莓', '20:50', { finished_at: today('21:02') }),
]
let reviews: Schemas['ReviewView'][] = [
  { id: 'v1', viewer: '路人甲', words: '晴天 周董', points: false, score: 92, requested_at: today('21:12'), song: { id: 's1', title: '晴天', artist: '周杰倫' } },
  { id: 'v2', viewer: '小雨', words: '那首很紅的抖音歌', points: false, score: 0, requested_at: today('21:18'), song: null },
]
queued = grow(queued, Infinity, (i) => request(`qm${i}`, made(i).title, made(i).artist, person(i), '21:30', { points: i % 3 === 0 }))
sung = grow(sung, Infinity, (i) => request(`dm${i}`, made(i + 50).title, made(i + 50).artist, person(i + 50), '20:10', { finished_at: today('20:30') }))
reviews = grow(reviews, Infinity, (i) => ({ id: `vm${i}`, viewer: person(i + 20), words: `${made(i).title} ${made(i).artist}`, points: i % 2 === 0, score: (i * 13) % 100, requested_at: today('21:25'), song: i % 3 ? { id: `sm${i + 4}`, title: made(i + 4).title, artist: made(i + 4).artist } : null }))
let unsettled: Board['unsettled'] = [{ id: 'u1', fulfil: false, viewer: '小雨', asked: '告白氣球' }]
const count = { sung: 14, byViewers: 6 }

const booth = new Map<string, Schemas['BoothState']>([['r0', 'ready'], ['q1', 'ready'], ['q2', 'preparing'], ['q3', 'missing'], ['q4', 'failed'], ['q5', 'no_link']])

function board(): Board {
  let eta = singing ? REMAINING : 0
  return {
    singing,
    queued: queued.map((r) => {
      const row = { ...r, eta_min: eta }
      eta += length[r.id] ?? 4
      return row
    }),
    sung,
    reviews,
    unsettled,
    today: { ...count },
  }
}
const shown = (r: Request): Schemas['ShownSong'] => ({ title: r.title, artist: r.artist, viewer: r.viewer })
/** The lists the admin socket's first message carries, read from the state at call time (a reconnect gets the current queue). */
export const snapshot = () => ({
  'songs.queue': [{ payload: { singing: singing && shown(singing), next: queued.slice(0, 5).map(shown) } satisfies Schemas['SongsQueuePayload'] }],
})
/** A request comes in; one is sung for every request past 30 waiting. */
export const flow = {
  every: 15,
  arrive(i: number) {
    const s = made(i)
    queued = [...queued, request(id(), s.title, s.artist, person(i), new Date().toTimeString().slice(0, 5), { points: i % 3 === 0 })]
    if (i % 5 === 0) reviews = [...reviews, { id: id(), viewer: person(i), words: s.title, points: false, score: 40, requested_at: new Date().toISOString(), song: null }]
    if (reviews.length > FLOW_KEPT) reviews = reviews.slice(1)
    if (queued.length > 30) {
      if (singing) sung = [{ ...singing, finished_at: new Date().toISOString() }, ...sung]
      singing = { ...queued[0]!, started_at: new Date().toISOString() }
      queued = queued.slice(1)
    }
    if (sung.length > FLOW_KEPT) sung = sung.slice(0, -1)
    publish('songs.changed', {})
    publish('songs.queue', snapshot()['songs.queue'][0]!.payload)
  },
}
const find = (rid: string) => [singing, ...queued].find((r) => r?.id === rid)
const gone = () => new Fail('songs.not_found', 404)

let rules: Schemas['SongRulesBody'] = {
  rules: { fuzzy: true, per_viewer: 2, same_song_days: 3, blocked: grow(['spam_bot_9', 'spam_bot_3'], Infinity, login), reward_id: 'r-song', random_reward_id: null, random_days: 7, favor_old: true, hints: true },
  replies: {
    queued: '{觀眾} 點了「{歌名}」，排在第 {順位} 首',
    random_queued: '{觀眾} 抽到「{歌名}」，排在第 {順位} 首',
    random_none: '{觀眾} 現在沒有能抽的歌',
    review: '{觀眾}「{輸入}」等實況主確認後再排入',
    not_found: '{觀眾} 歌單裡找不到「{輸入}」',
    several: '{觀眾} 有好幾首「{輸入}」，請加上歌手',
    not_open: '{觀眾}「{歌名}」現在不開放點',
    already_queued: '{觀眾}「{歌名}」已經在待唱了',
    full: '{觀眾} 待唱已經滿了，晚點再點',
    too_many: '{觀眾} 你點的歌還沒唱完，唱完再點',
    cooldown: '{觀眾}「{歌名}」最近唱過，{天數} 天後才能再點',
    blocked: '{觀眾} 現在不能點歌',
  },
}

const save = (body: Schemas['SongBody'], old: Song): Song => ({ ...old, ...body, title: body.title.trim(), artist: body.artist?.trim() ?? '', youtube_url: body.youtube_url || null })
/** What the Host refuses: no title, or a link that is not a YouTube address. */
const invalid = (body: Schemas['SongBody']) =>
  !body.title.trim() || (!!body.youtube_url?.trim() && !/^https?:\/\/(youtu\.be\/|((www|m)\.)?youtube\.com\/watch\?)/.test(body.youtube_url.trim()))
const imported: Schemas['ImportResult'] = { added: 12, updated: 3, unchanged: 113, new_categories: ['韓語'], skipped: [{ row: 41, reason: 'no_title', sheet: null }, { row: 87, reason: 'bad_link', sheet: null }] }

export default {
  '/api/admin/song-requests': {
    get: () => board(),
    post: (_, body) => {
      const s = everySong().find((x) => x.id === body.song_id)
      if (!s) return gone()
      if (find(s.id) || [singing, ...queued].some((r) => r?.title === s.title)) return new Fail('songs.already_queued', 409)
      queued = [...queued, request(id(), s.title, s.artist, body.viewer ?? null, new Date().toTimeString().slice(0, 5), { song_id: s.id, by_hand: true })]
    },
  },
  '/api/admin/song-requests/finish': {
    post: (_, body) => {
      if (singing?.id !== body.id) return new Fail('songs.not_allowed', 409)
      sung = [{ ...singing, finished_at: new Date().toISOString() }, ...sung]
      count.sung++
      if (!singing.by_hand) count.byViewers++
      for (const s of everySong()) if (s.id === singing.song_id) s.last_sung_at = new Date().toISOString()
      const first = queued.shift()
      singing = first ? { ...first, started_at: new Date().toISOString() } : null
    },
  },
  '/api/admin/song-requests/unsettled/dismiss': { post: (_, body) => void (unsettled = unsettled.filter((u) => !body.ids.includes(u.id))) },
  '/api/admin/song-requests/order': {
    put: (_, body) => {
      queued = body.ids.flatMap((rid) => queued.filter((r) => r.id === rid))
    },
  },
  '/api/admin/song-requests/{id}': {
    delete: (rid) => {
      if (!find(rid)) return gone()
      if (singing?.id === rid) singing = null
      else queued = queued.filter((r) => r.id !== rid)
    },
  },
  '/api/admin/song-requests/{id}/key': {
    put: (rid, body) => {
      const r = find(rid)
      if (!r) return gone()
      r.key_shift = body.key_shift
    },
  },
  '/api/admin/song-requests/{id}/redraw': {
    post: (rid) => {
      const r = find(rid)
      const drawn = songs.find((s) => s.category_id !== 'c-no' && ![singing, ...queued].some((x) => x?.title === s.title))
      if (!r) return gone()
      if (!drawn) return new Fail('songs.nothing_to_pick', 409)
      Object.assign(r, { title: drawn.title, artist: drawn.artist, song_id: drawn.id })
      booth.set(rid, 'missing')
    },
  },
  '/api/admin/song-requests/{id}/start': {
    post: (rid) => {
      const r = queued.find((x) => x.id === rid)
      if (!r || singing) return new Fail('songs.not_allowed', 409)
      queued = queued.filter((x) => x.id !== rid)
      singing = { ...r, started_at: new Date().toISOString() }
    },
  },
  '/api/admin/song-requests/reviews/{id}': {
    delete: (vid) => {
      reviews = reviews.filter((v) => v.id !== vid)
    },
  },
  '/api/admin/song-requests/reviews/{id}/accept': {
    post: (vid, body) => {
      const v = reviews.find((x) => x.id === vid)
      if (!v) return gone()
      // Back where it was asked, as the page's 排進第 N 首 says.
      const at = queued.findIndex((r) => r.requested_at > v.requested_at)
      const s = everySong().find((x) => x.title === body.title)
      const made = request(id(), body.title, body.artist ?? '', v.viewer ?? null, '00:00', { points: v.points, requested_at: v.requested_at, song_id: s?.id ?? null })
      queued.splice(at < 0 ? queued.length : at, 0, made)
      reviews = reviews.filter((x) => x !== v)
    },
  },
  '/api/admin/song-list': {
    get: () => ({ songs, more, categories, ...totals(), found: ['s3', 's4'].filter((sid) => songs.some((s) => s.id === sid && !s.youtube_url)).map(found) }),
  },
  '/api/admin/song-list/songs': {
    post: (_, body) => {
      if (invalid(body)) return new Fail('songs.invalid', 400)
      if (everySong().some((s) => s.title === body.title.trim() && s.artist === (body.artist?.trim() ?? ''))) return new Fail('songs.duplicate', 409)
      const made = save(body, song(id(), '', '', null, null, 0))
      songs = [...songs, made]
      return made
    },
  },
  '/api/admin/song-list/songs/{id}': {
    put: (sid, body) => {
      const old = everySong().find((s) => s.id === sid)
      if (!old) return gone()
      if (invalid(body)) return new Fail('songs.invalid', 400)
      const saved = save(body, old)
      songs = songs.map((s) => (s.id === sid ? saved : s))
      more = more.map((s) => (s.id === sid ? saved : s))
      return saved
    },
    delete: (sid) => {
      songs = songs.filter((s) => s.id !== sid)
      more = more.filter((s) => s.id !== sid)
    },
  },
  '/api/admin/song-list/categories': {
    post: (_, body) => {
      if (categories.some((c) => c.name === body.name)) return new Fail('songs.duplicate', 409)
      const made = category(id(), body.name, 0, body.requestable)
      categories = [...categories, made]
      return made
    },
  },
  '/api/admin/song-list/categories/{id}': {
    put: (cid, body) => {
      const old = categories.find((c) => c.id === cid)
      if (!old) return gone()
      if (categories.some((c) => c.id !== cid && c.name === body.name)) return new Fail('songs.duplicate', 409)
      const saved = { ...old, name: body.name, requestable: body.requestable }
      categories = categories.map((c) => (c.id === cid ? saved : c))
      return saved
    },
    delete: (cid) => {
      categories = categories.filter((c) => c.id !== cid)
      for (const s of everySong()) if (s.category_id === cid) s.category_id = null
    },
  },
  '/api/admin/song-list/import/preview': { post: () => imported },
  '/api/admin/song-list/import': { post: () => imported },
  '/api/admin/song-rules': {
    get: () => structuredClone(rules),
    put: (_, body) => {
      rules = structuredClone(body)
      return body
    },
  },
  '/api/admin/singing-booth': {
    get: () => ({ connected: true, address: '127.0.0.1:5173', requests: [singing, ...queued].flatMap((r) => (r ? [{ id: r.id, state: booth.get(r.id) ?? 'missing' }] : [])) }),
  },
  '/api/admin/singing-booth/prepare': {
    post: (_, body) => {
      for (const rid of body.ids) booth.set(rid, 'preparing')
      return { refused: [] }
    },
  },
  '/api/admin/singing-booth/open': { post: () => {} },
  '/api/admin/singing-booth/window': { post: () => {} },
  '/api/admin/singing-booth/find-links': { post: (_, body) => ({ found: body.songs.map((s) => found(s.id)) }) },
} satisfies Handlers
