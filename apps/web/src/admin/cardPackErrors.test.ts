import { expect, it } from 'vitest'
import { errorMessage } from '../i18n'
import errors from '../locales/zh-TW/errors.json'

// The Host's refusal of a pack zip carries only `detail` and, for a limit, `max` (crates/host/src/card_packs.rs).
it('words every card pack refusal with no placeholder left over', () => {
  for (const reason of Object.keys(errors.errors.card_pack)) {
    const text = errorMessage(`card_pack.${reason}`, { detail: 'fx/a.css', max: 200 })
    expect(text).not.toContain('{')
    expect(text).not.toContain(`card_pack.${reason}`)
  }
  expect(errorMessage('card_pack.too_many_files', { detail: '', max: 200 })).toBe('動畫包超過 200 個檔案。')
  expect(errorMessage('card_pack.missing_file', { detail: 'index.html' })).toBe('動畫包缺少 index.html。')
})
