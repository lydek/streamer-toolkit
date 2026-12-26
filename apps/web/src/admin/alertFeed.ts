import { computed, ref, shallowRef } from 'vue'
import { i18n } from '../i18n'
import { alertTitle } from '../overlay/alerts/alerts'
import type { Incoming } from '../overlay/chat/chat'
import { type Schemas, api, client } from './api'
import { type LogEvent, fromAlert, fromRedemption } from './chatLogView'

/** An alert (follow, sub, cheer, raid…) or a redemption as the chat panel lists it; the log page's 即時 draws the event. */
export interface FeedAlert extends LogEvent {
  title: string
  simulated: boolean
}

const LIMIT = 100
/** Without a live stream, the stored events of the last hour come back. */
const HOUR_MS = 3_600_000

/**
 * Every alert and redemption that arrived since the admin window opened, whether or not an overlay in OBS plays it, plus
 * this stream's stored ones from before (a restart or reload). The app bar feeds it (it stays mounted), so the chat panel
 * keeps the list while it is closed or reopened.
 */
const feed = shallowRef<FeedAlert[]>([])
export const alertFeed = computed(() => feed.value)
/** The stored events could not be read; the next live-state update (`stream.status`, or a reconnect's snapshot) tries again. */
const historyFailed = ref(false)
export const alertHistoryFailed = computed(() => historyFailed.value)
let seeded = false
let seeding = false
/** How far back redemptions are read: the admin window's opening, or as far as `seed` went. */
let since = new Date().toISOString()

const byTime = (a: FeedAlert, b: FeedAlert) => Date.parse(a.at) - Date.parse(b.at)

/**
 * Adds `events` to the list, in time order, each ID once, keeping the latest `LIMIT` alerts and as many redemptions:
 * counted apart, so a run of redemptions pushes out no follow or sub.
 */
function add(events: FeedAlert[]) {
  const known = new Set(feed.value.map((a) => a.id))
  const fresh = events.filter((a) => !known.has(a.id))
  if (!fresh.length) return
  const all = [...feed.value, ...fresh].sort(byTime)
  const latest = (redemptions: boolean) => all.filter((a) => (a.kind === 'redemption') === redemptions).slice(-LIMIT)
  feed.value = [...latest(false), ...latest(true)].sort(byTime)
}

const fromLog = (e: LogEvent): FeedAlert => ({
  ...e,
  title: e.kind === 'redemption' ? i18n.global.t('chatLog.event.redemption', { name: e.userName, reward: e.reward }) : alertTitle({ ...e, kind: e.kind }),
  simulated: false,
})

// Reads can answer out of order, and each one has every redemption up to when it was asked: the history is whole once the
// stored events are in and no read asked after the last good one failed.
let reads = 0
let good = 0
let failed = 0
let seedFailed = false
const settle = () => (historyFailed.value = seedFailed || failed > good)

/** Adds the redemptions since `since`: `redemption.changed` says only that a record changed, and none come while disconnected. */
async function addRedemptions() {
  const read = ++reads
  try {
    const { items } = await api(client.GET('/api/admin/redemptions', { params: { query: { from: since, limit: LIMIT } } }))
    add(items.map((r) => fromLog(fromRedemption(r))))
    good = Math.max(good, read)
  } catch {
    failed = Math.max(failed, read)
  }
  settle()
}

/** Reads the stored events since `from` into the list, once. */
async function seed(from: string) {
  seeding = true
  since = from
  const read = ++reads
  try {
    const log = await api(client.GET('/api/admin/chat/log', { params: { query: { from, to: new Date().toISOString() } } }))
    add(log.events.map(fromLog))
    seeded = true
    seedFailed = false
    good = Math.max(good, read)
  } catch {
    seedFailed = true
  }
  seeding = false
  settle()
}

/**
 * Brings the stored events back once the live state is confirmed: this stream's while live, the last hour's while
 * offline. While it is still unknown (Twitch not asked yet, or signed out) nothing is read: an old session not yet
 * marked ended must not pass for a live one.
 */
function streamKnown(s: Schemas['StreamStatusPayload']) {
  if (seeded || seeding || s.state === 'unknown') return
  const from = s.state === 'live' && s.startedAt ? s.startedAt : new Date(Date.now() - HOUR_MS).toISOString()
  void seed(from)
}

export function acceptAlert(msg: Incoming) {
  if (msg.type === 'snapshot') {
    const stream = msg.payload['stream.status'].at(-1)?.payload
    // Reconnected while the stored events still come: they were asked for before the connection was lost.
    if (seeded || seeding) void addRedemptions()
    else if (stream) streamKnown(stream)
    return
  }
  if (msg.type === 'stream.status') {
    if (seeded && historyFailed.value) void addRedemptions()
    return streamKnown(msg.payload)
  }
  if (msg.type === 'redemption.changed') return void addRedemptions()
  if (msg.type !== 'alert.received') return
  add([{ ...fromAlert(msg), title: alertTitle(msg.payload), simulated: msg.source === 'simulation' }])
}
