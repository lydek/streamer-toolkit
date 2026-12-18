// Lengths of time as digits; the only place that spells `h:mm:ss` and `m:ss`.

const two = (n: number) => String(n).padStart(2, '0')

/** Whole seconds in a length in milliseconds; negative, NaN or infinite counts as 0. */
const wholeSeconds = (ms: number, round = Math.floor) => (Number.isFinite(ms) ? Math.max(0, round(ms / 1000)) : 0)

/** `m:ss` for whole seconds; the minutes are not capped. */
export const formatMinSec = (seconds: number) => `${Math.floor(seconds / 60)}:${two(seconds % 60)}`

const hourText = (s: number) => `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`

/** `m:ss`, or `h:mm:ss` from an hour up. */
const lengthText = (s: number) => (s >= 3600 ? hourText(s) : formatMinSec(s))

/** `H:MM:SS` for a length in milliseconds. */
export const clockText = (ms: number) => hourText(wholeSeconds(ms))

/** A short time left (polls, predictions: 30 minutes at most) as m:ss; empty when it is not known (NaN). */
export const shortClockText = (ms: number) => (Number.isFinite(ms) ? formatMinSec(wholeSeconds(ms)) : '')

/** `m:ss`, or `h:mm:ss` from an hour up; a second counts once it has passed. */
export const durationText = (ms: number) => lengthText(wholeSeconds(ms))

/** A track's length: like `durationText`, to the nearest second. */
export const formatLength = (ms: number) => lengthText(wholeSeconds(ms, Math.round))

/** A countdown as `MM:SS`, or `H:MM:SS` from an hour up; a started second counts as a whole one. */
export function countdownText(ms: number): string {
  const s = wholeSeconds(ms, Math.ceil)
  return s >= 3600 ? hourText(s) : `${two(Math.floor(s / 60))}:${two(s % 60)}`
}
