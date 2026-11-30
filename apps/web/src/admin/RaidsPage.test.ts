// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { twitchOverview } from './home'
import RaidsPage from './RaidsPage.vue'
import { picking } from './scopes'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const refused = (code: string, status = 400) => Promise.resolve({ error: { code }, response: new Response(null, { status }) })
const overview = (scopes: string[]) => ({
  client_id: 'cid',
  eventsub_connected: true,
  irc_connected: false,
  scopes,
  status: { state: 'signed_in', user_id: '1', login: 'me' },
})
const BOTH = ['channel:manage:raids', 'user:write:chat']

beforeEach(() => {
  vi.spyOn(client, 'GET').mockImplementation((() => ok({ message: '揪團去 {頻道}！' })) as never)
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: unknown }) => ok(init.body)) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
  twitchOverview.value = undefined
  picking.value = undefined
})

async function open(scopes: string[]) {
  twitchOverview.value = overview(scopes) as never
  const router = testRouter([{ path: '/settings/:section', component: { render: () => null } }])
  await router.push('/')
  const w = mount(RaidsPage, { global: { plugins: [router, i18n, PrimeVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

it('starts a raid with the chat message first, and cancels it', async () => {
  const post = vi.fn(() => ok({ display_name: '鋼琴貓', announce_error: null }))
  const del = vi.fn(() => ok())
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
  const w = await open(BOTH)
  expect(w.find('.grant').exists()).toBe(false)
  expect(w.get('#raid-credits').attributes('disabled')).toBeDefined()
  expect((w.get('.message').element as HTMLInputElement).value).toBe('揪團去 {頻道}！')

  await w.get('#raid-channel').setValue(' pianocat ')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/raids', { body: { channel: 'pianocat', announce: true } })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('raids.started', { name: '鋼琴貓' }) }))

  await w.get('#raid-announce').trigger('click')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/raids', { body: { channel: 'pianocat', announce: false } })

  await button(w, t('raids.cancel')).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/raids')
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('raids.canceled') }))
})

it('saves the message as it changes', async () => {
  const put = vi.fn(() => ok({ message: '出發 {頻道}' }))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open(BOTH)
  await w.get('.message').setValue('出發 {頻道}')
  await w.get('.message').trigger('change')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/raids/settings', { body: { message: '出發 {頻道}' } })
})

it('saves the message on screen before the raid posts it, and starts no raid when that save fails', async () => {
  let finish!: () => void
  const order: string[] = []
  const put = vi
    .fn()
    .mockImplementationOnce(
      (_: string, init: { body: unknown }) =>
        new Promise((resolve) => (finish = () => resolve({ data: init.body, response: new Response(null, { status: 200 }) }))),
    )
    .mockImplementation((_: string, init: { body: unknown }) => {
      order.push('put')
      return ok(init.body)
    })
  const post = vi.fn(() => {
    order.push('post')
    return ok({ display_name: '鋼琴貓', announce_error: null })
  })
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(BOTH)
  await w.get('#raid-channel').setValue('pianocat')
  await w.get('.message').setValue('出發 {頻道}')
  await w.get('.message').trigger('change')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post, 'waits for the slow save').not.toHaveBeenCalled()
  finish()
  await flushPromises()
  expect(order.at(-1), 'posts after every save').toBe('post')
  expect(put).toHaveBeenLastCalledWith('/api/admin/raids/settings', { body: { message: '出發 {頻道}' } })

  put.mockImplementationOnce(() => refused('raids.invalid_message'))
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledTimes(1)
})

it("says why Twitch refused the raid, and warns when the message did not go out", async () => {
  const post = vi.fn().mockReturnValueOnce(refused('raids.refused')).mockReturnValueOnce(ok({ display_name: '鋼琴貓', announce_error: 'chat.send_dropped' }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(BOTH)
  await w.get('#raid-channel').setValue('pianocat')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('raids.refused') }))

  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(
    expect.objectContaining({ severity: 'warn', summary: t('raids.announceFailed', { reason: errorMessage('chat.send_dropped') }) }),
  )
})

it('disables raiding without its scope and the message without the chat one, and offers to grant them', async () => {
  const w = await open(['user:read:chat'])
  expect(button(w, t('raids.start')).attributes('disabled')).toBeDefined()
  expect(button(w, t('raids.cancel')).attributes('disabled')).toBeDefined()
  expect(w.get('#raid-announce').attributes('disabled')).toBeDefined()
  expect(w.get('.grant').text()).toContain('channel:manage:raids')
  await button(w, t('raids.grant')).trigger('click')
  expect(picking.value?.pre).toEqual(BOTH)

  const chatless = await open(['channel:manage:raids'])
  await chatless.get('#raid-channel').setValue('pianocat')
  expect(button(chatless, t('raids.start')).attributes('disabled')).toBeUndefined()
  expect(chatless.get('#raid-announce').attributes('disabled')).toBeDefined()
  expect(chatless.get('.message').attributes('disabled')).toBeDefined()
  expect(chatless.get('.grant').text()).not.toContain('channel:manage:raids')
})
