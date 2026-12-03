import { afterEach, describe, expect, it, vi } from 'vitest'
import { effectScope, nextTick, ref } from 'vue'
import { contentKeys, useThrottled } from './viewHelpers'

afterEach(() => vi.useRealTimers())

describe('contentKeys', () => {
  it('keys items by content and numbers repeats', () => {
    expect(contentKeys(['a', 'b', 'a'], (x) => x)).toEqual(['a#0', 'b#0', 'a#1'])
    // An item going away keeps the others' keys.
    expect(contentKeys(['b', 'a'], (x) => x)).toEqual(['b#0', 'a#0'])
  })
})

describe('useThrottled', () => {
  it('updates at most once per interval and always ends with the latest value', async () => {
    vi.useFakeTimers()
    const source = ref(0)
    const scope = effectScope()
    const shown = scope.run(() => useThrottled(() => source.value, 3000))!

    source.value = 1
    await nextTick()
    expect(shown.value).toBe(1) // first change is immediate

    source.value = 2
    await nextTick()
    source.value = 3
    await nextTick()
    expect(shown.value).toBe(1)
    vi.advanceTimersByTime(2999)
    expect(shown.value).toBe(1)
    vi.advanceTimersByTime(1)
    expect(shown.value).toBe(3) // trailing update with the latest value

    source.value = 4
    await nextTick()
    vi.advanceTimersByTime(3000)
    expect(shown.value).toBe(4)
    scope.stop()
  })

  it('shows a change at once when the gap drops to none while waiting', async () => {
    vi.useFakeTimers()
    const source = ref(0)
    const gap = ref(3000)
    const scope = effectScope()
    const shown = scope.run(() => useThrottled(() => source.value, () => gap.value))!
    source.value = 1
    await nextTick()
    source.value = 2
    await nextTick()
    expect(shown.value).toBe(1)
    gap.value = 0
    source.value = 3
    await nextTick()
    expect(shown.value).toBe(3)
    scope.stop()
  })
})
