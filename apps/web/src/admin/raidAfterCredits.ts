import { shallowRef } from 'vue'

/**
 * A raid waiting for 片尾名單 to finish rolling; kept outside the raids page, so leaving the page does not drop it.
 * `starting`: the wait is over and the raid request is out, so it can no longer be canceled.
 */
export const waiting = shallowRef<{ channel: string; starting?: boolean }>()
let timer: ReturnType<typeof setTimeout> | undefined

/** Runs `go` after `ms` unless canceled first; `waiting` stays set until `go` settles. */
export function waitThen(channel: string, ms: number, go: () => Promise<unknown>) {
  cancelWait()
  waiting.value = { channel }
  timer = setTimeout(async () => {
    timer = undefined
    waiting.value = { channel, starting: true }
    try {
      await go()
    } finally {
      waiting.value = undefined
    }
  }, ms)
}

/** Drops the wait; false once the raid request is out, which a cancel would race. */
export function cancelWait() {
  if (waiting.value?.starting) return false
  clearTimeout(timer)
  timer = undefined
  waiting.value = undefined
  return true
}
