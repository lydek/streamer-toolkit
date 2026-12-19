import { type Ref, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { canPinTop } from '../../../src/admin/pinTop'
import { useTextSize } from '../../../src/admin/textsize'

/** Whether the window is wide and tall enough for a bar to pin under the app bar (the page's own top block no longer pins here). */
export function usePinTop() {
  const on = ref(canPinTop())
  const update = () => (on.value = canPinTop())
  // The text size moves the height limit without a resize.
  const size = useTextSize()
  const stop = watch(size, () => void nextTick(update))
  onMounted(() => window.addEventListener('resize', update))
  onBeforeUnmount(() => {
    window.removeEventListener('resize', update)
    stop()
  })
  return on
}

/**
 * After a page turn the new rows may start under the pinned bar (the page was scrolled down the old page): scroll back
 * by what the bar covers, and only that, so the pager does not move under the pointer. The rows come with the load,
 * so it follows the page's changes for a moment.
 */
export function showRowsUnderBar(from: HTMLElement) {
  const bar = from.closest<HTMLElement>('.list-bar, .shown-head') ?? from
  const fix = () => {
    if (getComputedStyle(bar).position !== 'sticky') return
    // The first sibling with a size: a screen-reader-only line has none.
    let next = bar.nextElementSibling
    while (next && next.getBoundingClientRect().height < 2) next = next.nextElementSibling
    if (!next) return
    const covered = bar.getBoundingClientRect().bottom - next.getBoundingClientRect().top
    if (covered > 0) window.scrollBy(0, -covered)
  }
  const parent = bar.parentElement
  if (!parent) return
  let frame = 0
  const observer = new MutationObserver(() => {
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(fix)
  })
  observer.observe(parent, { childList: true, subtree: true })
  setTimeout(() => {
    observer.disconnect()
    cancelAnimationFrame(frame)
  }, 600)
  void nextTick(fix)
}

/** A pinned bar's height as --list-bar-h on what holds it, for the column names that pin under the bar. */
export function holdBar(bar: Ref<HTMLElement | undefined>, pinned: Ref<boolean>) {
  let holder: HTMLElement | null = null
  const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(() => set())
  // The CSS decides at last: a narrow content area, or an open filter form, leaves the bar in the flow.
  const sticks = (el: HTMLElement | undefined): el is HTMLElement => pinned.value && !!el && getComputedStyle(el).position === 'sticky'
  const set = () => holder?.style.setProperty('--list-bar-h', sticks(bar.value) ? `${bar.value.offsetHeight}px` : '0px')
  watch(
    [bar, pinned],
    ([el]) => {
      observer?.disconnect()
      holder?.style.removeProperty('--list-bar-h')
      holder = el?.parentElement ?? null
      if (el) observer?.observe(el)
      set()
    },
    { flush: 'post', immediate: true },
  )
  onBeforeUnmount(() => {
    observer?.disconnect()
    holder?.style.removeProperty('--list-bar-h')
  })
}
