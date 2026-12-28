// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import AvatarDrawer from './AvatarDrawer.vue'
import { DRAWER_ROWS, useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import type { LiveState } from './liveState'
import { testRouter } from './testRouter'

const t = i18n.global.t
const answer = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const notify = vi.fn()
const failed = vi.fn()
const live = (over = {}) => ({ status: 'open', lastSeq: 1, avatar: { address: '', connected: true, expression: 'joy', ...over } }) as LiveState
const drop = { act: 'drop', item: 'anvil', amount: { mode: 'count', count: 1 } }
const rain = { act: 'throw', item: 'cookie', amount: { mode: 'for_seconds', seconds: 5, per_second: 2 } }
let list: unknown[]

async function open(state = live()) {
  const w = mount(AvatarDrawer, {
    props: { title: '虛擬形象', live: state },
    attachTo: document.body,
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify, failed } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
    },
  })
  await useDrawer().open('avatar')
  await flushPromises()
  return { w, button: (label: string) => w.findAll('button').find((b) => b.text() === label) }
}

beforeEach(() => {
  list = [{ id: 'i1', name: '鐵砧', steps: [drop], triggers: [] }, { id: 'i2', name: '餅乾雨', steps: [rain], triggers: [] }]
  vi.spyOn(client, 'GET').mockImplementation((() => answer(list)) as never)
})
enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.restoreAllMocks()
  notify.mockReset()
  failed.mockReset()
})

it('sends a face and an interaction, and marks the face on now', async () => {
  const put = vi.spyOn(client, 'PUT').mockImplementation((() => answer()) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => answer()) as never)
  const { button } = await open()
  expect(button(t('avatar.face.joy'))!.attributes('aria-pressed')).toBe('true')
  await button(t('avatar.face.angry'))!.trigger('click')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/vtuber-plus/expression', { body: { expression: 'angry' } })
  expect(notify).toHaveBeenLastCalledWith(t('avatar.faceSent', { face: t('avatar.face.angry') }), false)
  await button(t('avatar.face.neutral'))!.trigger('click')
  await flushPromises()
  expect(notify).toHaveBeenLastCalledWith(t('avatar.faceReset'), false)

  await button('鐵砧')!.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/avatar/interactions/test', { body: { steps: [drop], id: 'i1' } })
  expect(notify).toHaveBeenLastCalledWith(t('avatar.sent', { name: '鐵砧' }), false)
  await button('餅乾雨')!.trigger('click')
  await flushPromises()
  expect(notify).toHaveBeenLastCalledWith(t('avatar.sentFor', { name: '餅乾雨', n: 5 }), false)

  post.mockReturnValueOnce(Promise.resolve({ error: { code: 'vtuber_plus.not_connected' }, response: new Response(null, { status: 409 }) }) as never)
  await button('鐵砧')!.trigger('click')
  await flushPromises()
  expect(failed).toHaveBeenCalledOnce()
})

it('stops the interaction the Host says is running, and keeps the focus in the drawer once it is over', async () => {
  const post = vi.spyOn(client, 'POST').mockImplementation((() => answer()) as never)
  const { w, button } = await open(live({ running: 'i2' }))
  const stop = button(t('avatar.stopLabel', { name: '餅乾雨' }))!
  ;(stop.element as HTMLElement).focus()
  await stop.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/avatar/interactions/stop', { body: { key: 'i2' } })
  await w.setProps({ live: live() })
  await flushPromises()
  expect(w.find('.stop').exists()).toBe(false)
  expect(document.activeElement?.textContent).toBe(t('avatar.interactions'))
  // A test of one not saved yet, started on its page.
  await w.setProps({ live: live({ running: 'draft' }) })
  expect(button(t('avatar.stop'))).toBeDefined()
})

it('greys the buttons while VTuber Plus is not connected, and lists only the first interactions', async () => {
  list = Array.from({ length: DRAWER_ROWS + 2 }, (_, n) => ({ id: `${n}`, name: `互動 ${n}`, steps: [drop], triggers: [] }))
  const { w } = await open(live({ connected: false }))
  expect(w.text()).toContain(t('avatar.notConnected'))
  const buttons = w.findAll('button')
  expect(buttons).toHaveLength(6 + DRAWER_ROWS)
  expect(buttons.every((b) => b.attributes('disabled') !== undefined)).toBe(true)
  expect(w.text()).toContain(t('drawer.showAll', { n: DRAWER_ROWS + 2 }))
})

it('says why the interactions cannot be read', async () => {
  vi.mocked(client.GET).mockImplementation((() => Promise.resolve({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })) as never)
  const { w } = await open()
  expect(w.get('[role="alert"] span').text()).toBe(errorMessage('internal'))
})

it('moves the focus to why the buttons are greyed when VTuber Plus goes away', async () => {
  const { w, button } = await open()
  ;(button('鐵砧')!.element as HTMLElement).focus()
  await w.setProps({ live: live({ connected: false }) })
  await flushPromises()
  expect(document.activeElement?.textContent).toContain(t('avatar.notConnected'))
})
