import { reactive, shallowReadonly } from 'vue'
import { type Schemas, api, client } from './api'

/**
 * A phone's tab bar as the user arranged it (settings.json): pinned group IDs in order (`null`: never edited, every
 * group pinned; `[]`: none, all in "More"). The bar shows the first four of them.
 */
const state = reactive<{ groups: string[] | null }>({ groups: null })
let loading: Promise<void> | undefined

export function useTabBar() {
  loading ??= api(client.GET('/api/admin/tab-bar'))
    .then((saved) => {
      if (saved) Object.assign(state, saved)
    })
    .catch(() => {
      loading = undefined
    })
  return shallowReadonly(state)
}

/** Saves the arrangement (`null` restores the defaults) and shows it once the Host has it. */
export async function saveTabBar(next: Schemas['TabBar'] | null) {
  await api(client.PUT('/api/admin/tab-bar', { body: next }))
  Object.assign(state, next ?? { groups: null })
}
