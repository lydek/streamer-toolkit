// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import ChatComposer from './ChatComposer.vue'
import { setTwitchOverview } from './status'
import { picking } from './scopes'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
let post: ReturnType<typeof vi.fn>
const overview = (state: 'signed_in' | 'signed_out', scopes: string[]) => ({
  client_id: 'cid',
  eventsub_connected: true,
  irc_connected: false,
  scopes,
  status: state === 'signed_in' ? { state, user_id: '1', login: 'me' } : { state },
})

beforeEach(() => {
  post = vi.fn((path: string) => (path === '/api/admin/chat/send' ? ok({ message_id: 'm1' }) : ok({})))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
  setTwitchOverview(undefined)
})

async function open() {
  const router = testRouter([{ path: '/settings/:section', component: { render: () => null } }])
  await router.push('/')
  return { w: mount(ChatComposer, { global: { plugins: [router, i18n, OpenVue] } }), router }
}

it('waits for a sign-in, and offers to grant the chat scope when it is missing', async () => {
  setTwitchOverview(overview('signed_out', []) as never)
  const { w: out } = await open()
  expect(out.get('input').attributes('disabled')).toBeDefined()

  setTwitchOverview(overview('signed_in', ['user:read:chat']) as never)
  const { w, router } = await open()
  // The box stays, disabled and saying why, beside the one button: 授權發言.
  expect(w.get('input').attributes('disabled')).toBeDefined()
  expect(w.get('input').attributes('placeholder')).toBe(t('dock.needsScope'))
  expect(w.findAll('button').map((b) => b.text())).toEqual([t('dock.grant')])
  expect(t('dock.grant')).toBe('授權發言')
  await w.get('button').trigger('click')
  await flushPromises()
  // The permission list opens with the chat scope ticked; the sign-in sends what was ticked there.
  expect(picking.value?.pre).toEqual(['user:write:chat'])
  picking.value!.done({ scopes: ['user:write:chat'], enable: [] })
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['user:write:chat'] } })
  expect(router.currentRoute.value.fullPath).toBe('/settings/connections#twitch')
})

it('sends on Enter and clears the box, and says why Twitch did not send it', async () => {
  setTwitchOverview(overview('signed_in', ['user:write:chat']) as never)
  const { w } = await open()
  await w.get('input').setValue('  大家好  ')
  await w.get('input').trigger('keydown', { key: 'Enter' })
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/chat/send', { body: { text: '大家好' } })
  expect((w.get('input').element as HTMLInputElement).value).toBe('')

  post.mockImplementation(() => Promise.resolve({ error: { code: 'chat.send_dropped' }, response: new Response(null, { status: 422 }) }))
  await w.get('input').setValue('again')
  await w.get('input').trigger('keydown', { key: 'Enter' })
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.chat.send_dropped') }))
  expect((w.get('input').element as HTMLInputElement).value).toBe('again')
})

it('says why an empty box is not sent on Enter', async () => {
  setTwitchOverview(overview('signed_in', ['user:write:chat']) as never)
  const { w } = await open()
  const report = vi.spyOn(w.get('input').element as HTMLInputElement, 'reportValidity')
  await w.get('input').trigger('keydown', { key: 'Enter' })
  expect(report).toHaveBeenCalled()
  expect(post).not.toHaveBeenCalled()
})

it('shows the send button as text when a page names it', async () => {
  setTwitchOverview(overview('signed_in', ['user:write:chat']) as never)
  const { w } = await open()
  expect(w.get('button').find('.pi-send').exists()).toBe(true)
  await w.setProps({ label: t('chatLog.send') })
  expect(w.get('button').text()).toBe(t('chatLog.send'))
  expect(w.get('button').find('.pi-send').exists()).toBe(false)
})

it('leaves the box usable while a message is on its way, keeping what is typed meanwhile', async () => {
  setTwitchOverview(overview('signed_in', ['user:write:chat']) as never)
  let answer = () => {}
  post.mockImplementation(() => new Promise((resolve) => (answer = () => resolve(ok({ message_id: 'm1' })))))
  const { w } = await open()
  await w.get('input').setValue('first')
  await w.get('input').trigger('keydown', { key: 'Enter' })
  // Disabling it would drop the focus.
  expect(w.get('input').attributes('disabled')).toBeUndefined()
  await w.get('input').setValue('second')
  await w.get('input').trigger('keydown', { key: 'Enter' })
  expect(post).toHaveBeenCalledTimes(1)
  answer()
  await flushPromises()
  expect((w.get('input').element as HTMLInputElement).value).toBe('second')
})
