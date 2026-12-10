// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { i18n } from '../i18n'
import AvatarPage from './AvatarPage.vue'
import type { LiveState } from './liveState'
import { testRouter } from './testRouter'

const t = i18n.global.t
const live = shallowRef<LiveState>({ status: 'open', lastSeq: 1 })

vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => live,
}))

async function page() {
  const router = testRouter([{ path: '/avatar', component: AvatarPage }])
  await router.push('/avatar')
  return mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue] } })
}

describe('AvatarPage', () => {
  it('follows the live VTuber Plus status', async () => {
    const w = await page()
    expect(w.get('.empty-cell').text()).toBe(t('avatar.notConnected'))
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: true } }
    await w.vm.$nextTick()
    expect(w.get('.empty-cell').text()).toBe(t('avatar.connected', { url: 'ws://localhost:4430/vtplus' }))
    live.value = { ...live.value, avatar: { address: 'localhost:4430', connected: false } }
    await w.vm.$nextTick()
    expect(w.get('.empty-cell').text()).toBe(t('avatar.notConnected'))
  })
})
