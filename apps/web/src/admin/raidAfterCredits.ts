import { computed, shallowRef } from 'vue'

/**
 * A raid waiting for 片尾名單 to finish rolling; kept outside the raids page, so leaving the page does not drop it.
 * `starting`: the wait is over and the raid request is out, so it can no longer be canceled.
 */
const wait = shallowRef<{ channel: string; starting?: boolean }>()
export const waiting = computed(() => wait.value)
let timer: ReturnType<typeof setTimeout> | undefined

/** Runs `go` after `ms` unless canceled first; `waiting` stays set until `go` settles. */
export function waitThen(channel: string, ms: number, go: () => Promise<unknown>) {
  cancelWait()
  wait.value = { channel }
  timer = setTimeout(async () => {
    timer = undefined
    wait.value = { channel, starting: true }
    try {
      await go()
    } finally {
      wait.value = undefined
    }
  }, ms)
}

/** Drops the wait; false once the raid request is out, which a cancel would race. */
export function cancelWait() {
  if (wait.value?.starting) return false
  clearTimeout(timer)
  timer = undefined
  wait.value = undefined
  return true
}
