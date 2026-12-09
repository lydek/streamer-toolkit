import { onScopeDispose, shallowRef, watch } from 'vue'

/**
 * A `v-for` key for each item from its content, numbered when the same content repeats: rows of a list without IDs
 * keep their elements when items come or go.
 */
export function contentKeys<T>(items: T[], content: (item: T) => string): string[] {
  const seen = new Map<string, number>()
  return items.map((item) => {
    const key = content(item)
    const n = seen.get(key) ?? 0
    seen.set(key, n + 1)
    return `${key}#${n}`
  })
}

/** Follows `source` at most once per `ms`, always ending with its latest value (trailing update). A value `same` as
 *  the one shown changes nothing, so a source rebuilt with equal content does not start a new wait. */
export function useThrottled<T>(source: () => T, ms: number | (() => number) = 3000, same: (a: T, b: T) => boolean = Object.is) {
  const shown = shallowRef(source())
  let last = 0
  let timer: ReturnType<typeof setTimeout> | undefined
  const flush = () => {
    timer = undefined
    const next = source()
    if (same(shown.value, next)) return
    last = Date.now()
    shown.value = next
  }
  const gap = () => (typeof ms === 'function' ? ms() : ms)
  watch(source, () => {
    // Waiting already: a gap that dropped to none (masked numbers) flushes now, not when the wait ends.
    if (timer && gap() > 0) return
    clearTimeout(timer)
    const wait = last + gap() - Date.now()
    if (wait <= 0) flush()
    else timer = setTimeout(flush, wait)
  })
  onScopeDispose(() => clearTimeout(timer))
  return shown
}
