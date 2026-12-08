// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import ToastLayer from './ToastLayer.vue'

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
  const w = mount(ToastLayer, { global: { plugins: [OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(show).toHaveBeenCalledTimes(1)
  w.unmount()
})
