import { computed, onBeforeUnmount, shallowRef, watch } from 'vue'
import { type Schemas, api, client } from './api'
import { useModules } from './features'

export type BoothState = Schemas['BoothState']
// shortcut: read every 5 seconds while a page shows it, since the booth tells nobody of changes; each read lists its
// whole library, so read less often if large libraries make it slow.
const POLL_MS = 5000

/**
 * 練唱台 while the page using it is open: whether it is on and connected, and each upcoming request's accompaniment.
 * `shown` false (a settings section kept mounted but hidden) reads nothing.
 */
export function useSingingBooth(shown: () => boolean = () => true) {
  const { modules } = useModules()
  const on = computed(() => !!modules.value?.find((m) => m.id === 'singing-booth')?.enabled)
  const reading = computed(() => on.value && shown())
  const overview = shallowRef<Schemas['BoothOverview']>()
  const connected = computed(() => !!overview.value?.connected)
  const states = computed(() => new Map(overview.value?.requests.map((r) => [r.id, r.state])))

  // Only the latest read is kept (a poll and a button can read at the same time).
  let reads = 0
  async function refresh() {
    const read = ++reads
    if (!reading.value) {
      // Hidden but on: keep what was read, so the address field keeps its value.
      if (!on.value) overview.value = undefined
      return
    }
    const next = await api(client.GET('/api/admin/singing-booth')).catch(() => undefined)
    if (read === reads) overview.value = next
  }
  watch(reading, () => void refresh(), { immediate: true })
  const timer = setInterval(() => reading.value && void refresh(), POLL_MS)
  onBeforeUnmount(() => clearInterval(timer))
  return { on, overview, connected, states, refresh }
}

/** A request's KEY with its sign, for `songs.key`. */
export const keyShift = (n: number) => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : '0')

/** The states a button can act on: prepare a missing accompaniment, or try a failed one again. */
export const preparable = (s: BoothState | undefined) => s === 'missing' || s === 'failed'
