// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastEventBus from 'openvue/toasteventbus'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import ToastLayer from './ToastLayer.vue'
import { errorToast } from './toasts'

const global = { plugins: [OpenVue, i18n] }

it('draws at most four toasts, and the same message once with its count', async () => {
  const w = mount(ToastLayer, { global, attachTo: document.body })
  await flushPromises()
  const texts = () => (w.findComponent({ name: 'Toast' }).vm as unknown as { messages: { summary: string }[] }).messages.map((m) => m.summary)
  for (let i = 0; i < 30; i++) ToastEventBus.emit('add', errorToast('存不進去'))
  expect(texts()).toEqual(['存不進去（×30）'])
  for (const summary of ['a', 'b', 'c', 'd']) ToastEventBus.emit('add', errorToast(summary))
  expect(texts()).toEqual(['a', 'b', 'c', 'd'])
  w.unmount()
})

it('says what kind of message each is before its words', async () => {
  const w = mount(ToastLayer, { global, attachTo: document.body })
  await flushPromises()
  const kinds = { success: '完成', info: '提示', warn: '注意', error: '失敗' }
  for (const severity of Object.keys(kinds)) ToastEventBus.emit('add', { severity, summary: '已儲存。', life: 9000 })
  await flushPromises()
  const drawn = [...document.querySelectorAll('.p-toast-message[role="alert"]')]
  expect(drawn.map((m) => [m.querySelector('.p-toast-summary')!.textContent, m.querySelector('.p-toast-detail')!.textContent])).toEqual(
    Object.values(kinds).map((kind) => [kind, '已儲存。']),
  )
  expect(drawn.every((m) => m.querySelector('.p-toast-message-icon.pi')?.getAttribute('aria-hidden') === 'true')).toBe(true)
  w.unmount()
})

afterEach(() => {
  vi.restoreAllMocks()
  for (const k of ['showPopover', 'hidePopover']) Reflect.deleteProperty(HTMLElement.prototype, k)
  document.body.innerHTML = ''
})

// jsdom has no popovers: the test gives the element the two calls the layer makes.
function stubPopover() {
  const show = vi.fn()
  Object.assign(HTMLElement.prototype, { showPopover: show, hidePopover: vi.fn() })
  return show
}

it('shows the toasts as a popover once mounted', async () => {
  const show = stubPopover()
  const w = mount(ToastLayer, { global, attachTo: document.body })
  await flushPromises()
  expect(show).toHaveBeenCalledTimes(1)
  w.unmount()
})
