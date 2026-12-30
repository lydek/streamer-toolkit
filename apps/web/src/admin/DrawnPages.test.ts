// @vitest-environment jsdom
// Pages drawn ahead of their backend (UI-G): they open in dev mode only (tabs.ts showUnbuilt), so their controls work on the example data, in memory.
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import { client } from './api'
import type { Component } from 'vue'
import { i18n } from '../i18n'
import AvatarPage from './AvatarPage.vue'
import CaptionsPage from './CaptionsPage.vue'
import GoalsPage from './GoalsPage.vue'
import MusicRequestsPage from './MusicRequestsPage.vue'
import OutfitsPage from './OutfitsPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

// OpenVue's Select reads matchMedia, which jsdom lacks.
beforeAll(() => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} })))

async function page(component: Component, path: string) {
  const router = testRouter([{ path, component }])
  await router.push(path)
  return mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue, ToastService], stubs: { ObsStatusLink: true } } })
}

const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

describe('虛擬形象', () => {
  it('3D: shows VTuber Plus not connected with its settings link, VSeeFace and the faces disabled, and no interactions', async () => {
    const get = vi.spyOn(client, 'GET').mockImplementation((() => Promise.resolve({ data: [], response: new Response(null, { status: 200 }) })) as never)
    const w = await page(AvatarPage, '/avatar')
    await flushPromises()
    expect(w.get('h1').text()).toBe(t('pages.avatar.name'))
    expect(w.findAll('.app-head .copyable').map((e) => e.text())).toEqual([t('avatar.notConnected')])
    expect(w.get('a[href$="/settings/connections#vtuber-plus"]').text()).toBe(t('avatar.setup'))
    expect(button(w, t('avatar.setup')).attributes('disabled')).toBeDefined()
    expect(w.get('.empty').text()).toBe(t('avatar.noInteractions'))
    expect(button(w, t('avatar.face.joy')).attributes('disabled')).toBeDefined()
    get.mockRestore()
  })

  it('換裝: wears the outfit pressed', async () => {
    const w = await page(OutfitsPage, '/outfits')
    expect(w.get('h1').text()).toBe(t('pages.outfits.name'))
    await vi.waitFor(() => expect(w.findAll('.tiles button')).toHaveLength(4))
    const pressed = () => w.findAll('.tiles button').map((b) => b.attributes('aria-pressed'))
    expect(pressed()).toEqual(['true', 'false', 'false', 'false'])
    await w.findAll('.tiles button')[1]!.trigger('click')
    expect(pressed()).toEqual(['false', 'true', 'false', 'false'])
    expect(w.find('#av-reward').exists()).toBe(true)
  })
})

describe('字幕與目標', () => {
  it('shows the caption settings, with switches that work', async () => {
    const w = await page(CaptionsPage, '/captions')
    expect(w.get('h1').text()).toBe(t('pages.captions.name'))
    const switches = w.findAll('[role="switch"]')
    expect(switches).toHaveLength(2)
    expect(switches.map((s) => (s.element as HTMLInputElement).checked)).toEqual([false, true])
    await switches[0]!.setValue(true)
    expect((switches[0]!.element as HTMLInputElement).checked).toBe(true)
  })

  it('shows no goals, then the example ones', async () => {
    const w = await page(GoalsPage, '/goals')
    expect(w.get('h1').text()).toBe(t('pages.goals.name'))
    expect(w.get('.empty').text()).toBe(t('goals.empty'))
    await vi.waitFor(() => expect(w.findAll('.list > li')).toHaveLength(2))
  })
})

describe('YouTube 點播', () => {
  it('skips the one playing to the next that fits, and takes a request off the list', async () => {
    const w = await page(MusicRequestsPage, '/music-requests')
    expect(w.get('h1').text()).toBe(t('pages.musicRequests.name'))
    expect(w.get('.empty').text()).toBe(t('musicRequests.empty'))
    const rows = () => w.findAll('[data-request]')
    await vi.waitFor(() => expect(rows()).toHaveLength(3))
    await button(w, t('musicRequests.skip')).trigger('click')
    expect(rows()).toHaveLength(2)
    expect(rows()[0]!.find('.pi-play').exists()).toBe(true)
    await w.get('[aria-label^="拒絕"]').trigger('click')
    expect(rows()).toHaveLength(1)
  })
})
