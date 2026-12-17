import { computed, ref, shallowRef } from 'vue'

/**
 * Rows ticked in a table, for one action on all of them. Only rows that are drawn count: one a search or a page turn
 * took off screen is not acted on.
 */
export function useRowSelection(rows: () => readonly { id: string }[]) {
  const ticked = shallowRef<ReadonlySet<string>>(new Set())
  const picked = computed(() => rows().filter((r) => ticked.value.has(r.id)).map((r) => r.id))
  const all = computed(() => rows().length > 0 && picked.value.length === rows().length)
  const busy = ref(false)

  function toggle(id: string, on: boolean) {
    const next = new Set(ticked.value)
    if (on) next.add(id)
    else next.delete(id)
    ticked.value = next
  }
  function setAll(on: boolean) {
    ticked.value = new Set(on ? rows().map((r) => r.id) : [])
  }
  /**
   * Deletes the picked rows one request at a time. A refused one does not stop the rest and stays ticked; `onFailure`
   * gets how many were refused and the first reason.
   */
  async function removeEach(remove: (id: string) => Promise<unknown>, onFailure: (n: number, first: unknown) => void) {
    if (busy.value) return
    busy.value = true
    const failed: string[] = []
    const acted = new Set(picked.value)
    let first: unknown
    for (const id of acted) {
      try {
        await remove(id)
      } catch (e) {
        if (!failed.length) first = e
        failed.push(id)
      }
    }
    // What was acted on is no longer ticked, except what was refused; ticks on other pages stay.
    ticked.value = new Set([...[...ticked.value].filter((id) => !acted.has(id)), ...failed])
    busy.value = false
    if (failed.length) onFailure(failed.length, first)
  }

  return { picked, all, busy, has: (id: string) => ticked.value.has(id), toggle, setAll, removeEach }
}
