import { nextTick } from 'vue'

/** After an add or import: brings the new item into view and focuses it, once it has rendered. */
export async function revealFocus(target: () => HTMLElement | null | undefined) {
  await nextTick()
  const el = target()
  if (!el) return
  // A row is not focusable on its own.
  if (el.tabIndex < 0 && !el.hasAttribute('tabindex')) el.tabIndex = -1
  // Not implemented by jsdom.
  el.scrollIntoView?.({ block: 'center' })
  el.focus({ preventScroll: true })
}
