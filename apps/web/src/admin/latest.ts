/**
 * A read whose answers can come back out of order: only the one asked for last is applied. A superseded one waits for
 * the newest, so what follows it finds the answer on screen; its own failure is dropped, and the newest one's is told by
 * the newest. Without `fail`, a failure rejects.
 */
export function latestOnly<T>(read: () => Promise<T>, apply: (value: T) => unknown, fail?: (error: unknown) => unknown) {
  let asked = 0
  let newest: Promise<void>
  const newer = () => newest.catch(() => {})
  async function run(mine: number): Promise<void> {
    let value: T
    try {
      value = await read()
      if (mine !== asked) return newer()
      await apply(value)
    } catch (error) {
      if (mine !== asked) return newer()
      if (!fail) throw error
      await fail(error)
    }
  }
  return () => (newest = run(++asked))
}

/**
 * Runs `job` now, or once more after the run under way however often it is asked meanwhile. For a control that reports
 * every move (a color picker): one request at a time, and the last value still goes out.
 */
export function oneAtATime(job: () => Promise<unknown>) {
  let running = false
  let again = false
  return async () => {
    again = true
    if (running) return
    running = true
    try {
      while (again) {
        again = false
        await job()
      }
    } finally {
      running = false
    }
  }
}
