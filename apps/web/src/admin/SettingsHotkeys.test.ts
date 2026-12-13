// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { reloadModules } from './features'
import SettingsHotkeys from './SettingsHotkeys.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

const invoke = vi.hoisted(() => vi.fn(async () => {}))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const client = vi.hoisted(() => ({ GET: vi.fn(), PUT: vi.fn() }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const scene = { id: 'a', combo: 'Ctrl+Alt+Digit1', action: { kind: 'scene', scene: '休息中' }, taken: false }
let modules = [{ id: 'scene', enabled: true, closed: false }]
let bindings: object[] = []

const unlock = { combo: 'Ctrl+Shift+KeyL', taken: false }
const answer = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })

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

beforeEach(() => {
  invoke.mockClear()
  modules = [{ id: 'scene', enabled: true, closed: false }]
  bindings = [scene]
  client.GET.mockImplementation(async (path: string) => answer(path === '/api/admin/modules' ? modules : { enabled: true, bindings, unlock }))
  client.PUT.mockReset()
  // What the body leaves out is unchanged.
  client.PUT.mockImplementation(async (_path: string, { body }: { body: { enabled?: boolean; bindings?: object[]; unlock?: string } }) =>
    answer({ enabled: body.enabled ?? true, bindings: body.bindings ?? bindings, unlock: body.unlock ? { combo: body.unlock, taken: false } : unlock }),
  )
})

async function page() {
  // The module list is shared by the whole app and read once: read it again for this test's switches.
  await reloadModules()
  const router = testRouter([{ path: '/settings/hotkeys', component: { template: '<div />' } }])
  await router.push('/settings/hotkeys')
  const w = mount(
    { template: '<SettingsHotkeys shown load-text="" :scenes="[\'開場\', \'結尾\']" /><Toast />', components: { SettingsHotkeys, Toast } },
    { attachTo: document.body, global: { plugins: [router, i18n, OpenVue, ToastService] } },
  )
  await flushPromises()
  return w
}

const press = async (w: Awaited<ReturnType<typeof page>>, init: KeyboardEventInit) => {
  await w.get('#hk-capture').trigger('keydown', init)
}
const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

describe('設定 › 快速鍵', () => {
  it('lists the shortcuts with readable keys, and says which are taken or failed', async () => {
    bindings = [
      { ...scene, taken: true },
      { id: 'b', combo: 'F13', action: { kind: 'scene', scene: '結尾' }, taken: false, failed: 'obs.not_connected' },
    ]
    const w = await page()
    const rows = w.findAll('.keys li')
    expect(rows[0].text()).toContain(t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' }))
    expect(rows[0].findAll('kbd').map((k) => k.text())).toEqual(['Ctrl', 'Alt', '1'])
    expect(rows[0].text()).toContain(t('hotkeys.takenElsewhere'))
    const reason = rows[1].get('.copyable')
    expect(reason.text()).toBe(t('hotkeys.failedBecause', { reason: t('errors.obs.not_connected') }))
    expect(rows[1].get('a').attributes('href')).toContain('/settings/connections#obs')
  })

  it('adds a shortcut by pressing its keys and Enter, with registration suspended meanwhile', async () => {
    const w = await page()
    await button(w, t('hotkeys.add')).trigger('click')
    expect(invoke).toHaveBeenLastCalledWith('capture_hotkeys', { on: true })
    await press(w, { code: 'KeyA', key: 'a' })
    expect(w.get('#hk-error').text()).toBe(t('hotkeys.needModifier'))
    await press(w, { code: 'Digit1', key: '1', ctrlKey: true, altKey: true })
    expect(w.get('#hk-error').text()).toBe(t('hotkeys.usedBy', { name: t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' }) }))
    await press(w, { code: 'KeyL', key: 'L', ctrlKey: true, shiftKey: true })
    expect(w.get('#hk-error').text()).toBe(t('hotkeys.usedBy', { name: t('hotkeys.actions.unlock') }))
    await press(w, { code: 'Digit2', key: '2', ctrlKey: true, altKey: true })
    await press(w, { code: 'Enter', key: 'Enter' })
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/hotkeys', {
      body: { bindings: [{ id: 'a', combo: scene.combo, action: scene.action }, { id: '', combo: 'Ctrl+Alt+Digit2', action: { kind: 'scene', scene: '開場' } }] },
    })
    expect(invoke).toHaveBeenLastCalledWith('capture_hotkeys', { on: false })
  })

  it('changes and deletes a shortcut, saying which one went', async () => {
    const w = await page()
    await w.get(`[aria-label="${t('hotkeys.changeLabel', { name: t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' }) })}"]`).trigger('click')
    await press(w, { code: 'F13', key: 'F13' })
    await button(w, t('hotkeys.save')).trigger('click')
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/hotkeys', { body: { bindings: [{ id: 'a', combo: 'F13', action: scene.action }] } })
    const name = t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' })
    await w.get(`[aria-label="${t('hotkeys.deleteLabel', { name })}"]`).trigger('click')
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/hotkeys', { body: { bindings: [] } })
    expect(document.body.textContent).toContain(t('hotkeys.deleted', { name }))
  })

  it('keeps the unlock keys as a last row that can be changed but not deleted', async () => {
    const w = await page()
    const last = () => w.findAll('.keys li').at(-1)!
    expect(last().text()).toContain(t('hotkeys.actions.unlock'))
    expect(last().find('.gone').attributes('disabled')).toBeDefined()
    await last().get(`[aria-label="${t('hotkeys.changeLabel', { name: t('hotkeys.actions.unlock') })}"]`).trigger('click')
    // Another row's keys are refused.
    await press(w, { code: 'Digit1', key: '1', ctrlKey: true, altKey: true })
    expect(w.get('#hk-error').text()).toBe(t('hotkeys.usedBy', { name: t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' }) }))
    await press(w, { code: 'F14', key: 'F14' })
    await press(w, { code: 'Enter', key: 'Enter' })
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/hotkeys', { body: { unlock: 'F14' } })
    expect(last().findAll('kbd').map((k) => k.text())).toEqual(['F14'])
  })

  it('marks a row whose feature is off, and adds none then', async () => {
    modules = [{ id: 'scene', enabled: false, closed: false }]
    const w = await page()
    expect(w.get('.keys .tag-pill').text()).toBe(t('hotkeys.featureOff'))
    await button(w, t('hotkeys.add')).trigger('click')
    await flushPromises()
    expect(document.body.textContent).toContain(t('hotkeys.noFeature'))
    expect(invoke).not.toHaveBeenCalled()
  })
})
