// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import AutoComplete from 'openvue/autocomplete'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { h, nextTick, ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import ViewerInput from './ViewerInput.vue'

const viewer = (login: string, display_name: string) => ({ login, display_name })
const ok = (data: unknown) => Promise.resolve({ data, response: new Response() })

enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

const open = (props = {}) => mount(ViewerInput, { props: { modelValue: '', ...props }, global: { plugins: [i18n, OpenVue] } })
async function ask(w: ReturnType<typeof open>, query: string) {
  w.findComponent(AutoComplete).vm.$emit('complete', { query })
  await flushPromises()
  return w.findComponent(AutoComplete).props('suggestions')
}

it('offers the viewers seen, by account or by name, without the ones left out', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation((() => ok({ items: [viewer('fish', '小魚'), viewer('troll', '小黑'), viewer('cat', 'Cat')] })) as never)
  expect(await ask(open({ without: ['Troll'] }), ' @小 ')).toEqual(['fish', 'cat'])
  expect(get).toHaveBeenCalledWith('/api/admin/viewers', { params: { query: { search: '小', limit: 9 } } })
  expect(await ask(open({ fill: 'display_name', without: ['小黑'] }), '')).toEqual(['小魚', 'Cat'])
})

it('shows only the latest answer, and nothing when the viewers cannot be read', async () => {
  const answers: ((v: unknown) => void)[] = []
  const get = vi.spyOn(client, 'GET').mockImplementation((() => new Promise((resolve) => answers.push(resolve))) as never)
  const w = open()
  await ask(w, 'f')
  await ask(w, 'fi')
  answers[1]!(await ok({ items: [viewer('fish', '小魚')] }))
  answers[0]!(await ok({ items: [viewer('fox', 'Fox')] }))
  await flushPromises()
  expect(w.findComponent(AutoComplete).props('suggestions')).toEqual(['fish'])
  get.mockImplementation((() => Promise.reject(new Error('down'))) as never)
  expect(await ask(w, 'x')).toEqual([])
})

it('keeps only the viewers that match as soon as the text changes, so a quick Enter never picks another one', async () => {
  vi.spyOn(client, 'GET').mockImplementation((() => ok({ items: [viewer('fish', '小魚'), viewer('bobby', '阿寶')] })) as never)
  const w = open()
  await ask(w, '')
  const list = w.findComponent(AutoComplete)
  // Before OpenVue asks about the new text.
  await list.vm.$emit('update:modelValue', '@Bob')
  await w.setProps({ modelValue: '@Bob' })
  expect(list.props('suggestions')).toEqual(['bobby'])
  await w.setProps({ modelValue: 'nobody' })
  expect(list.props('suggestions')).toEqual([])
})

it('drops an answer that comes after the field was left', async () => {
  let answer!: (v: unknown) => void
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((resolve) => (answer = resolve))) as never)
  const w = open()
  await w.get('input').trigger('focus')
  await w.get('input').trigger('blur')
  answer(await ok({ items: [viewer('fish', '小魚')] }))
  await flushPromises()
  expect(w.findComponent(AutoComplete).props('suggestions')).toEqual([])
})

it('empties the box when the one picked is taken over, also with nothing typed before', async () => {
  vi.spyOn(client, 'GET').mockImplementation((() => ok({ items: [viewer('fish', '小魚')] })) as never)
  const taken: string[] = []
  const name = ref('')
  const pick = () => {
    taken.push(name.value)
    name.value = ''
  }
  const w = mount(
    { render: () => h(ViewerInput, { modelValue: name.value, 'onUpdate:modelValue': (v: string) => (name.value = v), onPick: pick }) },
    { global: { plugins: [i18n, OpenVue] }, attachTo: document.body },
  )
  await w.get('input').trigger('focus')
  await flushPromises()
  await w.get('input').trigger('keydown', { code: 'ArrowDown' })
  await w.get('input').trigger('keydown', { code: 'Enter' })
  await flushPromises()
  expect(taken).toEqual(['fish'])
  expect(w.get('input').element.value).toBe('')
})

it('closes its own list on Esc, and leaves the next Esc to the dialog', async () => {
  const w = open()
  const list = w.findComponent(AutoComplete)
  const esc = () => {
    const event = new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true, cancelable: true })
    w.get('input').element.dispatchEvent(event)
    return event.defaultPrevented
  }
  list.vm.$emit('show')
  expect(esc()).toBe(true)
  list.vm.$emit('hide')
  expect(esc()).toBe(false)
})

it('has room for the longest account with its @', () => {
  expect(open().get('input').attributes('maxlength')).toBe('26')
})

it('asks nothing for a name the form took over and emptied, but still searches what is typed next', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation((() => ok({ items: [viewer('fish', '小魚')] })) as never)
  const name = ref('')
  const w = mount(
    { render: () => h(ViewerInput, { modelValue: name.value, 'onUpdate:modelValue': (v: string) => (name.value = v) }) },
    { global: { plugins: [i18n, OpenVue] }, attachTo: document.body },
  )
  const input = w.get('input')
  await input.trigger('focus')
  await flushPromises()
  get.mockClear()
  vi.useFakeTimers()
  await input.setValue('fi')
  // Enter: the form adds the name and empties the field.
  name.value = ''
  await nextTick()
  vi.runAllTimers()
  expect(get).not.toHaveBeenCalled()
  await input.setValue('fi')
  vi.runAllTimers()
  vi.useRealTimers()
  await flushPromises()
  expect(get).toHaveBeenCalledTimes(1)
})

it('does not open its list again for a search still waiting when a viewer is picked', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation((() => ok({ items: [viewer('fish', '小魚'), viewer('fisher', '釣客')] })) as never)
  const name = ref('')
  const w = mount(
    { render: () => h(ViewerInput, { modelValue: name.value, 'onUpdate:modelValue': (v: string) => (name.value = v) }) },
    { global: { plugins: [i18n, OpenVue] }, attachTo: document.body },
  )
  const input = w.get('input')
  await input.trigger('focus')
  await flushPromises()
  vi.useFakeTimers()
  await input.setValue('fi')
  await input.trigger('keydown', { code: 'ArrowDown' })
  await input.trigger('keydown', { code: 'Enter' })
  vi.runAllTimers()
  vi.useRealTimers()
  await flushPromises()
  expect(name.value).toBe('fish')
  expect(get).toHaveBeenCalledTimes(1)
  expect(document.querySelector('[role="option"]')).toBeNull()
})
