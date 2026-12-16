// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, watchEffect } from 'vue'
import type { Schemas } from './api'
import { EMPTY_LOG, applyChat } from './chatLog'
import { type LiveState, applyLive, useLiveEvents } from './liveState'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'test-token') }))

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
  payload: { 'chat.removed': [], 'chat.message': [], 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], ...payload },
})

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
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

  it('takes each overlay\'s presentation queue from the snapshot, then from newer events', () => {
    const status = (waiting: number, stage: Schemas['Stage'] = 'alerts'): Schemas['QueueStatus'] => ({
      stage,
      current: null,
      waiting: Array.from({ length: waiting }, () => ({
        stage: 'alerts' as const,
        subject: { kind: 'alert' as const, alert: 'follow', viewer: 'Fan' },
        showMs: 6000,
        onAir: true,
      })),
      gapMs: 1000,
    })
    const queueEvent = (seq: number, waiting: number, stage: Schemas['Stage'] = 'alerts'): Schemas['PresentationQueueEvent'] => ({
      id: `q${seq}`,
      type: 'presentation.queue',
      version: 1,
      seq,
      occurredAt: '',
      source: 'system',
      payload: status(waiting, stage),
    })
    let s = applyLive(start, snapshot(2, { 'presentation.queue': [queueEvent(1, 3), queueEvent(2, 1, 'sound')] }))
    expect(s.queues?.map((q) => [q.stage, q.waiting.length])).toEqual([
      ['alerts', 3],
      ['sound', 1],
    ])
    s = applyLive(s, queueEvent(3, 0))
    expect(s.queues?.map((q) => [q.stage, q.waiting.length])).toEqual([
      ['alerts', 0],
      ['sound', 1],
    ])
    s = applyLive(s, queueEvent(4, 2, 'checkin'))
    expect(s.queues?.map((q) => q.stage)).toEqual(['alerts', 'checkin', 'sound'])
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
    const counts = (chat: number): Schemas['OverlayCounts'] => ({ chat, alerts: 0, checkin: 0, sound: 0, bgm: 0, counter: 0, marathon: 0, clip: 0, break: 0, warnings: 0, leaderboard: 0, polls: 0, credits: 0, songs: 0, 'mic-avatar': 0, other: 0 })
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

    it('re-renders what reads the last chat message or alert by itself, and nothing else', async () => {
      const a = effectScope()
      const live = caller(a).live
      push(snapshot(1))
      let chatReads = 0
      let obsReads = 0
      a.run(() => {
        watchEffect(() => {
          void live.value.lastChat
          chatReads++
        })
        watchEffect(() => {
          void live.value.obs
          obsReads++
        })
      })
      await nextTick()
      const [chats, obs] = [chatReads, obsReads]
      push(chat(2))
      await nextTick()
      expect(live.value.lastChat?.seq).toBe(2)
      expect(chatReads).toBeGreaterThan(chats)
      expect(obsReads).toBe(obs)
      push(obsEvent(3, 'connected'))
      await nextTick()
      expect(obsReads).toBeGreaterThan(obs)
      a.stop()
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
