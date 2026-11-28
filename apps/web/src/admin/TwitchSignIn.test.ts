// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import { picking } from './scopes'
import TwitchSignIn from './TwitchSignIn.vue'
import { invoke } from '@tauri-apps/api/core'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { PUT: vi.fn(), POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const ok = () => ({ data: undefined, response: new Response(null, { status: 204 }) })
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
    global: { plugins: [i18n, PrimeVue] },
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

afterEach(() => (document.body.innerHTML = ''))

// Each action replaces the button it was started from; focus goes to the main control of the new state.
describe('TwitchSignIn focus', () => {
  it('after signing out, is on sign in', async () => {
    client.POST.mockResolvedValue(ok())
    const wrapper = mountSignIn(signedIn, signedOut)
    await press(wrapper, t('twitch.logout'))
    expect(document.activeElement?.textContent).toBe(t('twitch.login'))
  })

  it('after starting a sign-in, is on opening the activation page', async () => {
    client.POST.mockResolvedValue(ok())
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
    await press(wrapper, t('twitch.copyCode'))
    expect(writeText).toHaveBeenCalledWith('ABCD')
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('twitch.codeCopied') }))
    vi.unstubAllGlobals()
  })

  it('in Settings, puts focus back on the folded Client ID after saving it while signed in', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = mount(TwitchSignIn, {
      props: { overview: signedIn, busy: false, run: async (action: () => Promise<unknown>) => void (await action()), place: 'settings' },
      global: { plugins: [i18n, PrimeVue] },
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

  it('leaves out 變更 Client ID in first-run setup, which has a step for it', async () => {
    const label = (w: ReturnType<typeof mount>) => w.findAll('button').some((b) => b.text() === t('twitch.changeClientId'))
    expect(label(mountSignIn(signedOut, signedOut))).toBe(true)
    const setup = mount(TwitchSignIn, { props: { overview: signedOut, busy: false, run: async () => {}, place: 'setup' }, global: { plugins: [i18n, PrimeVue] } })
    expect(label(setup)).toBe(false)
  })
})
