// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { useAppEvents } from './appEvents'
import { type Profile, activeName, beforeSwitch, dismissDone, loadProfiles, switchProfile } from './profiles'
import SettingsProfiles from './SettingsProfiles.vue'
import AppBar from './AppBar.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t

const client = vi.hoisted(() => ({ GET: vi.fn(), POST: vi.fn(), PUT: vi.fn(), DELETE: vi.fn() }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const profile = (name: string, active: boolean, more: Partial<Profile> = {}): Profile => ({
  name,
  active,
  disabled_modules: [],
  home_tiles: null,
  home_tiles_before: null,
  home_tiles_after: null,
  hotkeys: [],
  bgm_scene_rules: [],
  ...more,
})
const answer = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
let list: Profile[] = []
let unused: string[] = []

beforeAll(() => {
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
  dismissDone()
  unused = []
  list = [profile('預設', true), profile('唱歌台', false, { disabled_modules: ['songs'], hotkeys: [{ id: 'a', combo: 'F13', action: { kind: 'scene', scene: '開場' } }] })]
  client.GET.mockReset()
  client.GET.mockImplementation(async (path: string) => {
    if (path === '/api/admin/profiles') return answer(list)
    if (path === '/api/admin/services') return answer({ unused, parked: [] })
    // The app bar shows the modes too.
    if (path === '/api/admin/modes') return answer({ modes: [], active: null })
    return answer([])
  })
  client.POST.mockReset()
  client.PUT.mockReset()
  client.DELETE.mockReset()
})

async function page() {
  const w = mount(
    { template: '<SettingsProfiles shown load-text="" /><Toast />', components: { SettingsProfiles, Toast } },
    { attachTo: document.body, global: { plugins: [i18n, OpenVue, ToastService] } },
  )
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!
const rows = (w: Awaited<ReturnType<typeof page>>) => w.findAll('tbody tr').map((tr) => tr.findAll('th, td').map((c) => c.text()))

describe('設定 › 設定檔', () => {
  it('compares only what differs, and everything when nothing does', async () => {
    const w = await page()
    expect(rows(w)).toEqual([
      [t('features.songs.name'), t('profiles.on'), t('profiles.off')],
      [t('profiles.keys'), t('profiles.keysCount', { n: 0 }), t('profiles.keysCount', { n: 1 })],
    ])
    expect(w.get('.help').text()).toContain(t('profiles.onlyDiffering'))
    w.unmount()

    list = [profile('預設', true)]
    const alone = await page()
    expect(rows(alone).length).toBeGreaterThan(10)
    expect(alone.get('.help').text()).toBe(t('profiles.shared'))
  })

  it('switches with the modules of unused services blocked, says what changed and undoes it', async () => {
    unused = ['obs']
    const switched = () => [{ ...list[0], active: false }, { ...list[1], active: true }]
    client.POST.mockImplementation(async (_path: string, { body }: { body: { name: string } }) =>
      body.name === '唱歌台'
        ? answer({ previous: '預設', held: ['songs'], unlinked: ['聊天時段'], profiles: switched() })
        : answer({ previous: '唱歌台', held: [], unlinked: [], profiles: list }),
    )
    const w = await page()
    await button(w, t('profiles.switch')).trigger('click')
    await flushPromises()

    const sent = client.POST.mock.calls[0][1].body
    expect(sent.blocked).toContainEqual({ id: 'scene', service: 'obs' })
    expect(sent.blocked.map((b: { id: string }) => b.id)).not.toContain('songs')
    const songs = t('features.songs.name')
    expect(w.get('.pf-done span').text()).toBe(
      t('profiles.switched', {
        name: '唱歌台',
        what: `${t('profiles.turnedOff', { name: songs })}；${t('profiles.alsoChanged', { what: t('profiles.keys') })}`,
      }) + t('profiles.held', { names: songs }) + t('profiles.unlinked', { names: '聊天時段' }),
    )

    await button(w, t('profiles.undo')).trigger('click')
    await flushPromises()
    expect(client.POST.mock.calls[1][1].body.name).toBe('預設')
    expect(w.find('.pf-done').exists()).toBe(false)
  })

  it('keeps 復原 on the profile left when the one in use is picked again', async () => {
    client.POST.mockImplementation(async (_path: string, { body }: { body: { name: string } }) => {
      const previous = list.find((p) => p.active)!.name
      list = list.map((p) => ({ ...p, active: p.name === body.name }))
      return answer({ previous, held: [], unlinked: [], profiles: list })
    })
    const w = await page()
    await switchProfile('唱歌台')
    await switchProfile('唱歌台')
    await flushPromises()
    await button(w, t('profiles.undo')).trigger('click')
    await flushPromises()
    expect(client.POST.mock.calls[2][1].body.name).toBe('預設')
  })

  it.each(['.', '..', ' .. '])('does not create a profile named "%s", which its URL cannot hold', async (name) => {
    const w = await page()
    await button(w, t('profiles.add')).trigger('click')
    await w.get('#pf-name').setValue(name)
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(w.get('#pf-error').text()).toBe(errorMessage('profiles.invalid_name'))
    expect(client.POST).not.toHaveBeenCalled()
  })

  it('does not switch when the saved services cannot be read', async () => {
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/profiles' ? answer(list) : { error: { code: 'settings.unreadable' }, response: new Response(null, { status: 500 }) },
    )
    const w = await page()
    await button(w, t('profiles.switch')).trigger('click')
    await flushPromises()
    expect(client.POST).not.toHaveBeenCalled()
  })

  it('switches only after the writes on their way are answered', async () => {
    client.POST.mockImplementation(async () => answer({ previous: '預設', held: [], unlinked: [], profiles: list }))
    let answered!: () => void
    beforeSwitch(new Promise<void>((resolve) => (answered = resolve)))
    const switching = switchProfile('唱歌台')
    await flushPromises()
    expect(client.POST).not.toHaveBeenCalled()
    answered()
    await switching
    expect(client.POST).toHaveBeenCalled()
  })

  it('drops a list asked for before a switch', async () => {
    client.POST.mockImplementation(async () => answer({ previous: '預設', held: [], unlinked: [], profiles: [{ ...list[0], active: false }, { ...list[1], active: true }] }))
    const before = list
    let late!: () => void
    client.GET.mockImplementationOnce(() => new Promise((resolve) => (late = () => resolve(answer(before)))))
    const reading = loadProfiles()
    await switchProfile('唱歌台')
    late()
    await reading
    expect(activeName()).toBe('唱歌台')
  })

  it('leaves a dialog opened again alone when the old save ends', async () => {
    let saved!: () => void
    client.POST.mockImplementation(() => new Promise((resolve) => (saved = () => resolve(answer(list)))))
    const w = await page()
    const input = w.get<HTMLInputElement>('#pf-name')
    const add = async (value: string) => {
      await button(w, t('profiles.add')).trigger('click')
      await input.setValue(value)
    }
    await add('遊戲台')
    await w.get('form').trigger('submit')
    const dialog = w.get('#pf-name').element.closest('dialog')!
    dialog.close()
    await add('聊天台')
    saved()
    await flushPromises()
    expect(dialog.open).toBe(true)
    expect(input.element.value).toBe('聊天台')
  })

  it('refuses an empty or taken name, and creates a copy', async () => {
    client.POST.mockImplementation(async () => answer([...list, profile('遊戲台', false)]))
    const w = await page()
    await button(w, t('profiles.add')).trigger('click')
    const input = w.get<HTMLInputElement>('#pf-name')
    const create = button(w, t('profiles.create'))
    expect(create.attributes('disabled')).toBeDefined()
    await input.setValue(' 預設 ')
    await input.trigger('input')
    expect(w.get('#pf-error').text()).toBe(t('profiles.sameName'))
    await input.setValue(' 遊戲台 ')
    // The unbuilt templates leave one answer outside dev mode: no choice is shown.
    expect(w.find('input[type="radio"]').exists()).toBe(false)
    await w.get('form').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/profiles', { body: { name: '遊戲台' } })
    expect(w.findAll('thead th b').map((b) => b.text())).toEqual(['預設', '唱歌台', '遊戲台'])
  })
})

describe('the profile button in the app bar and home', () => {
  it('lists the profiles, marks the one in use and switches from its menu', async () => {
    client.POST.mockImplementation(async () => answer({ previous: '預設', held: [], unlinked: [], profiles: [{ ...list[0], active: false }, { ...list[1], active: true }] }))
    vi.stubGlobal('WebSocket', class { close() {} })
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
    const router = testRouter([{ path: '/', component: { template: '<div />' } }])
    await router.push('/')
    const w = mount(
      defineComponent({ components: { AppBar, Toast }, setup: () => void useAppEvents(), template: '<AppBar /><Toast />' }),
      { attachTo: document.body, global: { plugins: [router, i18n, OpenVue, ToastService] } },
    )
    await flushPromises()
    const open = w.get('.profile')
    expect(open.text()).toBe(t('profiles.bar', { name: '預設' }))
    await open.trigger('click')
    await flushPromises()
    const items = [...document.querySelectorAll<HTMLElement>('#profile-menu [role="menuitem"]')]
    expect(items.map((i) => i.getAttribute('aria-label'))).toEqual(['預設', '唱歌台', t('profiles.manageAll')])
    items[1].querySelector<HTMLElement>('a')!.click()
    await flushPromises()
    expect(client.POST.mock.calls[0][1].body.name).toBe('唱歌台')
    expect(open.text()).toBe(t('profiles.bar', { name: '唱歌台' }))
    // Not on a page that shows the summary: a toast says it.
    expect(document.body.textContent).toContain(t('profiles.switched', { name: '唱歌台', what: '' }).split('：')[0])
  })

  it('reads the profiles once more when the first read fails', async () => {
    vi.stubGlobal('WebSocket', class { close() {} })
    vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} })
    let reads = 0
    const get = client.GET.getMockImplementation()!
    client.GET.mockImplementation(async (path: string) =>
      path === '/api/admin/profiles' && reads++ === 0
        ? { error: { code: 'settings.unreadable' }, response: new Response(null, { status: 500 }) }
        : get(path),
    )
    const router = testRouter([{ path: '/', component: { template: '<div />' } }])
    await router.push('/')
    mount(defineComponent({ components: { AppBar }, setup: () => void useAppEvents(), template: '<AppBar />' }), {
      attachTo: document.body,
      global: { plugins: [router, i18n, OpenVue, ToastService] },
    })
    await flushPromises()
    expect(reads).toBe(2)
  })
})
