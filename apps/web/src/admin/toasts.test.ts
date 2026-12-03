import { expect, describe, it } from 'vitest'
import { errorToast, successToast, warnToast } from './toasts'

describe('toasts', () => {
  it('dismisses every toast by itself, failures and warnings later than success', () => {
    expect(successToast('ok').life).toBeGreaterThan(0)
    expect(errorToast('no').life).toBeGreaterThan(successToast('ok').life)
    expect(warnToast('hm').life).toBeGreaterThan(successToast('ok').life)
  })
})
