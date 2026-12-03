/** Template refs for the rows of a `v-for`: `:ref="rows.keep(id)"` per row, `rows.get(id)` to reach one (e.g. to focus it). */
export function useRowRefs<T = { $el: HTMLElement }>() {
  const rows = new Map<string | number, T>()
  return {
    get: (id: string | number) => rows.get(id),
    // Vue calls the function ref with null when the row unmounts.
    keep: (id: string | number | undefined) => (c: unknown) => {
      if (id === undefined) return
      if (c) rows.set(id, c as T)
      else rows.delete(id)
    },
  }
}
