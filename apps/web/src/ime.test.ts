// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { holdComposingEnter } from './ime'

describe('holdComposingEnter', () => {
  const input = document.createElement('input')
  document.body.append(input)
  const seen = vi.fn()
  input.addEventListener('keydown', seen)
  holdComposingEnter()
  afterEach(() => seen.mockClear())

  it('holds the Enter that ends a composition', () => {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', isComposing: true, bubbles: true }))
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', keyCode: 229, bubbles: true }))
    expect(seen).not.toHaveBeenCalled()
  })

  it('lets a plain Enter and other composing keys through', () => {
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'a', isComposing: true, bubbles: true }))
    expect(seen).toHaveBeenCalledTimes(2)
  })
})
