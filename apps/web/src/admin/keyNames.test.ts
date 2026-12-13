import { describe, expect, it } from 'vitest'
import { comboOf, hasModifier, keyNames } from './keyNames'

const press = (code: string, held: Partial<Record<'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey', boolean>> = {}) => ({
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  code,
  ...held,
})

describe('shortcut keys', () => {
  it('spells a press one way and refuses keys that cannot be bound', () => {
    expect(comboOf(press('Digit1', { altKey: true, ctrlKey: true, metaKey: true }))).toBe('Ctrl+Alt+Super+Digit1')
    expect(comboOf(press('Escape', { ctrlKey: true }))).toBeUndefined()
    expect(comboOf(press('ControlLeft', { ctrlKey: true }))).toBeUndefined()
  })

  it('needs Ctrl or Alt, except for F13 to F24', () => {
    expect(['Ctrl+KeyA', 'Alt+F4', 'F13', 'Shift+F24'].map(hasModifier)).toEqual([true, true, true, true])
    expect(['KeyA', 'Shift+KeyA', 'F12'].map(hasModifier)).toEqual([false, false, false])
  })

  it('shows readable names', () => {
    expect(keyNames('Ctrl+Super+ArrowUp')).toEqual(['Ctrl', 'Win', '↑'])
    expect(keyNames('Alt+NumpadAdd')).toEqual(['Alt', 'Num +'])
    expect(keyNames('Alt+Numpad7')).toEqual(['Alt', 'Num 7'])
    expect(keyNames('Ctrl+BracketLeft')).toEqual(['Ctrl', '['])
  })
})
