import { nextTick, watch } from 'vue'
import type { RouteLocationNormalized } from 'vue-router'
import { focusTarget } from './drawer'

/*
 * Full pages at /admin/<feature> (docs/decisions.md 管理 UI 版面). FullPage.vue is the layout; a page is a route
 * whose component wraps its content in it:
 *
 *   <FullPage tile="…"> <template #actions>…</template> <section>…</section> </FullPage>
 *
 * - The title and icon are the page tab's; a page outside the tabs (settings) passes `title`. There is no back
 *   button: home is the 首頁 tab or Alt+←.
 * - Entering focuses the header's first action, else the title (or the element the URL hash names). Settings use
 *   `useDrawerSetting`; leaving the page submits them first, and a failed one keeps the page with its error shown
 *   under the title.
 * - Back on home, focus returns to the element that opened the page: a home element with `data-drawer-tile`,
 *   `data-page-opener` or `data-drawer-arrange` (a drawer's "Open full page" counts as its tile, because
 *   closing the drawer focuses the tile first), else the first tile, then "Arrange tiles".
 */

const OPENER_ATTRS = ['data-drawer-tile', 'data-page-opener', 'data-drawer-arrange']

/**
 * The page a category or page tab just opened: that page leaves focus on the category (still there) or moves it to
 * its own page tab (the old one went with the old page), instead of focusing the header.
 */
export const navOpened = { path: '' }

/** The page its turned-off notice's 開啟 just turned on (FeatureOffPage.vue): it focuses its title. */
export const turnedOn = { path: '' }

// The opener to focus once home has rendered again; undefined when home was not left for a page.
let returnTo: string | null | undefined

/** A selector that finds `el` again after home re-renders, or null when it is not a known opener. */
export function openerSelector(el: Element | null): string | null {
  for (const attr of OPENER_ATTRS) {
    const value = el?.getAttribute(attr)
    if (value != null) return `[${attr}="${value.replace(/["\\]/g, '\\$&')}"]`
  }
  return null
}

/**
 * Called by the router guard after the drawer closed: remembers the opener when home is left for a page.
 * `focused` is what had focus before the drawer closed (⚙ beside an open drawer); when it is no opener (a
 * drawer's "Open full page"), closing the drawer has moved focus to the drawer's tile.
 */
export function rememberOpener(to: RouteLocationNormalized, from: RouteLocationNormalized, focused: Element | null) {
  if (from.matched.length && from.path === '/' && to.path !== '/')
    returnTo = openerSelector(focused) ?? openerSelector(document.activeElement)
}

/** Called by home once its tiles have loaded: focuses the opener of the page the user came back from. */
export async function focusReturnTarget() {
  const selector = returnTo
  returnTo = undefined
  if (selector === undefined) return
  await nextTick()
  focusTarget(document, '', selector ? document.querySelector(selector) : null)?.focus()
}

/**
 * After an action whose focused control went away or is greyed (a deleted row, a dismissed notice, a replaced form),
 * moves focus to `target` once the DOM has updated. Focus left elsewhere (the control is still there) stays.
 */
export async function keepFocus(target: () => HTMLElement | null | undefined) {
  await nextTick()
  // In an open dialog the browser hands a lost focus to the dialog itself; a closed one hands it to the page heading when
  // its opener is gone (AppDialog).
  if (document.activeElement?.matches('body, dialog, main h1, :disabled') ?? true) target()?.focus()
}

/**
 * The second press of a double click. A button that takes its row away ignores it: by then the next row can be under the
 * pointer. (A key press has no count.)
 */
export const secondPress = (e: MouseEvent) => e.detail > 1

/**
 * Call it before `row`, one of `rows`, goes. It gives what `keepFocus` then moves to: the row that took its place, or the
 * last one. Focus the row itself or a button that opens something, never one that takes that row away as well. `within` when
 * the page has several lists of such rows.
 */
export function nextRow(rows: string, row: Element | null, within: ParentNode = document) {
  const at = [...within.querySelectorAll(rows)].findIndex((r) => r === row)
  return () => {
    const left = within.querySelectorAll<HTMLElement>(rows)
    return left[Math.min(at, left.length - 1)] as HTMLElement | undefined
  }
}

/**
 * A control disabled while its change saves drops its focus: it gets it back once `busy` is over, unless the focus
 * moved on. One drawn anew is found again by its ID or its name, where it was; a name others there share says nothing
 * about which row it was. With several changes at once, `busy` gives a new value for each and the last
 * control pressed gets it. Call it in `setup`.
 */
export function keepFocusWhile(busy: () => unknown) {
  let held: HTMLElement | null = null
  // What it is in, nearest first: the part still there says where to look for it.
  let around: { el: HTMLElement; alone: boolean }[] = []
  watch(busy, async (on) => {
    const focused = document.activeElement
    // Before the DOM updates: the control still has the focus. An earlier change that ends finds none, and changes nothing.
    if (focused instanceof HTMLElement && focused !== document.body) {
      held = focused
      around = []
      const name = byName(focused)
      for (let el = focused.parentElement; el; el = el.parentElement) around.push({ el, alone: !!name && el.querySelectorAll(name).length === 1 })
    }
    if (on) return
    // Another change may start before the DOM has updated.
    const [control, was] = [held, around]
    held = null
    around = []
    if (control) await keepFocus(() => (control.isConnected ? control : again(control, was)))
  })
}

function byName(control: HTMLElement) {
  const name = control.getAttribute('aria-label')
  return name && `[aria-label="${CSS.escape(name)}"]`
}

/** `control` as it was drawn anew in what is left of `around`. */
function again(control: HTMLElement, around: { el: HTMLElement; alone: boolean }[]): HTMLElement | null {
  const left = around.find(({ el }) => el.isConnected)
  const selector = control.id ? `#${CSS.escape(control.id)}` : left?.alone ? byName(control) : null
  return (selector && left?.el.querySelector<HTMLElement>(selector)) || null
}

/** Whether a drag left the element that listens: a `dragleave` also comes from each child the pointer moves off. */
export const dragLeft = (e: DragEvent) => !(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)
