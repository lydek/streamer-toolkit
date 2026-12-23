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
