// What the Host reads in a message (bot `domain/mod.rs`). No imports: the prototype's fake loads before the app may.

/** A `{` to the first `}`, as the Host reads a message. */
export const BRACES = /\{([^}]*)\}/g

// As the Host takes them: whole numbers from 0 up to 2^64 - 1, or numbers of up to 9 digits and 6 decimals.
const WHOLE = /^(\d+)-(\d+)$/
const NUMBER = /^(-?\d{1,9}(?:\.\d{1,6})?)-(-?\d{1,9}(?:\.\d{1,6})?)$/
const WHOLE_MAX = BigInt('18446744073709551615')

/** Both ends of `最小-最大` and how many decimals the drawn number shows: the most either end is written with. */
export function randomRange(value: string) {
  const whole = WHOLE.exec(value)
  if (whole && [whole[1]!, whole[2]!].every((n) => BigInt(n) <= WHOLE_MAX)) {
    const [min, max] = [BigInt(whole[1]!), BigInt(whole[2]!)]
    return min <= max ? { min: Number(min), max: Number(max), places: 0 } : null
  }
  const [, low, high] = NUMBER.exec(value) ?? []
  if (low === undefined || high === undefined || Number(low) > Number(high)) return null
  const places = Math.max(...[low, high].map((n) => n.split('.')[1]?.length ?? 0))
  return { min: Number(low), max: Number(high), places }
}

/** The variables that take a value after `:`, and which values the bot fills in. */
export const VALUES: Partial<Record<string, (value: string) => boolean>> = {
  random: (value) => !!randomRange(value),
  pick: (value) => !value.includes('{') && value.split('|').some((option) => option.trim()),
  count: (value) => !!value,
}
