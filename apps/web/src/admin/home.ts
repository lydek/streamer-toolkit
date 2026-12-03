import { type ShallowRef, computed, onScopeDispose, reactive, readonly, shallowRef, watch } from 'vue'
import { MAX_MESSAGES, removes, type ChatEvent, type Incoming } from '../overlay/chat/chat'
import { adminToken, type Schemas } from './api'
import { SOON_PAGES } from './tabs'

/** The Twitch status, kept on the latest `twitch.status` by the app (and the setup page); undefined until the first one. */
const overview = shallowRef<Schemas['Overview']>()
export const twitchOverview = computed(() => overview.value)
/** Sets the Twitch status; `followTwitch` does it in the app, tests call it directly. */
export const setTwitchOverview = (next: Schemas['Overview'] | undefined) => {
  overview.value = next
}

/** Keeps `twitchOverview` on the latest `twitch.status` `live` brings (the snapshot after every reconnect too). */
export function followTwitch(live: ShallowRef<LiveState>) {
  watch(
    () => live.value.twitch,
    (latest) => {
      if (latest) setTwitchOverview(latest)
    },
    { immediate: true },
  )
}

/**
 * Whether Twitch or OBS is down right now, set by the app from its lights. Unknown (still loading) is not down,
 * and losing the Host's own connection is not a service going down.
 */
const down = reactive({ twitch: false, obs: false })
export const servicesDown = readonly(down)
/** Only appEvents.ts derives this (tests set it directly). */
export const setServicesDown = (next: { twitch: boolean; obs: boolean }) => Object.assign(down, next)
export const isDown = (l: Light) => (l.state === 'error' || l.state === 'reconnecting') && l.key !== 'home.status.failed'

/** A status light in the status bar. `key` is the i18n key of its state text. */
export interface Light {
  state: 'connected' | 'reconnecting' | 'error' | 'loading'
  key: string
}

/** One tile status line: never blank, never a stale value while loading or failed. */
/** What a tile shows; `num` is its big value (a count or a short word) with `unit` after it, `text` the line under it. */
export type Line = { state: 'loading' } | { state: 'failed' } | { state: 'ready'; text: string; num?: string; unit?: string }

/** The Twitch light, from `GET /api/admin/twitch` (`failed`: the last request failed). */
export function twitchLight(overview: Schemas['Overview'] | undefined, failed: boolean): Light {
  if (failed) return { state: 'error', key: 'home.status.failed' }
  if (!overview) return { state: 'loading', key: 'app.loading' }
  if (!overview.client_id) return { state: 'error', key: 'home.status.twitch.setup' }
  switch (overview.status.state) {
    case 'signed_in':
      return { state: 'connected', key: 'home.status.connected' }
    case 'pending':
      return { state: 'reconnecting', key: 'home.status.twitch.pending' }
    case 'failed':
      return overview.status.code === 'twitch.scopes_missing'
        ? { state: 'error', key: 'home.status.twitch.relogin' }
        : { state: 'error', key: 'home.status.twitch.failed' }
    case 'signed_out':
      return { state: 'error', key: 'home.status.twitch.signedOut' }
  }
}

/** The OBS light, from the `obs.status` event kept in the live snapshot. */
export function obsLight(live: LiveState): Light {
  if (live.status === 'failed') return { state: 'error', key: 'home.status.failed' }
  if (!live.obs) return { state: 'loading', key: 'app.loading' }
  return {
    connected: { state: 'connected', key: 'home.status.connected' },
    reconnecting: { state: 'reconnecting', key: 'home.status.obs.reconnecting' },
    error: { state: 'error', key: 'home.status.obs.error' },
  }[live.obs.state] as Light
}

// Shared with overlays, which must not load this file.
export { clockText, shortClockText } from '../clock'

export type Stage = 'before' | 'live' | 'after'

/**
 * Which stage home shows by itself: live while Twitch says so; after a stream that ended while the Host was running
 * (the summary stays reachable until the next stream starts); before otherwise, signed out included.
 */
export function streamStage(stream: Schemas['StreamStatusPayload'] | undefined, summary: Schemas['StreamSummary'] | null | undefined): Stage {
  if (stream?.state === 'live') return 'live'
  if (stream?.state === 'offline' && summary?.endedAt && summary.endedSinceLaunch) return 'after'
  return 'before'
}

const twoDigits = (n: number) => String(n).padStart(2, '0')
const dayTime = (d: Date) => `${d.getMonth() + 1}/${d.getDate()} ${twoDigits(d.getHours())}:${twoDigits(d.getMinutes())}`

/** `11/18 19:58–22:39 · 2:41` in local time; the end's day shows when it differs. */
export function sessionRange(startedAt: string, endedAt: string): string {
  const start = new Date(startedAt)
  const end = new Date(endedAt)
  const sameDay = start.toDateString() === end.toDateString()
  const endText = sameDay ? `${twoDigits(end.getHours())}:${twoDigits(end.getMinutes())}` : dayTime(end)
  const minutes = Math.max(0, Math.floor((end.getTime() - start.getTime()) / 60000))
  return `${dayTime(start)}–${endText} · ${Math.floor(minutes / 60)}:${twoDigits(minutes % 60)}`
}

/** One pre-stream check: whether it is fine, and where to fix it (a page or a settings section). */
export interface Check {
  id: 'twitch' | 'eventsub' | 'obs' | `overlay.${OverlayKind}`
  ok: boolean
  fix: string
}

type OverlayKind = 'chat' | 'alerts' | 'checkin' | 'sound' | 'bgm' | 'polls' | 'clip'

/**
 * Each overlay kind, the module that needs it in OBS, and the page with its OBS address. The counter and marathon
 * overlays are left out: they only show numbers on screen, which is optional; counting works without them.
 */
const OVERLAYS: { kind: OverlayKind; module: string; page: string }[] = [
  { kind: 'chat', module: 'chat', page: '/chat' },
  { kind: 'alerts', module: 'alerts', page: '/alerts' },
  { kind: 'checkin', module: 'checkin', page: '/checkin' },
  { kind: 'sound', module: 'sound', page: '/sounds' },
  { kind: 'bgm', module: 'bgm', page: '/music' },
  { kind: 'polls', module: 'polls', page: '/polls' },
  { kind: 'clip', module: 'clips', page: '/shoutouts' },
]

/**
 * The pre-stream checklist: Twitch signed in, EventSub connected, OBS connected, and an OBS source open for each
 * enabled feature's overlay. Later features add their own checks here.
 */
export function preStreamChecks(
  overview: Schemas['Overview'] | undefined,
  live: LiveState,
  modules: Schemas['ModuleState'][] | undefined,
  overlays: Schemas['OverlayCounts'] | undefined,
  unused: Schemas['ExternalService'][] = [],
): Check[] {
  const twitch = '/settings/connections#twitch'
  const enabled = new Set((modules ?? []).filter((m) => m.enabled).map((m) => m.id))
  // A service not used is not checked, nor are overlays in OBS while OBS is not used.
  const usesTwitch = !unused.includes('twitch')
  const usesObs = !unused.includes('obs')
  return [
    ...(usesTwitch
      ? [
          { id: 'twitch', ok: overview?.status.state === 'signed_in', fix: twitch },
          { id: 'eventsub', ok: overview?.eventsub_connected === true, fix: twitch },
        ] satisfies Check[]
      : []),
    ...(usesObs ? [{ id: 'obs', ok: live.obs?.state === 'connected', fix: '/settings/connections#obs' } satisfies Check] : []),
    ...OVERLAYS.filter((o) => usesObs && enabled.has(o.module)).map(
      (o): Check => ({ id: `overlay.${o.kind}`, ok: (overlays?.[o.kind] ?? 0) > 0, fix: o.page }),
    ),
  ]
}

/** What the home page keeps from `/ws/overlay`. `loading` until the first snapshot, `failed` while disconnected. */
export interface LiveState {
  status: 'loading' | 'open' | 'failed'
  lastSeq: number
  obs?: Schemas['ObsStatusPayload']
  /** Scenes, inputs and outputs; empty while OBS is not connected. */
  obsState?: Schemas['StreamingState']
  /** What the presentation queue plays and holds. */
  queue?: Schemas['QueueStatus']
  /** Whether the broadcaster is live on Twitch, since when and for how many viewers. */
  stream?: Schemas['StreamStatusPayload']
  /** The background music player, with the time its position was taken. */
  bgm?: Schemas['BgmPlayerEvent']
  /** Every counter's latest value. */
  counters?: Schemas['CounterValue'][]
  /** The sub marathon timer, with the time its remaining time was taken. */
  marathon?: Schemas['MarathonEvent']
  /** The break card. */
  breakCard?: Schemas['BreakPayload']
  /** The on-stream warnings' settings and state. */
  warnings?: Schemas['WarningsPayload']
  /** The built-in overlays' theme and text size. */
  appearance?: Schemas['AppearancePayload']
  lastChat?: Schemas['ChatMessageEvent']
  /** Since this connection opened: alerts are not in snapshots. */
  lastAlert?: Schemas['AlertEvent']
  /** The Twitch sign-in and connections, as `GET /api/admin/twitch` gives them. */
  twitch?: Schemas['Overview']
  /** Open overlay sockets per kind, as `GET /api/admin/overlays` gives them. */
  overlays?: Schemas['OverlayCounts']
  /** The chat template in use and why the user's cannot be used, as `GET /api/admin/templates/chat` gives them. */
  template?: Schemas['TemplateStatus']
  /** The clip player's latest state. */
  clip?: Schemas['ClipStatePayload']
  /** The paired remote console devices. */
  consoleDevices?: Schemas['Device'][]
}

export function applyLive(state: LiveState, msg: Incoming): LiveState {
  if (msg.type === 'snapshot') {
    return {
      status: 'open',
      lastSeq: msg.seq,
      obs: msg.payload['obs.status'].at(-1)?.payload,
      clip: msg.payload['clip.state'].at(-1)?.payload,
      obsState: msg.payload['obs.state'].at(-1)?.payload,
      queue: msg.payload['presentation.queue'].at(-1)?.payload,
      stream: msg.payload['stream.status'].at(-1)?.payload,
      bgm: msg.payload['bgm.player'].at(-1),
      counters: msg.payload['counter.values'].at(-1)?.payload.counters,
      marathon: msg.payload['counter.marathon'].at(-1),
      breakCard: msg.payload['screen.break'].at(-1)?.payload,
      warnings: msg.payload['screen.warnings'].at(-1)?.payload,
      appearance: msg.payload['screen.appearance'].at(-1)?.payload,
      lastChat: msg.payload['chat.message'].at(-1),
      twitch: msg.payload['twitch.status']?.at(-1)?.payload,
      overlays: msg.payload['overlay.connections']?.at(-1)?.payload,
      template: msg.payload['template.status']?.at(-1)?.payload,
      consoleDevices: msg.payload['console.devices']?.at(-1)?.payload.devices,
    }
  }
  // Events before the snapshot, or replays, are already covered by it.
  if (state.status !== 'open' || msg.seq <= state.lastSeq) return state
  const next = { ...state, lastSeq: msg.seq }
  if (msg.type === 'obs.status') next.obs = msg.payload
  if (msg.type === 'clip.state') next.clip = msg.payload
  if (msg.type === 'obs.state') next.obsState = msg.payload
  if (msg.type === 'presentation.queue') next.queue = msg.payload
  if (msg.type === 'stream.status') next.stream = msg.payload
  if (msg.type === 'bgm.player') next.bgm = msg
  if (msg.type === 'counter.values') next.counters = msg.payload.counters
  if (msg.type === 'counter.marathon') next.marathon = msg
  if (msg.type === 'screen.break') next.breakCard = msg.payload
  if (msg.type === 'screen.warnings') next.warnings = msg.payload
  if (msg.type === 'screen.appearance') next.appearance = msg.payload
  if (msg.type === 'chat.message') next.lastChat = msg
  if (msg.type === 'chat.removed' && next.lastChat && removes(msg.payload, next.lastChat)) next.lastChat = undefined
  if (msg.type === 'alert') next.lastAlert = msg
  if (msg.type === 'twitch.status') next.twitch = msg.payload
  if (msg.type === 'overlay.connections') next.overlays = msg.payload
  if (msg.type === 'template.status') next.template = msg.payload
  if (msg.type === 'console.devices') next.consoleDevices = msg.payload.devices
  return next
}

const QUIET = new Set<string>(['lastSeq', 'lastChat', 'lastAlert'])

/** Whether `next` differs from `state` only in fields that change with every chat message or alert. */
function quietChange(state: LiveState, next: LiveState) {
  const a = state as unknown as Record<string, unknown>
  const b = next as unknown as Record<string, unknown>
  return [...Object.keys(a), ...Object.keys(b)].every((k) => QUIET.has(k) || a[k] === b[k])
}

/** A `useLiveEvents()` caller: its own live state, fed from a socket. */
interface Listener {
  state: ShallowRef<LiveState>
  onMessage?: (msg: Incoming) => void
  /** New messages held back while a late caller's `onMessage` catches up on the stored ones. */
  held?: Incoming[]
}

function hear(l: Listener, msg: Incoming) {
  const before = l.state.value
  const next = applyLive(before, msg)
  // Only home's tiles read these (home triggers itself): changed in place, the screens that read the rest stay put.
  if (next !== before && quietChange(before, next)) Object.assign(before, next)
  else l.state.value = next
  if (l.held) l.held.push(msg)
  else handOn(l.onMessage, msg)
}

/** A page's handler that throws is reported, not left to stop the other pages or the rest of a catch-up. */
function handOn(onMessage: ((msg: Incoming) => void) | undefined, msg: Incoming) {
  try {
    onMessage?.(msg)
  } catch (error) {
    setTimeout(() => {
      throw error
    })
  }
}

// Drop what was known: the reconnect snapshot brings the current values.
const lose = (l: Listener) => (l.state.value = { status: 'failed', lastSeq: 0 })

/**
 * Connects to `/ws/admin`, sends the admin token as the first message (on every reconnect too), and reconnects until
 * the returned function stops it.
 */
function adminSocket(retryMs: number, onMessage: (msg: Incoming) => void, onLost: () => void, onOpen?: (send: (text: string) => void) => void) {
  let ws: WebSocket | undefined
  let retry: ReturnType<typeof setTimeout> | undefined
  let stopped = false
  function connect() {
    const socket = new WebSocket(`ws://${location.host}/ws/admin`)
    ws = socket
    // The Host sends nothing until the token checks out; without one it closes the socket, and the retry asks again.
    // After the token, `onOpen` may ask for more (the mixer's meters), on every reconnect too.
    socket.onopen = () =>
      adminToken().then(
        (token) => {
          if (socket.readyState !== socket.OPEN) return
          socket.send(token)
          onOpen?.((text) => socket.readyState === socket.OPEN && socket.send(text))
        },
        () => socket.close(),
      )
    socket.onmessage = (e) => onMessage(JSON.parse(e.data) as Incoming)
    socket.onclose = () => {
      if (stopped) return
      onLost()
      retry = setTimeout(connect, retryMs)
    }
  }
  connect()
  return () => {
    stopped = true
    clearTimeout(retry)
    ws?.close()
  }
}

// The socket the admin window's callers share: opened by the first, closed with the last.
const listeners = new Set<Listener>()
let stopShared: (() => void) | undefined
/** The state every caller has now: where a late one starts. */
let latest: LiveState = { status: 'loading', lastSeq: 0 }
type Snapshot = Extract<Incoming, { type: 'snapshot' }>
/** The snapshot as the Host would send it now, for a late caller's `onMessage`: the last one with every event since. */
let current: Snapshot | undefined

/** How many events of a type the Host keeps for snapshots: one, except chat (the chat module's `RECENT`, `RECENT_REMOVALS`). */
const keep = (type: string) => (type === 'chat.message' || type === 'chat.removed' ? MAX_MESSAGES : 1)

/** `snapshot` after `msg`, as the Host changes what it keeps: only the types a snapshot holds, chat removals and marks applied. */
function fold(snapshot: Snapshot, msg: Incoming): Snapshot {
  const lists = { ...snapshot.payload } as Record<string, Incoming[] | undefined>
  const chat = lists['chat.message'] as ChatEvent[] | undefined
  if (msg.type === 'chat.removed') lists['chat.message'] = chat?.filter((m) => !removes(msg.payload, m))
  if (msg.type === 'chat.first') {
    const id = msg.payload.messageId
    lists['chat.message'] = chat?.map((m) => (m.id === id ? { ...m, payload: { ...m.payload, firstChat: true } } : m))
  }
  const list = lists[msg.type]
  if (list) lists[msg.type] = [...list, msg].slice(-keep(msg.type))
  return { ...snapshot, seq: msg.seq, payload: lists as Snapshot['payload'] }
}

function sharedMessage(msg: Incoming) {
  latest = applyLive(latest, msg)
  if (msg.type === 'snapshot') current = msg
  else if (current && msg.seq > current.seq) current = fold(current, msg)
  for (const l of listeners) hear(l, msg)
}

function sharedLost() {
  latest = { status: 'failed', lastSeq: 0 }
  current = undefined
  listeners.forEach(lose)
}

/**
 * The live state from `/ws/admin`, kept until the calling scope ends; `onMessage` also gets every message, snapshots
 * after a reconnect included. Each caller has its own state (a `triggerRef` re-renders only its own screen), but all
 * share one socket. A caller that comes later starts from the current state, and its `onMessage` first gets one
 * snapshot of now right after the call, as a socket of its own would (pages reload once on it). With `onOpen` (asked
 * after the token, on every reconnect too) the caller gets a socket of its own: the Host stops sending what it asked
 * for (the mixer's meters) only when that socket closes.
 */
export function useLiveEvents(retryMs = 2000, onMessage?: (msg: Incoming) => void, onOpen?: (send: (text: string) => void) => void) {
  if (onOpen) {
    const own: Listener = { state: shallowRef<LiveState>({ status: 'loading', lastSeq: 0 }), onMessage }
    onScopeDispose(adminSocket(retryMs, (msg) => hear(own, msg), () => lose(own), onOpen))
    return own.state
  }
  const l: Listener = { state: shallowRef<LiveState>({ ...latest }), onMessage }
  if (onMessage && current) {
    const catchUp = [current]
    l.held = []
    // After the call, as a message would come: the caller may still be setting up what `onMessage` uses.
    queueMicrotask(() => {
      if (!listeners.has(l)) return
      const held = l.held ?? []
      l.held = undefined
      for (const msg of [...catchUp, ...held]) handOn(onMessage, msg)
    })
  }
  listeners.add(l)
  stopShared ??= adminSocket(retryMs, sharedMessage, sharedLost)
  onScopeDispose(() => {
    listeners.delete(l)
    if (listeners.size) return
    stopShared?.()
    stopShared = undefined
    latest = { status: 'loading', lastSeq: 0 }
    current = undefined
  })
  return l.state
}

/**
 * A `v-for` key for each item from its content, numbered when the same content repeats: rows of a list without IDs
 * keep their elements when items come or go.
 */
export function contentKeys<T>(items: T[], content: (item: T) => string): string[] {
  const seen = new Map<string, number>()
  return items.map((item) => {
    const key = content(item)
    const n = seen.get(key) ?? 0
    seen.set(key, n + 1)
    return `${key}#${n}`
  })
}

/** A count (12, 1,234, +3) or a time (1:23, 2.5); anything else is a word (a scene, a state) and reads smaller. */
export const COUNT = /^[\d,+:.]+$/

/** Follows `source` at most once per `ms`, always ending with its latest value (trailing update). */
export function useThrottled<T>(source: () => T, ms: number | (() => number) = 3000) {
  const shown = shallowRef(source())
  let last = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const flush = () => {
    timer = undefined
    last = Date.now()
    shown.value = source()
  }
  const gap = () => (typeof ms === 'function' ? ms() : ms)
  watch(source, () => {
    // Waiting already: a gap that dropped to none (masked numbers) flushes now, not when the wait ends.
    if (timer && gap() > 0) return
    clearTimeout(timer)
    const wait = last + gap() - Date.now()
    if (wait <= 0) flush()
    else timer = setTimeout(flush, wait)
  })
  onScopeDispose(() => clearTimeout(timer))
  return shown
}

export interface Tile {
  id: string
  icon: string
  /** The icon's color (prototype tints); `muted` for a feature not built yet. */
  tint: 'primary' | 'green' | 'yellow' | 'red' | 'blue' | 'muted'
  /** Not a module's: shown whatever modules are on. */
  always?: boolean
  /** The module that shows it, when the ID is not that module's (a tile keeps the ID it had while unbuilt). */
  module?: string
  /** Wider than a tile in the 12-column grid: `m` a third of a row, `l` two thirds, `w` a whole row. */
  size?: 'm' | 'l' | 'w'
  /** A feature not built yet: a grey tile that does nothing; `label` is its page's name key. */
  unbuilt?: { label: string }
}

/** The small tiles that open in place into a block, and how wide the block is (prototype `NATURAL`). */
export const EXPANDS: Record<string, 'm' | 'l' | 'w'> = { stats: 'w', feed: 'l' }

/** Default home order: the stage blocks, then one tile per module (and the event feed); a disabled module shows no tile. */
const BUILT_TILES: Tile[] = [
  // The stage blocks, shown on home itself (no drawer); the Host puts them first in lists saved before they joined.
  { id: 'pending', icon: 'pi pi-exclamation-circle', tint: 'primary', always: true, size: 'w' },
  { id: 'checklist', icon: 'pi pi-verified', tint: 'green', always: true, size: 'w' },
  { id: 'stats', icon: 'pi pi-chart-bar', tint: 'blue', always: true },
  { id: 'summary', icon: 'pi pi-flag', tint: 'yellow', always: true, size: 'w' },
  { id: 'queue', icon: 'pi pi-list', tint: 'red', always: true },
  { id: 'chat', icon: 'pi pi-comments', tint: 'blue' },
  { id: 'alerts', icon: 'pi pi-bell', tint: 'yellow' },
  { id: 'feed', icon: 'pi pi-bolt', tint: 'yellow', always: true },
  { id: 'redemption', icon: 'pi pi-gift', tint: 'red' },
  { id: 'checkin', icon: 'pi pi-check-square', tint: 'green' },
  { id: 'sound', icon: 'pi pi-volume-up', tint: 'primary' },
  { id: 'scene', icon: 'pi pi-images', tint: 'blue' },
  { id: 'mixer', icon: 'pi pi-sliders-v', tint: 'blue' },
  { id: 'bgm', icon: 'pi pi-headphones', tint: 'yellow' },
  { id: 'counter', icon: 'pi pi-hashtag', tint: 'red' },
  { id: 'screen-tools', icon: 'pi pi-desktop', tint: 'yellow' },
  { id: 'rehearsal', icon: 'pi pi-play-circle', tint: 'blue', always: true },
  { id: 'image-sizes', icon: 'pi pi-image', tint: 'green', always: true },
  { id: 'stream-info', icon: 'pi pi-pencil', tint: 'red' },
  { id: 'rewards', icon: 'pi pi-star', tint: 'yellow' },
  { id: 'polls', icon: 'pi pi-chart-bar', tint: 'blue' },
  { id: 'commands', module: 'bot', icon: 'pi pi-reply', tint: 'green' },
  { id: 'songs', icon: 'pi pi-microphone', tint: 'primary' },
  { id: 'credits', icon: 'pi pi-list', tint: 'primary', always: true },
  { id: 'shoutouts', module: 'clips', icon: 'pi pi-video', tint: 'blue' },
  { id: 'raids', icon: 'pi pi-send', tint: 'blue' },
]

/**
 * Features not built yet, from the pages tabs.ts marks as home tiles. The ID is the page path without its `/`
 * (kebab-case, which the Host's `home-tiles` accepts), so a feature keeps its tile ID once it is built.
 */
export const UNBUILT_TILES: Tile[] = SOON_PAGES.filter((p) => p.soon!.tile).map((p) => ({
  id: p.path.slice(1),
  icon: p.soon!.icon,
  tint: 'muted',
  unbuilt: { label: p.label },
}))

/** Every tile: the built ones in default order, then the unbuilt ones (so hidden grey tiles list last). */
export const TILES: Tile[] = [...BUILT_TILES, ...UNBUILT_TILES]

/** The tiles home shows, in order: those of enabled modules, and the ones shown whatever modules are on (incl. grey ones). */
export function homeTiles(modules: Schemas['ModuleState'][], tiles = TILES) {
  const enabled = new Set(modules.filter((m) => m.enabled).map((m) => m.id))
  return tiles.filter((t) => t.always || t.unbuilt || enabled.has(t.module ?? t.id))
}

/** Each stage's home before it is arranged (prototype `DEFAULTS`, only built features). A saved arrangement always
 * wins, so changing these never rewrites a home the user arranged. */
export const STAGE_DEFAULTS: Record<Stage, string[]> = {
  before: ['checklist', 'scene', 'mixer', 'screen-tools', 'bgm', 'sound', 'alerts', 'chat'],
  live: ['pending', 'chat', 'alerts', 'scene', 'mixer', 'bgm', 'counter', 'sound', 'screen-tools', 'queue', 'redemption', 'checkin'],
  after: ['summary', 'credits', 'counter', 'redemption', 'checkin', 'chat'],
}
export const stageDefaults = (stage: Stage, tiles = TILES) =>
  STAGE_DEFAULTS[stage].flatMap((id) => tiles.find((t) => t.id === id) ?? [])

/**
 * The home's tiles in saved order (`null`: never arranged, `defaults`). Unknown and repeated IDs are skipped.
 */
export function arrangedTiles(saved: string[] | null, tiles = TILES, defaults = tiles): Tile[] {
  if (!saved) return defaults
  const byId = new Map(tiles.map((t) => [t.id, t]))
  return [...new Set(saved)].flatMap((id) => byId.get(id) ?? [])
}

/** Tiles not on the home: removed ones and features added since the last arrange (never inserted on their own). */
export function availableTiles(arranged: Tile[], tiles = TILES): Tile[] {
  const shown = new Set(arranged.map((t) => t.id))
  return tiles.filter((t) => !shown.has(t.id))
}

/** IDs with `id` swapped with its neighbour (`step` -1: earlier, 1: later). */
export function moveTile(arranged: Tile[], id: string, step: -1 | 1): string[] {
  const ids = arranged.map((t) => t.id)
  const from = ids.indexOf(id)
  const to = from + step
  if (from >= 0 && arranged[to]) [ids[from], ids[to]] = [ids[to], ids[from]]
  return ids
}

/** IDs with `id` dragged onto `target`: it takes the target's place. */
export function dropTile(arranged: Tile[], id: string, target: string): string[] {
  const ids = arranged.map((t) => t.id)
  const from = ids.indexOf(id)
  const to = ids.indexOf(target)
  if (from < 0 || to < 0) return ids
  ids.splice(from, 1)
  ids.splice(to, 0, id)
  return ids
}

/** 1-based position of tile `id`, for announcements. */
export const tilePosition = (arranged: Tile[], id: string) => arranged.findIndex((t) => t.id === id) + 1

/** Toast rules: every toast dismisses itself, so none is left on screen mid-stream; failures and warnings stay longer. */
export const successToast = (summary: string) => ({ severity: 'success' as const, summary, life: 3000 })
export const errorToast = (summary: string) => ({ severity: 'error' as const, summary, life: 8000 })
export const warnToast = (summary: string) => ({ severity: 'warn' as const, summary, life: 8000 })
