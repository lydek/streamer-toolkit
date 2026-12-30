// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { reloadModules } from './features'
import { switchProfile } from './profiles'
import SettingsHotkeys from './SettingsHotkeys.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

const invoke = vi.hoisted(() => vi.fn(async () => {}))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const client = vi.hoisted(() => ({ GET: vi.fn(), PUT: vi.fn(), POST: vi.fn() }))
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

it('does not poll while the window is hidden', async () => {
  vi.useFakeTimers()
  const hidden = vi.spyOn(document, 'hidden', 'get').mockReturnValue(true)
  try {
    await page()
    const reads = () => client.GET.mock.calls.filter(([path]) => path === '/api/admin/hotkeys').length
    const before = reads()
    await vi.advanceTimersByTimeAsync(6000)
    expect(reads()).toBe(before)
    hidden.mockReturnValue(false)
    await vi.advanceTimersByTimeAsync(2000)
    expect(reads()).toBe(before + 1)
  } finally {
    hidden.mockRestore()
    vi.useRealTimers()
  }
})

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

  it('draws the first ten of a long list, and a shortcut added past them with its row focused', async () => {
    bindings = Array.from({ length: 25 }, (_, i) => ({ ...scene, id: `k${i}`, combo: `Ctrl+Alt+F${i + 1}` }))
    client.PUT.mockImplementation(async (_path: string, { body }: { body: { bindings: { id: string }[] } }) =>
      answer({ enabled: true, bindings: body.bindings.map((b) => ({ taken: false, ...b, id: b.id || 'new' })), unlock }),
    )
    const w = await page()
    expect(w.findAll('.keys li')).toHaveLength(10)
    expect(w.get('input[type="search"]').attributes('aria-label')).toBe(t('shownList.search.hotkeys'))
    expect(w.get('[data-page="1"]').attributes('disabled')).toBeUndefined()

    await button(w, t('hotkeys.add')).trigger('click')
    await press(w, { code: 'Digit9', key: '9', ctrlKey: true, shiftKey: true })
    await press(w, { code: 'Enter', key: 'Enter' })
    await flushPromises()
    expect(document.activeElement?.getAttribute('data-hk-edit')).toBe('new')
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
    // The trash can only asks.
    expect(client.PUT).toHaveBeenCalledTimes(1)
    await button(w, t('deleteButton.confirm')).trigger('click')
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/hotkeys', { body: { bindings: [] } })
    expect(document.body.textContent).toContain(t('hotkeys.deleted', { name }))
  })

  it('keeps the unlock keys as a last row that can be changed but not deleted', async () => {
    const w = await page()
    const last = () => w.findAll('.keys li').at(-1)!
    expect(last().text()).toContain(t('hotkeys.actions.unlock'))
    expect(last().find('.gone button').attributes('disabled')).toBeDefined()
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

  it('reads the list again after a profile switch, so the other profile is not written over', async () => {
    client.POST.mockImplementation(async () => answer({ previous: 'A', held: [], unlinked: [], profiles: [] }))
    const w = await page()
    bindings = [{ ...scene, id: 'b', combo: 'F15' }]
    await switchProfile('B')
    await flushPromises()
    expect(w.findAll('.keys li')[0].findAll('kbd').map((k) => k.text())).toEqual(['F15'])
  })

  const label = (key: string) => t(key, { name: t('hotkeys.withTarget', { action: t('hotkeys.actions.scene'), target: '休息中' }) })
  const switched = () => answer({ previous: 'A', held: [], unlinked: [], profiles: [] })

  it('says why a change made while a profile switch is under way is not saved', async () => {
    let release!: () => void
    client.POST.mockImplementation(() => new Promise((done) => (release = () => done(switched()))))
    const w = await page()
    const switching = switchProfile('B')
    await flushPromises()
    await w.get(`[aria-label="${label('hotkeys.deleteLabel')}"]`).trigger('click')
    await button(w, t('deleteButton.confirm')).trigger('click')
    await flushPromises()
    expect(client.PUT).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(t('errors.profiles.switching'))
    release()
    await switching
  })

  it('does not report a change as saved when the profile switched to has no such row', async () => {
    client.POST.mockImplementation(async () => switched())
    const w = await page()
    await w.get(`[aria-label="${label('hotkeys.changeLabel')}"]`).trigger('click')
    bindings = [{ ...scene, id: 'b', combo: 'F15' }]
    await switchProfile('B')
    await flushPromises()
    await press(w, { code: 'F13', key: 'F13' })
    await press(w, { code: 'Enter', key: 'Enter' })
    await flushPromises()
    expect(client.PUT).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(t('hotkeys.gone'))
    expect(document.body.textContent).not.toContain(t('hotkeys.saved'))
  })

  it.each([
    { fails: 1, shown: true },
    { fails: 2, shown: false },
  ])('reads the list once more after a switch, then says why: $fails failed reads', async ({ fails, shown }) => {
    client.POST.mockImplementation(async () => switched())
    const w = await page()
    let left = fails
    const read = client.GET.getMockImplementation()!
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/hotkeys' && left-- > 0
        ? { error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) }
        : read(path),
    )
    await switchProfile('B')
    await flushPromises()
    // Read, then read once more: no further.
    expect(left).toBe(fails - 2)
    expect(w.find('.keys').exists()).toBe(shown)
    expect(document.body.textContent?.includes(t('errors.settings.save_failed'))).toBe(!shown)
  })

  it('says the list could not be read, not that a switch is under way, once the switch is over', async () => {
    client.POST.mockImplementation(async () => switched())
    const w = await page()
    await w.get(`[aria-label="${label('hotkeys.changeLabel')}"]`).trigger('click')
    const read = client.GET.getMockImplementation()!
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/hotkeys' ? { error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) } : read(path),
    )
    await switchProfile('B')
    await flushPromises()
    await press(w, { code: 'F13', key: 'F13' })
    await press(w, { code: 'Enter', key: 'Enter' })
    await flushPromises()
    expect(client.PUT).not.toHaveBeenCalled()
    expect(document.body.textContent).toContain(t('errors.hotkeys.unreadable'))
    expect(document.body.textContent).not.toContain(t('errors.profiles.switching'))
  })

  it('marks a row whose feature is off, and adds none then', async () => {
    modules = ['scene', 'sound', 'counter', 'bgm', 'rewards'].map((id) => ({ id, enabled: false, closed: false }))
    const w = await page()
    expect(w.get('.keys .tag-pill').text()).toBe(t('hotkeys.featureOff'))
    await button(w, t('hotkeys.add')).trigger('click')
    await flushPromises()
    expect(document.body.textContent).toContain(t('hotkeys.noFeature'))
    expect(invoke).not.toHaveBeenCalled()
  })
})

describe('actions on a mode, sound or counter', () => {
  beforeEach(() => {
    modules = ['scene', 'sound', 'counter', 'bgm', 'rewards'].map((id) => ({ id, enabled: true, closed: false }))
    bindings = [
      { id: 'a', combo: 'F13', action: { kind: 'counterUp', counter: 'c1' }, taken: false },
      { id: 'b', combo: 'F14', action: { kind: 'soundPlay', sound: 'gone' }, taken: false },
      { id: 'c', combo: 'F15', action: { kind: 'bgmToggle' }, taken: false },
    ]
    const data: Record<string, unknown> = {
      '/api/admin/modules': modules,
      '/api/admin/modes': { modes: [{ id: 'm1', name: '唱歌' }], active: null },
      '/api/admin/sounds': { sounds: [{ id: 's1', label: '拍手' }] },
      '/api/admin/counters': [{ id: 'c1', name: '死亡次數' }],
    }
    client.GET.mockImplementation(async (path: string) => answer(data[path] ?? { enabled: true, bindings, unlock }))
  })

  it('names each target and says which one is deleted', async () => {
    const w = await page()
    const rows = w.findAll('li').map((li) => li.text())
    expect(rows[0]).toContain('死亡次數 +1')
    expect(rows[1]).toContain(t('errors.sound.not_found'))
    expect(rows[2]).toContain(t('hotkeys.actions.bgmToggle'))
    expect(rows[2]).not.toContain(t('errors.sound.not_found'))
  })
})
