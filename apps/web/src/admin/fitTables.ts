import { onBeforeUnmount, onMounted, type Ref } from 'vue'

/** A value this long still reads as one word: a role, a time, a count. */
const SHORT_TEXT = 8

/** The columns whose every value (`rows`: the text of each row's cells) is short, leaving out columns with no text. */
export function shortColumns(rows: readonly (readonly string[])[]): Set<number> {
  const longest: number[] = []
  for (const row of rows) row.forEach((text, i) => (longest[i] = Math.max(longest[i] ?? 0, text.trim().length)))
  return new Set(longest.flatMap((length, i) => (length > 0 && length <= SHORT_TEXT ? [i] : [])))
}

/** Keeps a fitting table's short columns on one line (style.css `[data-short]`), unless that makes it outgrow the card. */
function keepShortColumns(card: HTMLElement, table: HTMLTableElement) {
  const rows = [...table.querySelectorAll<HTMLTableRowElement>(':scope > tbody > tr')].filter(
    (row) => ![...row.cells].some((cell) => cell.colSpan > 1),
  )
  // shortcut: the first 30 rows decide, so a long table is not read through on every change.
  const short = shortColumns(rows.slice(0, 30).map((row) => [...row.cells].map((cell) => cell.textContent ?? '')))
  const cells = [...rows, ...(table.tHead?.rows ?? [])].flatMap((row) => [...row.cells].filter((_, i) => short.has(i)))
  cells.forEach((cell) => cell.setAttribute('data-short', ''))
  if (table.offsetWidth > card.clientWidth) cells.forEach((cell) => cell.removeAttribute('data-short'))
}

/**
 * Marks each table card under `root` whose table fits it with `data-fits`. Only a marked card drops `overflow-x: auto`
 * (style.css), which would bind the sticky column names to the card instead of the page; a wider table keeps it and
 * scrolls sideways. CSS alone cannot tell the two apart.
 */
export function useFittingTables(root: Ref<HTMLElement | undefined>) {
  if (typeof ResizeObserver === 'undefined') return
  const mark = () =>
    root.value?.querySelectorAll<HTMLElement>('.tbl-wrap').forEach((card) => {
      const table = card.querySelector<HTMLElement>(':scope > .table')
      if (table) {
        // Observing an element twice does nothing. The table too: rows that grow past the card resize only it.
        sizes.observe(card)
        sizes.observe(table)
      }
      // Measured without the marks, or a table they once fitted in would keep them as its own width.
      table?.querySelectorAll('[data-short]').forEach((cell) => cell.removeAttribute('data-short'))
      const fits = !!table && table.offsetWidth <= card.clientWidth
      card.toggleAttribute('data-fits', fits)
      if (fits && table instanceof HTMLTableElement) keepShortColumns(card, table)
    })
  const sizes = new ResizeObserver(mark)
  // Tables that arrive after the page does (loaded rows, a v-if).
  const added = new MutationObserver(mark)
  onMounted(() => {
    if (!root.value) return
    added.observe(root.value, { childList: true, subtree: true })
    mark()
  })
  onBeforeUnmount(() => {
    sizes.disconnect()
    added.disconnect()
  })
}
