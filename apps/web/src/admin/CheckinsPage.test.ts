// @vitest-environment jsdom
import { type VueWrapper, enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import DatePicker from 'openvue/datepicker'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { testRouter } from './testRouter'
import { i18n } from '../i18n'
import CheckinsPage from './CheckinsPage.vue'
import { localDate } from './checkins'

const t = i18n.global.t

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
const viewer = { id: 'v1', user_login: 'ann', user_name: 'Ann', total: 3, available: 3, stamps: 3, card_slots: 10, last_check_in: null }

enableAutoUnmount(afterEach)

beforeAll(() => {
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
})
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['Date'] })
  vi.stubGlobal('WebSocket', class { close() {} })
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  client.GET.mockResolvedValue(ok({ items: [viewer], total: 1 }))
  client.POST.mockResolvedValue(ok({ added: 1 }))
  toastAdd.mockReset()
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

/** The last day the back-fill calendar offers, once it is opened from the first row. */
async function lastDay(wrapper: VueWrapper) {
  await wrapper.get(`button[aria-label='${t('checkin.backfill.for', { name: 'Ann' })}']`).trigger('click')
  await flushPromises()
  return localDate(wrapper.getComponent(DatePicker).props('maxDate') as Date)
}

describe('CheckinsPage', () => {
  it('says how many chat check-ins could not be stored, which the list cannot show', async () => {
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    let wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.find('[role="alert"]').exists()).toBe(false)
    wrapper.unmount()

    client.GET.mockResolvedValue(ok({ items: [viewer], total: 1, failed_writes: 2 }))
    wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.get('[role="alert"]').text()).toBe(i18n.global.t('checkin.page.writeFailed', { n: 2 }))
  })

  it('keeps the last row while its list is in use, though the list has nothing any more', async () => {
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    await wrapper.get('.viewers tbody tr').trigger('pointermove')
    client.GET.mockResolvedValue(ok({ items: [], total: 0 }))
    await wrapper.get('.viewers tbody button').trigger('click')
    await flushPromises()
    expect(wrapper.findAll('.viewers tbody tr')).toHaveLength(1)
    document.body.click()
    await flushPromises()
    expect(wrapper.find('.viewers').exists()).toBe(false)
  })

  it('sorts at once with the mouse on the rows, and gives the pressed button its focus back', async () => {
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const other = { ...viewer, id: 'v2', user_login: 'ben', user_name: 'Ben' }
    client.GET.mockResolvedValue(ok({ items: [other, viewer], total: 2 }))
    await wrapper.get('.viewers th button').trigger('click')
    await wrapper.get('.viewers tbody tr').trigger('pointermove')
    await flushPromises()
    expect(wrapper.findAll('.viewers tbody .name').map((n) => n.text())).toEqual(['Ben', 'Ann'])

    // A browser drops the focus of a button once it is disabled; jsdom does not.
    client.POST.mockImplementation(async () => {
      await nextTick()
      ;(document.activeElement as HTMLElement).blur()
      return ok({ added: 1 })
    })
    const register = wrapper.get<HTMLElement>('.viewers tbody button').element
    register.focus()
    register.click()
    await flushPromises()
    expect(document.activeElement).toBe(register)
  })

  it('shows the login only when it differs from the display name by more than case', async () => {
    const others = [
      { ...viewer, id: 'v2', user_login: 'akai', user_name: 'Akai' },
      { ...viewer, id: 'v3', user_login: 'akai_tw', user_name: '阿凱' },
    ]
    client.GET.mockResolvedValue(ok({ items: others, total: 2 }))
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.findAll('.viewers .name').map((n) => n.text())).toEqual(['Akai', '阿凱 akai_tw'])
  })

  it('caps the date at the business day in the check-in time zone as soon as the page opens', async () => {
    // 12:00 UTC is already 11-29 02:00 at UTC+14, while it is 11-28 in UTC and in Taipei.
    vi.setSystemTime(new Date('2026-11-28T12:00:00Z'))
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/checkin/settings'
        ? ok({ time_zone: 'Pacific/Kiritimati', reset_hour: 0, command: '!checkin', allowed: 'everyone', card_slots: 10 })
        : ok({ items: [viewer], total: 1, days: [] }),
    )
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(await lastDay(wrapper)).toBe('2026-11-29')
  })

  it('keeps today open when the last check-in date is today, since an imported date never blocks the day', async () => {
    vi.setSystemTime(new Date(2026, 10, 17, 12, 0, 0))
    client.GET.mockResolvedValue(ok({ items: [{ ...viewer, last_check_in: '2026-11-17' }], total: 1 }))
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    const today = wrapper.findAll('button').find((b) => b.text() === t('checkin.page.registerToday'))!
    expect(today.attributes('disabled')).toBeUndefined()
    await today.trigger('click')
    await flushPromises()
    expect(client.POST.mock.calls[0][1].body).toEqual({ dates: [] })
  })

  it('registers the day it is when clicked, even if the page opened before midnight', async () => {
    client.GET.mockResolvedValue(ok({ items: [viewer], total: 1, days: [] }))
    vi.setSystemTime(new Date(2026, 10, 17, 23, 59, 30))
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(await lastDay(wrapper)).toBe('2026-11-17')

    vi.setSystemTime(new Date(2026, 10, 18, 0, 0, 30))
    const button = wrapper.findAll('button').find((b) => b.text() === i18n.global.t('checkin.page.registerToday'))!
    await button.trigger('click')
    await flushPromises()

    expect(client.POST.mock.calls[0][1].body).toEqual({ dates: [] })
    expect(toastAdd.mock.calls[0][0].summary).toBe(
      i18n.global.t('checkin.page.registered', { name: 'Ann', date: '2026-11-18' }),
    )
    expect(await lastDay(wrapper)).toBe('2026-11-18')
  })

  it('pushes a viewer’s card to the screen and hides the card on screen', async () => {
    client.POST.mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) })
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    await wrapper.get(`button[aria-label='${t('checkin.push.showFor', { name: 'Ann' })}']`).trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/checkin/viewers/{id}/card', { params: { path: { id: 'v1' } } })
    await wrapper.findAll('button').find((b) => b.text() === t('checkin.push.hide'))!.trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/checkin/card/hide')
  })

  it('deducts stamps with an optional reason and lists the change', async () => {
    // jsdom has no modal dialogs: open and close them by the attribute, firing close like a browser.
    HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
      this.setAttribute('open', '')
    }
    HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
      this.removeAttribute('open')
      this.dispatchEvent(new Event('close'))
    }
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/checkin/deductions'
        ? ok([{ id: 'd1', viewer_id: 'v1', user_name: 'Ann', amount: 2, reason: '換一首歌', deducted_at: '2026-11-22T12:00:00.000Z' }])
        : ok({ items: [viewer], total: 1 }),
    )
    client.POST.mockResolvedValue(ok({ available: 1 }))
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    // The 可用印章 column.
    expect(wrapper.findAll('tbody td')[1].text()).toBe('3')
    expect(wrapper.text()).toContain(t('checkin.deduct.logLine', { name: 'Ann', n: 2 }))

    const open = async () => {
      await wrapper.get(`button[aria-label='${t('checkin.deduct.for', { name: 'Ann' })}']`).trigger('click')
      await flushPromises()
    }
    // Esc cancels: nothing is sent, and the next opening starts empty.
    await open()
    await wrapper.get('#deduct-reason').setValue('typed then cancelled')
    wrapper.get<HTMLDialogElement>('dialog.deduct').element.close()
    await flushPromises()
    await open()
    expect(wrapper.get<HTMLInputElement>('#deduct-reason').element.value).toBe('')
    expect(client.POST).not.toHaveBeenCalled()

    const amount = wrapper.get('#deduct-amount')
    await amount.setValue('2')
    await amount.trigger('blur')
    await wrapper.get('#deduct-reason').setValue('換一首歌')
    await wrapper.get('dialog.deduct form').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/checkin/viewers/{id}/deductions', {
      params: { path: { id: 'v1' } },
      body: { amount: 2, reason: '換一首歌' },
    })
    expect(toastAdd.mock.calls.at(-1)?.[0].summary).toBe(t('checkin.deduct.done', { name: 'Ann', n: 2, left: 1 }))
  })

  it('gives the open deduction form the numbers as they are after a refusal', async () => {
    HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
      this.setAttribute('open', '')
    }
    let available = 3
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/checkin/deductions' ? ok([]) : ok({ items: [{ ...viewer, available }], total: 1 }),
    )
    client.POST.mockImplementation(async () => {
      available = 1
      return { error: { code: 'checkin.not_enough_stamps' }, response: new Response(null, { status: 409 }) }
    })
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    await wrapper.get(`button[aria-label='${t('checkin.deduct.for', { name: 'Ann' })}']`).trigger('click')
    await wrapper.get('dialog.deduct form').trigger('submit')
    await flushPromises()
    expect(wrapper.get('dialog.deduct').text()).toContain(t('checkin.deduct.available', { n: 1 }))
  })

  it('draws the card from its slot setting: a dot a slot up to 20, a bar above, and the stamps on it', async () => {
    const rows = [
      { ...viewer, id: 'a', user_name: 'A', user_login: 'a', stamps: 1, card_slots: 1 },
      { ...viewer, id: 'b', user_name: 'B', user_login: 'b', stamps: 20, card_slots: 20, available: 0 },
      { ...viewer, id: 'c', user_name: 'C', user_login: 'c', stamps: 7, card_slots: 21 },
      { ...viewer, id: 'd', user_name: 'D', user_login: 'd', stamps: 50, card_slots: 100 },
    ]
    client.GET.mockImplementation((path: string) => Promise.resolve(ok(path.includes('deductions') ? [] : { items: rows, total: 4 })))
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    const cards = wrapper.findAll('.card-progress')
    expect(cards.map((c) => c.text())).toEqual(['1/1', '20/20', '7/21', '50/100'])
    expect(cards.map((c) => [c.findAll('.dots i').length, c.findAll('.dots i.on').length, c.find('.bar').exists()])).toEqual([
      [1, 1, false],
      [20, 20, false],
      [0, 0, true],
      [0, 0, true],
    ])
    expect(cards[3].get('.bar i').attributes('style')).toContain('width: 50%')
    // Stamps come from the lifetime count, never from what is left to spend (B has none left, its card is full).
    expect(wrapper.findAll('tbody tr')[1].findAll('td')[1].text()).toBe('0')
  })
})

describe('CheckinsPage header', () => {
  it('reads today’s count again when the page comes back on a new day', async () => {
    vi.setSystemTime(new Date(2026, 10, 17, 23, 59, 30))
    let count = 4
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/checkin/today' ? ok({ business_day: '2026-11-17', count, full_today: 0, recent: [] }) : ok({ items: [viewer], total: 12 }),
    )
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    expect(wrapper.get('.page-header .status').text()).toContain(t('checkin.page.todayCount', { n: 4 }))
    vi.setSystemTime(new Date(2026, 10, 18, 0, 0, 30))
    count = 0
    window.dispatchEvent(new Event('focus'))
    await flushPromises()
    expect(wrapper.get('.page-header .status').text()).toContain(t('checkin.page.todayCount', { n: 0 }))
  })

  it('shows how many viewers there are and how many checked in today, and reads today again on a check-in', async () => {
    let socket!: { onmessage?: (e: { data: string }) => void }
    vi.stubGlobal('WebSocket', class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    })
    let count = 4
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/checkin/today' ? ok({ business_day: '2026-11-17', count, full_today: 0, recent: [] }) : ok({ items: [viewer], total: 12 }),
    )
    const router = testRouter([{ path: '/checkins', component: CheckinsPage }])
    await router.push('/checkins')
    const wrapper = mount(CheckinsPage, { global: { plugins: [router, i18n, OpenVue] } })
    await flushPromises()
    const counts = () => `${t('checkin.page.total', { n: 12 })} · ${t('checkin.page.todayCount', { n: count })}`
    expect(wrapper.get('.page-header .status').text()).toBe(counts())
    expect(wrapper.get('[role="status"].counts').text()).toBe(counts())
    expect(wrapper.get('#cf-search').attributes('placeholder')).toBe(t('checkin.page.searchHint'))
    count = 5
    socket.onmessage!({ data: JSON.stringify({ seq: 1, type: 'checkin.changed', payload: {} }) })
    await flushPromises()
    expect(wrapper.get('.page-header .status').text()).toBe(counts())

    // A burst reads the list once more, after its last one.
    vi.useFakeTimers()
    const reads = () => client.GET.mock.calls.filter(([path]) => path === '/api/admin/checkin/viewers').length
    const before = reads()
    for (let seq = 2; seq < 32; seq++) socket.onmessage!({ data: JSON.stringify({ seq, type: 'checkin.changed', payload: {} }) })
    count = 35
    await vi.advanceTimersByTimeAsync(1000)
    expect(reads() - before).toBe(1)
    expect(wrapper.get('.page-header .status').text()).toBe(counts())
  })
})
