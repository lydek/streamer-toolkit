import type { components } from '../../api/schema'

export type Marathon = components['schemas']['MarathonPayload']

/** The remaining time at `now`: the Host's at `occurredAt`, counted down since while it runs, never below 0; the Host's own when `occurredAt` cannot be read. */
export function remainingMs(m: Marathon, occurredAt: string, now = Date.now()): number {
  const since = now - Date.parse(occurredAt)
  // NaN > 0 is false: an unreadable time counts no time down rather than ending a running marathon.
  const elapsed = m.running && since > 0 ? since : 0
  return Math.max(0, m.remainingMs - elapsed) || 0
}
