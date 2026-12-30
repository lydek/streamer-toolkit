// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import TemplatePicker from './TemplatePicker.vue'

const live = vi.hoisted(() => ({ on: undefined as unknown as (msg: unknown) => void }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
vi.mock('./liveState', async (original) => ({ ...(await original<typeof import('./liveState')>()), useLiveEvents: (_: number, on: typeof live.on) => void (live.on = on) }))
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

it('shows the template in use again when its row is clicked while another is previewed', async () => {
  vi.spyOn(client, 'GET').mockResolvedValue({ data: { selected: 'default' }, response: new Response() } as never)
  const props = { overlay: 'alerts' as const, ids: ['default', 'banner'], label: (id: string) => id, start: () => [] }
  const w = mount(TemplatePicker, { props, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await w.findAll('.row')[1]!.get('button').trigger('click')
  expect(w.get('.row.viewing').text()).toContain('banner')
  await w.findAll('.row')[0]!.get('label').trigger('click')
  expect(w.get('.row.viewing').text()).toContain('default')
})

it('follows the template in use after its own row was clicked', async () => {
  const read = vi.spyOn(client, 'GET').mockResolvedValue({ data: { selected: 'default' }, response: new Response() } as never)
  const props = { overlay: 'alerts' as const, ids: ['default', 'banner'], label: (id: string) => id, start: () => [] }
  const w = mount(TemplatePicker, { props, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await w.findAll('.row')[0]!.get('label').trigger('click')
  read.mockResolvedValue({ data: { selected: 'banner' }, response: new Response() } as never)
  live.on({ type: 'template.changed', payload: { overlay: 'alerts' } })
  await flushPromises()
  expect(w.get('.row.viewing').text()).toContain('banner')
})
