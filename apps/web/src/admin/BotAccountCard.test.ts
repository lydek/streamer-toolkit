// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount, RouterLinkStub } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import BotAccountCard from './BotAccountCard.vue'

const t = i18n.global.t

const client = vi.hoisted(() => ({ POST: vi.fn(async () => ({ data: undefined, response: new Response(null, { status: 204 }) })) }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

enableAutoUnmount(afterEach)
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

const overview = (bot?: Schemas['BotAccountStatus'], state = 'signed_in') =>
  ({ client_id: 'id', status: state === 'signed_in' ? { state, user_id: '1', login: 'me' } : { state }, bot_account: bot, scopes: [], eventsub_connected: true, irc_connected: true }) as Schemas['Overview']

const card = (value: Schemas['Overview']) =>
  mount(BotAccountCard, {
    props: { overview: value, busy: false, run: (action: () => Promise<unknown>) => action().then(() => {}) },
    global: { plugins: [i18n, OpenVue, ToastService], stubs: { RouterLink: RouterLinkStub } },
    attachTo: document.body,
  })
const button = (w: ReturnType<typeof card>, label: string) => w.findAll('button').find((b) => b.text() === label)

describe('機器人帳號', () => {
  it('offers signing in only while the broadcaster is signed in', async () => {
    const out = card(overview(undefined, 'signed_out'))
    expect(out.text()).toContain(t('settings.bot.out'))
    expect(button(out, t('settings.bot.login'))!.attributes('disabled')).toBeDefined()

    const ready = card(overview())
    await button(ready, t('settings.bot.login'))!.trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenLastCalledWith('/api/admin/twitch/bot/login')
  })

  it('counts the code down and hides it and its copy buttons once it lapsed', async () => {
    vi.useFakeTimers()
    const w = card(overview({ state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: Date.now() + 61_000 }))
    expect(w.text()).toContain(t('settings.bot.left', { time: '1:01' }))
    expect(w.get('.code').text()).toBe('ABCD')
    const copies = [t('copy.url'), t('copy.code')].map((name) => `[aria-label="${t('copy.label', { name })}"]`)
    for (const copy of copies) expect(w.find(copy).exists()).toBe(true)
    expect(w.get('b.copyable').text()).toBe('https://www.twitch.tv/activate')
    await vi.advanceTimersByTimeAsync(62_000)
    expect(w.find('.code').exists()).toBe(false)
    for (const copy of copies) expect(w.find(copy).exists()).toBe(false)
    expect(button(w, t('settings.bot.again'))).toBeDefined()
    vi.useRealTimers()
  })

  it('says who it is, or that it needs signing in again, and offers 登出 for both', () => {
    const signedIn = card(overview({ state: 'signed_in', login: 'mybot' }))
    expect(signedIn.text()).toContain(t('settings.bot.in', { login: 'mybot' }))
    expect(button(signedIn, t('settings.bot.logout'))).toBeDefined()

    const expired = card(overview({ state: 'expired', login: 'mybot', error: 'twitch.bot_same_account' }))
    expect(expired.text()).toContain(t('settings.bot.expired'))
    expect(expired.get('[role="alert"]').text()).toBe(t('errors.twitch.bot_same_account'))
    expect(button(expired, t('settings.bot.relogin'))).toBeDefined()
    expect(button(expired, t('settings.bot.logout'))).toBeDefined()
  })

  it.each(['signed_in', 'expired'] as const)('asks before signing out while %s; cancel keeps it', async (state) => {
    client.POST.mockClear()
    const w = card(overview({ state, login: 'mybot' }))
    const logout = button(w, t('settings.bot.logout'))!
    ;(logout.element as HTMLElement).focus()
    await logout.trigger('click')
    await flushPromises()
    expect(document.activeElement?.textContent).toBe(t('features.cancel'))
    await button(w, t('features.cancel'))!.trigger('click')
    await flushPromises()
    expect(client.POST).not.toHaveBeenCalled()
    expect(document.activeElement).toBe(logout.element)

    await logout.trigger('click')
    await w.findAll('.confirm button').find((b) => b.text() === t('settings.bot.logout'))!.trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledExactlyOnceWith('/api/admin/twitch/bot/logout')
  })

  it('says why Twitch refused the last message, with the /mod command when a moderator would get through', async () => {
    const writeText = vi.fn(async () => {})
    vi.stubGlobal('navigator', { clipboard: { writeText } })
    const refused = (reason: Schemas['RefusalReason'], message = '') =>
      card(overview({ state: 'signed_in', login: 'mybot', refusal: { reason, message } }))

    const followers = refused('followers_only')
    const line = followers.get('[data-bot-refused]')
    expect(line.text()).toContain(t('bot.account.refused', { reason: t('bot.account.reasons.followers_only') }) + t('bot.account.makeMod'))
    expect(followers.getComponent(RouterLinkStub).props('to')).toBe('/commands')
    await button(followers, t('bot.account.copyMod'))!.trigger('click')
    expect(writeText).toHaveBeenCalledWith('/mod mybot')

    // A ban is not lifted by /mod; an unknown reason keeps Twitch's words, as text.
    expect(button(refused('banned'), t('bot.account.copyMod'))).toBeUndefined()
    expect(refused('other', 'Your message is <b>identical</b>.').get('[data-bot-refused] span').text()).toBe(
      t('bot.account.refused', { reason: 'Your message is <b>identical</b>.' }),
    )
    vi.unstubAllGlobals()
  })
})
