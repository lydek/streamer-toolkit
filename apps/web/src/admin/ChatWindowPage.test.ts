// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import ChatWindowPage from './ChatWindowPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const SHOWN = { time: true, firstChat: true, redemptions: true, support: false }
const refused = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 400 }) })

beforeEach(() => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/chat-window' ? { opacity: 40, zoom: 120, show: { ...SHOWN } } : [])) as never)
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
  const w = mount({ template: '<RouterView />' }, { global: { plugins: [router, i18n, PrimeVue] } })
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
  expect(put).toHaveBeenCalledWith('/api/admin/chat-window', { body: { opacity: 55, zoom: 120, show: SHOWN } })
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
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', { body: { opacity: 40, zoom: 120, show: { ...SHOWN, support: true } } })
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.sub')))).toBe(true)
  await w.get('#cw-time').setValue(false)
  await w.get('#cw-firstChat').setValue(false)
  await w.get('#cw-redemptions').setValue(false)
  expect(put).toHaveBeenLastCalledWith('/api/admin/chat-window', {
    body: { opacity: 40, zoom: 120, show: { time: false, firstChat: false, redemptions: false, support: true } },
  })
  expect(w.find('.win time').exists()).toBe(false)
  expect(w.find('.win .tag').exists()).toBe(false)
  expect(lines().some((l) => l.text().includes(t('chatWindow.sample.redemption')))).toBe(false)
  expect(w.get<HTMLElement>('.win').element.style.zoom).toBe('1.2')
})

it('keeps click-through and rebinding the hotkey disabled', async () => {
  const w = await open()
  expect(w.get('[role="switch"]').attributes('disabled')).toBeDefined()
  expect(button(w, t('chatWindow.rebind')).attributes('disabled')).toBeDefined()
})
