import { onScopeDispose, type Ref, watch } from 'vue'

/**
 * Sets `now` to the time every 250 ms while `active()` says something on screen depends on it (a countdown, a result
 * that times out, a warning waiting for its delay), and not otherwise; stops with the component.
 */
export function tickWhile(now: Ref<number>, active: () => boolean, everyMs = 250) {
  let timer: ReturnType<typeof setInterval> | undefined
  const stop = () => {
    clearInterval(timer)
    timer = undefined
  }
  watch(
    active,
    (on) => {
      if (!on) return stop()
      if (timer) return
      now.value = Date.now()
      timer = setInterval(() => (now.value = Date.now()), everyMs)
    },
    { immediate: true },
  )
  onScopeDispose(stop)
}
