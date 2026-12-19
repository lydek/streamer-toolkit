// TCP ports, for the admin window, the port page and the dev server.
import limits from './api/limits.json'

/** The lowest port a broadcaster may pick for this app's own listeners. */
export const PORT_MIN = limits.ports.min
export const PORT_MAX = limits.ports.max

export const isPort = (n: number, min = 1) => Number.isInteger(n) && n >= min && n <= PORT_MAX
