// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import FeatureOffPage from './FeatureOffPage.vue'
import { FEATURES, shareModules, useModules } from './features'
import { turnedOn } from './page'
import { switchProfile } from './profiles'
import { clearGrant, clearPicking, pendingGrant, picking } from './scopes'
import { setServices } from './services'
import { setTwitchOverview } from './status'
import { tabPage } from './tabs'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const feature = (id: string) => FEATURES.find((f) => f.id === id)!
/** The notice's own buttons, not the closed confirmation's. */
const buttons = (w: ReturnType<typeof mount>) => w.findAll('.off-card button').map((b) => b.text())
const button = (w: ReturnType<typeof mount>, label: string) => w.findAll('button').find((b) => b.text() === label)!

async function offPage(id: string, path: string) {
  const router = testRouter([{ path: '/settings/:section', component: { render: () => null } }])
  await router.push(path)
  const wrapper = mount(FeatureOffPage, { props: { feature: feature(id) }, global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
  return { wrapper, router }
}

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
  setServices({ unused: [], parked: [] })
  setTwitchOverview(undefined)
  clearPicking()
  clearGrant()
  turnedOn.path = ''
})

it("says the feature is off and leads to its row in settings, focusing the notice", async () => {
  const { wrapper, router } = await offPage('bot', '/commands')
  const title = wrapper.get('h1')
  expect(title.text()).toBe(t('features.offPage', { name: t('features.bot.name') }))
  expect(document.activeElement).toBe(title.element)
  expect(buttons(wrapper)).toEqual([t('features.turnOn'), t('features.toSettings')])
  await button(wrapper, t('features.toSettings')).trigger('click')
  await flushPromises()
  expect(router.currentRoute.value.fullPath).toBe('/settings/features#feat-bot')
})

it('turns a feature with nothing to ask on at once, and the page it shows focuses its title', async () => {
  shareModules([{ id: 'counter', enabled: false, closed: false }])
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  const get = vi.spyOn(client, 'GET').mockImplementation((() => ok([{ id: 'counter', enabled: true, closed: false }])) as never)
  const { wrapper } = await offPage('counters', '/counters')
  await button(wrapper, t('features.turnOn')).trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/modules/{id}', { params: { path: { id: 'counter' } }, body: { enabled: true, close: false } })
  expect(get).toHaveBeenCalledWith('/api/admin/modules')
  expect(useModules().hidden.value.has('/counters')).toBe(false)
  expect(turnedOn.path).toBe('/counters')
})

it('says why it could not turn on, keeps the focus on 開啟 and nothing for the page to focus', async () => {
  shareModules([{ id: 'counter', enabled: false, closed: false }])
  vi.spyOn(client, 'PUT').mockImplementation((() => Promise.resolve({ error: { code: 'x' }, response: new Response(null, { status: 500 }) })) as never)
  vi.spyOn(client, 'GET').mockImplementation((() => ok([{ id: 'counter', enabled: false, closed: false }])) as never)
  const { wrapper } = await offPage('counters', '/counters')
  const on = button(wrapper, t('features.turnOn'))
  ;(on.element as HTMLElement).focus()
  await on.trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalled()
  expect(turnedOn.path).toBe('')
  expect(document.activeElement).toBe(on.element)
})

it('asks first for what it requires; a cancel turns nothing on and gives the focus back to 開啟', async () => {
  shareModules([
    { id: 'songs', enabled: false, closed: false },
    { id: 'singing-booth', enabled: false, closed: false },
  ])
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  vi.spyOn(client, 'GET').mockImplementation((() => ok([])) as never)
  const { wrapper } = await offPage('singingBooth', '/singing-booth')
  const on = button(wrapper, t('features.turnOn'))
  ;(on.element as HTMLElement).focus()
  await on.trigger('click')
  const dialog = wrapper.get('dialog')
  expect(dialog.attributes('open')).toBeDefined()
  expect(dialog.get('h2').text()).toBe(t('features.confirm.onTitle', { name: t('features.singingBooth.name') }))
  expect(dialog.findAll('li').map((li) => li.text())).toEqual([t('features.songs.name')])
  // Nothing is lost by it, so Enter confirms.
  expect(dialog.get('[autofocus]').text()).toBe(t('features.confirm.onOk'))
  await button(wrapper, t('features.cancel')).trigger('click')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(document.activeElement).toBe(on.element)

  await on.trigger('click')
  await button(wrapper, t('features.confirm.onOk')).trigger('click')
  await flushPromises()
  expect(put.mock.calls.map((c) => (c[1] as { params: { path: { id: string } } }).params.path.id)).toEqual(['songs', 'singing-booth'])
})

it('opens the permission list with the scopes it still needs ticked, then the sign-in, which turns it on', async () => {
  shareModules([{ id: 'bot', enabled: false, closed: false }])
  setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: [], status: { state: 'signed_in', user_id: '1', login: 'me' } } as never)
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => ok()) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok({ user_code: 'ABCD' })) as never)
  const { wrapper, router } = await offPage('bot', '/commands')
  await button(wrapper, t('features.turnOn')).trigger('click')
  await flushPromises()
  expect(picking.value?.pre).toEqual(['user:write:chat'])
  picking.value!.done({ scopes: ['user:write:chat'], enable: [] })
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['user:write:chat'] } })
  expect(router.currentRoute.value.fullPath).toBe('/settings/connections#twitch')
  // Turned on once Twitch grants it (useGrant), not from here.
  expect(pendingGrant.value?.changes).toEqual([{ id: 'bot', enabled: true }])
  expect(put).not.toHaveBeenCalled()
})

it('holds a profile switch back until everything it turns on is saved', async () => {
  shareModules([
    { id: 'songs', enabled: false, closed: false },
    { id: 'singing-booth', enabled: false, closed: false },
  ])
  const releases: (() => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation((() => new Promise((done) => releases.push(() => done(ok())))) as never)
  vi.spyOn(client, 'GET').mockImplementation((() => ok([])) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok({ previous: '預設', held: [], unlinked: [], profiles: [] })) as never)
  const { wrapper } = await offPage('singingBooth', '/singing-booth')
  await button(wrapper, t('features.turnOn')).trigger('click')
  await button(wrapper, t('features.confirm.onOk')).trigger('click')
  await flushPromises()
  const switching = switchProfile('唱歌台')
  for (let i = 0; i < 2; i++) {
    await vi.waitFor(() => expect(releases).toHaveLength(i + 1))
    expect(post).not.toHaveBeenCalled()
    releases[i]()
  }
  await switching
  expect(post).toHaveBeenCalledWith('/api/admin/profile-switch', expect.anything())
})

it('only leads to settings for a feature locked by an unused service', async () => {
  setServices({ unused: ['twitch'], parked: [] })
  const { wrapper } = await offPage('bot', '/commands')
  expect(buttons(wrapper)).toEqual([t('features.toSettings')])
  expect(wrapper.get('button').classes()).toContain('p-button-secondary')
})

it("leads a page opened by other features' modules (兌換播放) to the first of them, which has a row", async () => {
  const router = testRouter()
  await router.push('/reward-playback')
  const playback = FEATURES.find((f) => f.id === 'rewardPlayback')!
  const first = FEATURES.find((f) => f.module === playback.openWith![0])!
  const wrapper = mount(FeatureOffPage, { props: { feature: playback }, global: { plugins: [router, i18n, OpenVue] } })
  expect(wrapper.get('h1').text()).toBe(t('features.offPage', { name: t(tabPage('/reward-playback')!.label) }))
  // No switch of its own to turn on.
  expect(buttons(wrapper)).toEqual([t('features.toSettings')])
  await wrapper.get('button').trigger('click')
  await flushPromises()
  expect(router.currentRoute.value.hash).toBe(`#feat-${first.id}`)
  wrapper.unmount()
})

it('reads the switches again when the window comes back to the front, so a change made elsewhere shows', async () => {
  const list = (enabled: boolean) => Promise.resolve({ data: [{ id: 'bot', enabled, closed: false }], response: new Response(null, { status: 200 }) })
  const get = vi.spyOn(client, 'GET').mockImplementation((() => list(true)) as never)
  const { hidden } = useModules()
  await flushPromises()
  get.mockImplementation((() => list(false)) as never)
  window.dispatchEvent(new Event('focus'))
  await flushPromises()
  expect(hidden.value.has('/commands')).toBe(true)
})
