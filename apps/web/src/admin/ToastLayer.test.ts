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
