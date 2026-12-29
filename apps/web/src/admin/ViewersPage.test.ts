// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import { setServicesDown, setTwitchOverview } from './status'
import { testRouter } from './testRouter'
import ViewersPage from './ViewersPage.vue'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const viewer = (id: string, more: Partial<Schemas['ViewerListItem']> = {}): Schemas['ViewerListItem'] => ({
  twitch_user_id: id,
  login: `login_${id}`,
  display_name: `名字 ${id}`,
  avatar_url: null,
  broadcaster: false,
  moderator: false,
  vip: false,
  subscriber: false,
  test: false,
  group_ids: [],
  checkins: 3,
  first_seen_at: new Date().toISOString(),
  last_seen_at: new Date().toISOString(),
  first_chat: false,
  ...more,
})
let answer: Schemas['ViewerList']
let get: ReturnType<typeof vi.fn>, post: ReturnType<typeof vi.fn>

async function page() {
  const w = mount(ViewersPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!
const query = () => get.mock.lastCall![1].params.query

beforeEach(() => {
  answer = { items: [viewer('1', { moderator: true, subscriber: true }), viewer('2', { last_seen_at: '2020-03-02T12:00:00.000Z' })], matching: 120, total: 120, groups: null, show_checkins: true }
  get = vi.fn(() => ok(structuredClone(answer)))
  post = vi.fn(() => ok({ viewers: 120 }))
  vi.spyOn(client, 'GET').mockImplementation(get as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  setTwitchOverview({ status: { state: 'signed_in' }, scopes: ['moderation:read', 'channel:read:vips'] } as never)
  setServicesDown({ twitch: false, obs: false })
  toastAdd.mockReset()
})
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

describe('觀眾清單', () => {
  it('lists viewers with their roles, check-ins and when last seen, and no counter column', async () => {
    const w = await page()
    expect(w.text()).toContain(t('viewers.summary', { n: 120 }))
    expect(w.findAll('thead th').map((th) => th.text())).toEqual([t('viewers.viewer'), t('viewers.role'), t('viewers.checkins'), t('viewers.lastSeen'), t('viewers.details')])
    const [first, second] = w.findAll('tbody tr')
    expect(first.findAll('.role').map((r) => r.text())).toEqual([t('viewers.roles.moderator'), t('viewers.roles.subscriber')])
    expect(first.text()).toContain(t('viewers.today'))
    expect(second.text()).toContain('2020/3/2')
  })

  it('shows the broadcaster role, and the filter says 全部 until a role is picked', async () => {
    answer = { ...answer, items: [viewer('1', { broadcaster: true, subscriber: true })] }
    const w = await page()
    expect(w.find('tbody tr').findAll('.role').map((r) => r.text())).toEqual([t('viewers.roles.broadcaster'), t('viewers.roles.subscriber')])
    expect(w.findComponent(Select).text()).toBe(t('viewers.roles.all'))
    w.findComponent(Select).vm.$emit('update:modelValue', 'broadcaster')
    await button(w, t('viewers.searchButton')).trigger('submit')
    await flushPromises()
    expect(query()).toMatchObject({ role: 'broadcaster' })
    w.findComponent(Select).vm.$emit('update:modelValue', 'all')
    await button(w, t('viewers.searchButton')).trigger('submit')
    await flushPromises()
    expect(query()).toMatchObject({ role: undefined })
  })

  it('leaves out the check-in column when there is nothing for it', async () => {
    answer = { ...answer, show_checkins: false }
    const w = await page()
    expect(w.findAll('thead th')).toHaveLength(4)
  })

  it('searches and filters on 搜尋 only, going back to the first page', async () => {
    const w = await page()
    await button(w, t('viewers.next')).trigger('click')
    await flushPromises()
    expect(query()).toMatchObject({ offset: 50 })
    expect(w.text()).toContain(t('viewers.page', { page: 2, n: 3 }))

    await w.get('#vw-name').setValue(' fish ')
    expect(query()).toMatchObject({ offset: 50 })
    answer = { ...answer, items: [], matching: 0 }
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(query()).toEqual({ search: 'fish', role: undefined, offset: 0 })
    expect(w.get('.none').text()).toBe(t('viewers.noMatch'))
  })

  it('sorts by a heading and takes a page size, each going back to the first page', async () => {
    const w = await page()
    await button(w, t('viewers.next')).trigger('click')
    await flushPromises()
    await button(w, t('viewers.checkins')).trigger('click')
    await flushPromises()
    expect(query()).toMatchObject({ offset: 0, sort: 'checkins', order: 'desc' })
    expect(w.get('th[aria-sort]').attributes('aria-sort')).toBe('descending')
    await button(w, t('viewers.checkins')).trigger('click')
    await flushPromises()
    expect(query()).toMatchObject({ sort: 'checkins', order: 'asc' })

    await button(w, t('viewers.next')).trigger('click')
    await flushPromises()
    w.findAllComponents(Select).find((s) => s.attributes('data-page-size') !== undefined)!.vm.$emit('update:modelValue', 100)
    await flushPromises()
    expect(query()).toMatchObject({ offset: 0, limit: 100 })
  })

  it('says why it cannot sync while Twitch is down or a permission is missing, asking Twitch nothing', async () => {
    setServicesDown({ twitch: true, obs: false })
    const w = await page()
    await button(w, t('viewers.sync')).trigger('click')
    expect(w.get('.banner').text()).toContain(t('viewers.syncFailed.offline'))
    expect(w.get('.banner a').text()).toBe(t('viewers.connect'))

    setServicesDown({ twitch: false, obs: false })
    setTwitchOverview({ status: { state: 'signed_in' }, scopes: [] } as never)
    await button(w, t('viewers.sync')).trigger('click')
    expect(w.get('.banner').text()).toContain(t('viewers.syncFailed.scopes'))
    expect(w.get('.banner button').text()).toBe(t('features.scopes.choose'))
    expect(post).not.toHaveBeenCalled()
  })

  it('syncs and reads the list again, or says the list did not change', async () => {
    const w = await page()
    await button(w, t('viewers.sync')).trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/viewers/sync')
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('viewers.synced', { n: 120 }) }))
    expect(get).toHaveBeenCalledTimes(2)

    post.mockImplementationOnce(() => Promise.resolve({ error: { code: 'twitch.request_refused' }, response: new Response(null, { status: 502 }) }))
    await button(w, t('viewers.sync')).trigger('click')
    await flushPromises()
    expect(w.get('.banner').text()).toContain(t('viewers.syncFailed.failed', { reason: t('errors.twitch.request_refused') }))
  })
})

describe('觀眾詳細', () => {
  type Details = Schemas['ViewerDetails']
  const details = (more: Partial<Details> = {}): Details => ({
    twitch_user_id: '1',
    login: 'login_1',
    display_name: '名字 1',
    avatar_url: null,
    broadcaster: false,
    moderator: false,
    vip: true,
    subscriber: false,
    test: false,
    first_seen_at: '2025-03-02T12:00:00.000Z',
    groups: null,
    checkin: { viewer_id: null, total: 0, available: 0, stamps: 0, card_slots: 10, business_day: '2026-11-15' },
    counters: [{ name: '猜中', count: 2 }],
    history: [],
    ...more,
  })
  let shown: Details

  beforeEach(() => {
    HTMLDialogElement.prototype.showModal = function () {
      this.open = true
    }
    HTMLDialogElement.prototype.close = function (value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    }
    shown = details()
    get.mockImplementation((path: string) =>
      ok(path === '/api/admin/viewers' ? structuredClone(answer) : path === '/api/admin/viewers/history' ? [] : structuredClone(shown)),
    )
    post.mockImplementation((path: string) =>
      ok(path.endsWith('checkin-viewer') ? { id: 'c1' } : path.endsWith('check-ins') ? { result: 'checked_in' } : { available: 2 }),
    )
  })

  async function open() {
    const w = await page()
    await w.find('tbody button').trigger('click')
    await flushPromises()
    return w
  }
  const posted = () => post.mock.calls.map(([path, init]) => [path, init.params.path, init.body])

  it('shows the totals and counters, and makes the check-in viewer before a first back-fill', async () => {
    const w = await open()
    const dialog = w.find('.viewer-dialog')
    expect(dialog.findAll('.stats dd').map((d) => d.text())).toEqual(['0', '0', '0 / 10', '2'])
    expect(button(w, t('viewers.addToday')).exists()).toBe(true)
    await dialog.find('input[type=date]').setValue('2026-11-10')
    await button(w, t('viewers.addDay', { day: '11/10' })).trigger('submit')
    await flushPromises()
    expect(posted()).toEqual([
      ['/api/admin/viewers/{twitch_user_id}/checkin-viewer', { twitch_user_id: '1' }, undefined],
      ['/api/admin/checkin/viewers/{id}/check-ins', { id: 'c1' }, { dates: ['2026-11-10'] }],
    ])
  })

  it('sends nothing for the second press of a double click that began on a role above', async () => {
    shown = details({ checkin: { viewer_id: 'c9', total: 3, available: 3, stamps: 3, card_slots: 10, business_day: '2026-11-15' } })
    const w = await open()
    for (const label of [t('viewers.addToday'), t('checkin.deduct.confirm')]) await button(w, label).trigger('click', { detail: 2 })
    await flushPromises()
    expect(posted()).toEqual([])
    await button(w, t('viewers.addToday')).trigger('click', { detail: 1 })
    await flushPromises()
    expect(posted()).toHaveLength(1)
  })

  it('registers today, and deducts from a known check-in viewer', async () => {
    shown = details({ checkin: { viewer_id: 'c9', total: 3, available: 3, stamps: 3, card_slots: 10, business_day: '2026-11-15' } })
    const w = await open()
    await button(w, t('viewers.addToday')).trigger('submit')
    await flushPromises()
    await button(w, t('checkin.deduct.confirm')).trigger('submit')
    await flushPromises()
    expect(posted()).toEqual([
      ['/api/admin/checkin/viewers/{id}/check-ins', { id: 'c9' }, { dates: ['2026-11-15'] }],
      ['/api/admin/checkin/viewers/{id}/deductions', { id: 'c9' }, { amount: 1, reason: '' }],
    ])
  })

  it('shows the broadcaster role of a viewer', async () => {
    shown = details({ broadcaster: true })
    const w = await open()
    expect(w.find('.viewer-dialog .roles').text()).toContain(t('viewers.roles.broadcaster'))
  })

  it('leaves out every check-in block with check-ins off', async () => {
    shown = details({ checkin: null })
    const w = await open()
    const dialog = w.find('.viewer-dialog')
    expect(dialog.findAll('.stats dd').map((d) => d.text())).toEqual(['2'])
    expect(dialog.findAll('form')).toHaveLength(0)
  })

  it('shows the next viewer’s own test mark while the save of the one before is on its way', async () => {
    vi.spyOn(client, 'PUT').mockImplementation((() => new Promise(() => {})) as never)
    const w = await open()
    const mark = () => w.get<HTMLInputElement>('.viewer-dialog input[type=checkbox]')
    await mark().setValue(true)
    expect(mark().element.checked).toBe(true)
    shown = details({ twitch_user_id: '2', test: false })
    await w.find('tbody button').trigger('click')
    await flushPromises()
    expect(mark().element.checked).toBe(false)
  })

  it('marks a test account, and deletes only once confirmed', async () => {
    const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
    const w = await open()
    shown = details({ test: true })
    await w.find('.viewer-dialog input[type=checkbox]').setValue(true)
    await flushPromises()
    expect((put.mock.calls as unknown as [string, { body: unknown }][]).map(([path, init]) => [path, init.body])).toEqual([['/api/admin/viewers/{twitch_user_id}/test', { test: true }]])
    expect(w.find('.viewer-dialog .roles').text()).toContain(t('viewers.roles.test'))

    await button(w, t('viewers.delete')).trigger('click')
    await flushPromises()
    expect(w.text()).toContain(t('viewers.deleteKept'))
    expect(w.get('.viewer-dialog dialog [autofocus]').text()).toBe(t('features.cancel'))
    expect(del).not.toHaveBeenCalled()
    await button(w, t('viewers.deleteOk')).trigger('click')
    await flushPromises()
    expect(del).toHaveBeenCalledOnce()
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('viewers.deletedDone', { name: '名字 1' }) }))
  })

  it('leaves the focus where the user went while a delete runs', async () => {
    let answered!: (v: unknown) => void
    vi.spyOn(client, 'DELETE').mockImplementation((() => new Promise((r) => (answered = r))) as never)
    const w = await open()
    await button(w, t('viewers.delete')).trigger('click')
    await flushPromises()
    await button(w, t('viewers.deleteOk')).trigger('click')
    await flushPromises()
    ;(w.get('.viewer-dialog').element as HTMLDialogElement).close()
    const search = w.get<HTMLInputElement>('#vw-name').element
    search.focus()
    answered(await ok())
    await flushPromises()
    expect(document.activeElement).toBe(search)
  })

  it('adds to a custom group and takes out again, and the list shows and filters by groups', async () => {
    const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
    const del = vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
    answer.groups = [{ id: 'g1', name: '繪師', color: '#f472b6' }]
    answer.items[0].group_ids = ['g1']
    shown = details({ groups: [{ id: 'g1', name: '繪師', color: '#f472b6', member: false }] })
    const w = await open()
    expect(w.text()).toContain(t('viewers.summaryGroups', { n: 120, groups: 1 }))
    expect(w.find('tbody tr .roles').text()).toContain('繪師')

    await button(w, t('viewers.addRole')).trigger('click')
    shown = details({ groups: [{ id: 'g1', name: '繪師', color: '#f472b6', member: true }] })
    await button(w, '繪師').trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledOnce()
    await w.find(`button[aria-label="${t('viewers.removeRole', { name: '繪師' })}"]`).trigger('click')
    await flushPromises()
    expect(del.mock.calls[0]).toEqual(['/api/admin/viewers/{twitch_user_id}/groups/{group_id}', { params: { path: { twitch_user_id: '1', group_id: 'g1' } } }])

    w.findComponent(Select).vm.$emit('update:modelValue', 'group:g1')
    await button(w, t('viewers.searchButton')).trigger('submit')
    await flushPromises()
    expect(query()).toMatchObject({ group: 'g1', role: undefined })
  })

  it('opens the role list under the button, with a search only once more than eight are left', async () => {
    const group = (i: number, member = false) => ({ id: `g${i}`, name: `身分${i}`, color: '#f472b6', show_in_chat: true, members: 0, member })
    shown = details({ groups: [group(0, true), ...Array.from({ length: 8 }, (_, i) => group(i + 1))] })
    const w = await open()
    const toggle = button(w, t('viewers.addRole'))
    expect(toggle.attributes('aria-expanded')).toBe('false')
    await toggle.trigger('click')
    expect(toggle.attributes('aria-expanded')).toBe('true')
    expect(w.findAll('#vd-pick .option')).toHaveLength(8)
    expect(w.find('#vd-pick input').exists()).toBe(false)

    shown = details({ groups: [group(0, true), ...Array.from({ length: 9 }, (_, i) => group(i + 1))] })
    const again = await open()
    await button(again, t('viewers.addRole')).trigger('click')
    expect(again.findAll('#vd-pick .option')).toHaveLength(9)
    await again.get('#vd-pick input').setValue('5')
    expect(again.findAll('#vd-pick .option').map((o) => o.text())).toEqual(['身分5'])
    await again.get('#vd-pick input').setValue('沒有')
    expect(again.get('#vd-pick').text()).toContain(t('viewers.pickNone'))
  })

  it('Esc closes only the role list, even when the focus never went into it', async () => {
    // Everything is joined already: the list is empty, so the focus stays on the button.
    shown = details({ groups: [{ id: 'g1', name: '繪師', color: '#f472b6', member: true }] })
    const w = await open()
    const toggle = button(w, t('viewers.addRole'))
    await toggle.trigger('click')
    expect(toggle.attributes('aria-expanded')).toBe('true')
    const esc = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    toggle.element.dispatchEvent(esc)
    await flushPromises()
    expect(esc.defaultPrevented).toBe(true)
    expect(toggle.attributes('aria-expanded')).toBe('false')

    // With the list shut Esc is left to the dialog, which closes itself.
    const again = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })
    toggle.element.dispatchEvent(again)
    expect(again.defaultPrevented).toBe(false)
  })

  it('lists everyone’s changes from the header', async () => {
    get.mockImplementation((path: string) =>
      ok(
        path === '/api/admin/viewers/history'
          ? [
              { kind: 'deduction', at: '2026-11-15T13:00:00.000Z', twitch_user_id: '1', user_name: '阿凱', amount: 2, reason: '換獎品' },
              { kind: 'check_in', at: '2026-11-15T12:00:00.000Z', twitch_user_id: '2', user_name: '莓莓', business_day: '2026-11-10', backfilled: true },
              // Today's before the reset hour: the business day is still yesterday.
              { kind: 'check_in', at: '2026-11-14T17:00:00.000Z', twitch_user_id: '3', user_name: '小魚', business_day: '2026-11-14', backfilled: false },
            ]
          : structuredClone(answer),
      ),
    )
    const w = await page()
    await button(w, t('viewers.history')).trigger('click')
    await flushPromises()
    const lines = w.findAll('.history li').map((li) => li.text())
    expect(lines).toHaveLength(3)
    expect(lines[2]).toContain(`小魚 ${t('viewers.registered')}`)
    expect(lines[0]).toContain(`阿凱 ${t('viewers.deducted', { n: 2 })}`)
    expect(lines[0]).toContain('換獎品')
    expect(lines[1]).toContain(`莓莓 ${t('viewers.backfilled', { day: '11/10' })}`)
    // A record, not text to copy (style.css: only chat, codes, addresses, errors and diagnostics).
    expect(w.find('.history ol').classes()).not.toContain('copyable')
  })
})
