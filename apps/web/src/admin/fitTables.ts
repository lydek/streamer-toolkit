import { onBeforeUnmount, onMounted, type Ref } from 'vue'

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
      card.toggleAttribute('data-fits', !!table && table.offsetWidth <= card.clientWidth)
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
