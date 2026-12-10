// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import AvatarPage from './AvatarPage.vue'
import type { LiveState } from './liveState'
import { testRouter } from './testRouter'

const t = i18n.global.t
const live = shallowRef<LiveState>({ status: 'open', lastSeq: 1 })

const client = vi.hoisted(() => {
  const ok = async () => ({ data: [], response: new Response(null, { status: 200 }) })
  return { GET: vi.fn(ok), PUT: vi.fn(ok) }
})
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => live,
}))

async function page() {
  const router = testRouter([{ path: '/avatar', component: AvatarPage }])
  await router.push('/avatar')
  return mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue, ToastService] } })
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
})
