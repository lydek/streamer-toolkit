// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { computed } from 'vue'
import { testRouter } from './testRouter'
import { i18n } from '../i18n'
import RedemptionsPage from './RedemptionsPage.vue'

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
// Every GET here answers with the redemption list, so the page row's module states come from a stub.
vi.mock('./features', async (original) => ({
  ...(await original<typeof import('./features')>()),
  useModules: () => ({ hidden: computed(() => new Set<string>()) }),
}))

// The app shell's waiting counts, which the header shows.
const waiting = vi.hoisted(() => ({ n: 3 }))
vi.mock('./appEvents', () => ({ useAppEventsState: () => ({ pending: { countOf: () => waiting.n } }) }))

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })

async function mountPage() {
  const router = testRouter([{ path: '/redemptions', component: RedemptionsPage }])
  await router.push('/redemptions')
  return mount(RedemptionsPage, { global: { plugins: [router, i18n, OpenVue, ToastService] } })
}

beforeEach(() => {
  waiting.n = 3
  vi.stubGlobal('WebSocket', class { close() {} })
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})

describe('RedemptionsPage', () => {
  it('says in the header how many records there are and how many wait, whatever the filters', async () => {
    // 128 records, 4 waiting of the toolkit's rewards (the tabs' count); 2 match the filter.
    client.GET.mockImplementation((_path: string, init: { params: { query: Record<string, unknown> } }) =>
      Promise.resolve(ok({ items: [], total: init.params.query.viewer ? 2 : 128, failed_writes: 0 })),
    )
    waiting.n = 4
    const wrapper = await mountPage()
    await flushPromises()
    const header = () => wrapper.get('.page-header .status').text()
    expect(header()).toBe(i18n.global.t('redemption.summary', { n: 128, m: 4 }))
    expect(header()).toBe('共 128 筆 · 4 筆未完成')
    await wrapper.get('#rf-viewer').setValue('小魚')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(wrapper.get('[role="status"]').text()).toBe(i18n.global.t('redemption.total', { n: 2 }))
    expect(header()).toBe('共 128 筆 · 4 筆未完成')
    wrapper.unmount()
    // Nothing waiting: the total alone.
    waiting.n = 0
    const none = await mountPage()
    await flushPromises()
    expect(none.get('.page-header .status').text()).toBe(i18n.global.t('redemption.total', { n: 128 }))
    none.unmount()
  })

  it('lists the records as an eight-column table with each played result toned, and the waiting count in the header', async () => {
    const record = {
      id: 'r1', twitch_id: 'rd-1', reward_id: 'w', user_login: 'a', user_name: '小魚', reward_title: '點歌', reward_cost: 500, user_input: '', status: 'unfulfilled',
      redeemed_at: '2026-11-16T10:00:00.000Z', updated_at: '2026-11-16T10:00:00.000Z', settle_error: 'rewards.not_ours',
      played: [{ what: 'sound', result: 'played' }, { what: 'media', result: 'file_missing' }, { what: 'card', result: 'skipped' }],
    }
    client.GET.mockResolvedValue(ok({ items: [record], total: 120, failed_writes: 0 }))
    const wrapper = await mountPage()
    await vi.waitFor(() => expect(wrapper.find('table').exists()).toBe(true))
    expect(wrapper.get('.page-header .status').text()).toBe(i18n.global.t('redemption.summary', { n: 120, m: 3 }))
    expect(wrapper.findAll('thead th')).toHaveLength(8)
    const cells = wrapper.findAll('tbody td')
    expect(cells).toHaveLength(8)
    // Every cell but the action one names its column, for the narrow card layout.
    expect(cells.map((c) => c.attributes('data-label') !== undefined)).toEqual([true, true, true, true, true, true, true, false])
    // An empty message leaves the cell empty, so a narrow card drops it.
    expect(cells[4].element.textContent).toBe('')
    expect(wrapper.findAll('.parts .pill').map((p) => p.classes().find((c) => c !== 'pill'))).toEqual(['ok', 'bad', 'off'])
    expect(cells[5].get('.settle-error').text()).toBe(i18n.global.t('redemption.settleFailed', { reason: i18n.global.t('errors.rewards.not_ours') }))
    expect(wrapper.get('.tbl-wrap .tbl-foot').text()).toContain(i18n.global.t('redemption.page', { page: 1, pages: 3 }))
    wrapper.unmount()
  })

  it('shows 全部 in the status filter until a status is picked, and 全部 asks for every status again', async () => {
    client.GET.mockResolvedValue(ok({ items: [], total: 0, failed_writes: 0 }))
    const wrapper = await mountPage()
    await flushPromises()
    const status = () => wrapper.get('[aria-labelledby="rf-status-label"]')
    expect(status().text()).toBe(i18n.global.t('redemption.allStatuses'))
    const select = wrapper.findAllComponents({ name: 'Select' }).find((s) => s.props('inputId') === 'rf-status')!
    select.vm.$emit('update:modelValue', 'fulfilled')
    await flushPromises()
    expect(status().text()).toBe(i18n.global.t('redemption.status.fulfilled'))
    select.vm.$emit('update:modelValue', 'all')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(client.GET).toHaveBeenLastCalledWith('/api/admin/redemptions', { params: { query: expect.not.objectContaining({ status: expect.anything() }) } })
    wrapper.unmount()
  })

  it('says how many redemptions could not be stored, which the list cannot show', async () => {
    client.GET.mockResolvedValue(ok({ items: [], total: 0, failed_writes: 0 }))
    let wrapper = await mountPage()
    await vi.waitFor(() => expect(wrapper.text()).toContain(i18n.global.t('redemption.empty')))
    expect(wrapper.find('[role="alert"]').exists()).toBe(false)
    wrapper.unmount()

    client.GET.mockResolvedValue(ok({ items: [], total: 0, failed_writes: 2 }))
    wrapper = await mountPage()
    await vi.waitFor(() =>
      expect(wrapper.get('[role="alert"]').text()).toBe(i18n.global.t('redemption.writeFailed', { n: 2 })),
    )
  })

  it('shows an empty state in place of the table, with a way to clear filters that match nothing', async () => {
    client.GET.mockResolvedValue(ok({ items: [], total: 0, failed_writes: 0 }))
    const router = testRouter([{ path: '/redemptions', component: RedemptionsPage }])
    await router.push('/redemptions')
    const wrapper = mount(RedemptionsPage, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('.empty').exists()).toBe(true))
    expect(wrapper.find('table').exists()).toBe(false)
    expect(wrapper.get('.empty b').text()).toBe(i18n.global.t('redemption.empty'))
    expect(wrapper.get('.empty i').classes()).toContain('pi-gift')
    expect(wrapper.get('.empty span').text()).toBe(i18n.global.t('redemption.emptyNote'))

    await wrapper.get('#rf-viewer').setValue('nobody')
    await wrapper.get('form').trigger('submit')
    await vi.waitFor(() => expect(wrapper.get('.empty b').text()).toBe(i18n.global.t('redemption.noMatch')))
    expect(wrapper.get('.empty i').classes()).toContain('pi-filter-slash')
    const clear = wrapper.get('.empty button')
    expect(clear.text()).toBe(i18n.global.t('redemption.clear'))
    await clear.trigger('click')
    await vi.waitFor(() => expect(wrapper.get('.empty b').text()).toBe(i18n.global.t('redemption.empty')))
    expect((wrapper.get('#rf-viewer').element as HTMLInputElement).value).toBe('')
    // The button went with the filters: the keyboard is on the new count, not lost.
    await vi.waitFor(() => expect(document.activeElement?.getAttribute('role')).toBe('status'))
    wrapper.unmount()
  })
})
