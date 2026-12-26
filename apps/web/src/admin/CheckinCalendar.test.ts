// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import DatePicker from 'openvue/datepicker'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import CheckinCalendar from './CheckinCalendar.vue'

const t = i18n.global.t
const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const refused = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 500 }) })
const viewer = { id: 'v1', user_login: 'ann', user_name: 'Ann', total: 3, available: 3, stamps: 3, card_slots: 10, last_check_in: '2026-11-15' }
let days: string[]
const get = vi.fn(() => ok({ days }))
const post = vi.fn((): Promise<unknown> => ok({ added: 2 }))

beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
beforeEach(() => {
  days = ['2026-10-30', '2026-11-15']
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.useFakeTimers({ toFake: ['Date'], now: new Date(2026, 10, 20, 12) })
  vi.spyOn(client, 'GET').mockImplementation(get as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

async function open() {
  const w = mount(CheckinCalendar, { props: { today: '2026-11-20' }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  w.vm.open(viewer)
  await flushPromises()
  const day = (n: number) => w.findAll('.p-datepicker-day-cell:not(.p-datepicker-other-month) .p-datepicker-day').find((d) => d.text() === String(n))!
  const send = () => w.findAll('.sheet-actions button')[1]!
  return { w, day, send }
}

it('rings the days with a check-in, and registers the others picked in one request', async () => {
  const { w, day, send } = await open()
  expect(get).toHaveBeenCalledWith('/api/admin/checkin/viewers/{id}/check-ins', { params: { path: { id: 'v1' } } })
  expect(w.findAll('.checked').map((d) => d.text())).toContain('15')
  expect(send().text()).toBe(t('checkin.backfill.pick'))
  expect(send().attributes('disabled')).toBeDefined()
  // Neither one that has a check-in nor one to come can be picked.
  for (const n of [15, 21, 12, 10]) await day(n).trigger('click')
  expect(send().text()).toBe(t('checkin.backfill.register', { n: 2 }))
  await send().trigger('click')
  await flushPromises()
  expect(post.mock.calls).toEqual([
    ['/api/admin/checkin/viewers/{id}/check-ins', { params: { path: { id: 'v1' } }, body: { dates: ['2026-11-10', '2026-11-12'] } }],
  ])
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('checkin.backfill.done', { name: 'Ann', n: 2 }) }))
  expect(w.emitted('saved')).toHaveLength(1)
  expect(w.find('h2').exists()).toBe(false)
})

it('keeps the picked days when the Host refuses, and says why', async () => {
  const { w, day, send } = await open()
  await day(12).trigger('click')
  post.mockReturnValueOnce(refused('checkin.storage_failed'))
  await send().trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.checkin.storage_failed') }))
  expect(send().text()).toBe(t('checkin.backfill.register', { n: 1 }))
  expect(w.emitted('saved')).toBeUndefined()
})

it('lets go of a picked day that is checked in meanwhile, and stays on the month shown', async () => {
  const { w, day, send } = await open()
  await day(12).trigger('click')
  await day(10).trigger('click')
  await w.get('.p-datepicker-prev-button').trigger('click')
  days = [...days, '2026-11-12']
  w.vm.refresh()
  await flushPromises()
  expect(send().text()).toBe(t('checkin.backfill.register', { n: 1 }))
  expect((w.getComponent(DatePicker).vm as unknown as { currentMonth: number }).currentMonth).toBe(9)
})

it('stays on the month shown when another viewer checks in, and when the business day moves on', async () => {
  const { w } = await open()
  const month = () => (w.getComponent(DatePicker).vm as unknown as { currentMonth: number }).currentMonth
  await w.get('.p-datepicker-prev-button').trigger('click')
  expect(month()).toBe(9)
  w.vm.refresh()
  await flushPromises()
  expect(month()).toBe(9)
  await w.setProps({ today: '2026-11-21' })
  await flushPromises()
  expect(month()).toBe(9)
})

it('offers no calendar while the days could not be read, and reads them again on request', async () => {
  get.mockReturnValueOnce(refused('checkin.storage_failed') as never)
  const { w } = await open()
  expect(w.findComponent(DatePicker).exists()).toBe(false)
  await w.get('[role="alert"] button').trigger('click')
  await flushPromises()
  expect(w.findComponent(DatePicker).exists()).toBe(true)
})
