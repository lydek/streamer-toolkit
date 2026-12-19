// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { HOME_DRAWER } from './homeDrawer'
import { BUILT_IN } from './rehearsal'
import RehearsalDrawer from './RehearsalDrawer.vue'
import RehearsalPage from './RehearsalPage.vue'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'

const t = i18n.global.t

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
let post: ReturnType<typeof vi.fn>
const sockets: { onmessage?: (e: { data: string }) => void }[] = []
let seq: number

const receive = (type: string, payload: unknown) => sockets.at(-1)!.onmessage!({ data: JSON.stringify({ type, seq: ++seq, payload }) })
/** The Host's word on which script runs, as the first message of a connection. */
const connected = (running: { name: string; ends_at: string } | null) => {
  const empty = ['obs.status', 'obs.state', 'clip.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'chat.message']
  receive('snapshot', { ...Object.fromEntries(empty.map((type) => [type, []])), 'rehearsal.state': [{ payload: { running } }] })
}
const script = (name: string) => ({ name, ends_at: '2026-12-09T10:00:00.000Z' })
const mountPage = () => mount(RehearsalPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
const stopButton = (wrapper: ReturnType<typeof mountPage>) => wrapper.findAll('button').find((b) => b.text() === t('rehearsal.stop'))

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  seq = 0
  vi.stubGlobal('WebSocket', class {
    onmessage?: (e: { data: string }) => void
    constructor() {
      sockets.push(this)
    }
    close() {}
  })
  post = vi.fn((path: string, init?: { body: { script: string } }) => {
    if (path === '/api/admin/simulate/script' && init?.body.script.includes('broken')) {
      return Promise.resolve({ error: { code: 'rehearsal.invalid', line: 3, step: null }, response: new Response(null, { status: 400 }) })
    }
    return path === '/api/admin/simulate/script' ? ok({ steps: 10, duration_ms: 9000 }) : ok()
  })
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    path === '/api/admin/checkin/settings' ? ok({ card_slots: 5 }) : ok()) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('names the script size limit from limits.json', () => {
  const wrapper = mountPage()
  expect(wrapper.text()).toContain(`最多 ${limits.rehearsal.scriptMaxBytes / 1024} KB`)
})

it('plays a built-in script at the chosen speed, stops it, and names the line of a broken file', async () => {
  const wrapper = mountPage()
  connected(null)
  await wrapper.findAll('[aria-labelledby="rh-speed"] button').find((b) => b.text() === t('rehearsal.speeds.double'))!.trigger('click')
  await wrapper.findAll('li').find((l) => l.text().includes(t('rehearsal.scripts.checkins')))!.get('button').trigger('click')
  await flushPromises()
  const body = post.mock.calls[0][1].body as { script: string; speed: string }
  expect(body.speed).toBe('double')
  const stamps = JSON.parse(body.script).steps.map((s: { stamps: number }) => s.stamps)
  // A card of 5 slots: no step asks for more, and the last one fills it.
  expect(stamps).toEqual([1, 2, 3, 4, 5, 5, 5, 5, 5, 5])
  expect(body).toMatchObject({ name: t('rehearsal.scripts.checkins') })
  receive('rehearsal.state', { running: script(t('rehearsal.scripts.checkins')) })
  await flushPromises()

  await stopButton(wrapper)!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/simulate/script/stop')
  // The Host says it stopped: a file can be played again.
  receive('rehearsal.state', { running: null })
  await flushPromises()

  const input = wrapper.get<HTMLInputElement>('#rh-file')
  Object.defineProperty(input.element, 'files', { value: [new File(['{ broken'], 'mine.json')] })
  await input.trigger('change')
  await flushPromises()
  expect(post.mock.calls.at(-1)![1].body.name).toBe('mine.json')
  expect(wrapper.get('[role="alert"]').text()).toBe(t('rehearsal.badLine', { line: 3 }))
})

it('shows the stop bar for a script already running on the Host, until the Host says it ended', async () => {
  const wrapper = mountPage()
  connected(script('<b>mine</b>.json'))
  await flushPromises()
  // A file's name is text, never markup.
  expect(wrapper.get('[role="status"]').text()).toContain(`${t('rehearsal.running')}：<b>mine</b>.json`)
  expect(stopButton(wrapper)).toBeDefined()

  receive('rehearsal.state', { running: null })
  await flushPromises()
  expect(stopButton(wrapper)).toBeUndefined()
})

it('does not send a file whose read ends after another script started', async () => {
  const wrapper = mountPage()
  connected(null)
  await flushPromises()
  let read!: (text: string) => void
  const file = new File(['{}'], 'mine.json')
  file.text = () => new Promise((done) => (read = done))
  const input = wrapper.get<HTMLInputElement>('#rh-file')
  Object.defineProperty(input.element, 'files', { value: [file] })
  await input.trigger('change')
  // Another window starts one while the file is still being read.
  receive('rehearsal.state', { running: script(t('rehearsal.scripts.raid')) })
  await flushPromises()
  read('{"steps": []}')
  await flushPromises()
  expect(post).not.toHaveBeenCalledWith('/api/admin/simulate/script', expect.anything())
})

it('disables every 開始 and 匯入劇本, on the page and in the home drawer, while a script runs', async () => {
  const page = mountPage()
  const drawer = mount(RehearsalDrawer, {
    props: { title: '' },
    global: { plugins: [testRouter(), i18n, OpenVue], provide: { [HOME_DRAWER as symbol]: { failed: vi.fn() } }, stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } } },
  })
  const starts = () => [page, drawer].flatMap((w) => w.findAll('button').filter((b) => b.text() === t('rehearsal.start')))
  const file = () => page.get<HTMLInputElement>('#rh-file').element
  const pickButton = () => page.get('.own-card button')
  connected(null)
  await flushPromises()
  expect(starts()).toHaveLength(2 * BUILT_IN.length)
  expect(starts().map((b) => b.attributes('disabled'))).toEqual(starts().map(() => undefined))
  expect([file().disabled, pickButton().attributes('disabled')]).toEqual([false, undefined])

  receive('rehearsal.state', { running: script(t('rehearsal.scripts.raid')) })
  await flushPromises()
  expect(starts().every((b) => b.attributes('disabled') !== undefined)).toBe(true)
  expect([file().disabled, pickButton().attributes('disabled')]).toEqual([true, ''])

  // Played to the end (or stopped): all of them work again.
  receive('rehearsal.state', { running: null })
  await flushPromises()
  expect(starts().every((b) => b.attributes('disabled') === undefined)).toBe(true)
  expect(file().disabled).toBe(false)
  drawer.unmount()
})
