/** `H:MM:SS` for a length in milliseconds (negative, NaN or infinite counts as 0). */
export function clockText(ms: number): string {
  const total = Number.isFinite(ms) ? Math.max(0, Math.floor(ms / 1000)) : 0
  return `${Math.floor(total / 3600)}:${String(Math.floor(total / 60) % 60).padStart(2, '0')}:${String(total % 60).padStart(2, '0')}`
}

/** A short time left (polls, predictions: 30 minutes at most) as m:ss; empty when it is not known (NaN). */
export function shortClockText(ms: number): string {
  if (!Number.isFinite(ms)) return ''
  const total = Math.max(0, Math.floor(ms / 1000))
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`
}
