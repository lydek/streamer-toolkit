// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import ChatWindowPage from './ChatWindowPage.vue'
import { switchProfile } from './profiles'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const SHOWN = { time: true, badges: true, firstChat: true, redemptions: true, support: false }
const HOTKEYS = { enabled: true, bindings: [], unlock: { combo: 'Ctrl+Shift+KeyL', taken: false } }
const refused = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 400 }) })

beforeEach(() => {
  // OpenVue's Select reads matchMedia, which jsdom lacks.
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/chat-window'
        ? { opacity: 40, zoom: 120, show: { ...SHOWN }, clickThrough: false }
        : path === '/api/admin/templates/chat'
          ? { selected: 'default', error: null }
          : path === '/api/admin/hotkeys'
            ? HOTKEYS
            : [],
    )) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.mocked(invoke).mockReset()
  toastAdd.mockReset()
})

async function open() {
  const router = testRouter([{ path: '/chat-window', component: ChatWindowPage }])
  await router.push('/chat-window')
  const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, OpenVue] } })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

it('shows the saved look and saves a change when the slider is let go', async () => {
  const put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const opacity = w.get<HTMLInputElement>('#cw-opacity')
  expect(opacity.element.value).toBe('40')
  expect(w.get('#cw-zoom').element).toHaveProperty('value', '120')
  // Dragging only moves the number; letting go saves.
  opacity.element.value = '55'
  await opacity.trigger('input')
  expect(put).not.toHaveBeenCalled()
  await opacity.trigger('change')
  expect(put).toHaveBeenCalledWith('/api/admin/chat-window', { body: { opacity: 55, zoom: 120, show: SHOWN, clickThrough: false } })
  expect(w.get('output[for="cw-opacity"]').text()).toBe('55%')
})

it('reports a refused save', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => refused('chat_window.invalid')) as never)
  const w = await open()
  await w.get('#cw-zoom').trigger('change')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: errorMessage('chat_window.invalid') }))
})

it('opens the window through the desktop app, and reports when it cannot', async () => {
  const w = await open()
  await button(w, t('chatWindow.open')).trigger('click')
  expect(invoke).toHaveBeenCalledWith('open_chat_window')
  vi.mocked(invoke).mockRejectedValueOnce('chat_window.open_failed')
  await button(w, t('chatWindow.open')).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: errorMessage('chat_window.open_failed') }))
})

it('saves what the window shows, and the preview follows', async () => {
  const put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const lines = () => w.findAll('.win li')
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.redemption')))).toBe(true)
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.sub')))).toBe(false)
  expect(w.findAll('.win time').length).toBe(lines().length)
  expect(w.find('.win .tag').exists()).toBe(true)
  await w.get('#cw-support').setValue(true)
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', {
    body: { opacity: 40, zoom: 120, show: { ...SHOWN, support: true }, clickThrough: false },
  })
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.sub')))).toBe(true)
  await w.get('#cw-time').setValue(false)
  await w.get('#cw-firstChat').setValue(false)
  await w.get('#cw-redemptions').setValue(false)
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', {
    body: { opacity: 40, zoom: 120, show: { time: false, badges: true, firstChat: false, redemptions: false, support: true }, clickThrough: false },
  })
  expect(w.find('.win time').exists()).toBe(false)
  expect(w.find('.win .tag').exists()).toBe(false)
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.redemption')))).toBe(false)
  expect(w.get<HTMLElement>('.win').element.style.zoom).toBe('1.2')
})

it('saves hiding the badges, and the preview drops them', async () => {
  const put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  expect(w.find('.win .bdg').exists()).toBe(true)
  expect(w.get('.win .role').text()).toBe(t('chatWindow.sample.role'))
  // The window draws no avatars, and words only for a redemption: neither does the preview.
  expect(w.find('.win .av').exists()).toBe(false)
  expect(w.find('.win .item i').exists()).toBe(false)
  await w.get('#cw-badges').setValue(false)
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', { body: { opacity: 40, zoom: 120, show: { ...SHOWN, badges: false }, clickThrough: false } })
  expect(w.find('.win .bdg').exists()).toBe(false)
  expect(w.find('.win .role').exists()).toBe(false)
})

it('saves click-through, and says when another program holds the unlock hotkey', async () => {
  const put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.mocked(invoke).mockResolvedValue(false)
  const w = await open()
  expect(invoke).toHaveBeenCalledWith('chat_window_hotkey_taken')
  const taken = t('chatWindow.hotkeyTaken', { keys: 'Ctrl+Shift+L' })
  expect(w.text()).not.toContain(taken)
  // The desktop app registers the hotkey as click-through is applied, before the save answers.
  vi.mocked(invoke).mockResolvedValue(true)
  await w.get('input[role="switch"]').setValue(true)
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', { body: { opacity: 40, zoom: 120, show: SHOWN, clickThrough: true } })
  expect(w.get('[role="status"]').text()).toBe(taken)
})

it('reads the unlock keys again from 變更 when both reads after a profile switch failed', async () => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  vi.mocked(invoke).mockResolvedValue(false)
  vi.spyOn(client, 'POST').mockImplementation((() => ok({ previous: 'A', held: [], unlinked: [], profiles: [] })) as never)
  const w = await open()
  // The page has read its look already: the switch and the clicks read only lists from here.
  let failures = 2
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path !== '/api/admin/hotkeys' ? ok([]) : failures-- > 0 ? refused('settings.save_failed') : ok(HOTKEYS)) as never)
  await switchProfile('B')
  await flushPromises()
  expect(w.findAll('.keys kbd')).toHaveLength(0)
  await button(w, t('chatWindow.rebind')).trigger('click')
  await flushPromises()
  expect(w.findAll('.keys kbd').map((k) => k.text())).toEqual(['Ctrl', 'Shift', 'L'])
  expect(w.find('#hk-capture').exists()).toBe(true)
  // Closed while invoke still answers: the capture it started ends with it.
  w.findAll('dialog').forEach((d) => (d.element as HTMLDialogElement).close())
})

it('changes the unlock keys in place', async () => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  const put = vi.fn(() => ok({ enabled: true, bindings: [], unlock: { combo: 'Ctrl+Alt+KeyU', taken: false } }))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.mocked(invoke).mockResolvedValue(false)
  const w = await open()
  const keys = () => w.findAll('.keys kbd').map((k) => k.text())
  expect(keys()).toEqual(['Ctrl', 'Shift', 'L'])
  await button(w, t('chatWindow.rebind')).trigger('click')
  await w.get('#hk-capture').trigger('keydown', { code: 'KeyU', key: 'u', ctrlKey: true, altKey: true })
  await button(w, t('hotkeys.save')).trigger('click')
  await flushPromises()
  // The unlock keys alone: the list read when the page opened may be another profile's by now.
  expect(put).toHaveBeenCalledWith('/api/admin/hotkeys', { body: { unlock: 'Ctrl+Alt+KeyU' } })
  expect(keys()).toEqual(['Ctrl', 'Alt', 'U'])
})

it('saves one change after another, so the last one is kept', async () => {
  const answers: (() => void)[] = []
  const put = vi.fn(() => new Promise((resolve) => answers.push(() => resolve({ data: undefined, response: new Response(null, { status: 204 }) }))))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  const opacity = w.get<HTMLInputElement>('#cw-opacity')
  for (const v of ['71', '72']) {
    opacity.element.value = v
    await opacity.trigger('input')
    await opacity.trigger('change')
  }
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  answers[0]()
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(2)
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', { body: expect.objectContaining({ opacity: 72 }) })
})

it('goes back to the saved look when a save fails', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => refused('settings.save_failed')) as never)
  const w = await open()
  await w.get('input[role="switch"]').setValue(true)
  await flushPromises()
  expect(w.get<HTMLInputElement>('input[role="switch"]').element.checked).toBe(false)
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: errorMessage('settings.save_failed') }))
})

it('saves the picked style, and previews the chat overlay template while it follows OBS', async () => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/chat-window' ? { opacity: 40, zoom: 120, style: 'obs', show: { ...SHOWN }, clickThrough: false } : path === '/api/admin/hotkeys' ? HOTKEYS : { selected: 'bubble', error: null })) as never)
  const put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open()
  expect(w.get('.win').classes()).toContain('style-bubble')
  w.getComponent(Select).vm.$emit('update:modelValue', 'compact')
  await flushPromises()
  expect(w.get('.win').classes()).toContain('style-compact')
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', { body: { opacity: 40, zoom: 120, style: 'compact', show: SHOWN, clickThrough: false } })
})

it('previews the default look while it follows a custom OBS template', async () => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/chat-window' ? { opacity: 40, zoom: 120, style: 'obs', show: { ...SHOWN }, clickThrough: false } : path === '/api/admin/hotkeys' ? HOTKEYS : { selected: 'custom', error: null })) as never)
  const w = await open()
  expect(w.get('.win').classes()).toContain('style-default')
})

it('keeps 開啟視窗 in the settings card', async () => {
  const w = await open()
  expect(w.get('section[aria-labelledby="cw-title"]').findAll('button').map((b) => b.text())).toContain(t('chatWindow.open'))
  expect(w.get('section[aria-labelledby="cw-preview"]').text()).toContain(t('chatWindow.preview'))
})
