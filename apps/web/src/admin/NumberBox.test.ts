// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import NumberBox from './NumberBox.vue'

enableAutoUnmount(afterEach)

/** A box holding 5 whose saves end when the test says so. */
function box() {
  const ends: (() => void)[] = []
  const save = vi.fn<(value: number) => Promise<void>>(() => new Promise((done) => ends.push(done)))
  const w = mount(NumberBox, {
    props: { modelValue: 5, save },
    attrs: { 'input-id': 'n', min: 0, 'aria-label': 'N', class: 'mine' },
    global: { plugins: [OpenVue] },
    attachTo: document.body,
  })
  const input = w.get<HTMLInputElement>('#n')
  const type = async (value: string) => {
    await input.setValue(value)
    await input.trigger('keydown', { code: 'Enter' })
    await flushPromises()
  }
  return { w, input, shown: () => input.element.value, type, save, ends }
}

it("passes what it is given on to OpenVue's box, and says a number once for Enter and leaving", async () => {
  const { w, input, type, save } = box()
  expect(w.classes()).toContain('mine')
  expect(input.attributes('aria-label')).toBe('N')
  await type('8')
  await input.trigger('blur')
  await flushPromises()
  expect(w.emitted('update:modelValue')).toEqual([[8]])
  expect(save.mock.calls).toEqual([[8]])
  expect(w.emitted('blur')).toHaveLength(1)
})

it('goes back to its number when cleared, saying nothing and keeping the focus', async () => {
  const { w, input, shown, type } = box()
  input.element.focus()
  await type('')
  expect(shown()).toBe('5')
  expect(document.activeElement).toBe(input.element)
  await input.trigger('blur')
  await flushPromises()
  expect(shown()).toBe('5')
  expect(w.emitted('update:modelValue')).toBeUndefined()
})

it('shows a typed number until its save is done, then the number there is', async () => {
  const { w, shown, type, ends } = box()
  await type('8')
  expect(shown()).toBe('8')
  // Refused: the value stays 5.
  ends[0]!()
  await flushPromises()
  expect(shown()).toBe('5')

  await type('8')
  await w.setProps({ modelValue: 8 })
  ends[1]!()
  await flushPromises()
  expect(shown()).toBe('8')
})

it('keeps the last number typed while an earlier one is saved', async () => {
  const { w, input, shown, type, save, ends } = box()
  await type('8')
  await type('')
  await input.trigger('blur')
  await flushPromises()
  expect(shown()).toBe('8')
  await type('9')
  ends[0]!()
  await w.setProps({ modelValue: 8 })
  await flushPromises()
  expect(shown()).toBe('9')
  await w.setProps({ modelValue: 9 })
  ends[1]!()
  await flushPromises()
  expect(shown()).toBe('9')
  expect(save.mock.calls).toEqual([[8], [9]])
})

it('takes no number too long to hold', async () => {
  const { shown, type, save } = box()
  await type('9007199254740993')
  expect(shown()).toBe('5')
  expect(save).not.toHaveBeenCalled()
})
