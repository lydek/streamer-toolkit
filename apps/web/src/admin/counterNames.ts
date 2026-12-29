import { readonly, ref } from 'vue'
import { api, client } from './api'
import { latestOnly } from './latest'

/** The counters' names as last read; `undefined` until then, and nothing is called wrong on a guess. */
const names = ref<string[]>()
export const counterNames = readonly(names)

/** One that fails leaves the names as last read. */
export const readCounterNames = latestOnly(
  () => api(client.GET('/api/admin/counters')),
  (counters) => (names.value = counters.map((c) => c.name)),
  () => {},
)

/** For a page with blocks: reads them again as it opens. */
export function useCounterNames() {
  void readCounterNames()
  return counterNames
}
