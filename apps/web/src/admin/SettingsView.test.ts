// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { defineComponent } from 'vue'
import { i18n } from '../i18n'
import FeatureList from './FeatureList.vue'
import SettingsView from './SettingsView.vue'
import { testRouter } from './testRouter'
import { setServices } from './services'
import { switchProfile } from './profiles'
import { clearGrant, pendingGrant, picking, signIn, useGrant } from './scopes'
import { setServicesDown, setTwitchOverview } from './status'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), PUT: vi.fn(), POST: vi.fn(), DELETE: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

/** A new Twitch status, as the app bar takes it from `twitch.status` (and as a read after an action gets it). */
const twitchStatus = (overview: unknown) => {
  GETS['/api/admin/twitch'] = overview
  setTwitchOverview(overview as never)
}
// What the app root runs next to the page (App.vue).
const mountRoot = () => mount(defineComponent({ setup: () => useGrant(), template: '<div />' }), { global: { plugins: [ToastService] } })
const ok = (data?: unknown) => ({ data, response: new Response(null, { status: data === undefined ? 204 : 200 }) })
const GETS: Record<string, unknown> = {
  '/api/admin/general': { ask_before_close: true },
  '/api/admin/obs': { host: '127.0.0.1', port: 4455, password_set: false, status: { state: 'error', reason: null } },
  '/api/admin/twitch': { client_id: '', status: { state: 'signed_out' } },
  '/api/admin/modules': [{ id: 'chat', enabled: true, closed: false }],
  '/api/admin/checkin/settings': { command: '打卡', allowed: 'everyone', time_zone: 'Asia/Taipei', reset_hour: 0, card_slots: 10, reward_id: null },
  '/api/admin/checkin/rewards': [{ id: 'w-1', title: '打卡' }],
  '/api/admin/checkin/outbox': { pending: 0, oldest_pending_at: null, dead_letters: [] },
  '/api/admin/sounds': { sounds: [], slots: {} },
  '/api/admin/update': { current: '0.1.0', available: null, check: true, can_check: true },
}

async function mountSettings(section = '') {
  const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
  await router.push(`/settings/${section}`)
  const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
  await vi.waitFor(() => expect(wrapper.find('#obs-host').exists()).toBe(true))
  return wrapper
}

let socket: { onmessage?: (e: { data: string }) => void } | undefined
beforeEach(() => {
  vi.stubGlobal('WebSocket', class {
    onmessage?: (e: { data: string }) => void
    constructor() {
      // eslint-disable-next-line @typescript-eslint/no-this-alias
      socket = this
    }
    close() {}
  })
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  client.GET.mockImplementation(async (path: string) => ok(GETS[path]))
  client.PUT.mockReset()
})
afterEach(() => {
  document.body.innerHTML = ''
  GETS['/api/admin/general'] = { ask_before_close: true }
})

describe('SettingsView', () => {
  it('goes back to the language in use when the new one is not saved', async () => {
    const wrapper = await mountSettings('general')
    const select = wrapper.findAllComponents(Select).find((s) => s.props('inputId') === 'language')!
    client.PUT.mockResolvedValue({ error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) })
    select.vm.$emit('update:modelValue', 'en')
    select.vm.$emit('change', { value: 'en' })
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/language', { body: 'en' })
    expect(select.props('modelValue')).toBe('zh-TW')
    wrapper.unmount()
  })

  it('takes no second language while one is being saved', async () => {
    const wrapper = await mountSettings('general')
    const select = wrapper.findAllComponents(Select).find((s) => s.props('inputId') === 'language')!
    let fail!: () => void
    client.PUT.mockReturnValue(
      new Promise((resolve) => (fail = () => resolve({ error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) }))),
    )
    for (const value of ['en', 'ja']) {
      select.vm.$emit('update:modelValue', value)
      select.vm.$emit('change', { value })
    }
    await flushPromises()
    expect(client.PUT.mock.calls).toEqual([['/api/admin/language', { body: 'en' }]])
    expect(select.props('disabled')).toBe(true)
    fail()
    await flushPromises()
    expect(select.props('disabled')).toBe(false)
    expect(select.props('modelValue')).toBe('zh-TW')
    wrapper.unmount()
  })

  it('says when settings.json cannot be read, so saves are refused for a reason the broadcaster can see', async () => {
    let wrapper = await mountSettings()
    expect(wrapper.find('#general ~ [role="alert"]').exists()).toBe(false)
    wrapper.unmount()

    GETS['/api/admin/general'] = { ask_before_close: true, settings_unreadable: true }
    wrapper = await mountSettings()
    await vi.waitFor(() => expect(wrapper.get('#general ~ [role="alert"]').text()).toBe(i18n.global.t('settings.unreadable')))
  })

  it('draws 快速鍵 on its first visit and keeps it from then on', async () => {
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/features')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    const drawn = () => wrapper.findComponent({ name: 'SettingsHotkeys' }).exists()
    expect(drawn()).toBe(false)
    await router.push('/settings/hotkeys')
    await flushPromises()
    expect(drawn()).toBe(true)
    await router.push('/settings/features')
    await flushPromises()
    expect(drawn()).toBe(true)
    wrapper.unmount()
  })

  it('expands the OBS fields on 編輯 with the focus on the host, and gives it back to 編輯 once saved', async () => {
    client.PUT.mockResolvedValue(ok())
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/connections')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#obs-host').exists()).toBe(true))
    expect(wrapper.get('#obs-form').isVisible()).toBe(false)
    await wrapper.get('#obs-edit').trigger('click')
    await flushPromises()
    expect(wrapper.get('#obs-form').isVisible()).toBe(true)
    expect(document.activeElement?.id).toBe('obs-host')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    expect(wrapper.get('#obs-form').isVisible()).toBe(false)
    expect(document.activeElement?.id).toBe('obs-edit')
    wrapper.unmount()
  })

  it('drops the OBS field being typed on Esc and saves nothing, even as focus leaves it', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings('connections')
    await wrapper.get('#obs-edit').trigger('click')
    await flushPromises()
    await wrapper.get('#obs-host').setValue('typo-pc')
    await wrapper.get('#obs-host').trigger('keydown', { key: 'Escape' })
    await wrapper.get('#obs-host').trigger('blur')
    await flushPromises()
    expect(client.PUT).not.toHaveBeenCalled()
    expect(wrapper.get('#obs-form').isVisible()).toBe(false)
    expect((wrapper.get('#obs-host').element as HTMLInputElement).value).toBe('127.0.0.1')
    expect(document.activeElement?.id).toBe('obs-edit')
    wrapper.unmount()
  })

  it('updates the OBS card status from the live stream, not only from the first read', async () => {
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/connections')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#obs-host').exists()).toBe(true))
    expect(wrapper.get('#obs-status').text()).toContain(i18n.global.t('home.status.obs.error'))
    const empty = Object.fromEntries(
      ['clip.state', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'chat.message'].map((k) => [k, []]),
    )
    const status = { state: 'connected', reason: null }
    socket!.onmessage!({ data: JSON.stringify({ type: 'snapshot', seq: 1, payload: { ...empty, 'obs.status': [{ payload: status }] } }) })
    await flushPromises()
    expect(wrapper.get('#obs-status').text()).toContain(i18n.global.t('home.status.connected'))
    wrapper.unmount()
  })
  it('saves the OBS address and password in one request, and sends nothing while the port is wrong', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings('connections')
    await wrapper.get('#obs-edit').trigger('click')
    const field = (id: string) => wrapper.get<HTMLInputElement>(id)
    await field('#obs-host').setValue('obs-pc')
    await field('#obs-host').trigger('blur')
    await field('#obs-port').setValue('70000')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    expect(client.PUT).not.toHaveBeenCalled()
    expect(wrapper.get('#obs-form').isVisible()).toBe(true)
    expect(field('#obs-host').element.value).toBe('obs-pc')

    await field('#obs-port').setValue('4456')
    await field('#obs-password').setValue('hunter2')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    expect(client.PUT.mock.calls).toEqual([['/api/admin/obs', { body: { host: 'obs-pc', port: 4456, password: 'hunter2' } }]])
    expect(wrapper.get('#obs-form').isVisible()).toBe(false)
    expect(wrapper.get('#obs-status').text()).toContain('obs-pc:4456')
    // The password is never shown again; saving the address later leaves the stored one alone.
    expect(field('#obs-password').element.value).toBe('')
    expect(wrapper.get('#obs-password-state').text()).toBe(i18n.global.t('settings.obs.passwordSet'))
    await wrapper.get('#obs-edit').trigger('click')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/obs', { body: { host: 'obs-pc', port: 4456 } })
    wrapper.unmount()
  })

  it('shows the 練唱台 card while it is on, with its connection, and saves its address', async () => {
    GETS['/api/admin/modules'] = [{ id: 'singing-booth', enabled: true, closed: false }]
    GETS['/api/admin/singing-booth'] = { address: '127.0.0.1:8765', connected: true, requests: [] }
    client.PUT.mockResolvedValue(ok({ address: '127.0.0.1:9000' }))
    try {
      // Read only while the connections section shows.
      const wrapper = await mountSettings('connections')
      const field = () => wrapper.get<HTMLInputElement>('#booth-address')
      await vi.waitFor(() => expect(field().element.value).toBe('127.0.0.1:8765'))
      expect(wrapper.get('#singing-booth').element.closest('section')!.textContent).toContain(i18n.global.t('home.status.connected'))
      await field().setValue('127.0.0.1:9000')
      await field().trigger('blur')
      await vi.waitFor(() =>
        expect(client.PUT).toHaveBeenCalledWith('/api/admin/singing-booth', { body: { address: '127.0.0.1:9000' } }),
      )
      wrapper.unmount()
    } finally {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
      delete GETS['/api/admin/singing-booth']
    }
  })

  it('shows the VTuber Plus card while 虛擬形象 is on, with its live connection, and saves its address', async () => {
    GETS['/api/admin/modules'] = [{ id: 'avatar', enabled: true, closed: false }]
    client.PUT.mockResolvedValue(ok({ address: 'localhost:4431', connected: false }))
    try {
      const wrapper = await mountSettings('connections')
      const empty = Object.fromEntries(
        ['clip.state', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'chat.message', 'obs.status'].map((k) => [k, []]),
      )
      const status = { address: 'localhost:4430', connected: true }
      socket!.onmessage!({ data: JSON.stringify({ type: 'snapshot', seq: 1, payload: { ...empty, 'avatar.status': [{ payload: status }] } }) })
      const field = () => wrapper.get<HTMLInputElement>('#vtuber-plus-address')
      await vi.waitFor(() => expect(field().element.value).toBe('localhost:4430'))
      expect(wrapper.get('#vtuber-plus').element.closest('section')!.textContent).toContain(i18n.global.t('home.status.connected'))
      await field().setValue('localhost:4431')
      await field().trigger('blur')
      await vi.waitFor(() =>
        expect(client.PUT).toHaveBeenCalledWith('/api/admin/vtuber-plus', { body: { address: 'localhost:4431' } }),
      )
      wrapper.unmount()
    } finally {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
    }
  })

  it('saves VTuber Plus\'s install folder typed in, without 選擇 outside the desktop app', async () => {
    GETS['/api/admin/modules'] = [{ id: 'avatar', enabled: true, closed: false }]
    client.PUT.mockResolvedValue(ok({ address: 'localhost:4430', connected: false, install_dir: 'D:\\VTuber Plus' }))
    try {
      const wrapper = await mountSettings('connections')
      const empty = Object.fromEntries(
        ['clip.state', 'obs.state', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'chat.message', 'obs.status'].map((k) => [k, []]),
      )
      const status = { address: 'localhost:4430', connected: false, install_dir: 'C:\\VTuber Plus' }
      socket!.onmessage!({ data: JSON.stringify({ type: 'snapshot', seq: 1, payload: { ...empty, 'avatar.status': [{ payload: status }] } }) })
      const field = () => wrapper.get<HTMLInputElement>('#vtuber-plus-folder')
      await vi.waitFor(() => expect(field().element.value).toBe('C:\\VTuber Plus'))
      expect(field().attributes('aria-describedby')).toBe('vtuber-plus-folder-hint')
      expect(wrapper.findAll('button').some((b) => b.text() === i18n.global.t('settings.vtuberPlus.pick'))).toBe(false)
      await field().setValue('D:\\VTuber Plus')
      await field().trigger('blur')
      await vi.waitFor(() =>
        expect(client.PUT).toHaveBeenCalledWith('/api/admin/vtuber-plus/install-dir', { body: { install_dir: 'D:\\VTuber Plus' } }),
      )
      wrapper.unmount()
    } finally {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
    }
  })

  it('saves the folder 選擇 picks in the desktop app, and nothing when the picker is cancelled', async () => {
    GETS['/api/admin/modules'] = [{ id: 'avatar', enabled: true, closed: false }]
    client.PUT.mockResolvedValue(ok({ address: 'localhost:4430', connected: false, install_dir: 'E:\\VTuber Plus' }))
    Object.assign(window, { __TAURI_INTERNALS__: {} })
    try {
      const wrapper = await mountSettings('connections')
      const pick = () => wrapper.findAll('button').find((b) => b.text() === i18n.global.t('settings.vtuberPlus.pick'))!
      await vi.waitFor(() => expect(pick()).toBeDefined())
      vi.mocked(invoke).mockResolvedValueOnce(null)
      await pick().trigger('click')
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalledWith('/api/admin/vtuber-plus/install-dir', expect.anything())
      vi.mocked(invoke).mockResolvedValueOnce('E:\\VTuber Plus')
      await pick().trigger('click')
      expect(invoke).toHaveBeenCalledWith('pick_vtuber_plus_folder')
      await vi.waitFor(() =>
        expect(client.PUT).toHaveBeenCalledWith('/api/admin/vtuber-plus/install-dir', { body: { install_dir: 'E:\\VTuber Plus' } }),
      )
      wrapper.unmount()
    } finally {
      delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
    }
  })

  it('shows no VTuber Plus card while 虛擬形象 is off', async () => {
    const wrapper = await mountSettings()
    await vi.waitFor(() => expect(wrapper.find('#vtuber-plus-address').exists()).toBe(false))
    wrapper.unmount()
  })

  it('shows no 練唱台 card while it is off', async () => {
    const wrapper = await mountSettings()
    await vi.waitFor(() => expect(wrapper.find('#booth-address').exists()).toBe(false))
    wrapper.unmount()
  })

  it('locks the OBS fields while a save is out, and keeps what was typed when it is refused', async () => {
    let answer!: (r: unknown) => void
    client.PUT.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
    const wrapper = await mountSettings('connections')
    await wrapper.get('#obs-edit').trigger('click')
    const field = wrapper.get<HTMLInputElement>('#obs-password')
    await field.setValue('hunter2')
    await wrapper.get('#obs-form').trigger('submit')
    await wrapper.get('#obs-form').trigger('submit')
    expect(client.PUT).toHaveBeenCalledTimes(1)
    expect(field.element.readOnly).toBe(true)
    answer({ error: { code: 'obs.invalid_address' }, response: new Response(null, { status: 400 }) })
    await flushPromises()
    expect(field.element.readOnly).toBe(false)
    expect(field.element.value).toBe('hunter2')
    expect(wrapper.get('#obs-form [role="alert"]').text()).toBe('OBS 位址格式不正確。')
    expect(wrapper.get('#obs-form').isVisible()).toBe(true)
    wrapper.unmount()
  })

  it('shows the new OBS address as saved when only the password was refused', async () => {
    client.PUT.mockResolvedValue({ error: { code: 'obs.secret_store_failed' }, response: new Response(null, { status: 500 }) })
    const wrapper = await mountSettings('connections')
    await wrapper.get('#obs-edit').trigger('click')
    const field = (id: string) => wrapper.get<HTMLInputElement>(id)
    await field('#obs-host').setValue('obs-pc')
    await field('#obs-password').setValue('hunter2')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    expect(wrapper.get('#obs-form [role="alert"]').text()).toBe(i18n.global.t('errors.obs.secret_store_failed'))
    expect(field('#obs-password').element.value).toBe('hunter2')
    // The Host connects with the new address already: 取消 goes back to that one.
    expect(wrapper.get('#obs-status').text()).toContain('obs-pc:')
    await wrapper.get('#obs-form').trigger('keydown', { key: 'Escape' })
    expect(field('#obs-host').element.value).toBe('obs-pc')
    wrapper.unmount()
  })

  it('drops a typed OBS password with the stored one, so leaving the page does not store it again', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings('connections')
    await wrapper.get('#obs-edit').trigger('click')
    await wrapper.get('#obs-password').setValue('hunter2')
    await wrapper.get('#obs-form').trigger('submit')
    await flushPromises()
    await wrapper.get('#obs-edit').trigger('click')
    await wrapper.get('#obs-password').setValue('hunter3')
    client.PUT.mockClear()
    await wrapper.findAll('#obs-form button').find((b) => b.text() === i18n.global.t('settings.obs.removePassword'))!.trigger('click')
    await flushPromises()
    expect(client.PUT.mock.calls.map(([, o]) => (o as { body: { password: string } }).body.password)).toEqual([''])
    expect(wrapper.get<HTMLInputElement>('#obs-password').element.value).toBe('')
    wrapper.unmount()
  })

  it('says when the paired devices could not be read, and still revokes them all', async () => {
    // jsdom has no modal dialogs.
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
    HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement, value?: string) {
      if (value !== undefined) this.returnValue = value
      this.open = false
      this.dispatchEvent(new Event('close'))
    }
    const view = { enabled: true, port: 4801, status: { state: 'listening', port: 4801 } }
    GETS['/api/admin/console'] = { ...view, devices_unread: true }
    const wrapper = await mountSettings('console')
    await vi.waitFor(() => expect(wrapper.text()).toContain(i18n.global.t('settings.console.unread')))
    client.DELETE.mockImplementation(async () => {
      GETS['/api/admin/console'] = { ...view, devices_unread: false }
      return { response: new Response(null, { status: 204 }) }
    })
    const press = (scope: string) =>
      wrapper.findAll(`${scope} button`).find((b) => b.text() === i18n.global.t('settings.console.revokeAll'))!.trigger('click')
    await press('[aria-labelledby="console-devices"]')
    expect(wrapper.get('#revoke-all-title').text()).toBe(i18n.global.t('settings.console.revokeUnreadTitle'))
    await press('[aria-labelledby="revoke-all-title"]')
    await vi.waitFor(() => expect(wrapper.text()).toContain(i18n.global.t('settings.console.empty')))
    expect(client.DELETE).toHaveBeenCalledWith('/api/admin/console/devices')
    delete GETS['/api/admin/console']
    wrapper.unmount()
  })

  it('says that a revocation is not saved yet until it is', async () => {
    const view = { enabled: true, port: 4801, status: { state: 'listening', port: 4801 }, devices_unread: false }
    GETS['/api/admin/console'] = { ...view, revocation_unsaved: true }
    const wrapper = await mountSettings('console')
    const notice = i18n.global.t('settings.console.unsavedRevoke')
    await vi.waitFor(() => expect(wrapper.text()).toContain(notice))
    GETS['/api/admin/console'] = { ...view, revocation_unsaved: false }
    await wrapper.get('[aria-labelledby="console-devices"] .load-failed button').trigger('click')
    await vi.waitFor(() => expect(wrapper.text()).not.toContain(notice))
    delete GETS['/api/admin/console']
    wrapper.unmount()
  })

  it('drops the unsaved revocation notice once the Host has saved it by itself', async () => {
    const view = { enabled: true, port: 4801, status: { state: 'listening', port: 4801 }, devices_unread: false }
    GETS['/api/admin/console'] = { ...view, revocation_unsaved: true }
    const wrapper = await mountSettings('console')
    const notice = i18n.global.t('settings.console.unsavedRevoke')
    await vi.waitFor(() => expect(wrapper.text()).toContain(notice))
    GETS['/api/admin/console'] = { ...view, revocation_unsaved: false }
    const reads = () => client.GET.mock.calls.filter(([path]: unknown[]) => path === '/api/admin/console').length
    const before = reads()
    const event = { id: 'd', type: 'console.devices', version: 1, seq: 9, occurredAt: '', source: 'system', payload: { devices: [] } }
    socket!.onmessage!({ data: JSON.stringify(event) })
    await vi.waitFor(() => expect(wrapper.text()).not.toContain(notice))
    await flushPromises()
    expect(reads()).toBe(before + 1)
    delete GETS['/api/admin/console']
    wrapper.unmount()
  })

  it('puts the console switch back when the Host refuses it', async () => {
    GETS['/api/admin/console'] = { enabled: false, port: 4801, status: { state: 'off' } }
    client.PUT.mockResolvedValue({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
    const wrapper = await mountSettings('console')
    const toggle = () => wrapper.get<HTMLInputElement>(`[aria-label="${i18n.global.t('settings.console.toggle')}"]`)
    await vi.waitFor(() => toggle())
    await toggle().setValue(true)
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/console', { body: { enabled: true, port: 4801 } })
    expect(toggle().element.checked).toBe(false)
    delete GETS['/api/admin/console']
    wrapper.unmount()
  })

  it('turns the new-version check off from the general section', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings()
    await vi.waitFor(() => expect(wrapper.find('#check-updates').exists()).toBe(true))
    expect(wrapper.get<HTMLInputElement>('#check-updates').element.checked).toBe(true)

    await wrapper.get('#check-updates').setValue(false)
    await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledWith('/api/admin/update/check', { body: { enabled: false } }))
    wrapper.unmount()
  })

  it('shows the third-party licenses as plain text when opened, and a load failure without the file', async () => {
    const fetch = vi.fn()
    vi.stubGlobal('fetch', fetch)
    const wrapper = await mountSettings()
    const details = wrapper.get<HTMLDetailsElement>('details.more')

    fetch.mockResolvedValueOnce(new Response('<b>x</b>', { status: 404, headers: { 'content-type': 'text/html' } }))
    details.element.open = true
    await details.trigger('toggle')
    await vi.waitFor(() => expect(details.text()).toContain(i18n.global.t('home.loadFailed')))

    details.element.open = false
    await details.trigger('toggle')
    fetch.mockResolvedValueOnce(new Response('<b>MIT</b>', { headers: { 'content-type': 'text/plain; charset=utf-8' } }))
    details.element.open = true
    await details.trigger('toggle')
    await vi.waitFor(() => expect(details.find('pre').exists()).toBe(true))
    expect(fetch).toHaveBeenCalledWith('/THIRD_PARTY_LICENSES.txt')
    expect(details.get('pre').text()).toBe('<b>MIT</b>')
    expect(details.find('b').exists()).toBe(false)
    wrapper.unmount()
    vi.unstubAllGlobals()
  })

  it('keeps the module switches usable when the OBS settings fail to load', async () => {
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/obs'
        ? { error: { code: 'obs.secret_store_failed' }, response: new Response(null, { status: 500 }) }
        : ok(GETS[path]),
    )
    const router = testRouter([{ path: '/settings', component: SettingsView }])
    await router.push('/settings')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#module-chat').exists()).toBe(true))
    expect(wrapper.find('#ask-before-close').exists()).toBe(true)
    expect(wrapper.find('#obs-host').exists()).toBe(false)
    wrapper.unmount()
  })

  it('keeps "Check for updates" when the general settings fail to load', async () => {
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/general'
        ? { error: { code: 'settings.unreadable' }, response: new Response(null, { status: 500 }) }
        : ok(GETS[path]),
    )
    const router = testRouter([{ path: '/settings', component: SettingsView }])
    await router.push('/settings')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#check-updates').exists()).toBe(true))
    expect(wrapper.find('#ask-before-close').exists()).toBe(false)
    wrapper.unmount()
  })

  it('reads "Ask before closing" again when the window gets focus back', async () => {
    const wrapper = await mountSettings()
    expect(wrapper.get<HTMLInputElement>('#ask-before-close').element.checked).toBe(true)
    // A switch in a label-left row, named by its label.
    expect(wrapper.get('#ask-before-close').attributes('role')).toBe('switch')
    expect(wrapper.get('label[for="ask-before-close"]').text()).toBe(i18n.global.t('settings.askBeforeClose'))
    GETS['/api/admin/general'] = { ask_before_close: false } // the close hint's "Don't show again"
    window.dispatchEvent(new Event('focus'))
    await vi.waitFor(() => expect(wrapper.get<HTMLInputElement>('#ask-before-close').element.checked).toBe(false))
    expect(client.PUT).not.toHaveBeenCalled()
    wrapper.unmount()
  })

  it('keeps a toggle saved while that read was in flight', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings()
    let answer: (() => void) | undefined
    // Only the general read is held: the focus also reads other things again (the module switches).
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/general' && !answer ? new Promise((r) => (answer = () => r(ok({ ask_before_close: true })))) : ok(GETS[path]))
    window.dispatchEvent(new Event('focus')) // the read starts, returning the old value later
    await wrapper.get('#ask-before-close').trigger('change')
    await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledTimes(1))
    await flushPromises()
    answer!()
    await flushPromises()
    expect(wrapper.get<HTMLInputElement>('#ask-before-close').element.checked).toBe(false)
    wrapper.unmount()
  })

  it('turns a module off from Features', async () => {
    client.PUT.mockResolvedValue(ok())
    const wrapper = await mountSettings()
    await wrapper.get('#module-chat').trigger('change')
    await vi.waitFor(() =>
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', {
        params: { path: { id: 'chat' } },
        body: { enabled: false, close: false },
      }),
    )
    wrapper.unmount()
  })

  it('turns a feature needing Twitch scopes on only once the sign-in grants them', async () => {
    client.PUT.mockResolvedValue(ok())
    client.POST.mockResolvedValue(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 }))
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/features')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#obs-host').exists()).toBe(true))
    const root = mountRoot()
    const signedIn = (scopes: string[]) => ({ client_id: 'cid', scopes, status: { state: 'signed_in', user_id: '1', login: 'me' } })
    twitchStatus(signedIn([]))
    try {
      wrapper.findComponent(FeatureList).vm.$emit('scopes', ['channel:manage:broadcast'], [{ id: 'stream-info', enabled: true }])
      // The permission list opens with the scope ticked; confirming it signs in for what was ticked.
      await vi.waitFor(() => expect(picking.value?.pre).toEqual(['channel:manage:broadcast']))
      picking.value!.done({ scopes: ['channel:manage:broadcast'], enable: [] })
      await vi.waitFor(() =>
        expect(client.POST).toHaveBeenCalledWith('/api/admin/twitch/login', { body: { scopes: ['channel:manage:broadcast'] } }),
      )
      // The Host shows the code from now on (`twitch.status`).
      twitchStatus({ client_id: 'cid', scopes: [], status: { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 } })
      await vi.waitFor(() => expect(router.currentRoute.value.path).toBe('/settings/connections'))
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()
      // The sign-in finishes with the scope: the next read turns the feature on.
      twitchStatus(signedIn(['channel:manage:broadcast']))
      await vi.waitFor(
        () =>
          expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', {
            params: { path: { id: 'stream-info' } },
            body: { enabled: true, close: false },
          }),
        { timeout: 3000 },
      )
    } finally {
      twitchStatus({ client_id: '', status: { state: 'signed_out' } })
      setTwitchOverview(undefined)
      root.unmount()
      wrapper.unmount()
    }
  })

  it('turns nothing on from a grant that arrives while a profile switch is under way', async () => {
    client.PUT.mockResolvedValue(ok())
    let release!: () => void
    client.POST.mockImplementation((path: string) =>
      path === '/api/admin/profile-switch'
        ? new Promise((done) => (release = () => done(ok({ previous: '預設', held: [], unlinked: [], profiles: [] }))))
        : Promise.resolve(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 })),
    )
    const root = mountRoot()
    const scopes = ['channel:manage:broadcast']
    try {
      const signing = signIn(scopes, [{ id: 'stream-info', enabled: true }])
      picking.value!.done({ scopes, enable: [] })
      await signing
      const status = { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 }
      setTwitchOverview({ client_id: 'cid', scopes: [], status } as never)
      await flushPromises()
      const switching = switchProfile('唱歌台')
      await flushPromises()
      setTwitchOverview({ client_id: 'cid', scopes, status: { state: 'signed_in', user_id: '1', login: 'me' } } as never)
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()
      release()
      await switching
    } finally {
      setTwitchOverview(undefined)
      clearGrant()
      root.unmount()
    }
  })

  it('turns nothing on from the sign-in before, nor from one that is cancelled', { timeout: 15000 }, async () => {
    client.PUT.mockResolvedValue(ok())
    client.POST.mockResolvedValue(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 }))
    // Stream info's scope was granted before, but the feature is off.
    twitchStatus({ client_id: 'cid', scopes: ['channel:manage:broadcast'], status: { state: 'signed_in', user_id: '1', login: 'me' } })
    GETS['/api/admin/modules'] = [{ id: 'stream-info', enabled: false, closed: false }]
    const root = mountRoot()
    const router = testRouter([{ path: '/settings/:section?', component: SettingsView }])
    await router.push('/settings/connections')
    const wrapper = mount(SettingsView, { global: { plugins: [router, i18n, OpenVue, ToastService] }, attachTo: document.body })
    await vi.waitFor(() => expect(wrapper.find('#obs-host').exists()).toBe(true))
    try {
      const done = signIn()
      picking.value!.done({ scopes: ['channel:manage:broadcast'], enable: ['stream-info'] })
      await done
      // The overview read before the new sign-in already has the scope: not its outcome.
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()
      twitchStatus({ client_id: 'cid', scopes: [], status: { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 } })
      await vi.waitFor(() => expect(pendingGrant.value?.seen).toBe(true), { timeout: 5000 })
      // Declined or expired: it ends without turning anything on.
      twitchStatus({ client_id: 'cid', status: { state: 'signed_out' } })
      await vi.waitFor(() => expect(pendingGrant.value).toBeUndefined(), { timeout: 5000 })
      expect(client.PUT).not.toHaveBeenCalled()
    } finally {
      twitchStatus({ client_id: '', status: { state: 'signed_out' } })
      setTwitchOverview(undefined)
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
      clearGrant()
      root.unmount()
      wrapper.unmount()
    }
  })

  it('waits through an earlier sign-in still showing its code, and its end, for the new code', async () => {
    const code = (user_code: string) => ({ client_id: 'cid', scopes: [], status: { state: 'pending', user_code, verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 } })
    client.PUT.mockResolvedValue(ok())
    client.POST.mockResolvedValue(ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 }))
    twitchStatus(code('OLD1'))
    const root = mountRoot()
    try {
      const done = signIn()
      picking.value!.done({ scopes: ['channel:manage:broadcast'], enable: ['stream-info'] })
      await done
      expect(pendingGrant.value?.seen).toBe(false)
      // The earlier sign-in runs out before the new code shows: not this one's outcome.
      twitchStatus({ client_id: 'cid', status: { state: 'signed_out' } })
      await flushPromises()
      expect(pendingGrant.value).toBeDefined()
      twitchStatus(code('ABCD'))
      await flushPromises()
      expect(pendingGrant.value?.seen).toBe(true)
      twitchStatus({ client_id: 'cid', scopes: ['channel:manage:broadcast'], status: { state: 'signed_in', user_id: '1', login: 'me' } })
      await flushPromises()
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', {
        params: { path: { id: 'stream-info' } },
        body: { enabled: true, close: false },
      })
    } finally {
      setTwitchOverview(undefined)
      clearGrant()
      root.unmount()
    }
  })

  // First-run setup and the home drawer: no settings page is mounted when the sign-in finishes.
  it.each([
    ['after', false],
    ['before', true],
  ])('turns the ticked features on with no settings page, the code arriving %s the login answers', async (_, early) => {
    const pending = { client_id: 'cid', scopes: [], status: { state: 'pending', user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_at_ms: 0 } }
    client.PUT.mockResolvedValue(ok())
    client.POST.mockImplementation(async () => {
      if (early) twitchStatus(pending)
      return ok({ user_code: 'ABCD', verification_uri: 'https://www.twitch.tv/activate', expires_in_secs: 600 })
    })
    const root = mountRoot()
    try {
      const done = signIn()
      picking.value!.done({ scopes: ['channel:manage:broadcast'], enable: ['stream-info'] })
      await done
      if (!early) twitchStatus(pending)
      await flushPromises()
      twitchStatus({ client_id: 'cid', scopes: ['channel:manage:broadcast'], status: { state: 'signed_in', user_id: '1', login: 'me' } })
      await flushPromises()
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', {
        params: { path: { id: 'stream-info' } },
        body: { enabled: true, close: false },
      })
      expect(pendingGrant.value).toBeUndefined()
    } finally {
      setTwitchOverview(undefined)
      clearGrant()
      root.unmount()
    }
  })

  it('puts a dot on 連線 while a service in use is down: yellow reconnecting, red broken', async () => {
    const wrapper = await mountSettings()
    const dot = () => wrapper.find('.menu-dot')
    try {
      expect(dot().exists()).toBe(false)
      setTwitchOverview({ client_id: 'cid', status: { state: 'pending', user_code: 'ABCD' } } as never)
      setServicesDown({ twitch: true, obs: false })
      await flushPromises()
      expect(dot().classes()).toContain('reconnecting')
      expect(dot().attributes('title')).toContain(i18n.global.t('home.status.twitch.pending'))
      setTwitchOverview({ client_id: 'cid', status: { state: 'signed_out' } } as never)
      await flushPromises()
      expect(dot().classes()).toContain('error')
      // Signed in with no notification coming: said, though Twitch is not down.
      setServicesDown({ twitch: false, obs: false })
      setTwitchOverview({ client_id: 'cid', eventsub_connected: false, status: { state: 'signed_in', user_id: '1', login: 'me' } } as never)
      await flushPromises()
      expect(dot().classes()).toContain('reconnecting')
      expect(dot().attributes('title')).toContain(i18n.global.t('home.status.twitch.noEvents'))
      setTwitchOverview({ client_id: 'cid', status: { state: 'signed_out' } } as never)
      // Unused services are never down, whatever their state.
      setServicesDown({ twitch: false, obs: false })
      await flushPromises()
      expect(dot().exists()).toBe(false)
    } finally {
      setServicesDown({ twitch: false, obs: false })
      setTwitchOverview(undefined)
      wrapper.unmount()
    }
  })

  describe('check-in switch and outbox', () => {
    beforeEach(() => {
      HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
        this.open = true
      }
      HTMLDialogElement.prototype.close = function (this: HTMLDialogElement, value?: string) {
        if (value !== undefined) this.returnValue = value
        this.open = false
        this.dispatchEvent(new Event('close'))
      }
      GETS['/api/admin/modules'] = [{ id: 'checkin', enabled: true, closed: false }]
      GETS['/api/admin/checkin/outbox'] = { pending: 0, oldest_pending_at: null, dead_letters: [] }
      client.POST.mockReset()
    })
    afterEach(() => {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
    })

    it('asks whether to pause or close before turning check-ins off', async () => {
      client.PUT.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#module-checkin').exists()).toBe(true))
      const dialog = wrapper.get('dialog[aria-labelledby="checkin-disable-title"]').element as HTMLDialogElement

      await wrapper.get('#module-checkin').trigger('change')
      expect(dialog.open).toBe(true)
      expect(client.PUT).not.toHaveBeenCalled()
      dialog.close() // Esc or Cancel
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()
      expect(wrapper.get<HTMLInputElement>('#module-checkin').element.checked, 'the switch shows it is still on').toBe(true)

      await wrapper.get('#module-checkin').trigger('change')
      expect(wrapper.get('#checkin-close-warning').text()).toBe(i18n.global.t('checkin.disable.closeWarning'))
      await wrapper.get('dialog[aria-labelledby="checkin-disable-title"]').findAll('button')[1].trigger('click')
      await vi.waitFor(() =>
        expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', {
          params: { path: { id: 'checkin' } },
          body: { enabled: false, close: true },
        }),
      )
      wrapper.unmount()
    })

    it('asks pause or close before a whole group goes off with check-ins, and sends nothing when cancelled', async () => {
      GETS['/api/admin/modules'] = ['alerts', 'checkin', 'redemption'].map((id) => ({ id, enabled: true, closed: false }))
      client.PUT.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#module-checkin').exists()).toBe(true))
      const dialog = wrapper.get('dialog[aria-labelledby="checkin-disable-title"]').element as HTMLDialogElement
      const groupOff = () =>
        wrapper.findAll('button').find((b) => b.attributes('aria-label') === i18n.global.t('features.bulk.offLabel', { group: i18n.global.t('nav.groups.interact') }))!
      const confirmOk = () =>
        [...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(i18n.global.t('features.bulk.off')))!

      await groupOff().trigger('click')
      confirmOk().click()
      await flushPromises()
      expect(dialog.open).toBe(true)
      dialog.close() // Esc or Cancel
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()

      await groupOff().trigger('click')
      confirmOk().click()
      await flushPromises()
      await wrapper.get('dialog[aria-labelledby="checkin-disable-title"]').findAll('button')[1].trigger('click')
      await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledTimes(3))
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', { params: { path: { id: 'checkin' } }, body: { enabled: false, close: true } })
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', { params: { path: { id: 'alerts' } }, body: { enabled: false, close: false } })
      wrapper.unmount()
    })

    it('stops using Twitch: saves the choice, turns its features off (check-in asks first), and turns them on again', async () => {
      GETS['/api/admin/modules'] = ['chat', 'checkin', 'counter'].map((id) => ({ id, enabled: true, closed: false }))
      GETS['/api/admin/services'] = null
      client.PUT.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#use-twitch').exists()).toBe(true))
      await wrapper.get('#use-twitch').trigger('change')
      expect([...document.querySelectorAll('.confirm li')].map((li) => li.textContent)).toEqual(
        ['chat', 'checkin'].map((id) => i18n.global.t(`features.${id}.name`)),
      )
      ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(i18n.global.t('services.offOk')))!.click()
      await flushPromises()
      // Check-in asks pause or close before anything is saved.
      expect(client.PUT).not.toHaveBeenCalled()
      await wrapper.get('dialog[aria-labelledby="checkin-disable-title"]').findAll('button').at(-1)!.trigger('click')
      await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledTimes(3))
      expect(client.PUT.mock.calls[0]).toEqual([
        '/api/admin/services',
        { body: { unused: ['twitch'], parked: [{ service: 'twitch', id: 'chat' }, { service: 'twitch', id: 'checkin' }] } },
      ])
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', { params: { path: { id: 'checkin' } }, body: { enabled: false, close: false } })

      client.PUT.mockClear()
      await wrapper.get('#use-twitch').trigger('change')
      await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledTimes(3))
      expect(client.PUT.mock.calls[0]).toEqual(['/api/admin/services', { body: { unused: [], parked: [] } }])
      expect(client.PUT).toHaveBeenCalledWith('/api/admin/modules/{id}', { params: { path: { id: 'chat' } }, body: { enabled: true, close: false } })
      wrapper.unmount()
    })

    it('puts all back when turning a feature off for an unused service fails, so switching off retries', async () => {
      GETS['/api/admin/modules'] = ['chat', 'alerts'].map((id) => ({ id, enabled: true, closed: false }))
      GETS['/api/admin/services'] = null
      setServices({ unused: [], parked: [] })
      client.PUT.mockImplementation(((path: string, init: { params?: { path?: { id?: string } }; body?: { enabled?: boolean } }) =>
        Promise.resolve(
          init.params?.path?.id === 'alerts' && init.body?.enabled === false
            ? { error: { code: 'modules.save_failed' }, response: new Response(null, { status: 500 }) }
            : ok(),
        )) as never)
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#use-twitch').exists()).toBe(true))
      await wrapper.get('#use-twitch').trigger('change')
      ;[...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(i18n.global.t('services.offOk')))!.click()
      await flushPromises()
      const calls = () => client.PUT.mock.calls.map((c) => [c[0], (c[1] as { params?: { path?: { id?: string } } }).params?.path?.id, (c[1] as { body: unknown }).body])
      await vi.waitFor(() => expect(calls().at(-1)).toEqual(['/api/admin/services', undefined, { unused: [], parked: [] }]))
      // Chat went off before alerts failed: it goes on again, then the choice goes back.
      expect(calls().at(-2)).toEqual(['/api/admin/modules/{id}', 'chat', { enabled: true, close: false }])
      wrapper.unmount()
    })

    it('puts the choice back when turning a parked feature on again fails, so switching on retries', async () => {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: false, closed: false }, { id: 'checkin', enabled: false, closed: false }]
      const before = { unused: ['twitch'], parked: [{ service: 'twitch', id: 'chat' }, { service: 'twitch', id: 'checkin' }] }
      GETS['/api/admin/services'] = before
      // The services choice loads once per window; this one starts with Twitch unused.
      setServices(structuredClone(before) as never)
      client.PUT.mockImplementation(((path: string, init: { params?: { path?: { id?: string } } }) =>
        Promise.resolve(
          init.params?.path?.id === 'checkin'
            ? { error: { code: 'modules.save_failed' }, response: new Response(null, { status: 500 }) }
            : ok(),
        )) as never)
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#use-twitch').exists()).toBe(true))
      await wrapper.get('#use-twitch').trigger('change')
      await vi.waitFor(() => expect(client.PUT).toHaveBeenCalledTimes(5))
      expect(client.PUT.mock.calls[0]).toEqual(['/api/admin/services', { body: { unused: [], parked: [] } }])
      // Chat went on before check-in failed: it goes off again.
      expect(client.PUT.mock.calls[3]).toEqual(['/api/admin/modules/{id}', { params: { path: { id: 'chat' } }, body: { enabled: false, close: false } }])
      expect(client.PUT.mock.calls[4]).toEqual(['/api/admin/services', { body: before }])
      wrapper.unmount()
    })

    const switched = ok({ previous: '預設', held: [], unlinked: [], profiles: [] })
    const parkedBefore = { unused: ['twitch'], parked: [{ service: 'twitch', id: 'chat' }, { service: 'twitch', id: 'alerts' }] }
    const confirmWith = (label: string) =>
      [...document.querySelectorAll<HTMLButtonElement>('.confirm button')].find((b) => b.textContent?.includes(label))!.click()
    it.each([
      {
        what: 'a whole group going off',
        ids: ['alerts', 'redemption'],
        services: null,
        saves: 2,
        start: async (wrapper: Awaited<ReturnType<typeof mountSettings>>) => {
          const group = i18n.global.t('nav.groups.interact')
          await wrapper.findAll('button').find((b) => b.attributes('aria-label') === i18n.global.t('features.bulk.offLabel', { group }))!.trigger('click')
          confirmWith(i18n.global.t('features.bulk.off'))
        },
      },
      {
        what: 'a service going unused',
        ids: ['chat', 'alerts'],
        services: null,
        saves: 3,
        start: async (wrapper: Awaited<ReturnType<typeof mountSettings>>) => {
          await wrapper.get('#use-twitch').trigger('change')
          confirmWith(i18n.global.t('services.offOk'))
        },
      },
      {
        what: 'a service coming back',
        ids: ['chat', 'alerts'],
        services: parkedBefore,
        saves: 3,
        start: (wrapper: Awaited<ReturnType<typeof mountSettings>>) => wrapper.get('#use-twitch').trigger('change'),
      },
    ])('holds a profile switch back until $what is saved', async ({ ids, services, saves, start }) => {
      GETS['/api/admin/modules'] = ids.map((id) => ({ id, enabled: !services, closed: false }))
      GETS['/api/admin/services'] = services
      setServices(structuredClone(services ?? { unused: [], parked: [] }) as never)
      const releases: (() => void)[] = []
      client.PUT.mockImplementation((() => new Promise((done) => releases.push(() => done(ok())))) as never)
      client.POST.mockResolvedValue(switched)
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#module-alerts').exists()).toBe(true))
      client.POST.mockClear()
      await start(wrapper)
      await flushPromises()
      const switching = switchProfile('唱歌台')
      for (let i = 0; i < saves; i++) {
        await vi.waitFor(() => expect(releases).toHaveLength(i + 1))
        expect(client.POST).not.toHaveBeenCalled()
        releases[i]()
      }
      await switching
      expect(client.POST).toHaveBeenCalledWith('/api/admin/profile-switch', expect.anything())
      wrapper.unmount()
    })

    it('saves no module switch while a profile switch is under way', async () => {
      GETS['/api/admin/modules'] = [{ id: 'chat', enabled: true, closed: false }]
      GETS['/api/admin/services'] = null
      setServices({ unused: [], parked: [] })
      let release!: () => void
      client.POST.mockImplementation(() => new Promise((done) => (release = () => done(switched))))
      client.PUT.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#module-chat').exists()).toBe(true))
      const switching = switchProfile('唱歌台')
      await flushPromises()
      await wrapper.get('#module-chat').trigger('change')
      await flushPromises()
      expect(client.PUT).not.toHaveBeenCalled()
      release()
      await switching
      wrapper.unmount()
    })

    it('shows the backlog while paused and offers to close, warning about what gets skipped', async () => {
      GETS['/api/admin/modules'] = [{ id: 'checkin', enabled: false, closed: false }]
      GETS['/api/admin/checkin/outbox'] = { pending: 3, oldest_pending_at: '2026-11-16T15:00:00.000Z', dead_letters: [] }
      client.PUT.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.text()).toContain(i18n.global.t('checkin.outbox.paused', { n: 3 })))
      expect(wrapper.find('time[datetime="2026-11-16T15:00:00.000Z"]').exists()).toBe(true)
      const toClose = wrapper.findAll('button').find((b) => b.text() === i18n.global.t('checkin.outbox.switchToClose'))!
      await toClose.trigger('click')
      expect(wrapper.get('#checkin-close-warning').text()).toContain(
        i18n.global.t('checkin.disable.pendingSkipped', { n: 3 }),
      )
      wrapper.unmount()
    })

    it('retries or skips a dead letter, showing viewer text as text', async () => {
      GETS['/api/admin/checkin/outbox'] = {
        pending: 0,
        oldest_pending_at: null,
        dead_letters: [
          {
            event_id: 'e1',
            occurred_at: '2026-11-16T15:00:00.000Z',
            failed_at: '2026-11-16T15:00:20.000Z',
            attempts: 5,
            error: 'checkin.storage_failed: disk full',
            user_name: '<b>Viewer</b>',
            reward_title: '打卡',
          },
        ],
      }
      client.POST.mockResolvedValue(ok())
      const wrapper = await mountSettings()
      await vi.waitFor(() => expect(wrapper.find('#checkin-dead-letters').exists()).toBe(true))
      expect(wrapper.html()).toContain('&lt;b&gt;Viewer&lt;/b&gt;')
      expect(wrapper.find('b').exists()).toBe(false)
      const button = (label: string) => wrapper.findAll('button').find((b) => b.text() === i18n.global.t(label))!
      await button('checkin.outbox.retry').trigger('click')
      await vi.waitFor(() => expect(button('checkin.outbox.skip').attributes('disabled')).toBeUndefined())
      await button('checkin.outbox.skip').trigger('click')
      // 略過 cannot be undone, so it asks first.
      expect(client.POST).toHaveBeenCalledTimes(1)
      await wrapper.get('dialog[aria-labelledby="skip-title"] .p-button-danger').trigger('click')
      await vi.waitFor(() => expect(client.POST).toHaveBeenCalledTimes(2))
      expect(client.POST.mock.calls.map(([path]) => path)).toEqual([
        '/api/admin/checkin/outbox/{event_id}/retry',
        '/api/admin/checkin/outbox/{event_id}/skip',
      ])
      expect(client.POST.mock.calls[0][1]).toEqual({ params: { path: { event_id: 'e1' } } })
      wrapper.unmount()
    })
  })

  it('檢查新版 in About checks now and says what it found, leaving the automatic check alone', async () => {
    const t = i18n.global.t
    const wrapper = await mountSettings()
    const button = () => wrapper.findAll('button').find((b) => b.text() === t('settings.checkNow.button'))!
    const said = () => wrapper.get('.check-now').text()
    const answers = [
      [{ result: 'available', version: '0.2.0', skipped: false }, t('settings.checkNow.available', { version: '0.2.0' })],
      [{ result: 'available', version: '0.2.0', skipped: true }, t('settings.checkNow.availableSkipped', { version: '0.2.0' })],
      [{ result: 'failed', version: null, skipped: false }, t('settings.checkNow.failed')],
    ] as const
    for (const [answer, text] of answers) {
      let finish: (v: unknown) => void = () => {}
      client.POST.mockImplementationOnce(() => new Promise((resolve) => (finish = resolve)))
      await button().trigger('click')
      expect(said()).toContain(t('settings.checkNow.checking'))
      expect(button().attributes('disabled')).toBeDefined()
      finish(ok(answer))
      await flushPromises()
      expect(said()).toContain(text)
    }
    expect(client.POST).toHaveBeenCalledWith('/api/admin/update/check-now')
    expect(client.PUT).not.toHaveBeenCalledWith('/api/admin/update/check', expect.anything())
  })

  it('a new version found by 檢查新版 can be downloaded from About, as the header notice would', async () => {
    const t = i18n.global.t
    const wrapper = await mountSettings()
    const find = (label: string) => wrapper.findAll('button').find((b) => b.text() === label)
    expect(find(t('update.download'))).toBeUndefined()
    client.POST.mockResolvedValueOnce(ok({ result: 'available', version: '0.2.0', skipped: true }))
    await find(t('settings.checkNow.button'))!.trigger('click')
    await flushPromises()
    await find(t('update.download'))!.trigger('click')
    expect(vi.mocked(invoke)).toHaveBeenCalledWith('open_download_page')
    client.POST.mockResolvedValueOnce(ok({ result: 'up_to_date', version: null, skipped: false }))
    const toast = vi.spyOn((wrapper.vm as unknown as { $toast: { add: (m: object) => void } }).$toast, 'add')
    await find(t('settings.checkNow.button'))!.trigger('click')
    await flushPromises()
    expect(toast).toHaveBeenCalledWith(expect.objectContaining({ summary: t('settings.upToDate') }))
    expect(find(t('update.download'))).toBeUndefined()
  })

  it('檢查新版 is off in a build with nowhere to look, and says why', async () => {
    GETS['/api/admin/update'] = { current: '0.1.0', available: null, check: true, can_check: false }
    const wrapper = await mountSettings()
    await flushPromises()
    const button = wrapper.findAll('button').find((b) => b.text() === i18n.global.t('settings.checkNow.button'))!
    expect(button.attributes('disabled')).toBeDefined()
    expect(wrapper.get('#check-now-why').text()).toBe(i18n.global.t('settings.checkNow.unavailable'))
    GETS['/api/admin/update'] = { current: '0.1.0', available: null, check: true, can_check: true }
  })
})

describe('Settings › Connections without a Client ID', () => {
  it('sends and reads nothing when 登入 Twitch is pressed: it goes to the Client ID field', async () => {
    twitchStatus({ client_id: '', status: { state: 'signed_out' }, eventsub_connected: false, irc_connected: false, scopes: [] })
    const wrapper = await mountSettings('connections')
    try {
      await flushPromises()
      const listBefore = picking.value
      client.GET.mockClear()
      client.POST.mockClear()
      client.PUT.mockClear()
      await wrapper.findAll('button').find((b) => b.text() === i18n.global.t('twitch.login'))!.trigger('click')
      await flushPromises()
      expect(document.activeElement?.id).toBe('client-id')
      expect(client.GET).not.toHaveBeenCalled()
      expect(client.POST).not.toHaveBeenCalled()
      expect(client.PUT).not.toHaveBeenCalled()
      expect(picking.value).toBe(listBefore)
    } finally {
      setTwitchOverview(undefined)
      wrapper.unmount()
    }
  })
})
