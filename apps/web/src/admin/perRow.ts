/**
 * The per-rows to offer: those that fill every row of the card (the divisors of its slots, up to `max`), and the saved one
 * even when it no longer does (its last row is then short). The slots can change on 打卡規則; the saved style never does.
 */
export function perRowChoices(slots: number, max: number, saved?: number): number[] {
  const full = Array.from({ length: Math.min(slots, max) }, (_, i) => i + 1).filter((n) => slots % n === 0)
  return saved === undefined || full.includes(saved) ? full : [...full, saved].sort((a, b) => a - b)
}
