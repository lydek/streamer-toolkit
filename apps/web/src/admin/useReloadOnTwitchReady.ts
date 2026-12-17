import { type Ref, computed, onScopeDispose, shallowRef, watch } from 'vue'
import { errorMessage } from '../i18n'
import { ApiError } from './api'
import { servicesDown, twitchOverview } from './status'

/**
 * Reads now, and again each time Twitch becomes signed in or comes back up (the sign-in stays while the network
 * is down), so a page opened while Twitch was down recovers by itself. `failed` is why the latest read failed, or ''
 * once one works. Call `invalidate` when the page writes the value itself (a save, a live event), so a read sent
 * before it cannot bring back the old value. Call it in `setup`.
 */
export function useReloadOnTwitchReady<T>(
  read: () => Promise<T>,
  apply: (value: T) => unknown,
): { failed: Readonly<Ref<string>>; invalidate: () => void; reload: () => Promise<void> } {
  const failure = shallowRef<{ error: unknown }>()
  // Answers can come back out of order; only the latest read counts, and none sent before a write.
  let seq = 0
  async function load() {
    const mine = ++seq
    try {
      const value = await read()
      if (mine !== seq) return
      failure.value = undefined
      await apply(value)
    } catch (error) {
      if (mine === seq) failure.value = { error }
    }
  }
  // Signing in, or, still signed in while the network was down, EventSub coming back: Twitch answers again.
  watch(
    () => [twitchOverview.value?.status.state, twitchOverview.value?.eventsub_connected] as const,
    ([state, up], [wasState, wasUp]) => {
      if (state === 'signed_in' && (wasState !== 'signed_in' || (up && wasUp === false))) void load()
    },
  )
  watch(
    () => servicesDown.twitch,
    (down, was) => {
      if (was && !down) void load()
    },
  )
  // Gone with the page: an answer still on its way is never applied.
  onScopeDispose(() => seq++)
  void load()
  const failed = computed(() => {
    if (!failure.value) return ''
    const e = failure.value.error
    return e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  })
  function invalidate() {
    seq++
    // The page holds a value newer than any read: an earlier read's failure no longer says anything.
    failure.value = undefined
  }
  return { failed, invalidate, reload: load }
}
