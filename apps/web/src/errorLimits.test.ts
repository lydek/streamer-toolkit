import { expect, it } from 'vitest'
// Raw: the i18n plugin compiles locale JSON into functions.
import errorsJson from './locales/zh-TW/errors.json?raw'
import { errorText } from './console/console'
import { ERROR_LIMITS, mb } from './errorLimits'
import { errorMessage } from './i18n'
import limits from './api/limits.json'

const errors = JSON.parse(errorsJson) as { errors: unknown }
const placeholders = (text: string) => [...new Set([...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))].sort()
const message = (code: string) => code.split('.').reduce<unknown>((node, k) => (node as Record<string, unknown>)[k], errors.errors) as string

it.each(Object.entries(ERROR_LIMITS))('fills %s with the limits it names, in the admin window and the console', (code, params) => {
  // Only `port` comes from the Host; every other placeholder is a limit from the table.
  expect(placeholders(message(code)).filter((p) => p !== 'port')).toEqual(Object.keys(params).sort())
  for (const text of [errorMessage(code), errorText(code)]) {
    expect(text).not.toMatch(/[{}]/)
    for (const value of Object.values(params)) expect(text).toContain(String(value))
  }
  expect(errorText(code)).toBe(errorMessage(code))
})

it('shows the numbers from limits.json, in the units the messages use', () => {
  expect(errorMessage('chat.send_invalid')).toBe(`訊息不能是空的，最多 ${limits.chat.messageMax} 字。`)
  expect(errorMessage('music.too_large')).toBe(`檔案超過 ${mb(limits.music.maxBytes)} MB。`)
  expect(errorMessage('sound.combo_too_long')).toBe(`組合的總長度最多 ${limits.sound.comboLengthMaxMs / 1000} 秒。`)
  expect(errorMessage('rehearsal.too_large')).toBe(`劇本超過 ${limits.rehearsal.scriptMaxBytes / 1024} KB。`)
  expect(errorMessage('modes.invalid_volume')).toBe(`音量要在 ${limits.modes.volumeDbMin} 到 ${limits.modes.volumeDbMax} dB 之間。`)
})

it('lets a param from the Host win over the limit', () => {
  expect(errorMessage('console.port_in_use', { port: 4000, max: 5000 })).toContain('4000')
  expect(errorMessage('console.port_in_use', { port: 4000, max: 5000 })).toContain('～5000')
})

it('keeps the sizes whole numbers', () => {
  for (const params of Object.values(ERROR_LIMITS)) for (const v of Object.values(params)) expect(Number.isInteger(v)).toBe(true)
})
