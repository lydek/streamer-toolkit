import { expect, it } from 'vitest'
import { i18n } from '../i18n'
import { lastSungText } from './lastSung'

const t = i18n.global.t
const now = new Date(2026, 11, 8, 0, 10).getTime()
const at = (ms: number) => new Date(now - ms).toISOString()
const HOUR = 3_600_000

it('counts whole days since, so a song sung last night is still 今天 after midnight', () => {
  expect(lastSungText(null, now)).toBe(t('songList.never'))
  // 23:50 yesterday, read at 00:10.
  expect(lastSungText(at(20 * 60_000), now)).toBe(t('songList.today'))
  expect(lastSungText(at(23 * HOUR), now)).toBe(t('songList.today'))
  expect(lastSungText(at(24 * HOUR), now)).toBe(t('songList.daysAgo', { n: 1 }))
  expect(lastSungText(at(5 * 24 * HOUR + HOUR), now)).toBe(t('songList.daysAgo', { n: 5 }))
})
