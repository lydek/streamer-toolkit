import { shallowRef } from 'vue'
import { WS_RETRY_MS } from '../overlay/socket'
import { type Schemas, api, client } from './api'
import { useLiveEvents } from './liveState'
import { useReloadOnTwitchReady } from './useReloadOnTwitchReady'

/**
 * The newest poll and prediction: read from Twitch (the Host keeps them in memory only, so one started before the Host
 * was is known once Twitch is asked), then followed live. `set` is for what an action answers. Call it in `setup`.
 */
export function useContest() {
  const contest = shallowRef<Schemas['ContestPayload']>()
  const { failed, invalidate, reload } = useReloadOnTwitchReady(
    () => api(client.GET('/api/admin/polls')),
    (c) => (contest.value = c),
  )
  /** What a live event or an action says is newer than any read still on its way. */
  function set(c: Schemas['ContestPayload']) {
    invalidate()
    contest.value = c
  }
  let first = true
  useLiveEvents(WS_RETRY_MS, (msg) => {
    if (msg.type === 'twitch.contest') set(msg.payload)
    if (msg.type !== 'snapshot') return
    const kept = msg.payload['twitch.contest'].at(-1)?.payload
    // The first snapshot is only what the Host had kept. The read just sent asks Twitch, and has to say why when it
    // cannot; a snapshot after a reconnect is newer than what is shown.
    if (kept && first) contest.value = kept
    else if (kept) set(kept)
    first = false
  })
  return { contest, failed, set, reload }
}
