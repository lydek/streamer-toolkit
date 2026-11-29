import { shallowRef } from 'vue'
import { alertTitle } from '../overlay/alerts/alerts'
import type { Incoming } from '../overlay/chat/chat'

/** An alert (follow, sub, cheer, raid…) as the chat panel lists it. */
export interface FeedAlert {
  id: string
  title: string
  occurredAt: string
  simulated: boolean
}

const LIMIT = 100

/**
 * Every alert that arrived since the admin window opened, whether or not an overlay in OBS plays it. The app bar
 * feeds it (it stays mounted), so the chat panel keeps the list while it is closed or reopened.
 */
export const alertFeed = shallowRef<FeedAlert[]>([])

export function acceptAlert(msg: Incoming) {
  if (msg.type !== 'alert.received' || alertFeed.value.some((a) => a.id === msg.id)) return
  const alert = { id: msg.id, title: alertTitle(msg.payload), occurredAt: msg.occurredAt, simulated: msg.source === 'simulation' }
  alertFeed.value = [...alertFeed.value, alert].slice(-LIMIT)
}
