import { computed, ref, shallowRef } from 'vue'

/**
 * Rows ticked in a table, for one action on all of them. Only rows that are drawn (`rows`) are acted on: one a search
 * or a page turn took off screen keeps its tick and is counted in `away`. `items` is the whole list.
 */
export function useRowSelection(rows: () => readonly { id: string }[], items: () => readonly { id: string }[] = rows) {
  const ticked = shallowRef<ReadonlySet<string>>(new Set())
  const picked = computed(() => rows().filter((r) => ticked.value.has(r.id)).map((r) => r.id))
  const away = computed(() => items().filter((r) => ticked.value.has(r.id)).length - picked.value.length)
  /** Which of the rows drawn are ticked: another set of the same size is another set, and another question. */
  const ticks = computed(() => picked.value.join())
  const all = computed(() => rows().length > 0 && picked.value.length === rows().length)
  const busy = ref(false)
  /** How far a running action is. */
  const progress = shallowRef<{ done: number; total: number }>()
  let stopped = false

  function toggle(id: string, on: boolean) {
    const next = new Set(ticked.value)
    if (on) next.add(id)
    else next.delete(id)
    ticked.value = next
  }
  /** Ticks or unticks the rows drawn; ticks on other rows stay. */
  function setAll(on: boolean) {
    const next = new Set(ticked.value)
    for (const { id } of rows()) {
      if (on) next.add(id)
      else next.delete(id)
    }
    ticked.value = next
  }
  function clear() {
    ticked.value = new Set()
  }
  /** Ends the running action after the request on its way; the rows not reached stay ticked. */
  function stop() {
    stopped = true
  }
  /**
   * Deletes the picked rows one request at a time. A refused one does not stop the rest and stays ticked; `onFailure`
   * gets how many were refused and the first reason.
   */
  async function removeEach(remove: (id: string) => Promise<unknown>, onFailure: (n: number, first: unknown) => void) {
    if (busy.value) return
    busy.value = true
    stopped = false
    const failed: string[] = []
    const acted = new Set<string>()
    const todo = picked.value
    progress.value = { done: 0, total: todo.length }
    let first: unknown
    for (const id of todo) {
      if (stopped) break
      acted.add(id)
      try {
        await remove(id)
      } catch (e) {
        if (!failed.length) first = e
        failed.push(id)
      }
      progress.value = { done: acted.size, total: todo.length }
    }
    // What was acted on is no longer ticked, except what was refused; ticks on other pages stay.
    ticked.value = new Set([...[...ticked.value].filter((id) => !acted.has(id)), ...failed])
    busy.value = false
    progress.value = undefined
    if (failed.length) onFailure(failed.length, first)
  }

  return { picked, away, ticks, all, busy, progress, has: (id: string) => ticked.value.has(id), toggle, setAll, clear, stop, removeEach }
}
