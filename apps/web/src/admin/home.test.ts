// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import { EMPTY_LOG, applyChat } from './chatLog'
import { drawerId } from './drawer'
import {
  type Line,
  type LiveState,
  applyLive,
  preStreamChecks,
  sessionRange,
  streamStage,
  arrangedTiles,
  availableTiles,
  contentKeys,
  dropTile,
  errorToast,
  homeTiles,
  STAGE_DEFAULTS,
  stageDefaults,
  TILES,
  UNBUILT_TILES,
  moveTile,
  obsLight,
  successToast,
  tilePosition,
  warnToast,
  twitchLight,
  useLiveEvents,
  useThrottled,
} from './home'
import HomeTile from './HomeTile.vue'
import { testRouter } from './testRouter'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'test-token') }))

const t = i18n.global.t

const chat = (seq: number, text = `msg ${seq}`): Schemas['ChatMessageEvent'] => ({
  id: String(seq),
  type: 'chat.message',
  version: 1,
  seq,
  occurredAt: '2026-11-14T10:00:00.000Z',
  source: 'simulation',
  payload: { userId: '1', userLogin: 'u', userName: 'U', color: null, text, fragments: [], badges: [], highlighted: false },
})
const obsEvent = (seq: number, state: Schemas['ObsState']): Schemas['ObsStatusEvent'] => ({
  id: `o${seq}`,
  type: 'obs.status',
  version: 1,
  seq,
  occurredAt: '2026-11-14T10:00:00.000Z',
  source: 'obs',
  payload: { state, reason: null },
})
const snapshot = (seq: number, payload: Partial<Schemas['SnapshotPayload']> = {}): Schemas['Snapshot'] => ({
  type: 'snapshot',
  version: 1,
  seq,
  payload: { 'chat.removed': [], 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'chat.text_size': [], ...payload },
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('twitchLight', () => {
  const overview = (status: Schemas['AuthStatus'], client_id = 'abc'): Schemas['Overview'] => ({
    client_id,
    status,
    eventsub_connected: false,
    irc_connected: false, scopes: [],
  })

  it('maps loading, failure and each sign-in state', () => {
    expect(twitchLight(undefined, false)).toEqual({ state: 'loading', key: 'app.loading' })
    expect(twitchLight(overview({ state: 'signed_in', user_id: '1', login: 'me' }), true).state).toBe('error')
    expect(twitchLight(overview({ state: 'signed_out' }, ''), false).key).toBe('home.status.twitch.setup')
    expect(twitchLight(overview({ state: 'signed_in', user_id: '1', login: 'me' }), false).state).toBe('connected')
    expect(twitchLight(overview({ state: 'pending', user_code: 'X', verification_uri: 'u', expires_at_ms: 0 }), false).state).toBe(
      'reconnecting',
    )
    expect(twitchLight(overview({ state: 'failed', code: 'twitch.unreachable' }), false).state).toBe('error')
    expect(twitchLight(overview({ state: 'failed', code: 'twitch.scopes_missing' }), false)).toEqual({
      state: 'error',
      key: 'home.status.twitch.relogin',
    })
    expect(twitchLight(overview({ state: 'signed_out' }), false).key).toBe('home.status.twitch.signedOut')
  })

  it('has a translation for every key', () => {
    const states: Schemas['AuthStatus'][] = [
      { state: 'signed_in', user_id: '1', login: 'me' },
      { state: 'pending', user_code: 'X', verification_uri: 'u', expires_at_ms: 0 },
      { state: 'failed', code: 'x' },
      { state: 'failed', code: 'twitch.scopes_missing' },
      { state: 'signed_out' },
    ]
    const keys = [
      ...states.map((s) => twitchLight(overview(s), false).key),
      twitchLight(overview({ state: 'signed_out' }, ''), false).key,
      twitchLight(undefined, true).key,
      ...(['connected', 'reconnecting', 'error'] as const).map(
        (s) => obsLight({ status: 'open', lastSeq: 0, obs: { state: s, reason: null } }).key,
      ),
    ]
    for (const key of keys) expect(i18n.global.te(key), key).toBe(true)
  })
})

describe('obsLight', () => {
  it('is loading until the snapshot, failed while disconnected', () => {
    expect(obsLight({ status: 'loading', lastSeq: 0 }).state).toBe('loading')
    expect(obsLight({ status: 'open', lastSeq: 1 }).state).toBe('loading')
    expect(obsLight({ status: 'failed', lastSeq: 0 }).key).toBe('home.status.failed')
    expect(obsLight({ status: 'open', lastSeq: 1, obs: { state: 'reconnecting', reason: 'obs.unreachable' } }).state).toBe(
      'reconnecting',
    )
  })
})

describe('applyLive', () => {
  const start: LiveState = { status: 'loading', lastSeq: 0 }

  it('takes the latest OBS status and chat message from the snapshot, then newer events', () => {
    let s = applyLive(start, chat(1))
    expect(s).toBe(start)
    s = applyLive(s, snapshot(5, { 'chat.message': [chat(3), chat(4)], 'obs.status': [obsEvent(2, 'connected')] }))
    expect(s).toMatchObject({ status: 'open', lastSeq: 5, obs: { state: 'connected' }, lastChat: { seq: 4 } })
    expect(applyLive(s, chat(5))).toBe(s)
    s = applyLive(s, obsEvent(6, 'error'))
    s = applyLive(s, chat(7, 'hi'))
    expect(s).toMatchObject({ lastSeq: 7, obs: { state: 'error' }, lastChat: { payload: { text: 'hi' } } })
  })

  it('takes the OBS scenes and outputs from the snapshot, then from newer events', () => {
    const state = (streaming: boolean): Schemas['StreamingState'] => ({ scene: 'Live', scenes: [], inputs: [], streaming, recording: false, preview: null, transition: null })
    const stateEvent = (seq: number, streaming: boolean): Schemas['ObsStateEvent'] => ({
      id: `s${seq}`,
      type: 'obs.state',
      version: 1,
      seq,
      occurredAt: '',
      source: 'obs',
      payload: state(streaming),
    })
    let s = applyLive(start, snapshot(2, { 'obs.state': [stateEvent(1, false)] }))
    expect(s.obsState).toEqual(state(false))
    s = applyLive(s, stateEvent(3, true))
    expect(s.obsState?.streaming).toBe(true)
  })

  it('takes the presentation queue from the snapshot, then from newer events', () => {
    const status = (waiting: number): Schemas['QueueStatus'] => ({
      current: null,
      waiting: Array.from({ length: waiting }, () => ({
        stage: 'alerts' as const,
        subject: { kind: 'alert' as const, alert: 'follow', viewer: 'Fan' },
        showMs: 6000,
        onAir: true,
      })),
      gapMs: 1000,
    })
    const queueEvent = (seq: number, waiting: number): Schemas['PresentationQueueEvent'] => ({
      id: `q${seq}`,
      type: 'presentation.queue',
      version: 1,
      seq,
      occurredAt: '',
      source: 'system',
      payload: status(waiting),
    })
    let s = applyLive(start, snapshot(2, { 'presentation.queue': [queueEvent(1, 3)] }))
    expect(s.queue?.waiting).toHaveLength(3)
    s = applyLive(s, queueEvent(3, 0))
    expect(s.queue).toEqual(status(0))
  })

  it('takes the live state from the snapshot, then from newer events', () => {
    const streamEvent = (seq: number, payload: Schemas['StreamStatusPayload']): Schemas['StreamStatusEvent'] => ({
      id: `l${seq}`,
      type: 'stream.status',
      version: 1,
      seq,
      occurredAt: '',
      source: 'twitch',
      payload,
    })
    let s = applyLive(start, snapshot(2, { 'stream.status': [streamEvent(1, { state: 'unknown' })] }))
    expect(s.stream).toEqual({ state: 'unknown' })
    s = applyLive(s, streamEvent(3, { state: 'live', startedAt: '2026-11-19T10:00:00.000Z', viewers: 42 }))
    expect(s.stream).toEqual({ state: 'live', startedAt: '2026-11-19T10:00:00.000Z', viewers: 42 })
  })

  it('takes the Twitch status and the open overlays from the snapshot, then from newer events', () => {
    const signedOut: Schemas['Overview'] = { client_id: 'cid', status: { state: 'signed_out' }, eventsub_connected: false, irc_connected: false, scopes: [] }
    const signedIn: Schemas['Overview'] = { ...signedOut, status: { state: 'signed_in', user_id: '1', login: 'me' }, eventsub_connected: true }
    const counts = (chat: number): Schemas['OverlayCounts'] => ({ chat, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, other: 0 })
    const envelope = { version: 1, occurredAt: '', source: 'system' as const }
    let s = applyLive(start, snapshot(2, {
      'twitch.status': [{ id: 'a', type: 'twitch.status', seq: 1, payload: signedOut, ...envelope }],
      'overlay.connections': [{ id: 'b', type: 'overlay.connections', seq: 2, payload: counts(0), ...envelope }],
    }))
    expect([s.twitch, s.overlays]).toEqual([signedOut, counts(0)])
    s = applyLive(s, { id: 'c', type: 'twitch.status', seq: 3, payload: signedIn, ...envelope })
    s = applyLive(s, { id: 'd', type: 'overlay.connections', seq: 4, payload: counts(1), ...envelope })
    expect([s.twitch, s.overlays]).toEqual([signedIn, counts(1)])
  })

  it('keeps the latest alert until a new snapshot, which never holds alerts', () => {
    const alert = (seq: number): Schemas['AlertEvent'] => ({
      id: `a${seq}`,
      type: 'alert',
      version: 1,
      seq,
      occurredAt: '',
      source: 'simulation',
      payload: { kind: 'follow', userId: '7', userLogin: 'fan', userName: 'Fan', durationMs: 6000, sound: { kind: 'built_in', volume: 100 } },
    })
    let s = applyLive(start, snapshot(1, {}))
    s = applyLive(s, alert(2))
    expect(s.lastAlert?.id).toBe('a2')
    expect(applyLive(s, alert(2))).toBe(s)
    expect(applyLive(s, snapshot(3, {})).lastAlert).toBeUndefined()
  })
})

describe('useLiveEvents', () => {
  it('drops known state on disconnect, reconnects, and stops with its scope', () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void; onclose?: () => void; close: () => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        onclose?: () => void
        close = vi.fn()
        constructor() {
          sockets.push(this)
        }
      },
    )
    const scope = effectScope()
    const heard: string[] = []
    const live = scope.run(() => useLiveEvents(2000, (msg) => heard.push(msg.type)))!

    sockets[0].onmessage!({ data: JSON.stringify(snapshot(3, { 'obs.status': [obsEvent(2, 'connected')] })) })
    expect(live.value).toMatchObject({ status: 'open', obs: { state: 'connected' } })
    expect(heard).toEqual(['snapshot'])
    sockets[0].onclose!()
    expect(live.value).toEqual({ status: 'failed', lastSeq: 0 })
    vi.advanceTimersByTime(2000)
    expect(sockets).toHaveLength(2)

    scope.stop()
    expect(sockets[1].close).toHaveBeenCalled()
    sockets[1].onclose!()
    vi.advanceTimersByTime(2000)
    expect(sockets).toHaveLength(2)
  })

  it('opens the admin socket and sends the admin token first, again on every reconnect', async () => {
    const sockets: { url: string; sent: string[]; onopen?: () => void; onclose?: () => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        readonly OPEN = 1
        readyState = 1
        sent: string[] = []
        onopen?: () => void
        onclose?: () => void
        close = vi.fn()
        constructor(public url: string) {
          sockets.push(this)
        }
        send(text: string) {
          this.sent.push(text)
        }
      },
    )
    const scope = effectScope()
    scope.run(() => useLiveEvents(1))

    expect(sockets[0].url).toMatch(/\/ws\/admin$/)
    expect(sockets[0].sent).toEqual([])
    sockets[0].onopen!()
    await vi.waitFor(() => expect(sockets[0].sent).toEqual(['test-token']))
    sockets[0].onclose!()
    await vi.waitFor(() => expect(sockets).toHaveLength(2))
    sockets[1].onopen!()
    await vi.waitFor(() => expect(sockets[1].sent).toEqual(['test-token']))
    scope.stop()
  })

  describe('shared by every caller', () => {
    type Fake = { url: string; onmessage?: (e: { data: string }) => void; onclose?: () => void; close: ReturnType<typeof vi.fn> }
    let sockets: Fake[]
    const push = (msg: object) => sockets.at(-1)!.onmessage!({ data: JSON.stringify(msg) })
    const removed = (seq: number, messageId: string): Schemas['ChatRemovedEvent'] => ({
      id: `r${seq}`,
      type: 'chat.removed',
      version: 1,
      seq,
      occurredAt: '2026-11-14T10:00:00.000Z',
      source: 'twitch',
      payload: { messageId },
    })
    /** A caller that keeps every message it hears and the chat log built from them, as the pages do. */
    function caller(scope: ReturnType<typeof effectScope>) {
      const heard: string[] = []
      let log = EMPTY_LOG
      const live = scope.run(() =>
        useLiveEvents(2000, (msg) => {
          heard.push(`${msg.type}:${msg.seq}`)
          log = applyChat(log, msg)
        }),
      )!
      return { live, heard, log: () => log.messages.map((m) => (m.deleted ? `${m.id} deleted` : m.id)) }
    }

    beforeEach(() => {
      sockets = []
      vi.stubGlobal(
        'WebSocket',
        class {
          onmessage?: (e: { data: string }) => void
          onclose?: () => void
          close = vi.fn()
          constructor(public url: string) {
            sockets.push(this)
          }
        },
      )
    })

    it('opens one socket for the first caller and closes it with the last', () => {
      vi.useFakeTimers()
      const a = effectScope()
      const b = effectScope()
      const first = caller(a)
      const second = caller(b)
      expect(sockets).toHaveLength(1)

      push(snapshot(1, { 'obs.status': [obsEvent(1, 'connected')] }))
      expect([first.live.value.obs?.state, second.live.value.obs?.state]).toEqual(['connected', 'connected'])
      // Lost and back: every caller gets the new snapshot.
      sockets[0].onclose!()
      expect([first.live.value.status, second.live.value.status]).toEqual(['failed', 'failed'])
      vi.advanceTimersByTime(2000)
      expect(sockets).toHaveLength(2)
      push(snapshot(5, { 'obs.status': [obsEvent(4, 'error')] }))
      expect([first.live.value.obs?.state, second.live.value.obs?.state]).toEqual(['error', 'error'])

      a.stop()
      expect(sockets[1].close).not.toHaveBeenCalled()
      b.stop()
      expect(sockets[1].close).toHaveBeenCalled()
      const c = effectScope()
      expect(caller(c).live.value.status).toBe('loading')
      expect(sockets).toHaveLength(3)
      c.stop()
    })

    it('gives a late caller one snapshot of now, then newer messages', async () => {
      const a = effectScope()
      const b = effectScope()
      const early = caller(a)
      push(snapshot(3, { 'chat.message': [chat(1), chat(2)], 'obs.status': [obsEvent(3, 'reconnecting')] }))
      push(obsEvent(4, 'connected'))
      push(removed(5, '2'))
      push(chat(6))
      push({ id: 'f7', type: 'chat.first', version: 1, seq: 7, occurredAt: '2026-11-14T10:00:00.000Z', source: 'twitch', payload: { messageId: '6' } })

      const late = caller(b)
      // At once, before any message: a page shows the current state when it opens.
      expect(late.live.value).toEqual(early.live.value)
      expect(late.live.value.obs?.state).toBe('connected')
      push(chat(8))
      await nextTick()
      // One snapshot, as a socket of its own would get: a page that reloads on each message reloads once.
      expect(late.heard).toEqual(['snapshot:7', 'chat.message:8'])
      // The removed message is gone, as from the Host's snapshot; the first-chat mark is on.
      expect(late.log()).toEqual(['1', '6', '8'])
      expect(late.live.value).toEqual(early.live.value)
      const c = effectScope()
      let got: Schemas['Snapshot'] | undefined
      c.run(() => useLiveEvents(2000, (msg) => msg.type === 'snapshot' && (got = msg)))
      await nextTick()
      expect(got?.payload['chat.message'].map((m) => [m.id, m.payload.firstChat ?? false])).toEqual([['1', false], ['6', true], ['8', false]])
      a.stop()
      b.stop()
      c.stop()
    })

    it('keeps the latest state of every kind for a late caller, however much chat came since', async () => {
      const a = effectScope()
      const b = effectScope()
      caller(a)
      push(snapshot(1))
      const contest = { id: 'c2', type: 'twitch.contest', version: 1, seq: 2, occurredAt: '2026-11-14T10:00:00.000Z', source: 'twitch', payload: {} }
      push(contest)
      for (let seq = 3; seq < 1200; seq++) push(chat(seq))

      let got: Schemas['Snapshot'] | undefined
      b.run(() => useLiveEvents(2000, (msg) => msg.type === 'snapshot' && (got = msg)))
      await nextTick()
      expect(got?.payload['twitch.contest']).toEqual([contest])
      expect(got?.payload['chat.message'].map((m) => m.seq)).toEqual(Array.from({ length: 50 }, (_, i) => 1150 + i))
      a.stop()
      b.stop()
    })

    it('keeps handing messages to the others when a handler throws', async () => {
      vi.useFakeTimers()
      const a = effectScope()
      const b = effectScope()
      const c = effectScope()
      a.run(() => useLiveEvents(2000, () => {
        throw new Error('broken page')
      }))
      const early = caller(b)
      push(snapshot(1))
      push(chat(2))
      const late = caller(c)
      await Promise.resolve()
      expect(early.heard).toEqual(['snapshot:1', 'chat.message:2'])
      expect(late.heard).toEqual(['snapshot:2'])
      // The error is still reported, after the messages are handed on.
      expect(vi.getTimerCount()).toBe(2)
      vi.clearAllTimers()
      a.stop()
      b.stop()
      c.stop()
    })

    it('gives a caller that asks for more its own socket, closed with its scope', () => {
      const a = effectScope()
      const b = effectScope()
      a.run(() => useLiveEvents())
      b.run(() => useLiveEvents(2000, undefined, (send) => send('{"action":"subscribe","topic":"obs.meters"}')))
      expect(sockets).toHaveLength(2)
      b.stop()
      expect(sockets[1].close).toHaveBeenCalled()
      expect(sockets[0].close).not.toHaveBeenCalled()
      a.stop()
    })
  })
})

describe('contentKeys', () => {
  it('keys items by content and numbers repeats', () => {
    expect(contentKeys(['a', 'b', 'a'], (x) => x)).toEqual(['a#0', 'b#0', 'a#1'])
    // An item going away keeps the others' keys.
    expect(contentKeys(['b', 'a'], (x) => x)).toEqual(['b#0', 'a#0'])
  })
})

describe('useThrottled', () => {
  it('updates at most once per interval and always ends with the latest value', async () => {
    vi.useFakeTimers()
    const source = ref(0)
    const scope = effectScope()
    const shown = scope.run(() => useThrottled(() => source.value, 3000))!

    source.value = 1
    await nextTick()
    expect(shown.value).toBe(1) // first change is immediate

    source.value = 2
    await nextTick()
    source.value = 3
    await nextTick()
    expect(shown.value).toBe(1)
    vi.advanceTimersByTime(2999)
    expect(shown.value).toBe(1)
    vi.advanceTimersByTime(1)
    expect(shown.value).toBe(3) // trailing update with the latest value

    source.value = 4
    await nextTick()
    vi.advanceTimersByTime(3000)
    expect(shown.value).toBe(4)
    scope.stop()
  })

  it('shows a change at once when the gap drops to none while waiting', async () => {
    vi.useFakeTimers()
    const source = ref(0)
    const gap = ref(3000)
    const scope = effectScope()
    const shown = scope.run(() => useThrottled(() => source.value, () => gap.value))!
    source.value = 1
    await nextTick()
    source.value = 2
    await nextTick()
    expect(shown.value).toBe(1)
    gap.value = 0
    source.value = 3
    await nextTick()
    expect(shown.value).toBe(3)
    scope.stop()
  })
})

describe('unbuilt tiles', () => {
  it('come from the tile pages, with IDs the Host accepts and no clash with built tiles', () => {
    const built = TILES.filter((t) => !t.unbuilt).map((t) => t.id)
    const ids = UNBUILT_TILES.map((t) => t.id)
    expect(ids.length).toBeGreaterThan(0)
    for (const id of ids) expect(id).toMatch(/^[a-z0-9-]{1,32}$/)
    expect(new Set([...ids, ...built]).size).toBe(ids.length + built.length)
    expect(ids).toContain('singing-booth')
    // A feature keeps its tile ID once built.
    expect(built).toContain('stream-info')
    expect(built).toContain('polls')
    expect(built).toContain('songs')
    // Grey tiles are never in a default home.
    for (const order of Object.values(STAGE_DEFAULTS)) expect(order.filter((id) => ids.includes(id))).toEqual([])
  })

  it('stay on home whatever modules are on, and list after the built ones when hidden', () => {
    expect(homeTiles([], UNBUILT_TILES).map((t) => t.id)).toEqual(UNBUILT_TILES.map((t) => t.id))
    const hidden = availableTiles(arrangedTiles(['chat']))
    expect(hidden.findIndex((t) => t.unbuilt)).toBeGreaterThan(hidden.findIndex((t) => t.id === 'alerts'))
    expect(hidden.slice(hidden.findIndex((t) => t.unbuilt)).every((t) => t.unbuilt)).toBe(true)
  })
})

describe('stageDefaults', () => {
  it('gives each stage its own home from known tiles, and the defaults stand in until saved', () => {
    for (const stage of ['before', 'live', 'after'] as const) {
      expect(stageDefaults(stage).map((t) => t.id)).toEqual(STAGE_DEFAULTS[stage])
    }
    expect(stageDefaults('before')[0].id).toBe('checklist')
    expect(arrangedTiles(null, TILES, stageDefaults('after')).map((t) => t.id)).toEqual(STAGE_DEFAULTS.after)
    expect(arrangedTiles([], TILES, stageDefaults('after'))).toEqual([])
  })

  it('keeps tools and look-back blocks out of the live home by default; a saved home keeps them', () => {
    for (const id of ['image-sizes', 'stats', 'feed']) expect(STAGE_DEFAULTS.live).not.toContain(id)
    for (const stage of ['before', 'live', 'after'] as const) expect(STAGE_DEFAULTS[stage]).not.toContain('image-sizes')
    expect(arrangedTiles(['stats', 'image-sizes'], TILES, stageDefaults('live')).map((t) => t.id)).toEqual(['stats', 'image-sizes'])
  })
})

describe('homeTiles', () => {
  it('keeps the order and drops tiles of disabled modules, but not the ones shown always', () => {
    const tiles = [
      { id: 'checkin', icon: '', tint: 'blue' as const },
      { id: 'chat', icon: '', tint: 'blue' as const },
      { id: 'feed', icon: '', tint: 'blue' as const, always: true },
    ]
    const modules = [
      { id: 'chat', enabled: true, closed: false },
      { id: 'checkin', enabled: false, closed: false },
    ]
    expect(homeTiles(modules, tiles).map((t) => t.id)).toEqual(['chat', 'feed'])
  })
})

describe('tile arrangement', () => {
  const tiles = [
    { id: 'chat', icon: '', tint: 'blue' as const },
    { id: 'checkin', icon: '', tint: 'blue' as const },
    { id: 'alerts', icon: '', tint: 'blue' as const },
  ]
  const ids = (list: { id: string }[]) => list.map((t) => t.id)

  it('uses the defaults until saved, skips unknown and repeated IDs, keeps an emptied home empty', () => {
    expect(arrangedTiles(null, tiles)).toBe(tiles)
    expect(ids(arrangedTiles(['alerts', 'gone', 'chat', 'alerts'], tiles))).toEqual(['alerts', 'chat'])
    expect(arrangedTiles([], tiles)).toEqual([])
    expect(ids(availableTiles(arrangedTiles(['alerts'], tiles), tiles))).toEqual(['chat', 'checkin'])
  })

  it('swaps a tile with its neighbour, whatever it is, and not past the edge', () => {
    expect(moveTile(tiles, 'alerts', -1)).toEqual(['chat', 'alerts', 'checkin'])
    expect(moveTile(tiles, 'chat', 1)).toEqual(['checkin', 'chat', 'alerts'])
    expect(moveTile(tiles, 'chat', -1)).toEqual(['chat', 'checkin', 'alerts'])
    expect(moveTile(tiles, 'alerts', 1)).toEqual(['chat', 'checkin', 'alerts'])
  })

  it('drops a dragged tile into the target place, anywhere, and reports positions', () => {
    expect(dropTile(tiles, 'alerts', 'chat')).toEqual(['alerts', 'chat', 'checkin'])
    expect(dropTile(tiles, 'chat', 'alerts')).toEqual(['checkin', 'alerts', 'chat'])
    expect(tilePosition(tiles, 'alerts')).toBe(3)
    expect(tilePosition(tiles, 'checkin')).toBe(2)
  })
})

describe('toasts', () => {
  it('dismisses every toast by itself, failures and warnings later than success', () => {
    expect(successToast('ok').life).toBeGreaterThan(0)
    expect(errorToast('no').life).toBeGreaterThan(successToast('ok').life)
    expect(warnToast('hm').life).toBeGreaterThan(successToast('ok').life)
  })
})

describe('HomeTile', () => {
  const tile = (line: Line, attention = false) =>
    mount(HomeTile, {
      props: { id: 'chat', name: '聊天室', icon: 'pi pi-comments', tint: 'blue', line, attention, expanded: false },
      global: { plugins: [i18n, testRouter()] },
    })

  it('is a disclosure button for its drawer and the drawer focus fallback', () => {
    const btn = tile({ state: 'ready', text: 'U：hi' }).get('button')
    expect(btn.attributes('aria-expanded')).toBe('false')
    expect(btn.attributes('aria-controls')).toBe(drawerId('chat'))
    expect(btn.attributes('data-drawer-tile')).toBe('chat')
    expect(btn.text()).toContain('U：hi')
    expect(btn.find('.dot').exists()).toBe(false)
  })

  it('shows loading text, and failed text with the attention dot and hidden label', () => {
    expect(tile({ state: 'loading' }).text()).toContain(t('app.loading'))
    const failed = tile({ state: 'failed' })
    expect(failed.text()).toContain(t('home.loadFailed'))
    expect(failed.find('.dot').exists()).toBe(true)
    expect(failed.get('.sr-only').text()).toBe(t('home.attention'))
    expect(tile({ state: 'ready', text: 'x' }, true).find('.dot').exists()).toBe(true)
  })

  it('shows a feature not built yet as a grey block that does nothing', () => {
    const wrapper = mount(HomeTile, {
      props: { id: 'songs', name: '點歌', icon: 'pi pi-microphone', tint: 'muted', line: { state: 'loading' }, expanded: false, unbuilt: true },
      global: { plugins: [i18n, testRouter()] },
    })
    expect(wrapper.find('button').exists()).toBe(false)
    expect(wrapper.get('.tile').attributes('title')).toBe(t('home.unbuilt'))
    expect(wrapper.get('.tile').attributes('data-drawer-tile')).toBeUndefined()
    expect(wrapper.text()).toContain('點歌')
    expect(wrapper.text()).toContain(t('home.unbuilt'))
  })

  it('shows a big count with its unit, a word smaller, and viewer text only as text', () => {
    const counted = tile({ state: 'ready', num: '1,200', unit: '人今天打卡', text: '最新：<b>小魚</b>' })
    expect(counted.get('.num').text()).toBe('1,200人今天打卡')
    expect(counted.get('.num').classes()).not.toContain('word')
    expect(counted.get('.line').text()).toBe('最新：<b>小魚</b>')
    expect(counted.find('b').exists()).toBe(false)
    expect(tile({ state: 'ready', num: '遊戲畫面', text: '6 個場景' }).get('.num').classes()).toContain('word')
    // A small tile keeps all three rows, so every tile is the same height: an empty line, a dash for no number.
    const bare = tile({ state: 'ready', num: '12', unit: '死亡次數', text: '' })
    expect(bare.get('.line').text()).toBe('')
    const dash = tile({ state: 'ready', text: '還沒有音效' }).get('.num')
    expect(dash.text()).toBe('—')
    expect(dash.attributes('aria-hidden')).toBe('true')
  })
})

describe('stream stage', () => {
  const summary = (endedAt: string | null, endedSinceLaunch = true): Schemas['StreamSummary'] => ({
    startedAt: '2026-11-18T11:58:00.000Z',
    endedAt,
    endedSinceLaunch,
    peakViewers: 58,
    follows: 3,
    subs: 5,
    bits: 1200,
    raids: 1,
    redemptions: 42,
    chatMessages: 1204,
    firstChats: 8,
  })

  it('is live while Twitch says so, after a stream that ended this run, and before otherwise', () => {
    expect(streamStage({ state: 'live', startedAt: '2026-11-18T11:58:00.000Z' }, summary(null))).toBe('live')
    expect(streamStage({ state: 'offline' }, summary('2026-11-18T14:39:00.000Z'))).toBe('after')
    expect(streamStage({ state: 'offline' }, summary('2026-11-18T14:39:00.000Z', false))).toBe('before')
    expect(streamStage({ state: 'offline' }, null)).toBe('before')
    expect(streamStage({ state: 'unknown' }, summary('2026-11-18T14:39:00.000Z'))).toBe('before')
    expect(streamStage(undefined, undefined)).toBe('before')
  })

  it('writes a session as day, start–end and length, with the end day when it differs', () => {
    const local = (y: number, mo: number, d: number, h: number, mi: number) => new Date(y, mo - 1, d, h, mi).toISOString()
    expect(sessionRange(local(2026, 11, 18, 19, 58), local(2026, 11, 18, 22, 39))).toBe('11/18 19:58–22:39 · 2:41')
    expect(sessionRange(local(2026, 11, 18, 23, 30), local(2026, 11, 19, 1, 5))).toBe('11/18 23:30–11/19 01:05 · 1:35')
  })
})

describe('pre-stream checks', () => {
  const signedIn = (eventsub: boolean): Schemas['Overview'] => ({
    client_id: 'cid',
    status: { state: 'signed_in', user_id: '42', login: 'me' },
    eventsub_connected: eventsub,
    irc_connected: false, scopes: [],
  })
  const live = (obs: 'connected' | 'reconnecting'): LiveState => ({ status: 'open', lastSeq: 1, obs: { state: obs, reason: null } })
  const modules: Schemas['ModuleState'][] = [
    { id: 'chat', enabled: true, closed: false },
    { id: 'alerts', enabled: true, closed: false },
    { id: 'checkin', enabled: false, closed: false },
    { id: 'redemption', enabled: true, closed: false },
    { id: 'bgm', enabled: true, closed: false },
    // Optional on screen: never a check.
    { id: 'counter', enabled: true, closed: false },
  ]
  const overlays = { chat: 1, alerts: 0, checkin: 0, sound: 0, bgm: 1, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, other: 1 }

  it('lists Twitch, EventSub, OBS and the overlay of each enabled feature, with where to fix them', () => {
    expect(preStreamChecks(signedIn(true), live('connected'), modules, overlays)).toEqual([
      { id: 'twitch', ok: true, fix: '/settings/connections#twitch' },
      { id: 'eventsub', ok: true, fix: '/settings/connections#twitch' },
      { id: 'obs', ok: true, fix: '/settings/connections#obs' },
      { id: 'overlay.chat', ok: true, fix: '/chat' },
      { id: 'overlay.alerts', ok: false, fix: '/alerts' },
      { id: 'overlay.bgm', ok: true, fix: '/music' },
    ])
  })

  it('checks the clip overlay once SO is on', () => {
    const withClips = [...modules, { id: 'clips', enabled: true, closed: false }]
    expect(preStreamChecks(signedIn(true), live('connected'), withClips, overlays).at(-1)).toEqual({
      id: 'overlay.clip',
      ok: false,
      fix: '/shoutouts',
    })
  })

  it('checks the poll overlay once 投票與預測 is on', () => {
    const withPolls = [...modules, { id: 'polls', enabled: true, closed: false }]
    expect(preStreamChecks(signedIn(true), live('connected'), withPolls, { ...overlays, polls: 1 }).at(-1)).toEqual({
      id: 'overlay.polls',
      ok: true,
      fix: '/polls',
    })
  })

  it('counts nothing as fine before it is known', () => {
    const checks = preStreamChecks(undefined, { status: 'loading', lastSeq: 0 }, undefined, undefined)
    expect(checks.map((c) => [c.id, c.ok])).toEqual([
      ['twitch', false],
      ['eventsub', false],
      ['obs', false],
    ])
    expect(preStreamChecks(signedIn(false), live('reconnecting'), modules, overlays).filter((c) => !c.ok).map((c) => c.id)).toEqual([
      'eventsub',
      'obs',
      'overlay.alerts',
    ])
  })
})

describe('isDown', () => {
  it('counts an error or a reconnect as down, but not loading or a lost Host connection', async () => {
    const { isDown } = await import('./home')
    expect(isDown({ state: 'error', key: 'home.status.obs.error' })).toBe(true)
    expect(isDown({ state: 'reconnecting', key: 'home.status.obs.reconnecting' })).toBe(true)
    expect(isDown({ state: 'loading', key: 'app.loading' })).toBe(false)
    expect(isDown({ state: 'error', key: 'home.status.failed' })).toBe(false)
    expect(isDown({ state: 'connected', key: 'home.status.connected' })).toBe(false)
  })
})

describe('preStreamChecks for services not used', () => {
  it('skips Twitch checks, the OBS check and overlays in OBS for a service the broadcaster does not use', async () => {
    const { preStreamChecks } = await import('./home')
    const modules = [{ id: 'chat', enabled: true, closed: false }]
    const ids = (unused: ('twitch' | 'obs')[]) => preStreamChecks(undefined, { status: 'open', lastSeq: 0 }, modules, undefined, unused).map((c) => c.id)
    expect(ids([])).toEqual(['twitch', 'eventsub', 'obs', 'overlay.chat'])
    expect(ids(['twitch'])).toEqual(['obs', 'overlay.chat'])
    expect(ids(['obs'])).toEqual(['twitch', 'eventsub'])
  })
})
