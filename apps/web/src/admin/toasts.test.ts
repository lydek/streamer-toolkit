import { expect, describe, it } from 'vitest'
import { cappedToasts, errorToast, infoToast, successToast, warnToast } from './toasts'

describe('toasts', () => {
  it('dismisses every toast by itself, failures and warnings later than success', () => {
    expect(successToast('ok').life).toBeGreaterThan(0)
    expect(errorToast('no').life).toBeGreaterThan(successToast('ok').life)
    expect(warnToast('hm').life).toBeGreaterThan(successToast('ok').life)
  })
})

describe('cappedToasts', () => {
  const label = (summary: string, n: number) => `${summary} (x${n})`
  // One at a time, as the Toast receives them.
  const show = (messages: object[]) => messages.reduce<ReturnType<typeof errorToast>[]>((list, m) => cappedToasts([...list, m as never], label), [])

  it('keeps one toast for the same message, counting it', () => {
    const list = show(Array.from({ length: 30 }, (_, id) => ({ ...errorToast('failed'), id })))
    expect(list).toHaveLength(1)
    expect(list[0]).toMatchObject({ summary: 'failed (x30)', id: 29, life: 8000 })
  })

  it('moves a repeated message after the ones that came between', () => {
    expect(show([errorToast('a'), errorToast('b'), errorToast('a')]).map((m) => m.summary)).toEqual(['b', 'a (x2)'])
  })

  it('counts several that arrive together', () => {
    const list = cappedToasts([errorToast('a'), errorToast('a'), errorToast('a')], label)
    expect(list.map((m) => m.summary)).toEqual(['a (x3)'])
  })

  it('keeps messages of another severity or text apart', () => {
    expect(show([errorToast('a'), infoToast('a') as never, errorToast('b')])).toHaveLength(3)
  })

  it('drops the oldest past four', () => {
    expect(show(['a', 'b', 'c', 'd', 'e', 'f'].map(errorToast)).map((m) => m.summary)).toEqual(['c', 'd', 'e', 'f'])
  })

  it('answers the same list when there is nothing to do', () => {
    const list = [errorToast('a'), errorToast('b')]
    expect(cappedToasts(list, label)).toBe(list)
  })
})
