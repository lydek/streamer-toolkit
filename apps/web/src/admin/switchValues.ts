import { nextTick, shallowReactive } from 'vue'

/**
 * What a row's switch (or menu, tick box, text box) shows while the page has not stored its click yet. It keeps its own
 * state from a click on, and takes the page's value again only when that value changes: a save that fails, or a click
 * ignored while another row saves, would leave it showing the click. So the page shows the click for a moment and then
 * goes back to what is stored, which makes it take that again.
 */
export function useSwitchValues<T = boolean>() {
  const clicked = shallowReactive(new Map<string, T>())
  return {
    /** The value to give the switch; also read it in a row's `v-memo`. */
    of: (id: string, stored: T) => clicked.get(id) ?? stored,
    /** Run a click through `store`; afterwards the switch shows what is stored. */
    async click(id: string, on: T, store: () => Promise<unknown>) {
      clicked.set(id, on)
      try {
        await store()
      } finally {
        // One render with the click first, so that going back is a change.
        await nextTick()
        // Changed again meanwhile: that one stays until its own save is through.
        if (clicked.get(id) === on) clicked.delete(id)
      }
    },
  }
}
