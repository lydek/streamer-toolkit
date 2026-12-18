import type { components } from '../../api/schema'

export type BreakCard = components['schemas']['BreakPayload']

/** Time left on a shown card at `now`; 0 once its end has passed (or when it has none or cannot be read). */
export function breakLeftMs(card: BreakCard, now = Date.now()): number {
  return card.endsAt ? Math.max(0, Date.parse(card.endsAt) - now) || 0 : 0
}
