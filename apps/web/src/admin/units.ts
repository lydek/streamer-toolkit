// Placeholders and units the admin window shows in more than one place.

/** In place of a value there is none of. */
export const EMPTY = '—'
/** In place of a number the streamer chose not to see yet. */
export const MASKED = '––'
export const badgeText = (n: number) => (n > 99 ? '99+' : String(n))

export const KiB = 1024
export const MiB = 1024 * KiB
