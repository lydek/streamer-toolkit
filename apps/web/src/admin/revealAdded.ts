/** Scrolls what was just added into view and focuses it. Call once the dialog has given focus back to its opener. */
export function revealAdded(selector: string) {
  const el = document.querySelector<HTMLElement>(selector)
  el?.focus({ preventScroll: true })
  // jsdom has no scrollIntoView.
  el?.scrollIntoView?.({ block: 'center' })
}
