import { type ShallowRef, computed, reactive, readonly, shallowRef, watch } from 'vue'
import type { Schemas } from './api'
import type { LiveState } from './liveState'

/** The Twitch status, kept on the latest `twitch.status` by the app (and the setup page); undefined until the first one. */
const overview = shallowRef<Schemas['Overview']>()
export const twitchOverview = computed(() => overview.value)
/** Sets the Twitch status; `followTwitch` does it in the app, tests call it directly. */
export const setTwitchOverview = (next: Schemas['Overview'] | undefined) => {
  overview.value = next
}

/** Keeps `twitchOverview` on the latest `twitch.status` `live` brings (the snapshot after every reconnect too). */
export function followTwitch(live: ShallowRef<LiveState>) {
  watch(
    () => live.value.twitch,
    (latest) => {
      if (latest) setTwitchOverview(latest)
    },
    { immediate: true },
  )
}

/**
 * Whether Twitch or OBS is down right now, set by the app from its lights. Unknown (still loading) is not down,
 * and losing the Host's own connection is not a service going down.
 */
const down = reactive({ twitch: false, obs: false })
export const servicesDown = readonly(down)
/** Only appEvents.ts derives this (tests set it directly). */
export const setServicesDown = (next: { twitch: boolean; obs: boolean }) => Object.assign(down, next)
/**
 * Whether OBS is connected, from the live `obs.status`: undefined while unknown (still loading, the Host's own
 * connection lost) or when OBS is not used. Every place that says whether OBS is connected follows this, so they
 * never disagree; only appEvents.ts sets it (tests set it directly).
 */
const obsUp = shallowRef<boolean>()
export const obsConnected = computed(() => obsUp.value)
export const setObsConnected = (next: boolean | undefined) => {
  obsUp.value = next
}
/** Signed in, but no notification comes (chat, alerts, redemptions). Twitch itself answers, so it is not down: titles and
 *  viewers still work. */
export const NO_EVENTS = 'home.status.twitch.noEvents'
export const isDown = (l: Light) =>
  (l.state === 'error' || l.state === 'reconnecting') && l.key !== 'home.status.failed' && l.key !== NO_EVENTS

/** A status light in the status bar. `key` is the i18n key of its state text. */
export interface Light {
  state: 'connected' | 'reconnecting' | 'error' | 'loading'
  key: string
}

/** The Twitch light, from `GET /api/admin/twitch` (`failed`: the last request failed). */
export function twitchLight(overview: Schemas['Overview'] | undefined, failed: boolean): Light {
  if (failed) return { state: 'error', key: 'home.status.failed' }
  if (!overview) return { state: 'loading', key: 'app.loading' }
  if (!overview.client_id) return { state: 'error', key: 'home.status.twitch.setup' }
  switch (overview.status.state) {
    case 'signed_in':
      return overview.eventsub_connected
        ? { state: 'connected', key: 'home.status.connected' }
        : { state: 'reconnecting', key: NO_EVENTS }
    case 'pending':
      return { state: 'reconnecting', key: 'home.status.twitch.pending' }
    case 'failed':
      return overview.status.code === 'twitch.scopes_missing'
        ? { state: 'error', key: 'home.status.twitch.relogin' }
        : { state: 'error', key: 'home.status.twitch.failed' }
    case 'signed_out':
      return { state: 'error', key: 'home.status.twitch.signedOut' }
  }
}

/** The OBS light, from the `obs.status` event kept in the live snapshot. */
export function obsLight(live: LiveState): Light {
  if (live.status === 'failed') return { state: 'error', key: 'home.status.failed' }
  if (!live.obs) return { state: 'loading', key: 'app.loading' }
  return {
    connected: { state: 'connected', key: 'home.status.connected' },
    reconnecting: { state: 'reconnecting', key: 'home.status.obs.reconnecting' },
    error: { state: 'error', key: 'home.status.obs.error' },
  }[live.obs.state] as Light
}
