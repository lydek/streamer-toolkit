import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'
import { tickWhile } from './tick'

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

describe('tickWhile', () => {
  it('ticks only while active, and stops with its scope', async () => {
    const now = ref(0)
    const on = ref(false)
    const scope = effectScope()
    scope.run(() => tickWhile(now, () => on.value))
    expect(vi.getTimerCount()).toBe(0)

    on.value = true
    await nextTick()
    expect(vi.getTimerCount()).toBe(1)
    const start = now.value
    vi.advanceTimersByTime(250)
    expect(now.value).toBe(start + 250)

    on.value = false
    await nextTick()
    expect(vi.getTimerCount()).toBe(0)

    on.value = true
    await nextTick()
    scope.stop()
    expect(vi.getTimerCount()).toBe(0)
  })

  it('stops by itself once what it counts down to has passed', async () => {
    const now = ref(Date.now())
    const end = Date.now() + 600
    const scope = effectScope()
    scope.run(() => tickWhile(now, () => now.value < end))
    expect(vi.getTimerCount()).toBe(1)
    vi.advanceTimersByTime(750)
    await nextTick()
    expect(vi.getTimerCount()).toBe(0)
    scope.stop()
  })
})
