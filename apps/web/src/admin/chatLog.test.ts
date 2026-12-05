// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest'
import { effectScope } from 'vue'
import type { ChatEvent, Incoming } from '../overlay/chat/chat'
import {
  EMPTY_LOG,
  CONFIRM_MS,
  LOG_LIMIT,
  PENDING_LIMIT,
  type Rgb,
  applyChat,
  backgroundOf,
  contrast,
  nameColor,
  parseCssColor,
  parseHex,
  pause,
  readable,
  receive,
  resume,
  useChatHistory,
  withHistory,
} from './chatLog'

const { get } = vi.hoisted(() => ({ get: vi.fn() }))
vi.mock('./api', () => ({ api: (p: Promise<unknown>) => p, client: { GET: get } }))

// The drawer background (theme surface.900) and the page background (surface.950).
const DRAWER: Rgb = [0x15, 0x17, 0x25]
const PAGE: Rgb = [0x07, 0x08, 0x15]
const WHITE: Rgb = [255, 255, 255]

function hue(rgb: Rgb) {
  const [r, g, b] = rgb.map((c) => c / 255)
  const max = Math.max(r, g, b)
  const d = max - Math.min(r, g, b)
  const h = max === r ? ((g - b) / d) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4
  return (h * 60 + 360) % 360
}

describe('name colors', () => {
  it('computes WCAG contrast', () => {
    expect(contrast(WHITE, [0, 0, 0])).toBeCloseTo(21)
    expect(contrast([0x76, 0x76, 0x76], WHITE)).toBeCloseTo(4.54, 2)
  })

  it('makes #0000FF readable on the drawer and keeps it blue', () => {
    const fixed = parseHex(nameColor('#0000FF', '1', DRAWER))!
    expect(contrast(fixed, DRAWER)).toBeGreaterThanOrEqual(4.5)
    expect(contrast(parseHex('#0000FF')!, DRAWER)).toBeLessThan(4.5)
    // OKLCH hue 264° lands near 230-250° in HSL for lighter blues; it must stay blue, not drift to purple or cyan.
    expect(hue(fixed)).toBeGreaterThan(215)
    expect(hue(fixed)).toBeLessThan(255)
  })

  it('leaves colors that already pass unchanged', () => {
    expect(nameColor('#FF7F50', '1', DRAWER)).toBe('#ff7f50')
  })

  it('darkens on a light background', () => {
    const fixed = parseHex(nameColor('#FFFF00', '1', WHITE))!
    expect(contrast(fixed, WHITE)).toBeGreaterThanOrEqual(4.5)
    expect(fixed[2]).toBeLessThan(fixed[0])
  })

  it('gives viewers without a color a fixed color that passes', () => {
    for (const id of ['1', '42', '987654', 'abc', '']) {
      const color = nameColor(null, id, DRAWER)
      expect(color).toBe(nameColor(null, id, DRAWER))
      expect(contrast(parseHex(color)!, DRAWER)).toBeGreaterThanOrEqual(4.5)
      expect(contrast(parseHex(nameColor(null, id, WHITE))!, WHITE)).toBeGreaterThanOrEqual(4.5)
    }
    expect(nameColor(null, '1', DRAWER)).not.toBe(nameColor(null, '2', DRAWER))
  })

  it('reaches 4.5:1 for every hue and lightness on dark and mid backgrounds', () => {
    for (const bg of [DRAWER, PAGE, [0x76, 0x76, 0x76] as Rgb]) {
      for (let n = 0; n < 0x1000000; n += 0x0f0f0f + 0x10101) {
        const c: Rgb = [(n >> 16) & 255, (n >> 8) & 255, n & 255]
        expect(contrast(readable(c, bg), bg)).toBeGreaterThanOrEqual(4.5)
      }
    }
  })

  it('reads the painted background', () => {
    expect(parseCssColor('rgb(21, 23, 37)')).toEqual([21, 23, 37])
    expect(parseCssColor('rgba(0, 0, 0, 0)')).toBeNull()
    expect(parseCssColor('rgb(1 2 3 / 50%)')).toEqual([1, 2, 3])
    const outer = document.createElement('div')
    outer.style.backgroundColor = 'rgb(21, 23, 37)'
    const inner = document.createElement('div')
    outer.append(inner)
    document.body.append(outer)
    expect(backgroundOf(inner, WHITE)).toEqual([21, 23, 37])
    expect(backgroundOf(null, WHITE)).toEqual(WHITE)
    outer.remove()
  })
})

const chat = (n: number): ChatEvent => ({
  id: `c${n}`,
  type: 'chat.message',
  version: 1,
  seq: n,
  occurredAt: '2026-11-15T10:00:00.000Z',
  source: 'twitch',
  payload: { userId: '7', userLogin: 'v', userName: 'V', color: null, text: `m${n}`, fragments: [], badges: [], highlighted: false },
})
const snapshot = (...ns: number[]): Extract<Incoming, { type: 'snapshot' }> => ({
  type: 'snapshot',
  version: 1,
  seq: 0,
  payload: { 'chat.removed': [], 'chat.message': ns.map(chat), 'obs.status': [], 'obs.state': [], 'presentation.queue': [], 'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [], 'chat.text_size': [] },
})
const ids = (log: { messages: ChatEvent[] }) => log.messages.map((m) => m.seq)

describe('chat log', () => {
  it('merges a reconnect snapshot by id without duplicates', () => {
    let log = applyChat(EMPTY_LOG, snapshot(1, 2))
    log = applyChat(log, chat(3))
    // Reconnect: the new snapshot overlaps what is shown and adds what was missed while disconnected.
    log = applyChat(log, snapshot(2, 3, 4, 5))
    expect(ids(log)).toEqual([1, 2, 3, 4, 5])
    expect(applyChat(log, snapshot(4, 5))).toBe(log)
  })

  it('counts new messages while paused and keeps the paused state across a reconnect', () => {
    let log = pause(applyChat(EMPTY_LOG, snapshot(1)))
    log = applyChat(log, chat(2))
    log = applyChat(log, snapshot(1, 2, 3, 4))
    expect(log).toMatchObject({ paused: true, unseen: 3 })
    log = resume(log)
    expect(log).toMatchObject({ paused: false, unseen: 0 })
    expect(ids(applyChat(log, chat(5)))).toEqual([1, 2, 3, 4, 5])
    expect(applyChat(log, chat(5)).unseen).toBe(0)
  })

  it('trims the top only while following', () => {
    const many = Array.from({ length: LOG_LIMIT + 10 }, (_, i) => chat(i))
    expect(receive(EMPTY_LOG, many).messages).toHaveLength(LOG_LIMIT)
    const paused = receive(pause(EMPTY_LOG), many)
    expect(paused.messages).toHaveLength(LOG_LIMIT + 10)
    expect(resume(paused).messages).toHaveLength(LOG_LIMIT)
  })

  it('ignores other events', () => {
    const log = applyChat(EMPTY_LOG, snapshot(1))
    expect(applyChat(log, { type: 'template.changed', id: 't', version: 1, seq: 9, occurredAt: '', source: 'system', payload: { overlay: 'chat' } })).toBe(log)
  })
})

describe('stored chat and removals', () => {
  const stored = (n: number, deleted = false) => ({
    id: `c${n}`,
    sentAt: `2026-11-15T09:0${n}:00.000Z`,
    deleted,
    payload: { ...chat(n).payload, text: deleted ? '' : `m${n}` },
  })
  const at = (n: number, minute: number): ChatEvent => ({ ...chat(n), occurredAt: `2026-11-15T09:0${minute}:00.000Z` })

  it('puts stored chat ahead of the live log, in time order, without repeats', () => {
    let log = applyChat(EMPTY_LOG, { ...snapshot(), payload: { ...(snapshot() as { payload: object }).payload, 'chat.message': [at(3, 3), at(4, 4)] } } as Incoming)
    log = withHistory(log, [stored(1, true), stored(2), stored(3)])
    expect(log.messages.map((m) => m.id)).toEqual(['c1', 'c2', 'c3', 'c4'])
    expect(log.messages[0].deleted).toBe(true)
    expect(withHistory(log, [stored(2)])).toBe(log)
  })

  it('keeps persisted deletions and first-chat updates when merging an existing ID', () => {
    const live = receive(EMPTY_LOG, [at(1, 1)])
    expect(withHistory(live, [stored(1, true)]).messages[0].payload.text).toBe('')
    const first = { ...at(1, 1), payload: { ...at(1, 1).payload, firstChat: true } }
    expect(applyChat(live, { ...snapshot(), payload: { ...snapshot().payload, 'chat.message': [first] } }).messages[0].payload.firstChat).toBe(true)
  })

  it('a removal keeps the message in place with its text gone', () => {
    const log = receive(EMPTY_LOG, [chat(1), { ...chat(2), payload: { ...chat(2).payload, userId: '8' } }])
    const removed = applyChat(log, { id: 'r', type: 'chat.removed', version: 1, seq: 9, occurredAt: '', source: 'twitch', payload: { userId: '7' } })
    expect(removed.messages.map((m) => [m.id, m.deleted ?? false, m.payload.text])).toEqual([
      ['c1', true, ''],
      ['c2', false, 'm2'],
    ])
  })
})

describe('first chats', () => {
  it('chat.first marks a message already in the log', () => {
    const log = receive(EMPTY_LOG, [chat(1), chat(2)])
    const marked = applyChat(log, { id: 'f', type: 'chat.first', version: 1, seq: 9, occurredAt: '', source: 'twitch', payload: { messageId: 'c2' } })
    expect(marked.messages.map((m) => m.payload.firstChat ?? false)).toEqual([false, true])
  })
})

describe('回訪 tags', () => {
  it('bot.returning tags a message already in the log with the days away', () => {
    const log = receive(EMPTY_LOG, [chat(1), chat(2)])
    const tagged = applyChat(log, { id: 'r', type: 'bot.returning', version: 1, seq: 9, occurredAt: '', source: 'twitch', payload: { messageId: 'c1', days: 12 } })
    expect(tagged.messages.map((m) => m.returningDays)).toEqual([12, undefined])
  })
})

describe('history read', () => {
  it('accept reports only a live chat line that was added, not a snapshot, a repeat or the history read', async () => {
    get.mockResolvedValue([{ id: 'h1', sentAt: '2026-11-15T09:00:00.000Z', deleted: false, payload: chat(1).payload }])
    const scope = effectScope()
    const history = scope.run(() => useChatHistory())!
    await vi.waitFor(() => expect(history.log.value.messages.map((m) => m.id)).toEqual(['h1']))
    expect(history.accept(snapshot(2))).toBe(false)
    expect(history.accept(chat(3))).toBe(true)
    expect(history.accept(chat(3))).toBe(false)
    // A reconnect snapshot reads the history again; neither counts.
    expect(history.accept(snapshot(4))).toBe(false)
    expect(history.accept({ id: 'r', type: 'chat.removed', version: 1, seq: 9, occurredAt: '', source: 'twitch', payload: { messageId: 'c3' } })).toBe(false)
    scope.stop()
    get.mockReset()
  })


  it('waits for at most PENDING_LIMIT updates while the read keeps failing, then reads again without losing removals', async () => {
    vi.useFakeTimers()
    get.mockRejectedValue(new Error('offline'))
    const scope = effectScope()
    const history = scope.run(() => useChatHistory())!
    await vi.advanceTimersByTimeAsync(0)
    history.accept(snapshot())
    const removal = (n: number): Incoming => ({
      id: `r${n}`, type: 'chat.removed', version: 1, seq: n, occurredAt: '2026-11-15T10:00:00.000Z', source: 'twitch', payload: { messageId: `h${n}` },
    })
    for (let n = 1; n <= PENDING_LIMIT; n++) history.accept(removal(n))
    expect(get).toHaveBeenCalledTimes(1)
    // One more starts the read over instead of growing the list.
    history.accept(removal(PENDING_LIMIT + 1))
    expect(get).toHaveBeenCalledTimes(2)

    // The read works now, but the Host is behind: neither the oldest removal (dropped from the list) nor the newest
    // (kept) is stored yet.
    const stored = (n: number, deleted: boolean) => ({ id: `h${n}`, sentAt: '2026-11-15T09:00:00.000Z', deleted, payload: { ...chat(n).payload, text: deleted ? '' : 'x' } })
    const shown = () => history.log.value.messages.map((m) => [m.id, !!m.deleted])
    get.mockResolvedValue([stored(1, false), stored(PENDING_LIMIT + 1, false)])
    await vi.advanceTimersByTimeAsync(1000)
    expect(get).toHaveBeenCalledTimes(3)
    expect(shown()).toEqual([['h1', false], [`h${PENDING_LIMIT + 1}`, true]])
    // A second read once the Host has caught up marks the dropped one too.
    get.mockResolvedValue([stored(1, true), stored(PENDING_LIMIT + 1, true)])
    await vi.advanceTimersByTimeAsync(CONFIRM_MS)
    expect(get).toHaveBeenCalledTimes(4)
    expect(shown()).toEqual([['h1', true], [`h${PENDING_LIMIT + 1}`, true]])
    scope.stop()
    vi.useRealTimers()
  })
})
