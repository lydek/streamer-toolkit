// @vitest-environment jsdom
import { expect, test, vi } from 'vitest'
import { revealAdded } from './revealAdded'

test('focuses and scrolls to the added item, and does nothing when it is not there', () => {
  document.body.innerHTML = '<button data-added="a">a</button>'
  const el = document.querySelector('button')!
  el.scrollIntoView = vi.fn()
  revealAdded('[data-added="missing"]')
  expect(el.scrollIntoView).not.toHaveBeenCalled()
  revealAdded('[data-added="a"]')
  expect(document.activeElement).toBe(el)
  expect(el.scrollIntoView).toHaveBeenCalledOnce()
})
