import { type Ref, computed, readonly, ref, watch } from 'vue'
import { api, client } from './api'
import { twitchOverview } from './status'
import type { Incoming } from '../overlay/chat/chat'

/** The pages whose waiting items the tabs count: song requests waiting for review, redemptions not yet fulfilled. */
export const COUNTED = ['/songs', '/redemptions'] as const
type Counted = (typeof COUNTED)[number]

const rewardsChanged = ref(0)
/** A reward of the toolkit's was deleted here: its waiting redemptions stop counting. */
export const rewardDeleted = () => rewardsChanged.value++
/**
 * Which rewards are the toolkit's depends on the account and on being allowed to read them (all count while that is
 * unknown): this changes with another account, a scope granted or lost, or a reward deleted, and what lists or counts
 * only the toolkit's redemptions reads them again.
 */
export const managedKey = computed(() => {
  const o = twitchOverview.value
  const user = o?.status.state === 'signed_in' ? o.status.user_id : ''
  return `${user}|${[...(o?.scopes ?? [])].sort().join(' ')}|${rewardsChanged.value}`
})

const masked = ref(false)
/**
 * Home shows the count of waiting redemptions as 「––」 or folds its numbers away: the path and the tabs must not give it
 * away. Home sets it, and takes it back when it is left.
 */
export const waitingMasked = readonly(masked)
export const maskWaiting = (on: boolean) => (masked.value = on)

/**
 * What the tabs show as waiting, owned by the app so every page shows the same numbers. A page that is off
 * (in `hidden`) counts nothing and is not asked. `onMessage` takes each live message: a change on a page reloads its
 * count, and a snapshot (on connect and after a reconnect) reloads both.
 */
export function usePendingCounts(hidden: Ref<Set<string>>) {
  const counts = ref<Record<Counted, number>>({ '/songs': 0, '/redemptions': 0 })
  // Redemptions count only for the rewards the toolkit made, which it can fulfill or refund (all while that is unknown).
  const loaders: Record<Counted, () => Promise<number>> = {
    '/songs': async () => (await api(client.GET('/api/admin/song-requests'))).reviews.length,
    '/redemptions': async () =>
      (await api(client.GET('/api/admin/redemptions', { params: { query: { status: 'unfulfilled', managed: true, limit: 1 } } })))
        .total,
  }
  // Reads of one page can overlap (a snapshot, then a change): only the latest read's answer counts.
  const latest: Record<Counted, number> = { '/songs': 0, '/redemptions': 0 }
  async function load(path: Counted) {
    const mine = ++latest[path]
    if (hidden.value.has(path)) {
      counts.value = { ...counts.value, [path]: 0 }
      return
    }
    // A failed read keeps the last number: the next change or reconnect tries again. An answer that comes back
    // after the page was turned off is dropped, or it would bring back the count just cleared.
    const n = await loaders[path]().catch(() => undefined)
    if (n !== undefined && mine === latest[path] && !hidden.value.has(path)) counts.value = { ...counts.value, [path]: n }
  }
  const loadAll = () => Promise.all(COUNTED.map(load))
  // Turning a feature on or off shows or clears its count.
  watch(
    () => COUNTED.map((p) => hidden.value.has(p)).join(),
    () => void loadAll(),
  )
  watch(managedKey, () => void load('/redemptions'))
  function onMessage(msg: Incoming) {
    if (msg.type === 'snapshot') void loadAll()
    else if (msg.type === 'songs.changed') void load('/songs')
    else if (msg.type === 'redemption.changed') void load('/redemptions')
  }
  const shown = computed(() => (waitingMasked.value ? { ...counts.value, '/redemptions': 0 } : counts.value))
  /** The waiting items on these pages together. */
  const countOf = (paths: string[]) => paths.reduce((sum, p) => sum + (shown.value[p as Counted] ?? 0), 0)
  return { counts: shown, countOf, onMessage, loadAll }
}
