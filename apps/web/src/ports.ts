// TCP ports, for the admin window, the port page and the dev server.

/** The lowest port a broadcaster may pick for this app's own listeners. */
export const PORT_MIN = 1024
export const PORT_MAX = 65535

export const isPort = (n: number, min = 1) => Number.isInteger(n) && n >= min && n <= PORT_MAX
