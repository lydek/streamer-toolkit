import { onScopeDispose, shallowRef, watch } from 'vue'

/** How long after the last movement, press or key a list still counts as in use. */
export const HOLD_MS = 5000
// A row the page handled leaves with the read that follows. One still listed then stays, and newer rows pushing it off
// the list later must not move the ones below it.
const DROP_MS = 2000
const ELSEWHERE = ['click', 'input'] as const

/**
 * The rows of a live list whose rows have buttons, kept in place while the list is in use, so a press never lands on the
 * row that just took another one's place. `on` goes on one element around the rows (`v-on="on"`), without the headings
 * and pagers, whose presses are meant to change the rows. Its `v-if` goes by `rows`, not by the source.
 *
 * In use, the rows shown keep their order and take their newer data; new ones wait, unless they come after the last row,
 * where they push nothing (`more` false while something the pointer can be on comes below). One that is gone stays,
 * unless the page handled it itself (`drop`). The list catches up when the pointer leaves, on a press or typing elsewhere,
 * or HOLD_MS after the last sign of use, so a mouse left on it hides nothing for long. A finger has no hover: there the
 * first touch starts it.
 *
 * `view` names what the rows answer (search, page, order) and changes together with them, not when they are asked for:
 * the first rows of another view all show at once, since the streamer asked for them.
 */
export function useSteadyRows<T>(
  source: () => readonly T[],
  idOf: (row: T) => PropertyKey,
  { more = () => true, view = () => undefined }: { more?: () => boolean; view?: () => unknown } = {},
) {
  const rows = shallowRef(source())
  let shownView = view()
  const dropped = new Map<PropertyKey, ReturnType<typeof setTimeout>>()
  let region: Element | undefined
  let timer: ReturnType<typeof setTimeout> | undefined
  // A drag sends no pointer events, only that the pointer is gone; `dragend` comes back to the row it began on.
  let dragging = false

  function steady(next: readonly T[]) {
    const now = new Map(next.map((r) => [idOf(r), r]))
    const kept = rows.value.flatMap((r) => now.get(idOf(r)) ?? (dropped.has(idOf(r)) ? [] : [r]))
    if (!more()) return kept
    const shown = new Set(kept.map(idOf))
    let end = next.length
    while (end > 0 && !shown.has(idOf(next[end - 1]))) end--
    return [...kept, ...next.slice(end, end + Math.max(0, next.length - kept.length))]
  }

  function stop() {
    region = undefined
    dragging = false
    clearTimeout(timer)
    for (const type of ELSEWHERE) window.removeEventListener(type, elsewhere, true)
  }
  function release() {
    stop()
    rows.value = source()
  }
  const elsewhere = (e: Event) => {
    if (!region?.contains(e.target as Node)) release()
  }
  function use(e: Event) {
    if (!region) for (const type of ELSEWHERE) window.addEventListener(type, elsewhere, true)
    region = e.currentTarget as Element
    clearTimeout(timer)
    timer = setTimeout(release, HOLD_MS)
  }

  watch(source, (next) => {
    const now = view()
    if (now !== shownView) {
      shownView = now
      release()
    } else rows.value = region ? steady(next) : next
  })
  onScopeDispose(() => {
    stop()
    dropped.forEach(clearTimeout)
  })

  return {
    rows,
    /** Call when the page itself handled a row, so it goes with the read that follows. */
    drop(id: PropertyKey) {
      clearTimeout(dropped.get(id))
      dropped.set(id, setTimeout(() => dropped.delete(id), DROP_MS))
      if (region) rows.value = steady(source())
    },
    on: {
      pointermove: use,
      pointerdown: use,
      keydown: use,
      // Tabbing in: the key goes up on the row it reached. A focus the page moved itself is not use.
      keyup: use,
      // A finger leaves as it lifts, before its click.
      pointerleave: (e: PointerEvent) => e.pointerType === 'mouse' && region && !dragging && release(),
      dragstart: (e: DragEvent) => {
        use(e)
        dragging = true
      },
      dragover: use,
      dragend: () => (dragging = false),
      focusout: (e: FocusEvent) => {
        if (region && e.relatedTarget && !region.contains(e.relatedTarget as Node)) release()
      },
    },
  }
}
