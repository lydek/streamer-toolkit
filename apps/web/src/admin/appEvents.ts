import { type InjectionKey, computed, inject, onScopeDispose, provide, watchEffect } from 'vue'
import { acceptAlert } from './alertFeed'
import { acceptOutbox } from './checkinOutbox'
import { useModules } from './features'
import { followTwitch, isDown, obsLight, setObsConnected, setServicesDown, twitchLight, twitchOverview } from './status'
import { useLiveEvents } from './liveState'
import { followConnection, stopWait } from './raidAfterCredits'
import { usePendingCounts } from './pendingCounts'
import { useServices } from './services'
import { WS_RETRY_MS } from '../overlay/socket'

function create() {
  const { hidden } = useModules()
  const pending = usePendingCounts(hidden)
  // Every live message the whole app reacts to, whichever page or bar is on screen.
  const live = useLiveEvents(WS_RETRY_MS, (msg) => {
    pending.onMessage(msg)
    acceptAlert(msg)
    acceptOutbox(msg)
    // The emergency stop, from this window or the remote console.
    if (msg.type === 'presentation.stopped') stopWait()
  })
  // A stop is heard only while connected, and none is replayed: no raid waits through a gap.
  watchEffect(() => followConnection(live.value.status === 'open'))
  // The Twitch status follows `twitch.status`; losing the Host's own connection shows as failed.
  followTwitch(live)
  const twitch = computed(() => twitchLight(twitchOverview.value, live.value.status === 'failed'))
  const obs = computed(() => obsLight(live.value))
  const services = useServices()
  const unused = computed(() => services.unused)
  // Pages and the feature list warn from these (servicesDown, status.ts).
  watchEffect(() => {
    setServicesDown({
      twitch: !unused.value.includes('twitch') && isDown(twitch.value),
      obs: !unused.value.includes('obs') && isDown(obs.value),
    })
    const o = obs.value
    setObsConnected(unused.value.includes('obs') ? undefined : o.state === 'connected' ? true : isDown(o) ? false : undefined)
  })
  // Without the app's live state, nobody knows.
  onScopeDispose(() => setObsConnected(undefined))
  return { live, pending, twitch, obs, unused }
}

type AppEvents = ReturnType<typeof create>
const KEY: InjectionKey<AppEvents> = Symbol('appEvents')

/** Starts the app-wide live event handling; call once, from the root component. The app bar reads it by `useAppEventsState`. */
export function useAppEvents() {
  const events = create()
  provide(KEY, events)
  return events
}

/** What `useAppEvents` (started by an ancestor) keeps: the live state, the tabs' waiting counts and the status lights. */
export function useAppEventsState() {
  const events = inject(KEY)
  if (!events) throw new Error('useAppEvents() must be called by an ancestor first')
  return events
}
