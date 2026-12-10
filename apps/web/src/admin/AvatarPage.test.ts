// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import AvatarPage from './AvatarPage.vue'
import type { LiveState } from './liveState'
import { testRouter } from './testRouter'

const t = i18n.global.t
const live = shallowRef<LiveState>({ status: 'open', lastSeq: 1 })

const client = vi.hoisted(() => {
  const ok = async () => ({ data: [], response: new Response(null, { status: 200 }) })
  return { GET: vi.fn(ok), PUT: vi.fn(ok), POST: vi.fn(ok), DELETE: vi.fn(ok) }
})
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => live,
}))

const anvil = { id: 'a1', name: '砸鐵砧', steps: [{ kind: 'drop', item: 3, amount: { mode: 'once', count: 1 }, damage: 30 }] }
const rain = {
  id: 'r1',
  name: '水果雨',
  steps: [
    { kind: 'food', item: -1, amount: { mode: 'for_seconds', seconds: 10 }, damage: 1 },
    { kind: 'expression', face: 'sorrow' },
  ],
}

beforeAll(() => {
  // jsdom has no <dialog> methods and no matchMedia (OpenVue's Select reads it).
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
enableAutoUnmount(afterEach)

async function page() {
  const router = testRouter([{ path: '/avatar', component: AvatarPage }])
  await router.push('/avatar')
  return mount({ template: '<RouterView /><Toast />', components: { Toast } }, { attachTo: document.body, global: { plugins: [router, i18n, OpenVue, ToastService] } })
}

describe('AvatarPage', () => {
  it('follows the live VTuber Plus status and its current face', async () => {
    const w = await page()
    const joy = () => w.findAll('button').find((b) => b.text() === t('avatar.face.joy'))!
    expect(w.get('.empty-cell').text()).toBe(t('avatar.notConnected'))
    expect(joy().attributes('disabled')).toBeDefined()
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'joy' } }
    await w.vm.$nextTick()
    expect(w.get('.empty-cell').text()).toBe(t('avatar.connected', { url: 'ws://localhost:4430/vtplus' }))
    expect(w.get('h1').element.parentElement!.textContent).toContain(t('avatar.current', { face: t('avatar.face.joy') }))
    expect(joy().attributes('aria-pressed')).toBe('true')
    expect(joy().attributes('disabled')).toBeUndefined()
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: false, expression: 'neutral' } }
    await w.vm.$nextTick()
    expect(w.get('.empty-cell').text()).toBe(t('avatar.notConnected'))
    expect(joy().attributes('disabled')).toBeDefined()
  })

  it('sends a face when its button is pressed', async () => {
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'neutral' } }
    const w = await page()
    await w.findAll('button').find((b) => b.text() === t('avatar.face.angry'))!.trigger('click')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/vtuber-plus/expression', { body: { expression: 'angry' } })
  })

  it('lists the interactions as the prototype words them, tests one and stops the one running', async () => {
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'neutral' } }
    client.GET.mockImplementation(async () => ({ data: [anvil, rain], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await flushPromises()
    const rows = w.findAll('tbody tr')
    expect(rows.map((r) => r.get('td').text())).toEqual(['掉落 鐵砧 · 傷害 30', '食物 每個隨機 · 持續 10 秒（每秒 1 個） · 傷害 1 → 表情 難過'])
    await rows[1].findAll('button').find((b) => b.text() === t('avatar.test'))!.trigger('click')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/test', { body: { steps: rain.steps, id: 'r1' } })
    await flushPromises()
    expect(document.body.textContent).toContain(t('avatar.sentFor', { name: '水果雨', n: 10 }))
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true, expression: 'sorrow', running: 'r1' } }
    await w.vm.$nextTick()
    await w.get(`[aria-label="${t('avatar.stopLabel', { name: '水果雨' })}"]`).trigger('click')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/stop', { body: { key: 'r1' } })
  })

  it('adds an interaction from the dialog, and tests it before it is saved', async () => {
    client.GET.mockImplementation(async () => ({ data: [], response: new Response(null, { status: 200 }) }) as never)
    const w = await page()
    await w.findAll('button').find((b) => b.text() === t('avatar.add'))!.trigger('click')
    await w.get('#vtp-name').setValue('丟球')
    await w.findAll('button').find((b) => b.text() === t('avatar.test'))!.trigger('click')
    const three = { kind: 'throw', item: -1, amount: { mode: 'once', count: 3 }, damage: 0 }
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions/test', { body: { steps: [three], id: undefined } })
    await w.findAll('button').find((b) => b.text() === t('avatar.addStep'))!.trigger('click')
    expect(w.findAll('.vtp-step')).toHaveLength(2)
    await w.get('#vtp-form').trigger('submit')
    expect(client.POST).toHaveBeenCalledWith('/api/admin/avatar/interactions', {
      body: { name: '丟球', steps: [three, { kind: 'throw', item: 0, amount: { mode: 'once', count: 1 }, damage: 0 }] },
    })
  })

  it('shows the health as a number and a bar, and a dash without a number', async () => {
    client.GET.mockImplementation(async () => ({ data: [], response: new Response(null, { status: 200 }) }) as never)
    live.value = { ...live.value, hp: null }
    const w = await page()
    expect(w.get('.hp-line').text()).toBe('—')
    live.value = { ...live.value, hp: 72 }
    await w.vm.$nextTick()
    expect(w.get('.hp-line').text()).toBe(t('avatar.hpOf', { hp: 72 }))
    expect(w.get('[role="meter"]').attributes('aria-valuenow')).toBe('72')
  })
})
