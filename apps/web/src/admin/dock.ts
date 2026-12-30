import { reactive, readonly } from 'vue'
import limits from '../api/limits.json'
import { type Schemas, api, client } from './api'

/** The docked chat panel's width range in CSS pixels. */
export const DOCK_MIN = limits.chatDock.widthMin
export const DOCK_MAX = limits.chatDock.widthMax
export const DOCK_DEFAULT = 340
/** The pages beside the docked panel keep at least this width. */
export const PAGE_MIN = 720
/** Narrower windows get the slide-in panel: below this a docked chat squeezes the page too much. */
export const DOCK_WIDE_QUERY = '(min-width: 1100px)'

/** A panel never opened or closed starts open from this window width: narrower, the page beside it would be narrower
 * than in a 1024px window. */
export const DOCK_OPEN_MIN = 1440

/** The width the docked panel is shown at: the saved one, narrowed so the pages keep `PAGE_MIN`. */
export const shownWidth = (saved: number, viewport: number) => Math.min(saved, Math.max(DOCK_MIN, viewport - PAGE_MIN))

/**
 * The docked chat panel, shared by the app bar's chat button and the panel. `open`, `width` and `side` are the docked
 * state on wide windows, kept in settings.json; `sheet` is the slide-in panel on narrow windows, never saved.
 * Never saved: open (docs/decisions.md). Closed until the saved state has loaded, so a saved "closed" never flashes
 * open. `docked`: the panel is beside the pages right now (ChatDock.vue sets it), so home hides its chat tile.
 */
const state = reactive({ loaded: false, open: false, width: DOCK_DEFAULT, side: 'right' as Schemas['DockSide'], sheet: false, docked: false })
const shown = readonly(state)
let loading: Promise<void> | undefined

export function useDock() {
  loading ??= api(client.GET('/api/admin/chat-dock'))
    .then((saved) => {
      Object.assign(state, saved ? { open: saved.open, width: clampWidth(saved.width), side: saved.side ?? 'right' } : { open: innerWidth >= DOCK_OPEN_MIN })
      state.loaded = true
    })
    .catch(() => {
      loading = undefined
    })
  return shown
}

export const setOpen = (open: boolean) => {
  state.open = open
}
export const setSheet = (open: boolean) => {
  state.sheet = open
}
export const setWidth = (width: number) => {
  state.width = width
}
let chatToggle: HTMLElement | undefined
/** The app bar's chat button registers itself so the panel can give focus back to it when it closes. */
export const setChatToggle = (el: HTMLElement | undefined) => {
  chatToggle = el
}
// A wide window has no button in the top bar: the closed panel's tab takes the focus once it is drawn.
export const focusChatToggle = () =>
  setTimeout(() => (chatToggle?.isConnected ? chatToggle : document.querySelector<HTMLElement>('.chat-rail'))?.focus())
/** ChatDock.vue says whether the panel is beside the pages right now. */
export const setDocked = (docked: boolean) => {
  state.docked = docked
}

export const clampWidth = (w: number) => Math.round(Math.min(DOCK_MAX, Math.max(DOCK_MIN, w)))

let saving: Promise<unknown> = Promise.resolve()
/**
 * Saves the docked state; the caller reports a failure. One write at a time, each sending the panel as it is then: an
 * earlier one can never land after a later one.
 */
export function saveDock() {
  const done = saving.then(() => api(client.PUT('/api/admin/chat-dock', { body: { open: state.open, width: state.width, side: state.side } })))
  saving = done.catch(() => {})
  return done
}

/** Moves the panel to `side` and saves; a failed save puts the old side back and throws, for the caller to report. */
export async function setSide(side: Schemas['DockSide']) {
  const before = state.side
  state.side = side
  try {
    await saveDock()
  } catch (e) {
    state.side = before
    throw e
  }
}
