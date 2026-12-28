// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import { useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import RewardsDrawer from './RewardsDrawer.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

const reward = (id: string, title: string, is_paused: boolean) => ({ id, title, is_paused, is_enabled: true, manageable: true, cost: 1500 })

enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.restoreAllMocks()
})

describe('頻道點數獎勵抽屜', () => {
  it('has the switch on for open rewards, marks paused ones, and pauses when switched off', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: [reward('open', '喝水提醒', false), reward('held', '點歌', true)],
        response: new Response(null, { status: 200 }),
      })) as never)
    const patch = vi.spyOn(client, 'PATCH').mockImplementation((() =>
      Promise.resolve({ data: {}, response: new Response(null, { status: 200 }) })) as never)
    const w = mount(RewardsDrawer, {
      props: { title: '獎勵' },
      global: {
        plugins: [testRouter(), i18n, OpenVue],
        provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify: vi.fn(), failed: vi.fn() } },
        stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' } },
      },
    })
    await useDrawer().open('rewards')
    await flushPromises()
    const open = (name: string) => w.get(`input[aria-label="${t('rewards.openLabel', { name })}"]`)
    const checked = (name: string) => (open(name).element as HTMLInputElement).checked
    expect([checked('喝水提醒'), checked('點歌')]).toEqual([true, false])
    expect(w.get('[data-reward="held"]').text()).toContain(t('rewards.pausedTag'))
    expect(w.get('[data-reward="open"]').text()).not.toContain(t('rewards.pausedTag'))

    await open('喝水提醒').trigger('change')
    await flushPromises()
    expect(patch).toHaveBeenCalledWith('/api/admin/rewards/{id}', { params: { path: { id: 'open' } }, body: { is_paused: true } })
    // Home reads its reward tile again.
    expect(w.emitted('changed')).toHaveLength(1)

    // Two on their way: each stays off until its own answer.
    const answers: (() => void)[] = []
    patch.mockImplementation((() =>
      new Promise((r) => answers.push(() => r({ data: {}, response: new Response(null, { status: 200 }) })))) as never)
    const off = () => ['喝水提醒', '點歌'].map((name) => (open(name).element as HTMLInputElement).disabled)
    await open('喝水提醒').trigger('change')
    await open('點歌').trigger('change')
    expect(off()).toEqual([true, true])
    answers[1]()
    await flushPromises()
    expect(off()).toEqual([true, false])
  })
})
