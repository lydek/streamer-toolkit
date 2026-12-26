import { shallowRef } from 'vue'
import type { Incoming } from '../overlay/chat/chat'
import type { Schemas } from './api'
import { applyChat, EMPTY_LOG, fromStored, type ChatUpdate, type LoggedChat } from './chatLog'

/** What the chat log page filters by; message filters show messages only, event filters events only. */
export const LOG_FILTERS = ['all', 'mentions', 'commands', 'mods', 'subscribers', 'first', 'highlights', 'redemptions', 'alerts'] as const
export type LogFilter = (typeof LOG_FILTERS)[number]

/** The chat panel's filters, in the prototype's order: 事件 lists events, the rest are the chat log page's message
 *  filters (`messageMatches`), so both show the same messages. */
export const DOCK_FILTERS = ['all', 'mentions', 'events', 'mods', 'first', 'commands'] as const

/** The prototype's icon before each filter's name, shared with the chat panel (its 事件 included); none for the rest. */
export const FILTER_ICONS: Partial<Record<LogFilter | 'events', string>> = {
  mentions: 'pi pi-at',
  first: 'pi pi-sparkles',
  mods: 'pi pi-shield',
  subscribers: 'pi pi-star',
  highlights: 'pi pi-bolt',
  redemptions: 'pi pi-gift',
  alerts: 'pi pi-heart',
  events: 'pi pi-heart',
}

export type LogEvent = Schemas['LogEvent']

const SUBSCRIPTION = { icon: 'pi pi-star-fill', color: 'var(--p-primary-color)' }

/** The prototype's icon and tint for each kind of event line. */
export const EVENT_LOOKS: Record<LogEvent['kind'], { icon: string; color: string }> = {
  subscribe: SUBSCRIPTION,
  resubscribe: SUBSCRIPTION,
  gift: SUBSCRIPTION,
  cheer: { icon: 'pi pi-bolt', color: 'var(--p-yellow-400)' },
  raid: { icon: 'pi pi-users', color: 'var(--p-blue-400)' },
  redemption: { icon: 'pi pi-gift', color: 'var(--p-red-400)' },
  follow: { icon: 'pi pi-heart', color: 'var(--p-red-400)' },
}

/** One line of the chat log, placed by its time. */
export type Entry = { kind: 'message'; at: string; message: LoggedChat } | { kind: 'event'; at: string; event: LogEvent }

/** Messages and events in time order. */
export function merge(messages: LoggedChat[], events: LogEvent[]): Entry[] {
  const entries: Entry[] = [
    ...messages.map((m): Entry => ({ kind: 'message', at: m.occurredAt, message: m })),
    ...events.map((e): Entry => ({ kind: 'event', at: e.at, event: e })),
  ]
  // Each time parsed once, not in every comparison: a past period holds up to 9000 lines.
  const times = new Map(entries.map((e) => [e, Date.parse(e.at)]))
  return entries.sort((a, b) => times.get(a)! - times.get(b)!)
}

const ALERTS = new Set<LogEvent['kind']>(['follow', 'subscribe', 'resubscribe', 'gift', 'raid'])

/** Finds `@login` in a message, for 提到我; nothing to find while signed out. */
export const mentionOf = (login?: string) => (login ? new RegExp(`@${login}\\b`, 'i') : undefined)

/** Whether message `m` passes `filter`; the chat panel uses the same rules as the chat log page. */
export function messageMatches(m: LoggedChat, filter: LogFilter, mention: RegExp | undefined): boolean {
  const p = m.payload
  switch (filter) {
    case 'all':
      return true
    case 'mentions':
      return !!mention && mention.test(p.text)
    case 'commands':
      return p.text.trimStart().startsWith('!')
    case 'first':
      return !!p.firstChat
    case 'mods':
      return p.badges.some((b) => b === 'broadcaster' || b === 'moderator' || b === 'vip')
    case 'subscribers':
      return p.badges.includes('subscriber')
    case 'highlights':
      return p.highlighted || (p.bits ?? 0) > 0
    default:
      return false
  }
}

function eventMatches(e: LogEvent, filter: LogFilter): boolean {
  switch (filter) {
    case 'all':
      return true
    case 'redemptions':
      return e.kind === 'redemption'
    case 'alerts':
      return ALERTS.has(e.kind)
    case 'highlights':
      return e.kind === 'cheer'
    default:
      return false
  }
}

/**
 * The entries `filter`, the search text and 隱藏機器人 leave; `bots` holds the logins to hide (the Host's list, empty
 * when nothing is hidden), `login` is the broadcaster's, for 提到我.
 */
export function filterEntries(
  entries: Entry[],
  filter: LogFilter,
  query: string,
  bots: ReadonlySet<string>,
  login?: string,
): Entry[] {
  const q = query.trim().toLowerCase()
  const mention = mentionOf(login)
  return entries.filter((e) => {
    if (e.kind === 'message') {
      const p = e.message.payload
      if (bots.has(p.userLogin.toLowerCase())) return false
      if (q && !`${p.userName} ${p.text}`.toLowerCase().includes(q)) return false
      return messageMatches(e.message, filter, mention)
    }
    if (q && !`${e.event.userName ?? ''} ${e.event.reward ?? ''} ${e.event.message ?? ''}`.toLowerCase().includes(q)) return false
    return eventMatches(e.event, filter)
  })
}

/**
 * A key per entry that stays with it as lines come and go: a message's ID, or an event's kind, time and name (events
 * have no ID), counted when several are the same.
 */
export function entryKeys(entries: Entry[]): string[] {
  const seen = new Map<string, number>()
  return entries.map((e) => {
    if (e.kind === 'message') return e.message.id
    const key = `event|${e.event.kind}|${e.at}|${e.event.userName ?? ''}`
    const n = seen.get(key) ?? 0
    seen.set(key, n + 1)
    return n ? `${key}|${n}` : key
  })
}

const two = (n: number) => String(n).padStart(2, '0')
/** `11/16` in local time. */
export const dayText = (at: string) => {
  const d = new Date(at)
  return `${d.getMonth() + 1}/${d.getDate()}`
}
/** `21:30` in local time. */
export const clockText = (at: string) => {
  const d = new Date(at)
  return `${two(d.getHours())}:${two(d.getMinutes())}`
}

/** An alert the live view heard (`alert.received`) as a log event. */
export const fromAlert = (msg: Schemas['AlertReceivedEvent']): LogEvent => ({
  id: msg.id,
  at: msg.occurredAt,
  kind: msg.payload.kind,
  userName: msg.payload.userName,
  months: msg.payload.months,
  count: msg.payload.count,
  bits: msg.payload.bits,
  viewers: msg.payload.viewers,
  message: msg.payload.message,
})

/** A redemption record as a log event. */
export const fromRedemption = (row: Schemas['RedemptionRecord']): LogEvent => ({
  id: row.id,
  at: row.redeemed_at,
  kind: 'redemption',
  userName: row.user_name,
  reward: row.reward_title,
  cost: row.reward_cost,
  message: row.user_input || undefined,
})

type Period = Schemas['ChatPeriod']
type Snapshot = Extract<Incoming, { type: 'snapshot' }>
/** A period's stored chat, its messages as the live log holds them. */
export type PastLog = Omit<Schemas['ChatLogBody'], 'messages'> & { messages: LoggedChat[] }

/** `past` with `updates` (removals, first-chat marks) applied; messages they leave alone stay the same objects. */
export function updatePast(past: PastLog, updates: ChatUpdate[]): PastLog {
  if (!updates.length) return past
  return { ...past, messages: updates.reduce(applyChat, { ...EMPTY_LOG, messages: past.messages }).messages }
}

/** The first-chat marks a snapshot carries, set on the stored messages they name. */
function markFirst(past: PastLog, snapshot: Snapshot | undefined): PastLog {
  const first = new Set(snapshot?.payload['chat.message'].filter((m) => m.payload.firstChat).map((m) => m.id))
  if (!first.size) return past
  return { ...past, messages: past.messages.map((m) => (first.has(m.id) && !m.payload.firstChat ? { ...m, payload: { ...m.payload, firstChat: true } } : m)) }
}

/**
 * A past period's stored chat. `select` shows a period from scratch; a reconnect (`reconnect`) keeps the rows shown
 * and reads the period again in the background, so the list neither empties nor jumps. Removals and first-chat marks
 * heard while a read is pending are applied to what it returns. `onRead` hears each read's error, or none.
 */
export function usePastLog(read: (p: Period) => Promise<Schemas['ChatLogBody']>, onRead: (error?: unknown) => void) {
  const past = shallowRef<PastLog>()
  const loading = shallowRef(false)
  let period: Period | undefined
  let request = 0
  let pending: ChatUpdate[] | undefined
  async function load(p: Period, snapshot: Snapshot | undefined) {
    const version = ++request
    // A read still pending hands its updates on: the Host may not have stored them yet.
    const changes: ChatUpdate[] = [...(pending ?? []), ...(snapshot?.payload['chat.removed'] ?? [])]
    pending = changes
    try {
      const body = await read(p)
      if (version !== request) return
      past.value = updatePast(markFirst({ ...body, messages: body.messages.map(fromStored) }, snapshot), changes)
      onRead()
    } catch (e) {
      if (version === request) onRead(e)
    } finally {
      if (version === request) {
        loading.value = false
        pending = undefined
      }
    }
  }
  /** Shows period `p` (none: the live view) from scratch, with the marks of the latest `snapshot`. */
  function select(p: Period | undefined, snapshot: Snapshot | undefined) {
    period = p
    past.value = undefined
    loading.value = !!p
    pending = undefined
    if (p) return void load(p, snapshot)
    ++request
    pending = undefined
  }
  /** A reconnect: the rows stay, take the snapshot's removals now, and are swapped for a fresh read when it arrives. */
  function reconnect(snapshot: Snapshot) {
    if (!period) return
    if (past.value) past.value = updatePast(markFirst(past.value, snapshot), snapshot.payload['chat.removed'] ?? [])
    else loading.value = true
    void load(period, snapshot)
  }
  /** A removal or first-chat mark heard live. */
  function update(msg: ChatUpdate) {
    pending?.push(msg)
    if (past.value) past.value = updatePast(past.value, [msg])
  }
  return { past, loading, select, reconnect, update }
}
