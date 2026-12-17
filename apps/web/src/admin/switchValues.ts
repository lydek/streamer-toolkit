import { nextTick, shallowReactive } from 'vue'

/**
 * What a row's switch shows while the page has not stored its click yet. The switch keeps its own state from a click on,
 * and takes the page's value again only when that value changes: a save that fails, or a click ignored while another row
 * saves, would leave it showing the click. So the page shows the click for a moment and then goes back to what is
 * stored, which makes the switch take it again.
 */
export function useSwitchValues() {
  const clicked = shallowReactive(new Map<string, boolean>())
  return {
    /** The value to give the switch; also read it in a row's `v-memo`. */
    of: (id: string, stored: boolean) => clicked.get(id) ?? stored,
    /** Run a click through `store`; afterwards the switch shows what is stored. */
    async click(id: string, on: boolean, store: () => Promise<unknown>) {
      clicked.set(id, on)
      try {
        await store()
      } finally {
        // One render with the click first, so that going back is a change.
        await nextTick()
        clicked.delete(id)
      }
    },
  }
}
