import { afterEach, describe, expect, it, vi } from 'vitest'
import { CHAT_KEPT, applyLive, call, emptyLive, errorText, nextAt, playingText, t } from './console'
import { durationText } from '../clock'
import limits from '../api/limits.json'

afterEach(() => vi.unstubAllGlobals())

describe('console requests', () => {
  it('send X-Toolkit-Console on every state change, leave it off a GET and never send an Authorization header', async () => {
    const fetchMock = vi.fn(async () => new Response(null, { status: 204 }))
    vi.stubGlobal('fetch', fetchMock)

    await call('GET', '/api/console/state')
    await call('POST', '/api/console/stop', {})
    await call('PUT', '/api/console/counter', { value: 1 })

    const headers = fetchMock.mock.calls.map((args) => new Headers((args as unknown as [string, RequestInit])[1].headers))
    expect(headers[0].has('X-Toolkit-Console')).toBe(false)
    expect(headers[1].get('X-Toolkit-Console')).toBe('1')
    expect(headers[2].get('X-Toolkit-Console')).toBe('1')
    for (const h of headers) expect(h.has('Authorization')).toBe(false)
  })
})

const chat = (id: string, seq: number, userId = 'u1') => ({
  id,
  type: 'chat.message',
  version: 1,
  seq,
  occurredAt: '2026-11-30T10:00:00.000Z',
  source: 'twitch',
  payload: { userId, userName: '小魚', text: `hi ${id}`, broadcasterId: 'b' },
})

describe('the console page', () => {
  it('takes the snapshot, then follows later events once', () => {
    const snapshot = {
      type: 'snapshot',
      seq: 10,
      payload: {
        'twitch.status': [{ type: 'twitch.status', seq: 1, payload: { status: { state: 'signed_in' }, eventsub_connected: true } }],
        'obs.status': [{ type: 'obs.status', seq: 2, payload: { state: 'reconnecting', reason: null } }],
        'chat.message': [chat('a', 3), chat('b', 5, 'u2')],
        'chat.removed': [{ type: 'chat.removed', seq: 4, payload: { messageId: 'a' } }],
      },
    }
    let live = applyLive(emptyLive(), snapshot)
    expect(live.twitchOn).toBe(true)
    expect(live.obsOn).toBe(false)
    // The removal (seq 4) took the message before it, not the one after.
    expect(live.chat.map((m) => m.id)).toEqual(['b'])

    live = applyLive(live, { type: 'obs.status', seq: 11, payload: { state: 'connected' } })
    expect(live.obsOn).toBe(true)
    // Already in the snapshot: ignored.
    expect(applyLive(live, { type: 'obs.status', seq: 9, payload: { state: 'error' } })).toBe(live)
    live = applyLive(live, { type: 'chat.removed', seq: 12, payload: { userId: 'u2', broadcasterId: 'b' } })
    expect(live.chat).toEqual([])
  })

  it('keeps the latest chat messages only', () => {
    let live = emptyLive()
    for (let i = 1; i <= CHAT_KEPT + 5; i++) live = applyLive(live, chat(`m${i}`, i))
    expect(live.chat).toHaveLength(CHAT_KEPT)
    expect(live.chat[0].id).toBe('m6')
  })

  it('keeps the latest queue status of each overlay', () => {
    const queue = (seq: number, stage: string, waiting: number) => ({ type: 'presentation.queue', seq, payload: { stage, current: null, waiting: new Array(waiting).fill({}), gapMs: 0 } })
    let live = applyLive(emptyLive(), { type: 'snapshot', seq: 3, payload: { 'presentation.queue': [queue(1, 'alerts', 2), queue(2, 'sound', 1)] } })
    live = applyLive(live, queue(4, 'alerts', 0))
    expect(live.queues?.map((q) => [q.stage, q.waiting.length]).sort()).toEqual([
      ['alerts', 0],
      ['sound', 1],
    ])
  })

  it('says what plays, for how long, and when a break ends', () => {
    expect(playingText({ kind: 'alert', alert: 'follow', viewer: 'Kai' } as never)).toBe('Kai 的通知')
    expect(playingText({ kind: 'alert', alert: 'gift', viewer: null } as never)).toBe('一則通知')
    expect(playingText({ kind: 'card', viewer: 'Kai', slots: 10, stamps: 3 } as never)).toBe('Kai 的集點卡')
    expect(playingText({ kind: 'sound', viewer: 'Kai', sound: 'Bell' } as never)).toBe('Kai 的音效')
    expect(playingText({ kind: 'media', viewer: 'Kai', media: 'Clip' } as never)).toBe('Kai 的影片')
    expect(durationText(59_000)).toBe('0:59')
    expect(durationText(5_025_000)).toBe('1:23:45')
    for (const [ms, text] of [[0, '0:00'], [59_900, '0:59'], [3_600_000, '1:00:00'], [-5_000, '0:00'], [NaN, '0:00'], [Infinity, '0:00']] as const) {
      expect(durationText(ms), `${ms}`).toBe(text)
    }
    const now = new Date(2026, 10, 30, 21, 0, 0)
    expect(new Date(nextAt('22:30', now)!).getHours()).toBe(22)
    expect(new Date(nextAt('20:00', now)!).getDate()).toBe(1)
    expect(nextAt('later', now)).toBeUndefined()
  })

  it('words errors as the admin window does, and names an unknown one', () => {
    expect(t('queue.waiting', { n: 2 })).toBe('排隊 2 個')
    expect(errorText('console.devices_full')).toBe(`已經有 ${limits.console.maxDevices} 台裝置，請先撤銷一台。`)
    expect(errorText('nobody.knows')).toBe('沒有成功：nobody.knows')
  })
})
