import { getCurrentScope, nextTick, onScopeDispose, readonly, ref, watch, type Ref } from 'vue'
import { errorMessage } from '../i18n'
import { ApiError } from './api'

/*
 * Drawer state (docs/decisions.md 抽屜元件). One drawer at a time, shared by the whole admin window.
 *
 *   const drawer = useDrawer()
 *   <button data-drawer-tile="chat" @click="drawer.open('chat', $event.currentTarget)">…</button>
 *   <AppDrawer id="chat" :title="…" full-page="/chat"> <template #now>…</template> </AppDrawer>
 *
 * - `open(id, opener)` / `close()` submit changed settings first and resolve `false` (drawer stays as it was)
 *   when one fails, so its error stays visible. The router guard calls `close()` on every navigation.
 * - Focus returns to the opener on close, else to `[data-drawer-tile="<id>"]`, the first home tile
 *   (`[data-drawer-tile]`, or `[data-expand]`: a tile that opens in place, or its block's 收合), then
 *   `[data-drawer-arrange]` (「編輯首頁」). Tiles and that button carry these attributes.
 * - Settings inside a drawer or on a full page (FullPage.vue shows `error` there) use `useDrawerSetting`; OpenVue overlays inside it (Select, DatePicker…) need
 *   `appendTo="self"`, because a modal `<dialog>` is in the top layer and covers anything appended to `body`.
 */

type Submit = () => Promise<boolean>

/** The element id of drawer `id`'s content, for openers' `aria-controls`; it exists only while that drawer is open. */
export const drawerId = (id: string) => `drawer-${id}`

const current = ref<string | null>(null)
const error = ref('')
const submits = new Set<Submit>()
let opener: HTMLElement | null = null
// Opens and closes run one after another, so a second Esc during a slow submit cannot submit twice.
let queue: Promise<unknown> = Promise.resolve()

function serial<T>(task: () => Promise<T>): Promise<T> {
  const run = queue.then(task)
  queue = run.catch(() => {})
  return run
}

/** Runs every submit in order; all of them run even after a failure, so each changed field is tried. */
export async function submitAll(list: Iterable<Submit>): Promise<boolean> {
  let ok = true
  for (const submit of list) ok = (await submit()) && ok
  return ok
}

function usable(el: Element | null | undefined): el is HTMLElement {
  return !!el && el.isConnected && !(el as HTMLButtonElement).disabled && !el.closest('[hidden], [inert]')
}

/** Where focus goes when drawer `id` closes: the opener, its tile, the first tile, then 「編輯首頁」. */
export function focusTarget(root: ParentNode, id: string, from: HTMLElement | null): HTMLElement | null {
  const tiles = [...root.querySelectorAll('[data-drawer-tile], [data-expand]')].filter(usable)
  const candidates = [
    from,
    tiles.find((el) => el.getAttribute('data-drawer-tile') === id),
    tiles[0],
    root.querySelector('[data-drawer-arrange]'),
  ]
  return candidates.find(usable) ?? null
}

/** Switches to drawer `id`, submitting the open drawer's changed settings first. */
function open(id: string, from?: EventTarget | null): Promise<boolean> {
  return serial(async () => {
    if (current.value === id) return true
    if (current.value && !(await submitAll(submits))) return false
    error.value = ''
    opener = from instanceof HTMLElement ? from : null
    current.value = id
    return true
  })
}

let closing: Promise<boolean> | null = null

/**
 * Closes the open drawer after submitting its changed settings; `true` when nothing is open. A close requested
 * while one is pending (double Esc, double click on ✕) shares its result, so a failed save keeps the drawer.
 */
function close(): Promise<boolean> {
  return (closing ??= serial(doClose).finally(() => (closing = null)))
}

async function doClose(): Promise<boolean> {
  const id = current.value
  // No drawer: the submits are a full page's settings (FullPage.vue), so leaving the page saves them too.
  if (!(await submitAll(submits))) return false
  error.value = ''
  if (!id) return true
  current.value = null
  await nextTick()
  focusTarget(document, id, opener)?.focus()
  opener = null
  return true
}

export function useDrawer() {
  return { current: readonly(current), error: readonly(error), open, close }
}

/** Registers a submit that `open`/`close` run first; it must resolve `false` on failure. */
export function onDrawerSubmit(submit: Submit): () => void {
  submits.add(submit)
  const remove = () => submits.delete(submit)
  if (getCurrentScope()) onScopeDispose(remove)
  return remove
}

/** Settings sent together in one PUT share a queue, so each save starts after the previous one updated its `saved`. */
export const settingQueue = () => ({ chain: Promise.resolve(true) })

/**
 * An immediately applied drawer setting (no Save button): bind `value`, call `commit()` on toggle, or on Enter
 * and blur for text. A failed save restores the saved value and shows the error at the top of the drawer. `reset()`
 * drops what was typed since: a value already on its way stays, since it cannot be taken back.
 */
export function useDrawerSetting<T>(saved: Ref<T>, save: (value: T) => Promise<unknown>, queue = settingQueue()) {
  const value = ref(saved.value) as Ref<T>
  // What a save in flight has sent: an answer (or a read) never takes back a value changed since.
  let sending: { value: T } | undefined
  watch(
    saved,
    (v) => {
      if (!sending || Object.is(value.value, sending.value)) value.value = v
    },
    // At once, while `sending` still says whether this is that save's own write.
    { flush: 'sync' },
  )
  // The error this setting showed, so another setting's success does not hide it (and this one's does).
  let shown = ''
  // A failure nobody awaited yet (a blur commit), reported by the next close/switch so the drawer stays open.
  let unreported = false
  async function apply(): Promise<boolean> {
    const next = value.value
    if (Object.is(next, saved.value)) return true
    const before = saved.value
    sending = { value: next }
    try {
      await save(next)
      // `save` may have written what the Host made of it (an address without its spaces).
      if (Object.is(saved.value, before)) saved.value = next
      if (shown && error.value === shown) error.value = ''
      shown = ''
      unreported = false
      return true
    } catch (e) {
      // A value changed since stays; the commit queued for it saves it.
      if (Object.is(value.value, next)) value.value = saved.value
      error.value = shown = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
      unreported = true
      return false
    } finally {
      sending = undefined
    }
  }
  // Chained, so blur followed at once by Esc saves once: the second call sees the value already saved.
  const commit = () => (queue.chain = queue.chain.then(apply))
  onDrawerSubmit(async () => {
    const ok = await commit()
    const failed = unreported
    unreported = false
    return ok && !failed
  })
  const reset = () => void (value.value = sending ? sending.value : saved.value)
  return { value, commit, reset }
}

/** How many rows a list in a drawer shows: a drawer is for a quick look, the rest is on the full page. */
export const DRAWER_ROWS = 10
