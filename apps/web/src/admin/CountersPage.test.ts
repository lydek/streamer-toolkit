// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Menu from 'openvue/menu'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { type Schemas, client } from './api'
import { counterTile } from './counters'
import CounterRow from './CounterRow.vue'
import CountersPage from './CountersPage.vue'
import MarathonPage from './MarathonPage.vue'
import ObsStatusLink from './ObsStatusLink.vue'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
let counters: Schemas['CounterBody'][]
let viewerCounters: Schemas['ViewerCounterBody'][]
let viewerCounts: Schemas['ViewerCountBody'][]
let socket: { onmessage?: (e: { data: string }) => void }
let get: ReturnType<typeof vi.fn>, post: ReturnType<typeof vi.fn>, put: ReturnType<typeof vi.fn>

async function page() {
  const wrapper = mount(CountersPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

async function marathonPage() {
  const wrapper = mount(MarathonPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

const deaths: Schemas['CounterBody'] = { id: 'c1', name: '死亡次數', value: 12, command: '死亡', allowed: 'moderator', per_stream: true }

beforeEach(() => {
  counters = [structuredClone(deaths)]
  viewerCounts = [
    { twitch_user_id: '1', login: 'fish', display_name: '小魚', value: 3 },
    { twitch_user_id: '2', login: 'berry', display_name: '莓莓', value: 2 },
  ]
  viewerCounters = [{ id: 'v1', name: '猜中死亡次數', total: 5, top: structuredClone(viewerCounts) }]
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    },
  )
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  get = vi.fn((path: string, init?: { params: { query?: { q: string } } }) => {
    if (path === '/api/admin/counters/viewers') return ok(structuredClone(viewerCounters))
    if (path === '/api/admin/counters/viewers/{id}/counts') return ok(structuredClone(viewerCounts))
    if (path === '/api/admin/counters/viewers/{id}/search') {
      const q = init!.params.query!.q.toLowerCase()
      const directory = [...viewerCounts, { twitch_user_id: '3', login: 'fishbone', display_name: '魚骨', value: 0 }]
      return ok(directory.filter((v) => v.login.includes(q)))
    }
    return ok(structuredClone(counters))
  })
  post = vi.fn((path: string, init: { body: Schemas['CounterInput'] }) => {
    if (path !== '/api/admin/counters') return ok()
    if (init.body.command === '打卡') {
      return Promise.resolve({ error: { code: 'commands.taken', module: 'checkin', label: '!打卡' }, response: new Response(null, { status: 409 }) })
    }
    const c = { id: `c${counters.length + 1}`, value: 0, ...init.body }
    counters.push(c)
    return ok(c)
  })
  put = vi.fn((_: string, init: { body: Schemas['CounterInput'] }) => ok({ ...deaths, ...init.body }))
  vi.spyOn(client, 'GET').mockImplementation(get as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'DELETE').mockImplementation((() => ok()) as never)
  toastAdd.mockReset()
})
  /** The next PUT waits until `release` is called. */
  const holdNextPut = () => {
    let release!: () => void
    put.mockImplementationOnce(
      (_: string, init: { body: object }) =>
        new Promise((resolve) => (release = () => resolve({ data: { ...deaths, ...init.body }, response: new Response(null, { status: 200 }) }))),
    )
    return () => release()
  }
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('CountersPage', () => {
  it('lists counters with live values and counts with the buttons and the menu', async () => {
    const wrapper = await page()
    expect(wrapper.get('output.value').text()).toBe('12')
    socket.onmessage!({
      data: JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          'chat.message': [],
          'chat.removed': [],
          'obs.status': [],
          'obs.state': [],
          'presentation.queue': [],
          'stream.status': [],
          'bgm.player': [],
          'counter.values': [{ id: 'v', type: 'counter.values', version: 1, seq: 1, occurredAt: '', source: 'system', payload: { counters: [{ id: 'c1', name: '死亡次數', value: 13 }] } }],
          'counter.marathon': [],
          'screen.break': [],
          'screen.warnings': [],
          'screen.appearance': [],
          'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
        },
      }),
    })
    await flushPromises()
    // A chat command counted it.
    expect(wrapper.get('output.value').text()).toBe('13')

    const button = (label: string) => wrapper.findAll('button').find((b) => b.text() === label)!
    await button(t('counter.plusOne')).trigger('click')
    expect(post).toHaveBeenCalledWith('/api/admin/counters/{id}/add', { params: { path: { id: 'c1' } }, body: { delta: 1 } })
    await button(t('counter.reset')).trigger('click')
    expect(post).toHaveBeenCalledWith('/api/admin/counters/{id}/reset', { params: { path: { id: 'c1' } } })
    await flushPromises()
    // The number just lost is still on the message.
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('counter.resetDone', { name: '死亡次數', value: 13 }) }))
    await wrapper.get(`[aria-label="${t('counter.minusOneFor', { name: '死亡次數' })}"]`).trigger('click')
    expect(post).toHaveBeenLastCalledWith('/api/admin/counters/{id}/add', { params: { path: { id: 'c1' } }, body: { delta: -1 } })
  })

  it('saves a setting with the others as saved', async () => {
    const wrapper = await page()
    await wrapper.get('#counter-command-c1').setValue('!抓包')
    await wrapper.get('#counter-command-c1').trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/counters/{id}', {
      params: { path: { id: 'c1' } },
      body: { name: '死亡次數', command: '抓包', allowed: 'moderator', per_stream: true },
    })
  })

  it('saves settings changed together one after another, each with the other', async () => {
    const wrapper = await page()
    const release = holdNextPut()
    await wrapper.get('#counter-name-c1').setValue('被抓包')
    await wrapper.get('#counter-name-c1').trigger('blur')
    await wrapper.get('#counter-command-c1').setValue('抓包')
    await wrapper.get('#counter-command-c1').trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    release()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(2)
    expect(put).toHaveBeenLastCalledWith('/api/admin/counters/{id}', {
      params: { path: { id: 'c1' } },
      body: { name: '被抓包', command: '抓包', allowed: 'moderator', per_stream: true },
    })
  })

  it('adds counters, and says which feature has a command name', async () => {
    const wrapper = await page()
    await wrapper.get('#new-counter-name').setValue('被抓包')
    await wrapper.get('#new-counter-command').setValue('!打卡')
    await wrapper.get('#new-counter-name').element.closest('form')!.dispatchEvent(new Event('submit'))
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.commands.taken', { feature: t('modules.names.checkin'), label: '!打卡' }) }))
    await wrapper.get('#new-counter-command').setValue('抓包')
    await wrapper.get('#new-counter-name').element.closest('form')!.dispatchEvent(new Event('submit'))
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/counters', {
      body: { name: '被抓包', command: '抓包', allowed: 'moderator', per_stream: false },
    })
    expect(wrapper.findAll('li.counter')).toHaveLength(2)
  })

  it('shows one kind at a time, and focuses a counter that was just added', async () => {
    const wrapper = await page()
    const panel = (id: string) => wrapper.get(`section[aria-labelledby="counters-tab-${id}"]`).element as HTMLElement
    expect([panel('global').style.display, panel('viewers').style.display]).toEqual(['', 'none'])
    await wrapper.get('#new-counter-name').setValue('被抓包')
    await wrapper.get('#new-counter-name').element.closest('form')!.dispatchEvent(new Event('submit'))
    await flushPromises()
    expect(document.activeElement?.closest('[data-id]')?.getAttribute('data-id')).toBe('c2')
    await wrapper.get('#counters-tab-viewers').trigger('click')
    expect([panel('global').style.display, panel('viewers').style.display]).toEqual(['none', ''])
  })

  it('says in place why the viewer counters cannot be read, and reads them again', async () => {
    let broken = true
    const read = get.getMockImplementation() as (path: string, init?: never) => unknown
    get.mockImplementation((path: string, init?: never) =>
      broken && path === '/api/admin/counters/viewers'
        ? Promise.resolve({ error: { code: 'counter.storage_failed' }, response: new Response(null, { status: 503 }) })
        : read(path, init),
    )
    const wrapper = await page()
    const panel = wrapper.get('section[aria-labelledby="counters-tab-viewers"]')
    expect(panel.get('.load-failed span').text()).toBe(errorMessage('counter.storage_failed'))
    expect(toastAdd).not.toHaveBeenCalled()
    broken = false
    await panel.get('.load-failed button').trigger('click')
    await flushPromises()
    expect(panel.find('.load-failed').exists()).toBe(false)
    expect(panel.text()).toContain('猜中死亡次數')
  })

  it('shows a long list ten a page, and searches it by name or command', async () => {
    counters = Array.from({ length: 16 }, (_, i) => ({ ...deaths, id: `c${i + 1}`, name: `計數${i + 1}`, command: `cmd${i + 1}` }))
    const wrapper = await page()
    const shown = () => wrapper.findAll('li.counter').filter((r) => (r.element as HTMLElement).style.display !== 'none').length
    expect(shown()).toBe(10)
    await wrapper.get('[data-page="1"]').trigger('click')
    expect(shown()).toBe(6)
    const search = wrapper.get(`input[aria-label="${t('counter.search')}"]`)
    await search.setValue('!cmd16')
    expect(shown()).toBe(1)
    await search.setValue('沒有這個')
    expect(wrapper.text()).toContain(t('shownList.none'))
  })

  it('turns a long list ten rows a press, and draws a search result\'s first ten', async () => {
    counters = Array.from({ length: 70 }, (_, i) => ({ ...deaths, id: `c${i + 1}`, name: `計數${i + 1}`, command: `cmd${i + 1}` }))
    const w = await page()
    const ids = () => w.findAll('li.counter').map((r) => r.attributes('data-id'))
    const seen = ids()
    expect(seen).toHaveLength(10)
    for (let page = 2; page <= 7; page++) {
      await w.get('[data-page="1"]').trigger('click')
      expect(ids()).toHaveLength(10)
      seen.push(...ids())
    }
    expect(new Set(seen).size).toBe(70)
    await w.get(`input[aria-label="${t('counter.search')}"]`).setValue('計數')
    expect(w.findAll('li.counter')).toHaveLength(10)
    expect(w.findAll(`input[aria-label="${t('counter.search')}"]`)).toHaveLength(1)
  })

  it('mounts only the rows on screen, and keeps a row that was used', async () => {
    counters = Array.from({ length: 30 }, (_, i) => ({ ...deaths, id: `c${i + 1}`, name: `計數${i + 1}`, command: `cmd${i + 1}` }))
    const w = await page()
    expect(w.findAll('li.counter')).toHaveLength(10)
    await w.get('[data-id="c2"]').trigger('focusin')
    await w.get('input[type="search"]').setValue('cmd30')
    expect(w.findAll('li.counter').map((r) => r.attributes('data-id'))).toEqual(['c2', 'c30'])
    expect(w.get('[data-id="c2"]').isVisible()).toBe(false)
  })

  it('deletes a counter after confirming', async () => {
    const wrapper = await page()
    await wrapper.get(`[aria-label="${t('counter.deleteFor', { name: '死亡次數' })}"]`).trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain(t('counter.deleteNote'))
    counters = []
    await wrapper.findAll('button').find((b) => b.text() === t('counter.confirmDelete'))!.trigger('click')
    await flushPromises()
    expect(wrapper.text()).toContain(t('counter.empty'))
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('counter.deleted', { name: '死亡次數' }) }))
  })
})

describe('CountersPage per-viewer counts', () => {
  it('shows the total and top three, finds viewers and counts for them', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const wrapper = await page()
    const row = () => wrapper.get('tbody.viewer-counter')
    expect(row().text()).toContain(t('counter.viewers.total', { n: 5 }))
    expect(row().get('.top').text()).toContain('小魚 3 · 莓莓 2')

    await row().get('#viewer-search-v1').setValue('fish')
    await vi.advanceTimersByTimeAsync(300)
    await flushPromises()
    const results = row().findAll('.viewers .vrow')
    expect(results.map((r) => r.get('.who').text())).toEqual([
      t('counter.viewers.entry', { name: '小魚', login: 'fish' }),
      t('counter.viewers.entry', { name: '魚骨', login: 'fishbone' }),
    ])
    await results[1].findAll('button').find((b) => b.text() === t('counter.plusOne'))!.trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/counters/viewers/{id}/add', {
      params: { path: { id: 'v1' } },
      body: { twitch_user_id: '3', delta: 1 },
    })
    expect(get).toHaveBeenCalledWith('/api/admin/counters/viewers')

    await row().findAll('.viewers .vrow')[0].get(`[aria-label="${t('counter.more', { name: '小魚' })}"]`).trigger('click')
    const minus = row().getComponent(Menu).props('model')!.find((i) => i.label === t('counter.minusOne'))!
    minus.command!({} as never)
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/counters/viewers/{id}/add', {
      params: { path: { id: 'v1' } },
      body: { twitch_user_id: '1', delta: -1 },
    })
    vi.useRealTimers()
  })

  // Vue drops a component's emits once it is unmounted, so what the page does after a save is a prop of the row.
  it('shows the new name of a counter whose row a search took away before its save answered', async () => {
    viewerCounters = Array.from({ length: 16 }, (_, i) => ({ id: `v${i + 1}`, name: `計數${i + 1}`, total: 0, top: [] }))
    const wrapper = await page()
    let release!: () => void
    put.mockImplementationOnce(
      (_: string, init: { body: { name: string } }) =>
        new Promise((resolve) => {
          release = () => {
            viewerCounters[0]!.name = init.body.name
            resolve({ response: new Response(null, { status: 204 }) })
          }
        }),
    )
    await wrapper.get(`[aria-label="${t('counter.editFor', { name: '計數1' })}"]`).trigger('click')
    await wrapper.get('#viewer-counter-name-v1').setValue('改名')
    await wrapper.get('#viewer-counter-name-v1').trigger('blur')
    await flushPromises()
    const search = wrapper.get(`input[aria-label="${t('counter.viewers.searchCounters')}"]`)
    await search.setValue('計數16')
    expect(wrapper.find('#viewer-counter-name-v1').exists()).toBe(false)
    release()
    await flushPromises()
    await search.setValue('')
    expect(wrapper.get('tbody.viewer-counter th b').text()).toBe('改名')
  })

  it('tells the page what a global counter saved as, also after its row is gone', async () => {
    const onSaved = vi.fn()
    const row = mount(CounterRow, {
      props: { counter: deaths, value: 12, onSaved, onDeleted: vi.fn(), onError: vi.fn() },
      global: { plugins: [i18n, OpenVue] },
    })
    const release = holdNextPut()
    await row.get('#counter-name-c1').setValue('被抓包')
    await row.get('#counter-name-c1').trigger('blur')
    await flushPromises()
    row.unmount()
    release()
    await flushPromises()
    expect(onSaved).toHaveBeenCalledWith(expect.objectContaining({ name: '被抓包' }))
  })

  it('opens a long list of one counter fifty rows a press', async () => {
    viewerCounts = Array.from({ length: 120 }, (_, i) => ({ ...viewerCounts[0]!, twitch_user_id: `u${i}`, login: `viewer${i}`, display_name: `觀眾${i}`, value: 120 - i }))
    const wrapper = await page()
    await wrapper.findAll('button').find((b) => b.text() === t('counter.viewers.showAll'))!.trigger('click')
    await flushPromises()
    const rows = () => wrapper.findAll('.viewers .vrow').length
    expect(rows()).toBe(50)
    await wrapper.findAll('button').find((b) => b.text() === t('shownList.more', { n: 50 }))!.trigger('click')
    expect(rows()).toBe(100)
    await wrapper.findAll('button').find((b) => b.text() === t('shownList.more', { n: 20 }))!.trigger('click')
    expect(rows()).toBe(120)
    expect(wrapper.findAll('button').some((b) => b.text().startsWith('再顯示'))).toBe(false)
  })

  it('shows whom a search finds even with the mouse already back on the list', async () => {
    const wrapper = await page()
    await wrapper.findAll('button').find((b) => b.text() === t('counter.viewers.showAll'))!.trigger('click')
    await flushPromises()
    await wrapper.get('#viewer-search-v1').setValue('berry')
    await wrapper.get('.viewers').trigger('pointermove')
    await vi.waitFor(() => expect(wrapper.findAll('.viewers .vrow').map((r) => r.get('.who').text())).toEqual([expect.stringContaining('莓莓')]))
  })

  it('keeps the list of everyone closed when its answer comes after it was closed', async () => {
    const wrapper = await page()
    const toggle = () => wrapper.get('.viewer-counter [aria-expanded]:nth-child(2)')
    const read = get.getMockImplementation() as (path: string, init?: unknown) => unknown
    const answers: (() => void)[] = []
    get.mockImplementation((path: string, init?: unknown) =>
      path === '/api/admin/counters/viewers/{id}/counts' ? new Promise((resolve) => answers.push(() => resolve(read(path, init)))) : read(path, init),
    )
    await toggle().trigger('click')
    await toggle().trigger('click')
    answers.forEach((a) => a())
    await flushPromises()
    expect(wrapper.findAll('.viewers .vrow')).toHaveLength(0)
    await toggle().trigger('click')
    answers.forEach((a) => a())
    await flushPromises()
    expect(wrapper.findAll('.viewers .vrow')).toHaveLength(2)
  })

  it('lists everyone when asked, and adds per-viewer counters', async () => {
    const wrapper = await page()
    await wrapper.findAll('button').find((b) => b.text() === t('counter.viewers.showAll'))!.trigger('click')
    await flushPromises()
    expect(wrapper.findAll('.viewers .vrow').map((r) => r.get('.value').text())).toEqual(['3', '2'])

    await wrapper.get('#new-viewer-counter-name').setValue('猜中')
    await wrapper.get('#new-viewer-counter-name').element.closest('form')!.dispatchEvent(new Event('submit'))
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/counters/viewers', { body: { name: '猜中' } })
  })
})

// 訂閱馬拉松 has its own page.
describe('MarathonPage', () => {
  const marathon = (p: Partial<Schemas['MarathonPayload']>) => ({
    id: 'm',
    type: 'counter.marathon',
    version: 1,
    seq: 1,
    occurredAt: new Date().toISOString(),
    source: 'system',
    payload: { remainingMs: 3_725_000, running: false, paused: true, live: true, subMinutes: 5, bitsMinutes: 2, maxHours: 24, ...p },
  })
  const receive = async (event: ReturnType<typeof marathon>) => {
    socket.onmessage!({
      data: JSON.stringify({
        type: 'snapshot',
        version: 1,
        seq: 1,
        payload: {
          'chat.message': [],
          'chat.removed': [],
          'obs.status': [],
          'obs.state': [],
          'presentation.queue': [],
          'stream.status': [],
          'bgm.player': [],
          'counter.values': [],
          'counter.marathon': [event],
          'screen.break': [],
          'screen.warnings': [],
          'screen.appearance': [],
          'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
        },
      }),
    })
    await flushPromises()
  }

  it('shows where its overlay is in OBS once', async () => {
    const wrapper = await marathonPage()
    expect(wrapper.findAllComponents(ObsStatusLink)).toHaveLength(1)
  })

  it('shows the remaining time and state, pauses, resumes, adds time and saves the options', async () => {
    const wrapper = await marathonPage()
    await receive(marathon({}))
    expect(wrapper.get('.remaining').text()).toContain('1:02:05')
    expect(wrapper.get('.remaining').text()).toContain(t('counter.marathon.paused'))
    const button = (label: string) => wrapper.findAll('button').find((b) => b.text() === label)!
    await button(t('counter.marathon.resume')).trigger('click')
    expect(post).toHaveBeenCalledWith('/api/admin/counters/marathon/pause', { body: { paused: false } })

    await wrapper.get('#marathon-add-minutes').element.closest('form')!.dispatchEvent(new Event('submit'))
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/counters/marathon/add', { body: { minutes: 10 } })

    const hours = wrapper.get('#marathon-hours')
    await hours.setValue('12')
    await hours.trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/counters/marathon/options', {
      body: { sub_minutes: 5, bits_minutes: 2, max_hours: 12 },
    })

    await receive(marathon({ paused: false, live: false }))
    expect(wrapper.get('.remaining').text()).toContain(t('counter.marathon.waiting'))
  })

  it('saves options changed together one after another, each with the other', async () => {
    const wrapper = await marathonPage()
    await receive(marathon({}))
    const release = holdNextPut()
    await wrapper.get('#marathon-sub').setValue('7')
    await wrapper.get('#marathon-sub').trigger('blur')
    await wrapper.get('#marathon-hours').setValue('12')
    await wrapper.get('#marathon-hours').trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    release()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(2)
    expect(put).toHaveBeenLastCalledWith('/api/admin/counters/marathon/options', {
      body: { sub_minutes: 7, bits_minutes: 2, max_hours: 12 },
    })
  })
})

describe('counterTile', () => {
  it('shows the first counter big, the others on the line, or that there is none', () => {
    expect(counterTile([{ id: 'a', name: '死亡次數', value: 1200 }, { id: 'b', name: '被抓包', value: 3 }])).toEqual({
      state: 'ready',
      num: '1,200',
      unit: '死亡次數',
      text: t('counter.line', { name: '被抓包', value: 3 }),
    })
    expect(counterTile([{ id: 'a', name: '死亡次數', value: 12 }])).toEqual({ state: 'ready', num: '12', unit: '死亡次數', text: '' })
    expect(counterTile([])).toEqual({ state: 'ready', text: t('counter.empty') })
  })
})
