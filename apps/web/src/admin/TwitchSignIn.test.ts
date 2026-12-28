// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import { picking } from './scopes'
import TwitchSignIn from './TwitchSignIn.vue'
import { invoke } from '@tauri-apps/api/core'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { PUT: vi.fn(), POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const ok = (data?: unknown) => ({ data, response: new Response(null, { status: data === undefined ? 204 : 200 }) })
const t = i18n.global.t
const signedIn: Schemas['Overview'] = {
  client_id: 'cid',
  status: { state: 'signed_in', user_id: '42', login: 'streamer' },
  eventsub_connected: true,
  irc_connected: false, scopes: [],
}
const signedOut: Schemas['Overview'] = { client_id: 'cid', status: { state: 'signed_out' }, eventsub_connected: false, irc_connected: false, scopes: [] }
const pending: Schemas['Overview'] = {
  client_id: 'cid',
  eventsub_connected: false,
  irc_connected: false, scopes: [],
  status: { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 },
}

/** Mounted like its parents do: `run` performs the action, then the overview changes to `after`. */
function mountSignIn(overview: Schemas['Overview'], after: Schemas['Overview']) {
  const wrapper = mount(TwitchSignIn, {
    props: {
      overview,
      busy: false,
      run: async (action: () => Promise<unknown>) => {
        await action()
        await wrapper.setProps({ overview: after })
      },
    },
    global: { plugins: [i18n, OpenVue] },
    attachTo: document.body,
  })
  return wrapper
}

async function press(wrapper: ReturnType<typeof mountSignIn>, label: string) {
  const button = wrapper.findAll('button').find((b) => b.text() === label)!
  ;(button.element as HTMLButtonElement).focus()
  await button.trigger('click')
  await flushPromises()
}

beforeEach(() => {
  HTMLDialogElement.prototype.showModal = function () {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (value?: string) {
    if (value !== undefined) this.returnValue = value
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
afterEach(() => (document.body.innerHTML = ''))

// Each action replaces the button it was started from; focus goes to the main control of the new state.
describe('TwitchSignIn focus', () => {
  it('after signing out, is on sign in', async () => {
    client.POST.mockResolvedValue(ok())
    const wrapper = mountSignIn(signedIn, signedOut)
    await press(wrapper, t('twitch.logout'))
    // It asks first.
    expect(client.POST).not.toHaveBeenCalled()
    await wrapper.findAll('.confirm button').find((b) => b.text() === t('twitch.logout'))!.trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/twitch/logout')
    expect(document.activeElement?.textContent).toBe(t('twitch.login'))
  })

  it('stays signed in when the question before signing out is cancelled', async () => {
    const wrapper = mountSignIn(signedIn, signedOut)
    await press(wrapper, t('twitch.logout'))
    expect(document.activeElement?.textContent).toBe(t('features.cancel'))
    await press(wrapper, t('features.cancel'))
    expect(client.POST).not.toHaveBeenCalled()
    expect(document.activeElement?.textContent).toBe(t('twitch.logout'))
  })

  it('after starting a sign-in, is on opening the activation page', async () => {
    client.POST.mockResolvedValue(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 }))
    const wrapper = mountSignIn(signedOut, pending)
    await press(wrapper, t('twitch.login'))
    // The permission list comes first; nothing is sent until it is confirmed.
    expect(client.POST).not.toHaveBeenCalled()
    picking.value!.done({ scopes: ['user:write:chat'], enable: [] })
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['user:write:chat'] } })
    expect(document.activeElement?.textContent).toBe(t('twitch.openActivate'))
  })

  it('opens the activation page with the code of this sign-in filled in', async () => {
    vi.mocked(invoke).mockResolvedValue(undefined)
    const wrapper = mountSignIn(pending, pending)
    await press(wrapper, t('twitch.openActivate'))
    expect(invoke).toHaveBeenCalledWith('open_twitch_activate', { code: 'ABCD' })
  })

  it('keeps no clock running while no code shows', () => {
    vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'] })
    try {
      mountSignIn(signedIn, signedIn)
      expect(vi.getTimerCount()).toBe(0)
    } finally {
      vi.useRealTimers()
    }
  })

  it('counts the code down, and says when it has expired', async () => {
    vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'] })
    vi.setSystemTime(1_000_000)
    try {
      const soon = { ...pending, status: { ...pending.status, expires_at_ms: 1_000_000 + 90_000 } } as Schemas['Overview']
      const wrapper = mountSignIn(soon, soon)
      expect(wrapper.text()).toContain(t('twitch.expiresIn', { time: '1:30' }))
      vi.advanceTimersByTime(85_000)
      await flushPromises()
      expect(wrapper.text()).toContain(t('twitch.expiresIn', { time: '0:05' }))
      vi.advanceTimersByTime(5_000)
      await flushPromises()
      expect(wrapper.text()).toContain(t('twitch.expired'))
    } finally {
      vi.useRealTimers()
    }
  })

  it('after saving the Client ID, is on sign in', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = mountSignIn(signedOut, signedOut)
    await press(wrapper, t('twitch.changeClientId'))
    expect(document.activeElement?.id).toBe('client-id')
    await wrapper.get('#client-id').setValue('newcid')
    ;(wrapper.get('button[type="submit"]').element as HTMLButtonElement).focus()
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(document.activeElement?.textContent).toBe(t('twitch.login'))
  })
})

describe('TwitchSignIn code and place', () => {
  it('copies the sign-in code, and says so', async () => {
    const writeText = vi.fn(() => Promise.resolve())
    vi.stubGlobal('navigator', { clipboard: { writeText } })
    const wrapper = mountSignIn(pending, pending)
    await wrapper.get(`[aria-label="${t('copy.label', { name: t('copy.code') })}"]`).trigger('click')
    await flushPromises()
    expect(writeText).toHaveBeenCalledWith('ABCD')
    expect(wrapper.get('[role="status"]').text()).toBe(t('copy.done', { name: t('copy.code') }))
    vi.unstubAllGlobals()
  })

  it('in Settings, puts focus back on the folded Client ID after saving it while signed in', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = mount(TwitchSignIn, {
      props: { overview: signedIn, busy: false, run: async (action: () => Promise<unknown>) => void (await action()), place: 'settings' },
      global: { plugins: [i18n, OpenVue] },
      attachTo: document.body,
    })
    const box = wrapper.get('details.client-id').element as HTMLDetailsElement
    box.open = true
    await wrapper.get('details.client-id').trigger('toggle')
    expect((wrapper.get('#client-id').element as HTMLInputElement).value).toBe('cid')
    ;(wrapper.get('details button[type="submit"]').element as HTMLButtonElement).focus()
    await wrapper.get('details form').trigger('submit')
    await flushPromises()
    expect(box.open).toBe(false)
    expect(document.activeElement?.tagName).toBe('SUMMARY')
  })

  const noClientId: Schemas['Overview'] = { ...signedOut, client_id: '' }
  // The fold opens after mounting; its toggle event (which fills the field from the saved ID) comes a task later.
  const opened = async () => {
    await flushPromises()
    await new Promise((r) => setTimeout(r))
  }
  const inSettings = (overview: Schemas['Overview'], run: (action: () => Promise<unknown>) => Promise<void>) =>
    mount(TwitchSignIn, { props: { overview, busy: false, run, place: 'settings' }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })

  it('in Settings without a Client ID, shows it open, and 登入 Twitch in the card head goes to the field', async () => {
    const run = vi.fn(async (action: () => Promise<unknown>) => void (await action()))
    const listBefore = picking.value
    const wrapper = inSettings(noClientId, run)
    await opened()
    const box = wrapper.get('details.client-id').element as HTMLDetailsElement
    expect(box.open).toBe(true)
    expect(box.textContent).toContain('http://localhost')
    expect(wrapper.find('form:not(details form)').exists()).toBe(false)
    // 登入 Twitch is in the card's head (SettingsConnections.vue), so not here too.
    expect(wrapper.findAll('button').some((b) => b.text() === t('twitch.login'))).toBe(false)

    // Folded by hand, it stays folded through other changes.
    box.open = false
    await wrapper.setProps({ busy: true })
    await wrapper.setProps({ busy: false })
    expect(box.open).toBe(false)

    await (wrapper.vm as unknown as { start: () => Promise<void> }).start()
    await flushPromises()
    expect(box.open).toBe(true)
    expect(document.activeElement?.id).toBe('client-id')
    // Nothing is read or sent, and no permission list opens.
    expect(run).not.toHaveBeenCalled()
    expect(client.POST).not.toHaveBeenCalled()
    expect(picking.value).toBe(listBefore)
  })

  it('in Settings without a Client ID, folds it after saving, and 登入 then signs in', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = inSettings(noClientId, async (action) => {
      await action()
      await wrapper.setProps({ overview: signedOut })
    })
    await opened()
    await wrapper.get('#client-id').setValue('newcid')
    await wrapper.get('details form').trigger('submit')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/twitch/client-id', { body: { client_id: 'newcid' } })
    expect((wrapper.get('details.client-id').element as HTMLDetailsElement).open).toBe(false)
    expect(document.activeElement?.tagName).toBe('SUMMARY')
    void (wrapper.vm as unknown as { start: () => Promise<void> }).start()
    await flushPromises()
    expect(picking.value).toBeDefined()
    picking.value!.done(undefined)
    await flushPromises()
  })

  it('in Settings, keeps the Client ID open with what was typed when saving it fails', async () => {
    client.PUT.mockRejectedValue(new Error('refused'))
    // The parent's runner reports a failure and goes on.
    const wrapper = inSettings(noClientId, async (action) => void (await action().catch(() => {})))
    await opened()
    await wrapper.get('#client-id').setValue('badcid')
    await wrapper.get('details form').trigger('submit')
    await flushPromises()
    expect((wrapper.get('details.client-id').element as HTMLDetailsElement).open).toBe(true)
    expect((wrapper.get('#client-id').element as HTMLInputElement).value).toBe('badcid')
  })

  it('without a Client ID, the drawer and first-run setup still show the form itself', () => {
    for (const place of ['drawer', 'setup'] as const) {
      const wrapper = mount(TwitchSignIn, { props: { overview: noClientId, busy: false, run: async () => {}, place }, global: { plugins: [i18n, OpenVue] } })
      expect(wrapper.find('details').exists(), place).toBe(false)
      expect(wrapper.find('form #client-id').exists(), place).toBe(true)
    }
  })

  it('leaves out 變更 Client ID in first-run setup, which has a step for it', async () => {
    const label = (w: ReturnType<typeof mount>) => w.findAll('button').some((b) => b.text() === t('twitch.changeClientId'))
    expect(label(mountSignIn(signedOut, signedOut))).toBe(true)
    const setup = mount(TwitchSignIn, { props: { overview: signedOut, busy: false, run: async () => {}, place: 'setup' }, global: { plugins: [i18n, OpenVue] } })
    expect(label(setup)).toBe(false)
  })
})
