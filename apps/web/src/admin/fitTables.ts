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

/** What a measurement depends on besides the rows: the room, and the widths the table and its columns came out at. */
function widths(card: HTMLElement, table: HTMLElement) {
  const columns = [...(table.querySelector('tr')?.children ?? [])].map((cell) => (cell as HTMLElement).offsetWidth)
  return [card.clientWidth, table.offsetWidth, ...columns].join()
}

/**
 * Marks each table card under `root` whose table fits it with `data-fits`. Only a marked card drops `overflow-x: auto`
 * (style.css), which would bind the sticky column names to the card instead of the page; a wider table keeps it and
 * scrolls sideways. CSS alone cannot tell the two apart.
 */
export function useFittingTables(root: Ref<HTMLElement | undefined>) {
  if (typeof ResizeObserver === 'undefined') return
  // Measuring takes the marks off every row and lays the table out twice, so a table is measured again only when
  // nodes changed inside it, or a resize moved its widths. A change outside it is not measured for at all: even reading
  // a width then would lay the whole table out, and one that does move the table comes back as a resize.
  const measured = new WeakMap<HTMLElement, string>()
  const changed = new Set<Node>()
  let frame = 0
  const mark = (resized = false) => {
    cancelAnimationFrame(frame)
    frame = 0
    root.value?.querySelectorAll<HTMLElement>('.tbl-wrap').forEach((card) => {
      const table = card.querySelector<HTMLElement>(':scope > .table')
      if (table) {
        // Observing an element twice does nothing. The table too: rows that grow past the card resize only it.
        sizes.observe(card)
        sizes.observe(table)
        const known = measured.get(table)
        if (known && ![...changed].some((node) => table.contains(node)) && (!resized || known === widths(card, table))) return
      }
      // Measured without the marks, or a table they once fitted in would keep them as its own width.
      table?.querySelectorAll('[data-short]').forEach((cell) => cell.removeAttribute('data-short'))
      const fits = !!table && table.offsetWidth <= card.clientWidth
      card.toggleAttribute('data-fits', fits)
      if (fits && table instanceof HTMLTableElement) keepShortColumns(card, table)
      if (table) measured.set(table, widths(card, table))
    })
    changed.clear()
  }
  const sizes = new ResizeObserver(() => mark(true))
  // Tables that arrive after the page does (loaded rows, a v-if).
  // Once a frame, however many changes a render makes.
  const added = new MutationObserver((records) => {
    for (const record of records) changed.add(record.target)
    frame ||= requestAnimationFrame(() => mark())
  })
  onMounted(() => {
    if (!root.value) return
    added.observe(root.value, { childList: true, subtree: true })
    mark()
  })
  onBeforeUnmount(() => {
    sizes.disconnect()
    added.disconnect()
    cancelAnimationFrame(frame)
  })
}
