import { afterEach, describe, expect, it } from 'vitest'
import { formatClock, formatDayClock, formatNumber } from './format'
import { i18n } from './overlay/i18n'

afterEach(() => void (i18n.global.locale.value = 'zh-TW'))

describe('locale formatting', () => {
  it('groups a number', () => {
    expect(formatNumber(1234567)).toBe('1,234,567')
  })

  it('writes a time on the 24-hour clock', () => {
    const at = new Date(2026, 0, 5, 0, 5)
    expect(formatClock(at)).toBe('00:05')
    expect(formatDayClock(at)).toBe('1/5\u200900:05')
    expect(formatClock(new Date(2026, 0, 5, 23, 40).toISOString())).toBe('23:40')
  })

  it('follows the current locale', () => {
    ;(i18n.global.locale as { value: string }).value = 'de-DE'
    expect(formatNumber(1234567)).toBe('1.234.567')
  })
})
