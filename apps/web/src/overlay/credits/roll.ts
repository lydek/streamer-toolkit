import type { components } from '../../api/schema'

/** The kinds in the order they roll; a kind with nobody in it is left out. */
export const KINDS = ['raids', 'subs', 'bits', 'follows', 'redemptions', 'songs', 'chatters'] as const

/** A moment to start, then this long per line, and never longer than the cap. */
const START_S = 6
const LINE_S = 0.8
const MAX_S = 180

/** How long the list rolls on the credits overlay, in seconds; the raid page waits this long after 片尾名單. */
export function rollSeconds(credits: components['schemas']['Credits']): number {
  const lines = KINDS.reduce((n, k) => n + (credits[k].length ? 2 + credits[k].length : 0), 0)
  return Math.min(MAX_S, START_S + lines * LINE_S)
}
