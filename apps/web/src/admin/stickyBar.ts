import { type Ref, computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { canPinTop } from './pinTop'
import { textSizeNow } from './textsize'

/** Whether the window is wide and tall enough for a bar to pin under the app bar. */
function usePinTop() {
  const on = ref(canPinTop())
  const update = () => (on.value = canPinTop())
  // The text size moves the height limit without a resize.
  const stop = watch(textSizeNow, () => void nextTick(update))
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
  const parent = bar.parentElement
  if (!parent) return
  const fix = () => {
    if (getComputedStyle(bar).position !== 'sticky') return
    // In a card with a table the rows are the table's, whatever is drawn between it and the bar; else the first sibling in
    // the flow with a size: a screen-reader-only line has none, and the bar over ticked rows floats.
    let next: Element | null = parent.matches('.tbl-wrap') ? parent.querySelector('table') : null
    next ??= bar.nextElementSibling
    while (next && (next.getBoundingClientRect().height < 2 || getComputedStyle(next).position === 'fixed')) next = next.nextElementSibling
    if (!next) return
    const covered = bar.getBoundingClientRect().bottom - next.getBoundingClientRect().top
    if (covered > 0) window.scrollBy(0, -covered)
  }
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

// A bar taller than this many text sizes (two lines of controls and its padding) scrolls away: it would take the window.
const TALLEST = 7.5

/**
 * Whether `bar` pins under the page's top block, for its class: `wanted`, a window wide and tall enough, and a bar not
 * too tall. A pinned bar's height is --list-bar-h on what holds it, for the column names that pin under the bar.
 */
export function useBarPin(bar: Ref<HTMLElement | undefined>, wanted: () => boolean = () => true) {
  const pinTop = usePinTop()
  const tall = ref(false)
  const pinned = computed(() => wanted() && pinTop.value && !tall.value)
  let holder: HTMLElement | null = null
  let judged = ''
  const textSize = () => parseFloat(getComputedStyle(document.documentElement).fontSize)
  const sizeOf = (el: HTMLElement) => `${el.offsetWidth} ${el.offsetHeight} ${textSize()}`
  // Pinning changes the bar's own padding, so its height: always judged as it is when pinned, and not again until its size
  // is another than the one this left it at. The answer never depends on the one before.
  async function judge() {
    const el = bar.value
    if (!el || sizeOf(el) === judged) return
    tall.value = false
    await nextTick()
    tall.value = el.offsetHeight > TALLEST * textSize()
    await nextTick()
    judged = sizeOf(el)
  }
  const observer = typeof ResizeObserver === 'undefined' ? undefined : new ResizeObserver(() => void judge().then(set))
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
  return pinned
}
