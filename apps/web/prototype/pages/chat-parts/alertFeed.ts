import { computed, ref, shallowRef } from 'vue'
import { i18n } from '../../../src/i18n'
import { alertTitle } from '../../../src/overlay/alerts/alerts'
import type { Incoming } from '../../../src/overlay/chat/chat'
import { type Schemas, api, client } from '../../../src/admin/api'

/** An alert (follow, sub, cheer, raid…) as the chat panel lists it. */
export interface FeedAlert {
  id: string
  title: string
  occurredAt: string
  simulated: boolean
  /** The event's kind, for the row's icon and colour. */
  kind?: string
}

const LIMIT = 100
/** Without a live stream, the stored alerts of the last hour come back. */
const HOUR_MS = 3_600_000

/**
 * Every alert that arrived since the admin window opened, whether or not an overlay in OBS plays it, plus this
 * stream's stored ones from before (a restart or reload). The app bar feeds it (it stays mounted), so the chat panel
 * keeps the list while it is closed or reopened.
 */
const feed = shallowRef<FeedAlert[]>([])
export const alertFeed = computed(() => feed.value)
/** The stored alerts could not be read; the next live-state update (`stream.status`, or a reconnect's snapshot) tries again. */
const historyFailed = ref(false)
export const alertHistoryFailed = computed(() => historyFailed.value)
let seeded = false
let seeding = false

const byTime = (a: FeedAlert, b: FeedAlert) => Date.parse(a.occurredAt) - Date.parse(b.occurredAt)

/** Adds `alerts` to the list, in time order, each ID once, keeping the latest `LIMIT`. */
function add(alerts: FeedAlert[]) {
  const known = new Set(feed.value.map((a) => a.id))
  const fresh = alerts.filter((a) => !known.has(a.id))
  if (fresh.length) feed.value = [...feed.value, ...fresh].sort(byTime).slice(-LIMIT)
}

/** Reads the stored alerts since `from` into the list, once. */
async function seed(from: string) {
  seeding = true
  try {
    const log = await api(client.GET('/api/admin/chat/log', { params: { query: { from, to: new Date().toISOString() } } }))
    // The old prototype lists redemptions among the panel's events too, in the log page's words. An event without an ID
    // cannot be told from one heard live.
    add(
      log.events.flatMap((e) =>
        !e.id
          ? []
          : [{ id: e.id, kind: e.kind, title: i18n.global.t(`chatLog.event.${e.kind}`, { name: e.userName, months: e.months, bits: e.bits, viewers: e.viewers, reward: e.reward }), occurredAt: e.at, simulated: false }],
      ),
    )
    seeded = true
    historyFailed.value = false
  } catch {
    historyFailed.value = true
  } finally {
    seeding = false
  }
}

/**
 * Brings the stored alerts back once the live state is confirmed: this stream's while live, the last hour's while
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
    if (stream) streamKnown(stream)
    return
  }
  if (msg.type === 'stream.status') return streamKnown(msg.payload)
  if (msg.type !== 'alert.received') return
  add([{ id: msg.id, title: alertTitle(msg.payload), occurredAt: msg.occurredAt, simulated: msg.source === 'simulation' }])
}
