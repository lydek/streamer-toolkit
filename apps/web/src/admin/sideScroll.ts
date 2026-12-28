import { ref, type Ref } from 'vue'
import { revealFocusedTab } from './tabs'

// Pixels a mouse moves before a press on the row turns into a drag rather than a click.
const DRAG_FROM = 5

/**
 * A row of tabs that scrolls sideways in one line. Touch swipes it natively; a mouse drags it or turns its wheel over it
 * (its scrollbar is hidden). `atStart` and `atEnd` say whether more lies past each edge, for the fades there. A drag
 * swallows the click that ends it, so letting go over a tab does not open it.
 */
export function useSideScroll(row: Ref<HTMLElement | undefined>) {
  const atStart = ref(true)
  const atEnd = ref(true)
  function check() {
    const el = row.value
    if (!el) return
    atStart.value = el.scrollLeft <= 1
    atEnd.value = el.scrollLeft + el.clientWidth >= el.scrollWidth - 1
  }
  let pointer = -1
  let fromX = 0
  let fromLeft = 0
  let dragged = false
  function pointerdown(e: PointerEvent) {
    dragged = false
    if (e.pointerType !== 'mouse' || e.button !== 0 || !row.value) return
    pointer = e.pointerId
    fromX = e.clientX
    fromLeft = row.value.scrollLeft
  }
  function pointermove(e: PointerEvent) {
    const el = row.value
    if (e.pointerId !== pointer || !el) return
    // Let go outside the row before the drag took the pointer: no `pointerup` came here.
    if (!(e.buttons & 1)) {
      pointer = -1
      return
    }
    const dx = e.clientX - fromX
    if (!dragged && Math.abs(dx) < DRAG_FROM) return
    if (!dragged) {
      dragged = true
      el.setPointerCapture(pointer)
    }
    el.scrollLeft = fromLeft - dx
  }
  function pointerup(e: PointerEvent) {
    if (e.pointerId === pointer) pointer = -1
  }
  // Taken away by the browser: no click follows to swallow.
  function pointercancel(e: PointerEvent) {
    pointerup(e)
    dragged = false
  }
  // An up-and-down wheel moves the row while it can still go that way, then the page as usual.
  function wheel(e: WheelEvent) {
    const el = row.value
    if (!el || e.ctrlKey || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return
    const room = e.deltaY > 0 ? el.scrollWidth - el.clientWidth - el.scrollLeft : el.scrollLeft
    if (room < 1) return
    e.preventDefault()
    el.scrollLeft += e.deltaY
  }
  function click(e: MouseEvent) {
    if (!dragged) return
    dragged = false
    // Enter on a tab (detail 0) is never the click that ends a drag.
    if (e.detail === 0) return
    e.preventDefault()
    e.stopPropagation()
  }
  return {
    atStart,
    atEnd,
    check,
    click,
    on: { pointerdown, pointermove, pointerup, pointercancel, wheel, scroll: check, focusin: revealFocusedTab, dragstart: (e: DragEvent) => e.preventDefault() },
  }
}
