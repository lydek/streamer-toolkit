// @vitest-environment jsdom
// Pages drawn ahead of their backend (UI-G): they render the prototype's layout empty, with backend actions disabled.
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { beforeAll, describe, expect, it, vi } from 'vitest'
import type { Component } from 'vue'
import { i18n } from '../i18n'
import { client } from './api'
import ModesPage from './ModesPage.vue'
import ViewersPage from './ViewersPage.vue'
import RolesPage from './RolesPage.vue'
import ChatFilterPage from './ChatFilterPage.vue'
import AvatarPage from './AvatarPage.vue'
import CaptionsPage from './CaptionsPage.vue'
import GoalsPage from './GoalsPage.vue'
import MusicRequestsPage from './MusicRequestsPage.vue'
import SettingsHotkeys from './SettingsHotkeys.vue'
import SettingsProfiles from './SettingsProfiles.vue'
import MicAvatarPage from './MicAvatarPage.vue'
import OutfitsPage from './OutfitsPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

// OpenVue's Select reads matchMedia, which jsdom lacks.
beforeAll(() => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} })))

async function page(component: Component, path: string) {
  const router = testRouter([{ path, component }])
  await router.push(path)
  return mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue, ToastService] } })
}

const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

describe('模式', () => {
  it('shows no modes, with creating one disabled', async () => {
    const w = await page(ModesPage, '/modes')
    expect(w.get('h1').text()).toBe(t('pages.modes.name'))
    expect(w.get('.empty').text()).toBe(t('modes.empty'))
    expect(button(w, t('modes.fromObs')).attributes('disabled')).toBeDefined()
  })
})

describe('觀眾清單', () => {
  it('shows the search with no viewers yet, with syncing and searching disabled', async () => {
    const w = await page(ViewersPage, '/viewers')
    expect(w.get('h1').text()).toBe(t('pages.viewers.name'))
    expect(w.get('.empty').text()).toBe(t('viewers.empty'))
    for (const label of [t('viewers.sync'), t('viewers.history'), t('viewers.searchButton')])
      expect(button(w, label).attributes('disabled')).toBeDefined()
  })

  it('shows no custom roles, with adding one disabled', async () => {
    const w = await page(RolesPage, '/roles')
    expect(w.get('h1').text()).toBe(t('pages.roles.name'))
    expect(w.get('.empty').text()).toBe(t('viewers.groups.empty'))
    expect(button(w, t('viewers.groups.add')).attributes('disabled')).toBeDefined()
  })
})

describe('聊天過濾', () => {
  it('shows one row per rule with its switch disabled, and nothing caught yet', async () => {
    const w = await page(ChatFilterPage, '/chat-filter')
    expect(w.get('h1').text()).toBe(t('pages.chatFilter.name'))
    const switches = w.findAll('[role="switch"]')
    expect(switches).toHaveLength(6)
    expect(switches.every((s) => s.attributes('disabled') !== undefined)).toBe(true)
    expect(w.findAll('.empty-cell').map((e) => e.text())).toEqual([t('chatFilter.noTerms'), t('chatFilter.noUrls')])
    expect(w.get('.empty').text()).toBe(t('chatFilter.noRecent'))
    expect(button(w, t('chatFilter.addUrlButton')).attributes('disabled')).toBeDefined()
    // The prototype's thresholds, and a timeout length only on the rules that time out (repeats, characters).
    expect(w.find(`[aria-label="${t('chatFilter.limits.repeats.seconds')}"]`).exists()).toBe(true)
    expect(w.findAll(`[aria-label$="${t('chatFilter.duration', { name: '' })}"]`)).toHaveLength(2)
  })
})

describe('虛擬形象', () => {
  it('3D: shows VTuber Plus not connected with its settings link, VSeeFace and the faces disabled, and no interactions', async () => {
    const w = await page(AvatarPage, '/avatar')
    expect(w.get('h1').text()).toBe(t('pages.avatar.name'))
    expect(w.findAll('.empty-cell').map((e) => e.text())).toEqual([t('avatar.notConnected')])
    expect(w.get('a[href$="/settings/connections#vtuber-plus"]').text()).toBe(t('avatar.setup'))
    expect(button(w, t('avatar.setup')).attributes('disabled')).toBeDefined()
    expect(w.get('.empty').text()).toBe(t('avatar.noInteractions'))
    expect(button(w, t('avatar.face.joy')).attributes('disabled')).toBeDefined()
  })

  it('跳跳: shows the mic settings and no image sets yet', async () => {
    vi.stubGlobal('WebSocket', class { close() {} })
    const get = vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({ data: path === '/api/admin/mic-avatar/sets' ? { sets: [], active: null } : path === '/api/admin/mic-avatar/detect' ? { input: null, threshold: 30, smoothing: 60, afkMinutes: 3 } : [], response: new Response(null, { status: 200 }) })) as never)
    const w = await page(MicAvatarPage, '/mic-avatar')
    await flushPromises()
    expect(w.get('h1').text()).toBe(t('pages.micAvatar.name'))
    expect(w.get('.none').text()).toBe(t('avatar.mic.noSets'))
    expect(button(w, t('avatar.addSet')).attributes('disabled')).toBeUndefined()
    get.mockRestore()
  })

  it('換裝: shows no outfits and no reward to pick', async () => {
    const w = await page(OutfitsPage, '/outfits')
    expect(w.get('h1').text()).toBe(t('pages.outfits.name'))
    expect(w.text()).toContain(t('avatar.outfits.none'))
    expect(w.find('#av-reward').exists()).toBe(true)
  })
})

describe('字幕與目標', () => {
  it('shows the caption settings with their switches disabled', async () => {
    const w = await page(CaptionsPage, '/captions')
    expect(w.get('h1').text()).toBe(t('pages.captions.name'))
    const switches = w.findAll('[role="switch"]')
    expect(switches).toHaveLength(2)
    expect(switches.every((s) => s.attributes('disabled') !== undefined)).toBe(true)
  })

  it('shows no goals', async () => {
    const w = await page(GoalsPage, '/goals')
    expect(w.get('h1').text()).toBe(t('pages.goals.name'))
    expect(w.get('.empty').text()).toBe(t('goals.empty'))
  })
})

describe('YouTube 點播', () => {
  it('shows no requests, with opening requests and the settings disabled', async () => {
    const w = await page(MusicRequestsPage, '/music-requests')
    expect(w.get('h1').text()).toBe(t('pages.musicRequests.name'))
    expect(w.get('.empty').text()).toBe(t('musicRequests.empty'))
    expect(w.get('#mr-open').attributes('disabled')).toBeDefined()
    expect(button(w, t('musicRequests.settings')).attributes('disabled')).toBeDefined()
  })
})

describe('設定 › 設定檔與快速鍵', () => {
  it('shows no other profiles and no hotkeys, with adding them and global hotkeys disabled', async () => {
    const profiles = await page(SettingsProfiles, '/settings/profiles')
    expect(profiles.get('.empty').text()).toBe(t('profiles.empty'))
    expect(button(profiles, t('profiles.add')).attributes('disabled')).toBeDefined()
    const hotkeys = await page(SettingsHotkeys, '/settings/hotkeys')
    expect(hotkeys.get('[role="switch"]').attributes('disabled')).toBeDefined()
    expect(button(hotkeys, t('hotkeys.add')).attributes('disabled')).toBeDefined()
  })
})
