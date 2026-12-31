import { type ShallowRef, onScopeDispose, shallowReactive, shallowRef } from 'vue'
import { MAX_MESSAGES, removes, type ChatEvent, type Incoming } from '../overlay/chat/chat'
import { adminToken, type Schemas } from './api'
import { withStage } from './queue'
import { WS_RETRY_MS } from '../overlay/socket'

/** What the home page keeps from `/ws/overlay`. `loading` until the first snapshot, `failed` while disconnected. */
export interface LiveState {
  status: 'loading' | 'open' | 'failed'
  lastSeq: number
  obs?: Schemas['ObsStatusPayload']
  /** Scenes, inputs and outputs; empty while OBS is not connected. */
  obsState?: Schemas['StreamingState']
  /** What each overlay's presentation queue plays and holds, in `QUEUE_STAGES` order. */
  queues?: Schemas['QueueStatus'][]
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
  /** The rehearsal script running; null or absent when none is. */
  rehearsal?: Schemas['RunningScript'] | null
  /** The VTuber Plus connection. */
  avatar?: Schemas['AvatarStatus']
  /** VTuber Plus's health, 0–100; `null` without a number to show. */
  hp?: number | null
  /** 跳跳's state; only while the page (or its overlay) shows, otherwise `idle`. */
  micAvatar?: Schemas['MicState']
}

export function applyLive(state: LiveState, msg: Incoming): LiveState {
  if (msg.type === 'snapshot') {
    return {
      status: 'open',
      lastSeq: msg.seq,
      obs: msg.payload['obs.status'].at(-1)?.payload,
      clip: msg.payload['clip.state'].at(-1)?.payload,
      obsState: msg.payload['obs.state'].at(-1)?.payload,
      queues: msg.payload['presentation.queue'].reduce<Schemas['QueueStatus'][]>((all, e) => withStage(all, e.payload), []),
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
      rehearsal: msg.payload['rehearsal.state']?.at(-1)?.payload.running,
      avatar: msg.payload['avatar.status']?.at(-1)?.payload,
      hp: msg.payload['avatar.health']?.at(-1)?.payload.hp,
      micAvatar: msg.payload['mic-avatar.state']?.at(-1)?.payload,
    }
  }
  // Events before the snapshot, or replays, are already covered by it.
  if (state.status !== 'open' || msg.seq <= state.lastSeq) return state
  const next = { ...state, lastSeq: msg.seq }
  if (msg.type === 'obs.status') next.obs = msg.payload
  if (msg.type === 'clip.state') next.clip = msg.payload
  if (msg.type === 'obs.state') next.obsState = msg.payload
  if (msg.type === 'presentation.queue') next.queues = withStage(next.queues, msg.payload)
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
  if (msg.type === 'rehearsal.state') next.rehearsal = msg.payload.running
  if (msg.type === 'avatar.status') next.avatar = msg.payload
  if (msg.type === 'avatar.health') next.hp = msg.payload.hp
  if (msg.type === 'mic-avatar.state') next.micAvatar = msg.payload
  return next
}

/** A caller's state: its keys are tracked one by one, so a change in place re-renders only the screens that read them. */
const track = (state: LiveState): LiveState => shallowReactive(state)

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
  // Only home's tiles read these: changed in place on the reactive state, so just what reads those keys re-renders and
  // the screens that read the rest stay put. Any other change is a new state, which re-renders every reader.
  if (next !== before && quietChange(before, next)) Object.assign(before, next)
  else l.state.value = track(next)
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
const lose = (l: Listener) => (l.state.value = track({ status: 'failed', lastSeq: 0 }))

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
      // Handing on what waited may have closed the last caller.
      if (stopped) return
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

// A busy chat would redraw the window for every message, so messages that follow one another wait this long and come together.
export const CHAT_BATCH_MS = 100
/** So many waiting go on without the timer: a hidden window's timers can run as rarely as once a minute. */
export const CHAT_BATCH_MAX = 200
let waiting: Incoming[] = []
// Runs from the last chat delivery. A timer, not an animation frame: a hidden window has no frames.
let batch: ReturnType<typeof setTimeout> | undefined

/** Hands on the chat that waits, in order; call it before using a read that may hold the same messages. */
export function deliver() {
  clearTimeout(batch)
  batch = undefined
  const messages = waiting
  waiting = []
  messages.forEach(sharedMessage)
  return messages.length > 0
}

function startBatch() {
  // A message may have closed the last caller.
  if (stopShared) batch = setTimeout(endBatch, CHAT_BATCH_MS)
}

function endBatch() {
  if (deliver()) startBatch()
}

/** Any other message goes on at once, after the chat that came before it. */
function received(msg: Incoming) {
  if (msg.type === 'chat.message' && batch !== undefined) {
    waiting.push(msg)
    if (waiting.length >= CHAT_BATCH_MAX) endBatch()
    return
  }
  deliver()
  // The waiting chat may have closed the last caller: the next one starts afresh, not from what comes now.
  if (!stopShared) return
  sharedMessage(msg)
  if (msg.type === 'chat.message') startBatch()
}

function sharedLost() {
  deliver()
  if (!stopShared) return
  latest = { status: 'failed', lastSeq: 0 }
  current = undefined
  listeners.forEach(lose)
}

/**
 * The live state from `/ws/admin`, kept until the calling scope ends; `onMessage` also gets every message, snapshots
 * after a reconnect included. Each caller has its own state (a change re-renders only its own screen, and for chat messages and alerts
 * only what reads them), but all share one socket. A caller that comes later starts from the current state, and its `onMessage` first gets one
 * snapshot of now right after the call, as a socket of its own would (pages reload once on it). With `onOpen` (asked
 * after the token, on every reconnect too) the caller gets a socket of its own: the Host stops sending what it asked
 * for (the mixer's meters) only when that socket closes.
 */
export function useLiveEvents(retryMs = WS_RETRY_MS, onMessage?: (msg: Incoming) => void, onOpen?: (send: (text: string) => void) => void) {
  if (onOpen) {
    const own: Listener = { state: shallowRef<LiveState>(track({ status: 'loading', lastSeq: 0 })), onMessage }
    onScopeDispose(adminSocket(retryMs, (msg) => hear(own, msg), () => lose(own), onOpen))
    return own.state
  }
  deliver()
  const l: Listener = { state: shallowRef<LiveState>(track({ ...latest })), onMessage }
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
  stopShared ??= adminSocket(retryMs, received, sharedLost)
  onScopeDispose(() => {
    listeners.delete(l)
    if (listeners.size) return
    stopShared?.()
    stopShared = undefined
    clearTimeout(batch)
    batch = undefined
    waiting = []
    latest = { status: 'loading', lastSeq: 0 }
    current = undefined
  })
  return l.state
}
