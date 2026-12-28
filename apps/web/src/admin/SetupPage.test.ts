// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { setTwitchOverview, twitchOverview } from './status'
import { forgetSetup, needsSetup } from './setup'
import SetupPage from './SetupPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const failed = () => Promise.resolve({ error: { code: 'e2e.unmocked' }, response: new Response(null, { status: 404 }) })
let put: ReturnType<typeof vi.fn>

beforeEach(() => {
  forgetSetup()
  setTwitchOverview(undefined)
  toastAdd.mockReset()
  put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
})
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

describe('needsSetup', () => {
  it('follows the Host, asks once, and counts a failed request as done', async () => {
    const get = vi.spyOn(client, 'GET').mockImplementation((() => ok({ done: false })) as never)
    expect(await needsSetup()).toBe(true)
    expect(await needsSetup()).toBe(true)
    expect(get).toHaveBeenCalledTimes(1)
    forgetSetup()
    get.mockImplementation((() => ok({ done: true })) as never)
    expect(await needsSetup()).toBe(false)
    forgetSetup()
    get.mockImplementation(failed as never)
    expect(await needsSetup()).toBe(false)
  })
})

describe('首次設定', () => {
  let overview = { client_id: '', irc_connected: false, status: { state: 'signed_out' } }
  beforeEach(() => (overview = { client_id: '', irc_connected: false, status: { state: 'signed_out' } }))

  /** Opens the wizard; given what OBS holds, with OBS connected before it, so it starts at the last step. */
  async function open(sources?: object) {
    const saved = { host: '127.0.0.1', port: 4455, ...(sources ? { status: { state: 'connected' } } : {}) }
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      path === '/api/admin/twitch'
        ? ok(overview)
        : path === '/api/admin/obs'
          ? ok(saved)
          : path === '/api/admin/obs/sources' && sources
            ? ok(structuredClone(sources))
            : ok()) as never)
    const router = testRouter([{ path: '/setup', component: SetupPage }])
    await router.push('/setup')
    const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    return { w, router }
  }
  type Page = Awaited<ReturnType<typeof open>>['w']
  const button = (w: Page, label: string) => w.findAll('button').find((b) => b.text() === label)!
  /** From registering the app to `step`, with a Client ID Twitch knows. */
  async function walkTo(w: Page, step: 'signIn' | 'obs') {
    put.mockImplementation((path: string) => {
      if (path === '/api/admin/twitch/client-id') overview = { ...overview, client_id: 'abc' }
      return ok()
    })
    await button(w, t('setup.next')).trigger('click')
    await w.get('#setup-client-id').setValue('abc')
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    if (step === 'obs') await button(w, t('setup.next')).trigger('click')
    expect(w.get('h2').text()).toBe(t(`setup.heading.${step}`))
    put.mockClear()
  }

  it('walks the five steps, saves OBS on the way, and finishes on home for good', async () => {
    const { w, router } = await open()
    expect(w.get('h2').text()).toBe(t('setup.heading.register'))
    expect(button(w, t('setup.back')).attributes('disabled')).toBeDefined()
    // Not shown on the first step, but it keeps its place.
    expect(button(w, t('setup.back')).isVisible()).toBe(false)
    await button(w, t('setup.next')).trigger('click')
    expect(button(w, t('setup.back')).isVisible()).toBe(true)
    await button(w, t('setup.back')).trigger('click')
    expect(w.get('h2').text()).toBe(t('setup.heading.register'))
    await walkTo(w, 'obs')
    await w.get('#setup-obs-port').setValue('4460')
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs', { body: { host: '127.0.0.1', port: 4460 } })
    expect(w.get('h2').text()).toBe(t('setup.heading.overlays'))
    await button(w, t('setup.finish')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/first-run', { body: { done: true } })
    expect(router.currentRoute.value.path).toBe('/')
    expect(await needsSetup()).toBe(false)
  })

  it('stays on the step the streamer moved to while the first read was still out', async () => {
    let answer!: () => void
    const slow = new Promise<void>((r) => (answer = r))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      path === '/api/admin/twitch'
        ? slow.then(() => ok({ client_id: '', irc_connected: false, status: { state: 'signed_out' } }))
        : path === '/api/admin/obs'
          ? ok({ host: '127.0.0.1', port: 4455, status: { state: 'reconnecting', reason: null } })
          : ok()) as never)
    const router = testRouter([{ path: '/setup', component: SetupPage }])
    await router.push('/setup')
    const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(w.get('h2').text()).toBe(t('setup.heading.clientId'))
    // The read says to start at registering the app, but the streamer has already moved past it.
    answer()
    await flushPromises()
    expect(w.get('h2').text()).toBe(t('setup.heading.clientId'))
  })

  it('adds an overlay to the scene on air from the last step, and shows the ones already there as on', async () => {
    overview = { client_id: 'abc', irc_connected: false, status: { state: 'signed_in' } }
    const chat = { name: 'Chat', overlay: '/overlay/chat/', scenes: ['Game'], indirect: [] }
    const obs = { connected: true, local: true, live_scene: 'Game', scenes: ['Game'], sources: [chat] }
    const post = vi.spyOn(client, 'POST').mockImplementation((() => {
      obs.sources = [chat, { name: 'Sound', overlay: '/overlay/sound/', scenes: ['Game'], indirect: [] }]
      return ok()
    }) as never)
    const { w } = await open(obs)
    const toggle = (id: string) =>
      w.get(`input[aria-label="${t('setup.overlays.addFor', { name: t(`obsSources.names.${id}`), scene: 'Game' })}"]`)
    const checked = (id: string) => (toggle(id).element as HTMLInputElement).checked
    expect([checked('chat'), checked('sound')]).toEqual([true, false])
    expect(w.text()).toContain(t('obsSources.audioOnly'))
    await toggle('sound').setValue(true)
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/obs/sources', {
      body: expect.objectContaining({ scene: 'Game', overlay: '/overlay/sound/', width: 100, height: 100 }),
    })
    expect(checked('sound')).toBe(true)
    // A refused change says so and leaves the switch as OBS has it.
    post.mockImplementation((() => Promise.resolve({ error: { code: 'obs.request_failed' }, response: new Response(null, { status: 502 }) })) as never)
    await toggle('alerts').trigger('change')
    await flushPromises()
    expect(post).toHaveBeenCalledTimes(2)
    expect(toastAdd).toHaveBeenCalled()
    expect(checked('alerts')).toBe(false)
  })

  it('shows an overlay only in a group on the last step as on, labelled and not switchable', async () => {
    overview = { client_id: 'abc', irc_connected: false, status: { state: 'signed_in' } }
    const chat = { name: 'Chat', overlay: '/overlay/chat/', scenes: ['Game'], indirect: [{ scene: 'Game', via: 'group' }] }
    const { w } = await open({ connected: true, local: true, live_scene: 'Game', scenes: ['Game'], sources: [chat] })
    const toggle = w.get(`input[aria-label="${t('setup.overlays.addFor', { name: t('obsSources.names.chat'), scene: 'Game' })}"]`)
      .element as HTMLInputElement
    expect([toggle.checked, toggle.disabled]).toEqual([true, true])
    expect(toggle.closest('td')!.textContent).toContain(t('obsSources.via.group'))
  })

  it('lists only addresses and sizes on the last step while OBS is not connected', async () => {
    overview = { client_id: 'abc', irc_connected: false, status: { state: 'signed_in' } }
    const { w } = await open({ connected: false, local: true, live_scene: null, scenes: [], sources: [] })
    for (const o of ['/overlay/chat/', '/overlay/alerts/', '/overlay/checkin/', '/overlay/sound/']) expect(w.text()).toContain(o)
    expect(w.text()).toContain('1920 × 1080')
    expect(w.text()).toContain(t('obsSources.audioOnly'))
    expect(w.find('input[role="switch"]').exists()).toBe(false)
  })

  it('keeps the OBS step on a port out of range', async () => {
    const { w } = await open()
    await walkTo(w, 'obs')
    await w.get('#setup-obs-port').setValue('70000')
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(put).not.toHaveBeenCalled()
    expect(w.get('h2').text()).toBe(t('setup.heading.obs'))
  })

  it('skips the whole setup from any step', async () => {
    const { w, router } = await open()
    await button(w, t('setup.later')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/first-run', { body: { done: true } })
    expect(router.currentRoute.value.path).toBe('/')
  })

  it('saves the Client ID with 下一步, and stays on its step while it is missing', async () => {
    const { w } = await open()
    await button(w, t('setup.next')).trigger('click')
    // One field and the step buttons: no separate 儲存.
    expect(button(w, t('twitch.save'))).toBeUndefined()
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(put).not.toHaveBeenCalled()
    expect(w.get('h2').text()).toBe(t('setup.heading.clientId'))
    expect(w.get('#setup-client-id-error').text()).toBe(t('setup.clientIdMissing'))
    put.mockImplementation((path: string) => {
      if (path === '/api/admin/twitch/client-id') overview = { ...overview, client_id: 'abc' }
      return ok()
    })
    await w.get('#setup-client-id').setValue(' abc ')
    await w.get('form.client-id').trigger('submit')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/twitch/client-id', { body: { client_id: 'abc' } })
    expect(w.get('h2').text()).toBe(t('setup.heading.signIn'))
  })

  it('ticks the Twitch permissions on the sign-in step itself, signs in for those only, then shows the code', async () => {
    const { w } = await open()
    await walkTo(w, 'signIn')
    const post = vi.spyOn(client, 'POST').mockImplementation(((path: string) => {
      if (path !== '/api/admin/twitch/login') return ok()
      overview = { ...overview, status: { state: 'pending', user_code: 'ABCD-1234', expires_at_ms: Date.now() + 60_000 } } as never
      return ok({ user_code: 'ABCD-1234' })
    }) as never)
    expect((w.get('#scope-base').element as HTMLInputElement).disabled).toBe(true)
    await w.get('#scope-polls').setValue(true)
    // The overview arriving again (a live status) leaves the ticks alone.
    setTwitchOverview({ ...twitchOverview.value! })
    await flushPromises()
    expect((w.get('#scope-polls').element as HTMLInputElement).checked).toBe(true)
    ;(button(w, t('setup.signIn.getCode')).element as HTMLElement).focus()
    await button(w, t('setup.signIn.getCode')).trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['channel:manage:polls', 'channel:manage:predictions'] } })
    expect(w.find('#scope-polls').exists()).toBe(false)
    expect(w.text()).toContain('ABCD-1234')
    expect(document.activeElement?.textContent).toContain(t('twitch.openActivate'))
  })

  it('saves the Client ID once and moves one step when Enter is pressed twice', async () => {
    const { w } = await open()
    await button(w, t('setup.next')).trigger('click')
    let answer!: () => void
    put.mockImplementation((path: string) => {
      if (path === '/api/admin/twitch/client-id') overview = { ...overview, client_id: 'abc' }
      return new Promise((r) => (answer = () => r({ data: undefined, response: new Response(null, { status: 204 }) })))
    })
    await w.get('#setup-client-id').setValue('abc')
    await w.get('form.client-id').trigger('submit')
    await w.get('form.client-id').trigger('submit')
    // What is typed now would be left behind.
    expect(w.get<HTMLInputElement>('#setup-client-id').element.readOnly).toBe(true)
    answer()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(w.get('h2').text()).toBe(t('setup.heading.signIn'))
  })

  it('keeps a refused Client ID on its step with the reason under the field, and moves on unchanged without saving', async () => {
    overview = { ...overview, client_id: 'saved' }
    const { w } = await open()
    // Signed out with a Client ID: it starts at signing in; back to the Client ID, which shows what is saved.
    await button(w, t('setup.back')).trigger('click')
    expect((w.get('#setup-client-id').element as HTMLInputElement).value).toBe('saved')
    put.mockImplementation(() => Promise.resolve({ error: { code: 'twitch.unknown_client_id' }, response: new Response(null, { status: 400 }) }))
    await w.get('#setup-client-id').setValue('wrong')
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(w.get('h2').text()).toBe(t('setup.heading.clientId'))
    expect(w.get('#setup-client-id-error').text()).toBe(t('errors.twitch.unknown_client_id'))
    expect(w.get('#setup-client-id').attributes('aria-describedby')).toBe('setup-client-id-error')
    expect(toastAdd).not.toHaveBeenCalled()

    // Another step clears the error; back again, the saved value goes on without a save.
    await button(w, t('setup.back')).trigger('click')
    await button(w, t('setup.next')).trigger('click')
    expect(w.find('#setup-client-id-error').exists()).toBe(false)
    put.mockClear()
    await button(w, t('setup.next')).trigger('click')
    await flushPromises()
    expect(put).not.toHaveBeenCalled()
    expect(w.get('h2').text()).toBe(t('setup.heading.signIn'))
  })

  it('keeps the shared Twitch state current, which the permission list reads', async () => {
    overview = { ...overview, client_id: 'abc' }
    await open()
    expect(twitchOverview.value).toEqual(overview)
  })

  it('says so when copying fails', async () => {
    vi.stubGlobal('navigator', { clipboard: { writeText: () => Promise.reject(new Error('busy')) } })
    const { w } = await open()
    await w.get(`[aria-label="${t('copy.label', { name: ' Redirect URL' })}"]`).trigger('click')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('chat.copyFailed') }))
    vi.unstubAllGlobals()
  })
})
