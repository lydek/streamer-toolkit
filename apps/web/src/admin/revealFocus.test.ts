// @vitest-environment jsdom
import { expect, it, vi } from 'vitest'
import { revealFocus } from './revealFocus'

it('scrolls the new item into view and focuses it, also a row that is not focusable on its own', async () => {
  const row = document.createElement('li')
  row.scrollIntoView = vi.fn()
  document.body.append(row)
  await revealFocus(() => row)
  expect(row.scrollIntoView).toHaveBeenCalledWith({ block: 'center' })
  expect(document.activeElement).toBe(row)

  const button = document.createElement('button')
  document.body.append(button)
  await revealFocus(() => button)
  expect(document.activeElement).toBe(button)
  expect(button.hasAttribute('tabindex')).toBe(false)

  await revealFocus(() => null)
  expect(document.activeElement).toBe(button)
})
