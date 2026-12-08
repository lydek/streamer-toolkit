import { computed, shallowRef } from 'vue'

/**
 * A raid waiting for 片尾名單 to finish rolling; kept outside the raids page, so leaving the page does not drop it.
 * `starting`: the wait is over and the raid request is out, so it can no longer be canceled.
 */
const wait = shallowRef<{ channel: string; stopped: () => void; starting?: boolean }>()
export const waiting = computed(() => wait.value)
let timer: ReturnType<typeof setTimeout> | undefined
let stops = 0
// Whether the admin socket that tells of an emergency stop is open (`followConnection`); true until told otherwise.
let connected = true

/**
 * Runs `go` after `ms` unless canceled first (`stopped` runs if by `stopWait`); `waiting` stays set until `go` settles.
 * False when no wait started (`stopped` has run).
 */
export function waitThen(channel: string, ms: number, go: () => Promise<unknown>, stopped: () => void) {
  cancelWait()
  // A stop in a gap is never replayed, so no wait starts during one.
  if (!connected) {
    stopped()
    return false
  }
  wait.value = { channel, stopped }
  timer = setTimeout(async () => {
    timer = undefined
    wait.value = { channel, stopped, starting: true }
    try {
      await go()
    } finally {
      wait.value = undefined
    }
  }, ms)
  return true
}

/** Drops the wait; false once the raid request is out, which a cancel would race. */
export function cancelWait() {
  if (wait.value?.starting) return false
  clearTimeout(timer)
  timer = undefined
  wait.value = undefined
  return true
}

/** An emergency stop, or losing the connection that would tell of one: drops a wait not yet over. */
export function stopWait() {
  stops++
  const stopped = wait.value?.stopped
  if (stopped && cancelWait()) stopped()
}

/** Follows the admin socket: losing it drops a wait not yet over, and none starts until it is back. */
export function followConnection(open: boolean) {
  connected = open
  if (!open) stopWait()
}

/** Taken before asking for the roll: the returned check says whether `stopWait` ran since, with no wait yet to drop. */
export function markStops() {
  const at = stops
  return () => stops !== at
}
