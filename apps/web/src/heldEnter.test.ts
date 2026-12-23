// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { ignoreHeldEnter } from './heldEnter'

it('lets the first Enter press a button or send a form, not the ones that come from holding it down', () => {
  ignoreHeldEnter()
  document.body.innerHTML = '<button><i></i></button><input><textarea></textarea>'
  // `dispatchEvent` gives false once the default, here the press, is prevented.
  const press = (on: string, init: KeyboardEventInit) => document.querySelector(on)!.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }))
  expect(press('button', { key: 'Enter' })).toBe(true)
  expect(press('button', { key: 'Enter', repeat: true })).toBe(false)
  expect(press('i', { key: 'Enter', repeat: true })).toBe(false)
  expect(press('input', { key: 'Enter' })).toBe(true)
  expect(press('input', { key: 'Enter', repeat: true })).toBe(false)
  // A box that sends by its own handler: once per press.
  let sent = 0
  document.querySelector('input')!.addEventListener('keydown', () => sent++)
  for (const repeat of [false, true, true, false, true]) press('input', { key: 'Enter', repeat })
  expect(sent).toBe(2)
  // Held arrows still move, and new lines are still typed.
  expect(press('button', { key: 'ArrowDown', repeat: true })).toBe(true)
  expect(press('textarea', { key: 'Enter', repeat: true })).toBe(true)
})
