// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import TemplatePicker from './TemplatePicker.vue'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
vi.mock('./liveState', async (original) => ({ ...(await original<typeof import('./liveState')>()), useLiveEvents: () => {} }))
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

it('an answer read before the latest pick never puts the old template back', async () => {
  const ok = (data?: unknown) => ({ data, response: new Response(null, { status: data ? 200 : 204 }) })
  const reads: ((v: unknown) => void)[] = []
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((r) => reads.push(r))) as never)
  vi.spyOn(client, 'PUT').mockImplementation((() => Promise.resolve(ok())) as never)
  const props = { overlay: 'alerts' as const, ids: ['default', 'banner', 'text'], label: (id: string) => id, start: () => [] }
  const w = mount(TemplatePicker, { props, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  reads[0]!(ok({ selected: 'default' }))
  await flushPromises()
  const checked = () => w.findAll<HTMLInputElement>('input[type=radio]').find((r) => r.element.checked)!.element.value
  for (const id of ['banner', 'text']) {
    await w.get(`input[type=radio][value=${id}]`).setValue()
    await flushPromises()
  }
  reads[2]!(ok({ selected: 'text' }))
  await flushPromises()
  reads[1]!(ok({ selected: 'banner' }))
  await flushPromises()
  expect(checked()).toBe('text')
})
