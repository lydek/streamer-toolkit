// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { shareModules } from './features'
import { setTwitchOverview, twitchOverview } from './status'
import ScopePicker from './ScopePicker.vue'
import { clearGrant, pendingGrant, picking, signIn } from './scopes'

const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const t = i18n.global.t
const ok = (data?: unknown) => ({ data, response: new Response(null, { status: 200 }) })

beforeEach(() => {
  client.POST.mockReset().mockResolvedValue(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 }))
  // jsdom has no modal dialogs; the real behavior is checked by hand (docs/dev.md).
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  // The bot is granted; polls is on but waits for its scopes; stream info and rewards are off.
  const modules = ['bot', 'polls', 'stream-info', 'rewards'].map((id) => ({ id, enabled: id === 'bot' || id === 'polls', closed: false }))
  client.GET.mockResolvedValue(ok(modules))
  shareModules(modules)
  setTwitchOverview({
    client_id: 'cid',
    eventsub_connected: true,
    irc_connected: false,
    scopes: ['user:read:chat', 'user:write:chat'],
    status: { state: 'signed_in', user_id: '1', login: 'me' },
  } as never)
})
afterEach(() => {
  setTwitchOverview(undefined)
  clearGrant()
  document.body.innerHTML = ''
})

const open = () => mount(ScopePicker, { global: { plugins: [i18n, OpenVue, ToastService] }, attachTo: document.body })
const box = (w: ReturnType<typeof open>, feature: string) => w.get(`[data-feature="${feature}"] input`).element as HTMLInputElement
const press = (w: ReturnType<typeof open>, label: string) => w.findAll('button').find((b) => b.text() === label)!.trigger('click')

describe('ScopePicker', () => {
  it('offers 置頂 on its own row: off until asked for, and unticking it gives the permission up', async () => {
    const PIN = 'moderator:manage:chat_messages'
    const w = open()
    let done = signIn()
    await flushPromises()
    expect([box(w, 'chatPin').checked, box(w, 'chatPin').disabled]).toEqual([false, false])
    await press(w, t('twitch.cancel'))
    await done

    // Granted: ticked; the filter shares the permission but is off, so it does not hold on to it (nor turn on).
    setTwitchOverview({ ...twitchOverview.value!, scopes: ['user:read:chat', PIN] })
    done = signIn()
    await flushPromises()
    expect(box(w, 'chatPin').checked).toBe(true)
    expect(box(w, 'chatFilter').checked).toBe(false)
    await w.get('[data-feature="chatPin"] input').trigger('click')
    await press(w, t('features.scopes.grant'))
    await done
    expect(client.POST.mock.calls.at(-1)![1].body.scopes).not.toContain(PIN)
    w.unmount()
  })

  it('offers 禁言與封鎖 on its own row, apart from 置頂 and the chat filter', async () => {
    const BAN = 'moderator:manage:banned_users'
    Element.prototype.scrollIntoView = vi.fn()
    const w = open()
    const done = signIn([BAN], [])
    await flushPromises()
    expect(['chatBan', 'chatPin', 'chatFilter'].map((id) => box(w, id).checked)).toEqual([true, false, false])
    await press(w, t('features.scopes.grant'))
    await done
    const { scopes } = client.POST.mock.calls.at(-1)![1].body
    expect(scopes).toContain(BAN)
    expect(scopes).not.toContain('moderator:manage:chat_messages')
    w.unmount()
  })

  it('ticks the chat filter only when it is on or its own switch asked, never for 置頂 alone', async () => {
    const PIN = 'moderator:manage:chat_messages'
    Element.prototype.scrollIntoView = vi.fn()
    const filterOn = async (pre: string[], changes: { id: string; enabled: boolean }[]) => {
      const w = open()
      const done = signIn(pre, changes)
      await flushPromises()
      const checked = box(w, 'chatFilter').checked
      await press(w, t('features.scopes.grant'))
      await done
      w.unmount()
      return checked
    }
    setTwitchOverview({ ...twitchOverview.value!, scopes: ['user:read:chat', PIN] })
    // 置頂 asking, and signing in again: the filter stays off.
    expect(await filterOn([PIN], [])).toBe(false)
    expect(pendingGrant.value).toBeUndefined()
    expect(await filterOn([], [])).toBe(false)
    expect(pendingGrant.value).toBeUndefined()
    // Its own switch.
    setTwitchOverview({ ...twitchOverview.value!, scopes: ['user:read:chat'] })
    expect(await filterOn([PIN], [{ id: 'chat-filter', enabled: true }])).toBe(true)
    expect(pendingGrant.value!.changes).toEqual([{ id: 'chat-filter', enabled: true }])
    clearGrant()
    // Already on, and waiting for the permission.
    shareModules([{ id: 'chat-filter', enabled: true, closed: false }])
    expect(await filterOn([], [])).toBe(true)
  })

  it('ticks what is granted, what was asked for and what is on, brings the asked row into view, and leaves features not built yet out', async () => {
    const scroll = vi.fn()
    Element.prototype.scrollIntoView = scroll
    const w = open()
    const done = signIn(['channel:manage:broadcast'], [])
    await flushPromises()
    expect((w.get('dialog').element as HTMLDialogElement).open).toBe(true)
    expect(box(w, 'bot').checked).toBe(true)
    expect(box(w, 'polls').checked).toBe(true)
    expect(box(w, 'streamInfo').checked).toBe(true)
    expect(box(w, 'rewards').checked).toBe(false)
    expect(box(w, 'chatFilter').checked).toBe(false)
    expect(scroll.mock.contexts).toEqual([w.get('[data-feature="streamInfo"]').element])
    expect(client.POST).not.toHaveBeenCalled()

    // Untick polls, tick rewards: the sign-in asks for exactly what is ticked, and the features ticked while off
    // turn on once it is granted. Polls stays on (it just waits for a new sign-in).
    await w.get('[data-feature="polls"] input').trigger('click')
    await w.get('[data-feature="rewards"] input').trigger('click')
    await press(w, t('features.scopes.grant'))
    expect(await done).toBe(true)
    expect(client.POST).toHaveBeenCalledWith('/api/admin/twitch/login', {
      body: { scopes: ['channel:manage:broadcast', 'user:write:chat', 'channel:manage:redemptions'] },
    })
    expect(pendingGrant.value).toEqual({
      scopes: ['channel:manage:broadcast', 'user:write:chat', 'channel:manage:redemptions'],
      changes: [
        { id: 'stream-info', enabled: true },
        { id: 'rewards', enabled: true },
      ],
      code: 'ABCD',
      seen: false,
    })
    w.unmount()
  })

  it('a feature the opener asked for but unticked in the list stays off', async () => {
    const w = open()
    const done = signIn(['channel:manage:broadcast'], [{ id: 'stream-info', enabled: true }])
    await flushPromises()
    await w.get('[data-feature="streamInfo"] input').trigger('click')
    await press(w, t('features.scopes.grant'))
    expect(await done).toBe(true)
    expect(client.POST).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['user:write:chat', 'channel:manage:polls', 'channel:manage:predictions'] } })
    expect(pendingGrant.value).toBeUndefined()
    w.unmount()
  })

  it('asking for the shoutout permission ticks the 推薦頻道 row and sends it', async () => {
    const w = open()
    const done = signIn(['moderator:manage:shoutouts'], [])
    await flushPromises()
    expect(box(w, 'shoutouts').checked).toBe(true)
    await press(w, t('features.scopes.grant'))
    expect(await done).toBe(true)
    expect(client.POST.mock.calls.at(-1)![1].body.scopes).toContain('moderator:manage:shoutouts')
    w.unmount()
  })

  it('a cancelled list sends nothing and turns nothing on', async () => {
    const w = open()
    const done = signIn([], [{ id: 'stream-info', enabled: true }])
    await flushPromises()
    await press(w, t('twitch.cancel'))
    expect(await done).toBe(false)
    expect(client.POST).not.toHaveBeenCalled()
    expect(pendingGrant.value).toBeUndefined()
    expect(picking.value).toBeUndefined()
    w.unmount()
  })

  it('signed out, it says sign in rather than sign in again', async () => {
    setTwitchOverview({ client_id: 'cid', eventsub_connected: false, irc_connected: false, scopes: [], status: { state: 'signed_out' } } as never)
    const w = open()
    void signIn()
    await flushPromises()
    expect(w.findAll('button').some((b) => b.text() === t('features.scopes.signIn'))).toBe(true)
    await press(w, t('twitch.cancel'))
    w.unmount()
  })
})
