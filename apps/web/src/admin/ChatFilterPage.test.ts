// @vitest-environment jsdom
// 聊天過濾: rules, lists and who is exempt, read from and saved to the Host; the record and lifting from it; the
// AutoMod link.
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import BulkBar from './BulkBar.vue'
import ChatFilterPage from './ChatFilterPage.vue'
import { setTwitchOverview } from './status'
import { testRouter } from './testRouter'

const { client, live, invoke } = vi.hoisted(() => ({
  invoke: vi.fn(() => Promise.resolve()),
  client: { GET: vi.fn(), PUT: vi.fn(), POST: vi.fn() },
  live: { listener: undefined as unknown as (msg: { type: string }) => void },
}))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_ms: number, onMessage: (msg: { type: string }) => void) => (live.listener = onMessage),
}))

const t = i18n.global.t
const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })
const off = { enabled: false, action: 'delete', timeout_seconds: 600 }
const saved = () => ({
  terms: { ...off },
  links: { ...off },
  repeats: { ...off, action: 'timeout', timeout_seconds: 60, seconds: 30, times: 3 },
  emotes: { ...off, count: 15 },
  caps: { ...off, count: 10 },
  chars: { ...off, action: 'timeout', timeout_seconds: 30, count: 12 },
  blocked_terms: ['買粉'],
  allowed_urls: [] as string[],
  exempt: { vips: true, subscribers: true, groups: ['g1', 'deleted'] },
})
const groups = [
  { id: 'g1', name: '老朋友', color: '#ff0000', show_in_chat: false, members: 2 },
  { id: 'g2', name: '贊助者', color: '#00ff00', show_in_chat: true, members: 0 },
]

const row = (id: string, action: string, more: object = {}) => ({ id, at: '2026-12-13T10:00:00Z', user_name: `觀眾${id}`, message: '<b>abc.com</b>', rule: 'links', action, timeout_seconds: action === 'timeout' ? 60 : null, failed: false, undone: false, ...more })
let record = { items: [] as ReturnType<typeof row>[], today: 0, failed_writes: 0 }

// jsdom has no layout, so nothing to watch.
vi.stubGlobal('ResizeObserver', class {
  observe() {}
  unobserve() {}
  disconnect() {}
})
beforeAll(() => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} })))
beforeEach(() => {
  record = { items: [], today: 0, failed_writes: 0 }
  client.GET.mockReset().mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? saved() : path === '/api/admin/chat-filter/actions' ? record : path === '/api/admin/viewers/groups' ? groups : []))
  client.POST.mockReset().mockImplementation(() => Promise.resolve({ response: new Response(null, { status: 204 }) }))
  client.PUT.mockReset().mockImplementation((_: string, { body }: { body: unknown }) => ok(JSON.parse(JSON.stringify(body))))
})

async function page(path = '/chat-filter') {
  const router = testRouter([
    { path: '/chat-filter', component: ChatFilterPage, props: { part: 'rules' } },
    { path: '/chat-filter-log', component: ChatFilterPage, props: { part: 'log' } },
  ])
  await router.push(path)
  const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
  await flushPromises()
  return w
}
const log = () => page('/chat-filter-log')
const sent = () => client.PUT.mock.calls.at(-1)![1].body

describe('聊天過濾', () => {
  it('shows every rule off with its default action', async () => {
    const w = await page()
    const switches = w.findAll('[role="switch"]')
    expect(switches).toHaveLength(6)
    expect(switches.map((s) => (s.element as HTMLInputElement).checked)).toEqual(Array(6).fill(false))
    expect(w.findAll('.p-select.p-disabled')).toHaveLength(0)
    // 重複訊息 and 同一字元洗版 time out, so only they have a length.
    expect(w.findAll('[data-rule]').filter((r) => r.find('.dur').exists()).map((r) => r.attributes('data-rule'))).toEqual(['repeats', 'chars'])
    expect(w.text()).toContain(t('chatFilter.termsCount', { n: 1 }))
    // What was handled is on its own page.
    expect(w.text()).not.toContain(t('chatFilter.noRecent'))
    w.unmount()
  })

  it('sorts a list by its text, back to the order added on the third press', async () => {
    const before = saved()
    client.GET.mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? { ...before, blocked_terms: ['b2', 'a', 'b10'] } : path === '/api/admin/chat-filter/actions' ? record : []))
    const w = await page()
    const rows = () => w.findAll('[data-list="terms"] tr[data-item]').map((r) => r.attributes('data-item'))
    const heading = w.get('[data-list="terms"] thead button')
    const seen = [rows()]
    for (let i = 0; i < 3; i++) {
      await heading.trigger('click')
      seen.push(rows())
    }
    expect(seen).toEqual([['b2', 'a', 'b10'], ['a', 'b2', 'b10'], ['b10', 'b2', 'a'], ['b2', 'a', 'b10']])
    expect(client.PUT).not.toHaveBeenCalled()
    w.unmount()
  })

  it('draws a long list a page at a time, each from its first row, and turns to the entry just added', async () => {
    const terms = Array.from({ length: 25 }, (_, i) => `word${i}`)
    client.GET.mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? { ...saved(), blocked_terms: terms } : path === '/api/admin/chat-filter/actions' ? record : []))
    const scrollTo = vi.fn()
    Element.prototype.scrollTo = scrollTo
    const w = await page()
    const rows = () => w.findAll('[data-list="terms"] tr[data-item]').map((r) => r.attributes('data-item'))
    expect(rows()).toEqual(terms.slice(0, 10))
    scrollTo.mockClear()
    await w.get('[data-page="1"]').trigger('click')
    expect(rows()).toEqual(terms.slice(10, 20))
    expect(scrollTo).toHaveBeenCalledWith({ top: 0 })
    await w.get('[data-page="-1"]').trigger('click')
    await w.get('[data-add="terms"]').setValue('newest')
    await w.get('.cf-add').trigger('submit')
    await flushPromises()
    expect(rows()).toEqual([...terms.slice(20), 'newest'])
    w.unmount()
  })

  it('saves a switch at once, and adds and removes list entries', async () => {
    const w = await page()
    await w.get('[data-rule="links"] [role="switch"]').trigger('change')
    await flushPromises()
    expect(sent().links).toEqual({ ...off, enabled: true })

    const [terms, urls] = w.findAll('.cf-add')
    await urls!.get('input').setValue('instagram.com')
    await urls!.trigger('submit')
    await flushPromises()
    expect(sent().allowed_urls).toEqual(['instagram.com'])
    expect((urls!.get('input').element as HTMLInputElement).value).toBe('')

    const cross = w.get<HTMLElement>(`[aria-label="${t('chatFilter.removeItem', { item: '買粉' })}"]`)
    cross.element.focus()
    await cross.trigger('click')
    await flushPromises()
    expect(sent().blocked_terms).toEqual([])
    // Focus goes to the card's box once the last row is gone.
    expect(document.activeElement).toBe(terms!.get('input').element)
    w.unmount()
  })

  it('takes one term away per press, and leaves the focus on the next one, not on its ×', async () => {
    const before = saved()
    client.GET.mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? { ...before, blocked_terms: ['甲', '乙', '丙'] } : path === '/api/admin/chat-filter/actions' ? record : []))
    const w = await page()
    const cross = (item: string) => w.get<HTMLElement>(`[aria-label="${t('chatFilter.removeItem', { item })}"]`)
    cross('甲').element.focus()
    await cross('甲').trigger('click', { detail: 1 })
    await flushPromises()
    expect(document.activeElement?.getAttribute('data-item')).toBe('乙')
    // The second press of a double click falls on what is there now.
    await cross('乙').trigger('click', { detail: 2 })
    await flushPromises()
    expect(sent().blocked_terms).toEqual(['乙', '丙'])
    w.unmount()
  })

  const paste = async (box: { element: Element }, text: string) => {
    const event = new Event('paste', { cancelable: true, bubbles: true })
    Object.assign(event, { clipboardData: { getData: () => text } })
    box.element.dispatchEvent(event)
    await flushPromises()
    return event
  }
  it('adds a pasted list in one write, naming what it leaves out', async () => {
    const w = await page()
    const said = vi.spyOn(w.vm.$.appContext.config.globalProperties.$toast, 'add')
    const [terms, urls] = w.findAll('.cf-add')
    expect((await paste(terms!.get('input'), '代刷')).defaultPrevented).toBe(false)
    expect(client.PUT).not.toHaveBeenCalled()

    client.PUT.mockImplementationOnce((_: string, { body }: { body: { blocked_terms: string[] } }) => ok({ ...body, blocked_terms: [...new Set(body.blocked_terms)] }))
    expect((await paste(terms!.get('input'), '代刷\r\n買粉\n**\n點我, 領取')).defaultPrevented).toBe(true)
    expect(client.PUT).toHaveBeenCalledTimes(1)
    expect(sent().blocked_terms).toEqual(['買粉', '代刷', '買粉', '點我, 領取'])
    expect(said.mock.calls.map(([m]) => m.summary)).toEqual([
      t('chatFilter.pasteBad', { n: 1, items: '**' }),
      t('chatFilter.pasteAdded', { n: 2 }) + t('chatFilter.pasteListed', { n: 1 }),
    ])

    await paste(urls!.get('input'), 'instagram.com, https://a.org/x,1')
    expect(sent().allowed_urls).toEqual(['instagram.com', 'https://a.org/x,1'])
    w.unmount()
  })

  it('removes every ticked entry in one write, once confirmed', async () => {
    client.GET.mockImplementation((path: string) => ok(path === '/api/admin/chat-filter' ? { ...saved(), blocked_terms: ['甲', '乙', '丙'] } : path === '/api/admin/chat-filter/actions' ? record : []))
    const w = await page()
    for (const name of ['甲', '丙']) await w.get(`[aria-label="${t('bulk.row', { name })}"]`).setValue(true)
    client.PUT.mockResolvedValueOnce({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
    const bar = () => w.getComponent(BulkBar)
    expect(bar().props('count')).toBe(2)
    bar().vm.$emit('delete')
    await flushPromises()
    // Refused: both stay listed and ticked.
    expect(bar().props('count')).toBe(2)
    bar().vm.$emit('delete')
    await flushPromises()
    expect(sent().blocked_terms).toEqual(['乙'])
    expect(bar().props('count')).toBe(0)
    expect(w.findAll('tr[data-item]').map((r) => r.attributes('data-item'))).toEqual(['乙'])
    w.unmount()
  })

  it('says how many actions could not be recorded', async () => {
    record = { items: [], today: 3, failed_writes: 2 }
    const w = await log()
    expect(w.text()).toContain(t('chatFilter.noRecent'))
    expect(w.get('.banner.error').text()).toBe(t('chatFilter.writeFailed', { n: 2 }))
    w.unmount()
  })

  it('writes one at a time, so an older answer never undoes a newer change', async () => {
    const w = await page()
    const answers: (() => void)[] = []
    client.PUT.mockImplementation((_: string, { body }: { body: unknown }) => new Promise((done) => answers.push(() => done(ok(JSON.parse(JSON.stringify(body)))))))
    const urls = w.findAll('.cf-add')[1]!
    await urls.get('input').setValue('instagram.com')
    await urls.trigger('submit')
    await flushPromises()
    await w.get('[data-rule="links"] [role="switch"]').trigger('change')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledTimes(1)

    answers[0]!()
    await flushPromises()
    expect(sent()).toMatchObject({ links: { enabled: true }, allowed_urls: ['instagram.com'] })
    answers[1]!()
    await flushPromises()
    expect((w.get('[data-rule="links"] [role="switch"]').element as HTMLInputElement).checked).toBe(true)
    expect(w.find('tr[data-item="instagram.com"]').exists()).toBe(true)
    w.unmount()
  })

  it('a refused write takes back only its own change, not one made since', async () => {
    const w = await page()
    let refuse!: () => void
    client.PUT.mockImplementationOnce(() => new Promise((done) => (refuse = () => done({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) }))))
    const on = (rule: string) => w.get<HTMLInputElement>(`[data-rule="${rule}"] [role="switch"]`)
    await on('links').setValue(true)
    await flushPromises()
    await on('caps').setValue(true)
    refuse()
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledTimes(2)
    expect(sent()).toMatchObject({ links: { enabled: false }, caps: { enabled: true } })
    expect(on('links').element.checked).toBe(false)
    expect(on('caps').element.checked).toBe(true)
    w.unmount()
  })

  it('a refused entry stays in the box, and the list shows what is saved', async () => {
    const w = await page()
    client.PUT.mockResolvedValue({ error: { code: 'chat_filter.invalid_term' }, response: new Response(null, { status: 400 }) })
    const terms = w.findAll('.cf-add')[0]!
    await terms.get('input').setValue('**')
    await terms.trigger('submit')
    await flushPromises()
    expect((terms.get('input').element as HTMLInputElement).value).toBe('**')
    expect(w.findAll('tr[data-item]').map((r) => r.attributes('data-item'))).toEqual(['買粉'])
    w.unmount()
  })

  it('a unit keeps the number, and a timeout stops at 14 days', async () => {
    const w = await page()
    const unit = w.get('[data-rule="repeats"] .dur').findComponent({ name: 'Select' })
    unit.vm.$emit('update:modelValue', 'h')
    await flushPromises()
    expect(sent().repeats.timeout_seconds).toBe(3600)

    const field = () => w.get('#cf-length-repeats')
    // Twice: the second time the length is at the limit already.
    for (let i = 0; i < 2; i++) {
      await field().setValue('999')
      await field().trigger('blur')
      await flushPromises()
      expect(sent().repeats.timeout_seconds).toBe(14 * 86400)
      expect((field().element as HTMLInputElement).value).toBe('336')
    }
    w.unmount()
  })

  it('lists what was done as text, offering to lift only a timeout or ban that went through', async () => {
    record = { items: [row('1', 'timeout'), row('2', 'delete'), row('3', 'ban', { failed: true }), row('4', 'ban', { undone: true })], today: 3, failed_writes: 0 }
    const w = await log()
    expect(w.get('.title-note').text()).toBe(t('chatFilter.handledToday', { n: 3 }))
    const rows = w.findAll('tbody tr')
    expect(rows[0]!.get('.msg').text()).toBe('<b>abc.com</b>')
    expect(rows.map((r) => r.findAll('button').length)).toEqual([1, 0, 0, 0])
    expect(rows[0]!.text()).toContain(`${t('chatFilter.actions.timeout')} 1 ${t('chatFilter.units.m')}`)
    expect(rows[2]!.text()).toContain(t('chatFilter.failed'))
    expect(rows[3]!.text()).toContain(t('chatFilter.undone'))

    record = { items: [row('1', 'timeout', { undone: true })], today: 3, failed_writes: 0 }
    await w.get(`[aria-label="${t('chatFilter.revokeLabel', { name: '觀眾1', action: t('chatFilter.short.timeout') })}"]`).trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/chat-filter/actions/{id}/undo', { params: { path: { id: '1' } } })
    expect(w.get('tbody tr').text()).toContain(t('chatFilter.undone'))
    w.unmount()
  })

  it('a later timeout or ban is said on the row, and the record follows the Host', async () => {
    record = { items: [row('1', 'ban')], today: 1, failed_writes: 0 }
    const w = await log()
    client.POST.mockResolvedValue({ error: { code: 'chat_filter.newer_action' }, response: new Response(null, { status: 409 }) })
    await w.get('tbody button').trigger('click')
    await flushPromises()
    expect(w.get('tbody tr').text()).toContain(t('chatFilter.newer'))
    expect(w.find('tbody button').exists()).toBe(false)

    record = { items: [row('2', 'delete'), row('1', 'ban')], today: 2, failed_writes: 0 }
    live.listener({ type: 'chat_filter.changed' })
    await flushPromises()
    expect(w.findAll('tbody tr')).toHaveLength(2)
    w.unmount()
  })

  it('links today\'s count to the record, which opens without the rules having loaded', async () => {
    record = { items: [row('1', 'ban')], today: 4, failed_writes: 0 }
    const w = await page()
    expect(w.get('.title-link').attributes('href')).toBe('/chat-filter-log')
    expect(w.get('.title-link').text()).toBe(t('chatFilter.handledToday', { n: 4 }))
    w.unmount()

    client.GET.mockImplementation((path: string) => (path === '/api/admin/chat-filter/actions' ? ok(record) : path === '/api/admin/chat-filter' ? Promise.resolve({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) }) : ok([])))
    const other = await log()
    expect(other.findAll('tbody tr')).toHaveLength(1)
    other.unmount()
  })

  it('ticks VIPs, subscribers and groups as exempt; the broadcaster and mods always are', async () => {
    const w = await page()
    const button = (label: string) => w.findAll('button').find((b) => b.text() === label)!
    const fixed = `${t('chatFilter.broadcaster')}、${t('chatFilter.mods')}`
    expect(w.text()).toContain(`${fixed}、${t('chatFilter.vip')}、${t('chatFilter.subscriber')}、老朋友`)
    HTMLDialogElement.prototype.showModal ??= function () {}
    HTMLDialogElement.prototype.close ??= function () {}
    await button(t('chatFilter.change')).trigger('click')
    const boxes = w.findAll('dialog input[type="checkbox"]').map((b) => b.element as HTMLInputElement)
    expect(boxes.map((b) => [b.checked, b.disabled])).toEqual([[true, true], [true, false], [true, false], [true, false], [false, false]])

    await w.get('#cf-pick-1').trigger('change')
    await w.get('#cf-pick-4').trigger('change')
    await button(t('chatFilter.save')).trigger('click')
    await flushPromises()
    // The deleted group's ID goes with the save.
    expect(sent().exempt).toEqual({ vips: false, subscribers: true, groups: ['g1', 'g2'] })
    w.unmount()
  })

  it('opens AutoMod by the signed-in login, and not before a sign-in', async () => {
    setTwitchOverview(undefined)
    let w = await page()
    const open = () => w.findAll('button').find((b) => b.text() === t('chatFilter.open'))!
    expect(open().attributes('disabled')).toBeDefined()
    w.unmount()

    setTwitchOverview({ status: { state: 'signed_in', login: 'streamer', user_id: '42' } } as never)
    w = await page()
    await open().trigger('click')
    expect(invoke).toHaveBeenCalledWith('open_twitch_automod', { login: 'streamer' })
    setTwitchOverview(undefined)
    w.unmount()
  })

  it('lists the bot account as always exempt while it is set up', async () => {
    setTwitchOverview({ status: { state: 'signed_out' }, bot_account: { state: 'signed_in', login: 'my_bot' } } as unknown as Schemas['Overview'])
    const w = await page()
    const fixed = [t('chatFilter.broadcaster'), t('chatFilter.mods'), t('chatFilter.bot', { name: 'my_bot' })].join('、')
    expect(w.text()).toContain(fixed)
    setTwitchOverview(undefined)
    await flushPromises()
    expect(w.text()).not.toContain('my_bot')
    w.unmount()
  })
})
