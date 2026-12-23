import { nextTick, reactive } from 'vue'

/**
 * For a number box whose typed value was adjusted back to what it already held: its value does not change, so it would go
 * on showing what was typed. A new `:key` draws it afresh; `redraw` keeps the focus in it.
 */
export function useRedraw() {
  const keys = reactive<Record<string, number>>({})
  async function redraw(id: string) {
    const typing = document.activeElement?.id === id
    keys[id] = (keys[id] ?? 0) + 1
    await nextTick()
    if (typing) document.getElementById(id)?.focus()
  }
  return { keys, redraw }
}
