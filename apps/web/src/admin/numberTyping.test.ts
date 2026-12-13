// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import InputNumber from 'openvue/inputnumber'
import { afterEach, describe, expect, it } from 'vitest'
import { numberTypingPt } from './numberTyping'

enableAutoUnmount(afterEach)

function field(props: Record<string, unknown> = {}) {
  const wrapper = mount(InputNumber, {
    props: { modelValue: null, ...props },
    global: { plugins: [[OpenVue, { pt: { inputnumber: numberTypingPt } }]] },
    attachTo: document.body,
  })
  return wrapper.get('input')
}

// Key by key: `setValue` skips the component's keypress handling.
async function type(input: ReturnType<typeof field>, ...keys: string[]) {
  for (const key of keys) {
    await input.trigger('keydown', { key })
    if (key.length === 1) await input.trigger('keypress', { key })
  }
  return input.element.value
}

describe('typing into an integer number field', () => {
  it.each([
    [undefined, '7.5', '7'],
    [0, '1.5', '1'],
    [0, '12.34', '12'],
    [0, '.5', ''],
  ])('drops what follows the decimal sign (max digits %s, "%s")', async (digits, keys, shown) => {
    expect(await type(field({ maxFractionDigits: digits }), ...keys)).toBe(shown)
  })

  it.each([
    ['Backspace', '2'], // the component's own Backspace removed the 7
    ['ArrowLeft', '72'],
  ])('takes digits again after %s', async (key, shown) => {
    expect(await type(field(), ...'7.5', key, '2')).toBe(shown)
  })

  it.each(['focusout', 'pointerdown'])('takes digits again after %s', async (event) => {
    const input = field()
    await type(input, ...'7.')
    await input.trigger(event)
    expect(await type(input, '2')).toBe('72')
  })

  it("follows the field's locale: a German '.' groups thousands", async () => {
    expect(await type(field({ locale: 'de-DE' }), ...'1.000')).toBe('1.000')
    expect(await type(field({ locale: 'de-DE' }), ...'7,5')).toBe('7')
  })
})

describe('typing into a decimal number field', () => {
  it.each([
    ['7.5', '7.5'],
    ['.5', '0.5'],
    ['-.5', '-0.5'],
    ['-0.5', '-0.5'],
  ])('keeps "%s" as %s', async (keys, shown) => {
    expect(await type(field({ maxFractionDigits: 1 }), ...keys)).toBe(shown)
  })

  it('starts from zero when the decimal sign replaces the whole value', async () => {
    const input = field({ modelValue: 12, maxFractionDigits: 1 })
    input.element.setSelectionRange(0, 2)
    expect(await type(input, ...'.5')).toBe('0.5')
  })
})
