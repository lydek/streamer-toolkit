// What every page shows, as prototype/ui-v2.html does: Twitch, OBS, the stream, the modules and the live channels.
// The lists a page's fake owns (the break card, the song queue, the clip player) are seeded by that page's snapshot().
import type { components } from '../../../src/api/schema'
import { Fail, type Handlers } from '../../contract'
import { controls, publish } from '../../world'
import { FLOW_KEPT, at as pick, before, grow, name, person } from '../../many'
import { THEME_IDS } from '../../../src/admin/themes'

type Schemas = components['schemas']

const ago = (seconds: number) => new Date(Date.now() - seconds * 1000).toISOString()
/** Today at the old file's clock times. */
const at = (hhmm: string) => {
  const d = new Date()
  const [h, m] = hhmm.split(':').map(Number)
  d.setHours(h!, m, 0, 0)
  return d.toISOString()
}
const STARTED = ago(4985) // 1:23:05

/** The feature switches; a profile switch flips them too. */
export const modules: Schemas['ModuleState'][] = 'alerts avatar bgm bot chat checkin clips counter marathon media mic-avatar mixer polls raids redemption rewards scene screen-tools singing-booth songs sound stream-info warnings'
  .split(' ')
  .map((id) => ({ id, enabled: true, closed: false }))

const twitch: Schemas['Overview'] = {
  client_id: 'a1b2c3d4e5f6g7h8',
  eventsub_connected: true,
  irc_connected: true,
  // As the old file at start: everything but 揪團, which waits for a new sign-in (the app shows its own notice on that page).
  // The other pages with a notice there stay granted: the app would lock them, which the old file does not.
  scopes: [
    'user:read:chat', 'moderator:read:followers', 'channel:read:subscriptions', 'channel:read:redemptions', 'bits:read',
    'channel:manage:broadcast', 'channel:manage:polls', 'channel:manage:predictions',
    'channel:manage:redemptions', 'channel:read:vips', 'moderation:read', 'moderator:manage:banned_users', 'moderator:manage:chat_messages',
    'moderator:manage:shoutouts', 'user:read:follows', 'user:write:chat',
  ],
  chat_missed_writes: null,
  chat_write_delayed: null,
  status: { state: 'signed_in', user_id: '1', login: 'streamer_demo' },
  bot_account: { state: 'signed_out' },
}

// Connected, as the scenes and sources shown need it. To try it without OBS:
// __fake.publish('obs.status', { state: 'reconnecting', reason: null })
const obsStatus: Schemas['ObsStatusPayload'] = { state: 'connected', reason: null }

// One queue per overlay: they play side by side, and each skips and clears on its own.
const queues: Record<Schemas['Stage'], Schemas['QueueStatus']> = {
  alerts: {
    stage: 'alerts',
    current: { subject: { kind: 'alert', alert: 'subscribe', viewer: '阿凱' }, stage: 'alerts', showMs: 15000, startedAt: ago(1), problem: null },
    waiting: [{ subject: { kind: 'alert', alert: 'follow', viewer: '小白' }, stage: 'alerts', showMs: 6000, onAir: true }],
    gapMs: 500,
  },
  checkin: {
    stage: 'checkin',
    current: { subject: { kind: 'card', viewer: '小魚', stamps: 7, slots: 10 }, stage: 'checkin', showMs: 8000, startedAt: ago(1), problem: null },
    waiting: [],
    gapMs: 500,
  },
  sound: {
    stage: 'sound',
    current: null,
    waiting: [{ subject: { kind: 'sound', sound: '喝水', viewer: '橘子' }, stage: 'sound', showMs: 3000, onAir: true }],
    gapMs: 500,
  },
}
const stagesOf = (query: URLSearchParams) => {
  const stage = query.get('stage') as Schemas['Stage'] | null
  return stage ? [queues[stage]] : Object.values(queues)
}
const queueChanged = (stages: Schemas['QueueStatus'][]) => stages.forEach((q) => publish('presentation.queue', q))

const session: Schemas['StreamSummary'] = {
  startedAt: STARTED, endedAt: null, endedSinceLaunch: false, peakViewers: 58, follows: 3, subs: 5, bits: 1200,
  raids: 1, redemptions: 42, chatMessages: 128, firstChats: 8, alerts: 6, songsSung: 3, title: '【唱歌】週二點歌夜 🎤 !點歌 開放中',
}
let stream: Schemas['StreamStatusPayload'] = { state: 'live', startedAt: STARTED, viewers: 42 }
/** Ends the faked stream, or puts it back on: the app follows it to 下播後 and back, as it follows Twitch. */
export function setLive(live: boolean) {
  Object.assign(session, { endedAt: live ? null : new Date().toISOString(), endedSinceLaunch: !live })
  stream = live ? { state: 'live', startedAt: STARTED, viewers: 42 } : { state: 'offline' }
  publish('stream.status', stream)
}

// The look the user picked stays across reloads and visits, as the Host keeps it. The sandboxed overlay previews
// (`allow-scripts` only) load this file too, and reading localStorage there throws: the value then lives for this load.
function kept<T>(key: string, fallback: T): T {
  try {
    const value = localStorage.getItem(`proto.${key}`)
    return value === null ? fallback : (JSON.parse(value) as T)
  } catch {
    return fallback
  }
}
function keep(key: string, value: unknown) {
  try {
    localStorage.setItem(`proto.${key}`, JSON.stringify(value))
  } catch {
    // No storage here.
  }
}

// Starts on 靜默深灰, the app's own default, not following the system; a theme since removed falls back to it.
const keptTheme = kept<string>('theme', 'quiet')
let theme = ([...THEME_IDS, 'system'].includes(keptTheme) ? keptTheme : 'quiet') as Schemas['AdminTheme']

let language = kept<Schemas['AdminLanguage'] | null>('language', null)

// The Host's own range: 90-150 in steps of 10; null until it was changed.
let textSize = kept<number | null>('textSize', null)

let tabBar = kept<Schemas['TabBar'] | null>('tabBar', null)
let afterNumbers: Schemas['AfterNumbers'] | null = null
let update: Schemas['UpdateState'] = { current: '0.1.0', available: '0.2.0', check: true, can_check: true }

const feed: Schemas['FeedItem'][] = [
  { id: 'r1', at: at('21:42'), viewer: '小雨', simulated: false, event: { kind: 'redemption', reward: '點歌' }, result: null },
  { id: 'a1', at: at('21:40'), viewer: '阿凱', simulated: false, event: { kind: 'alert', alert: 'subscribe' }, result: { triggered: 'sound', sound: '叮咚', media: null, outcome: 'played', reason: null } },
  { id: null, at: at('21:36'), viewer: '莓莓', simulated: false, event: { kind: 'checkin', trigger: 'reward' }, result: { triggered: 'card', sound: null, media: null, outcome: 'played', reason: null } },
  { id: 'r2', at: at('21:34'), viewer: '橘子', simulated: false, event: { kind: 'redemption', reward: '喝水提醒' }, result: { triggered: 'sound', sound: '喝水', media: null, outcome: 'queued', reason: null } },
  { id: 'a2', at: at('21:31'), viewer: '莓莓', simulated: false, event: { kind: 'alert', alert: 'cheer', amount: 100 }, result: { triggered: 'alert', sound: null, media: null, outcome: 'sound_missing', reason: null } },
]

feed.push(...grow<Schemas['FeedItem']>([], Infinity, (i) => ({ id: `rm${i}`, at: before(i + 1, 3), viewer: person(i), simulated: false, event: { kind: 'redemption', reward: name(i) }, result: null })))
queues.alerts.waiting.push(...grow<Schemas['Waiting']>([], Infinity, (i) => ({ subject: { kind: 'alert', alert: 'follow', viewer: person(i) }, stage: 'alerts', showMs: 6000, onAir: true })))

/** Alert `id` waits in the queue again, so the feed no longer says it did not play. */
export function requeued(id: string) {
  const result = feed.find((item) => item.id === id)?.result
  if (result) result.outcome = 'queued'
}

/** An alert joins the queue and the feed, and past 8 waiting the first one plays; the viewer count moves with it. */
export const flow = {
  every: 8,
  arrive(i: number) {
    const q = queues.alerts
    const alert = pick(['follow', 'subscribe', 'cheer', 'raid'] as const, i)
    q.waiting.push({ subject: { kind: 'alert', alert, viewer: person(i) }, stage: 'alerts', showMs: 6000, onAir: true })
    if (q.waiting.length > 8) {
      const { subject, stage, showMs } = q.waiting.shift()!
      q.current = { subject, stage, showMs, startedAt: new Date().toISOString(), problem: null }
    }
    feed.unshift({ id: null, at: new Date().toISOString(), viewer: person(i), simulated: false, event: i % 2 ? { kind: 'alert', alert } : { kind: 'redemption', reward: name(i) }, result: null })
    if (feed.length > FLOW_KEPT) feed.pop()
    queueChanged([q])
    if (stream.state !== 'live') return
    stream = { ...stream, viewers: 42 + (i % 90) }
    publish('stream.status', stream)
  },
}

export const overlayCounts: Schemas['OverlayCounts'] = {
  alerts: 1, bgm: 1, break: 1, chat: 1, checkin: 1, clip: 1, counter: 1, credits: 1, leaderboard: 1, 'mic-avatar': 1,
  marathon: 1, polls: 1, songs: 1, sound: 1, warnings: 1,
}
let alertSent = false

export function snapshot() {
  // The latest alert is not a snapshot channel: send it once, when the first socket listens, not on every reconnect.
  // register() also calls this at install, with no socket yet: that call must not spend it.
  if (!alertSent && controls.sockets() > 0) {
    alertSent = true
    setTimeout(() =>
      publish('alert', {
        kind: 'subscribe', userName: '阿凱', userLogin: 'akai', userId: '2', tier: 1, durationMs: 5000, sound: { kind: 'built_in', volume: 80 },
      } satisfies Schemas['AlertPayload']), 50)
  }
  return {
    'twitch.status': [{ payload: twitch }],
    'obs.status': [{ payload: obsStatus }],
    'stream.status': [{ payload: stream }],
    'presentation.queue': Object.values(queues).map((payload) => ({ payload })),
    'overlay.connections': [{ payload: overlayCounts }],
  }
}

// The scopes the Host knows (crates/integrations/src/twitch/mod.rs): the base ones every sign-in asks for, and the features'.
const BASE = ['user:read:chat', 'moderator:read:followers', 'channel:read:subscriptions', 'channel:read:redemptions', 'bits:read']
const FEATURE = [
  'channel:manage:broadcast', 'channel:manage:redemptions', 'channel:manage:polls', 'channel:manage:predictions', 'user:write:chat',
  'moderator:manage:chat_messages', 'moderation:read', 'channel:read:vips', 'moderator:manage:shoutouts', 'channel:manage:raids', 'user:read:follows',
]
/** The feature scopes the last sign-in granted: what a sign-in that names none asks for again. */
let saved = twitch.scopes.filter((s) => FEATURE.includes(s))

// A new code each login, so a replaced flow cannot be finished by the timer of the one before it.
const USER_CODES = ['WDJB-MJHT', 'KQRN-8F2P', 'ZXVC-4LMA']
let logins = 0
// What a cancelled sign-in goes back to.
let botBefore: Schemas['Overview']['bot_account']
function setBot(next: Schemas['Overview']['bot_account']) {
  twitch.bot_account = next
  publish('twitch.status', twitch)
}
/** The saved tiles of each home, by stage; a profile holds them. */
export const homeTiles = new Map<string, string[] | null>()

export default {
  '/api/admin/modules': { get: () => modules },
  '/api/admin/modules/{id}': {
    put: (id, body) => {
      const m = modules.find((m) => m.id === id)
      if (m) Object.assign(m, { enabled: body.enabled, closed: body.close ?? false })
    },
  },
  '/api/admin/twitch': { get: () => twitch },
  '/api/admin/twitch/login': {
    // As the Host: a login (again while one waits) starts a new Device Code flow; Twitch grants what it asked for once the viewer approves.
    post: (_, body) => {
      // The contract's body is optional here, which `Handlers` types as none: read it as what the operation takes.
      const asked = (body as Schemas['LoginBody'] | null | undefined)?.scopes
      if (asked?.some((s) => !BASE.includes(s) && !FEATURE.includes(s))) return new Fail('twitch.unknown_scope', 400)
      const verification_uri = 'https://www.twitch.tv/activate'
      const user_code = USER_CODES[logins++ % USER_CODES.length]!
      twitch.status = { state: 'pending', user_code, verification_uri, expires_at_ms: Date.now() + 30 * 60_000 }
      publish('twitch.status', twitch)
      // The prototype has no Twitch page: the viewer "approves" a few seconds later, unless the flow was cancelled or replaced.
      setTimeout(() => {
        if (twitch.status.state !== 'pending' || twitch.status.user_code !== user_code) return
        // In place of the old ones: a scope left out this time is gone.
        saved = (asked ?? saved).filter((s) => FEATURE.includes(s))
        twitch.scopes = [...BASE, ...saved]
        twitch.status = { state: 'signed_in', user_id: '1', login: 'streamer_demo' }
        publish('twitch.status', twitch)
      }, 4000)
      return { user_code, verification_uri, expires_in_secs: 30 * 60 }
    },
  },
  '/api/admin/twitch/logout': {
    post: () => {
      twitch.status = { state: 'signed_out' }
      twitch.scopes = [] // no token, no scopes
      publish('twitch.status', twitch)
    },
  },
  // The bot account signs in as the streamer does, and is approved a few seconds later.
  '/api/admin/twitch/bot/login': {
    post: () => {
      const verification_uri = 'https://www.twitch.tv/activate'
      const user_code = USER_CODES[logins++ % USER_CODES.length]!
      if (twitch.bot_account?.state !== 'pending') botBefore = twitch.bot_account
      setBot({ state: 'pending', user_code, verification_uri, expires_at_ms: Date.now() + 30 * 60_000 })
      setTimeout(() => {
        const now = twitch.bot_account
        if (now?.state === 'pending' && now.user_code === user_code) setBot({ state: 'signed_in', login: 'demo_helper' })
      }, 4000)
      return { user_code, verification_uri, expires_in_secs: 30 * 60 }
    },
  },
  '/api/admin/twitch/bot/cancel': { post: () => void (twitch.bot_account?.state === 'pending' && setBot(botBefore)) },
  '/api/admin/twitch/bot/logout': { post: () => setBot({ state: 'signed_out' }) },
  '/api/admin/twitch/client-id': {
    put: (_, body) => {
      const id = body.client_id.trim()
      if (!/^[A-Za-z0-9]{1,64}$/.test(id)) return new Fail('admin.invalid_client_id', 400)
      if (id === twitch.client_id) return
      // Twitch's Client IDs are 30 letters and digits: a shorter one is one Twitch does not know.
      if (id.length < 30) return new Fail('twitch.unknown_client_id', 400)
      // Tokens belong to the previous app registration, so a new Client ID starts signed out.
      twitch.client_id = id
      twitch.status = { state: 'signed_out' }
      twitch.scopes = []
      publish('twitch.status', twitch)
    },
  },
  '/api/admin/theme': {
    get: () => theme,
    put: (_, body) => {
      theme = body
      keep('theme', body)
    },
  },
  '/api/admin/language': {
    get: () => language,
    put: (_, body) => {
      language = body
      keep('language', body)
    },
  },
  '/api/admin/text-size': {
    get: () => textSize,
    put: (_, body) => {
      if (typeof body !== 'number' || !Number.isInteger(body) || body < 90 || body > 150 || body % 10) return new Fail('text_size.invalid', 400)
      textSize = body
      keep('textSize', body)
    },
  },
  '/api/admin/obs': { get: () => ({ host: '127.0.0.1', port: 4455, password_set: false, status: obsStatus }) },
  '/api/admin/queue/skip': {
    post: (_, __, query) => {
      const stages = stagesOf(query)
      const skipped = stages.some((q) => q.current)
      for (const q of stages) {
        const next = q.waiting.shift()
        q.current = next ? { subject: next.subject, stage: next.stage, showMs: next.showMs, startedAt: new Date().toISOString(), problem: null } : null
      }
      queueChanged(stages)
      return { skipped }
    },
  },
  '/api/admin/queue/clear': {
    post: (_, __, query) => {
      const stages = stagesOf(query)
      const cancelled = stages.reduce((n, q) => n + q.waiting.length, 0)
      for (const q of stages) q.waiting = []
      queueChanged(stages)
      return { cancelled }
    },
  },
  '/api/admin/queue/stop': {
    post: () => {
      const stages = Object.values(queues)
      const answer = { stopped: stages.some((q) => q.current), cancelled: stages.reduce((n, q) => n + q.waiting.length, 0) }
      for (const q of stages) {
        q.current = null
        q.waiting = []
      }
      queueChanged(stages)
      return answer
    },
  },
  '/api/admin/stream/summary': { get: () => session },
  '/api/admin/feed': { get: () => feed },
  '/api/admin/home-tiles': {
    get: (_, __, query) => homeTiles.get(query.get('stage')!) ?? null,
    put: (_, body, query) => {
      homeTiles.set(query.get('stage')!, body ?? null)
    },
  },
  '/api/admin/tab-bar': {
    get: () => tabBar,
    put: (_, body) => {
      tabBar = body ?? null
      keep('tabBar', tabBar)
    },
  },
  '/api/admin/after-numbers': {
    get: () => afterNumbers,
    put: (_, body) => {
      afterNumbers = body ?? null
    },
  },
  '/api/admin/update': { get: () => update },
  '/api/admin/update/dismiss': {
    put: () => {
      update = { ...update, available: null }
    },
  },
} satisfies Handlers
