/** Toast rules: every toast dismisses itself, so none is left on screen mid-stream; failures and warnings stay longer. */
export const successToast = (summary: string) => ({ severity: 'success' as const, summary, life: 3000 })
export const errorToast = (summary: string) => ({ severity: 'error' as const, summary, life: 8000 })
export const infoToast = (summary: string) => ({ severity: 'info' as const, summary, life: 5000 })
export const warnToast = (summary: string) => ({ severity: 'warn' as const, summary, life: 8000 })

/** A message as the Toast holds it; `base` and `count` are on one that stands for several. */
export interface ShownToast {
  severity?: string
  summary?: string
  detail?: string
  base?: string
  count?: number
}

const TOASTS_SHOWN = 4

/**
 * The toasts to draw: the same message again becomes one with a count, in the newest one's place and with its timer,
 * and past four the oldest go. Answers `list` itself when nothing changes.
 */
export function cappedToasts<T extends ShownToast>(list: T[], label: (summary: string, n: number) => string): T[] {
  const out: T[] = []
  for (const m of list) {
    const base = m.base ?? m.summary
    const at = out.findIndex((o) => o.severity === m.severity && (o.base ?? o.summary) === base && o.detail === m.detail)
    if (at < 0) {
      out.push(m)
      continue
    }
    const [old] = out.splice(at, 1)
    const count = (old!.count ?? 1) + (m.count ?? 1)
    out.push({ ...m, base, count, summary: label(base ?? '', count) })
  }
  return out.length === list.length && out.length <= TOASTS_SHOWN ? list : out.slice(-TOASTS_SHOWN)
}
