// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import ChatWindow from './ChatWindow.vue'

class FakeSocket {
  static last: FakeSocket
  onopen?: () => void
  onmessage?: (e: { data: string }) => void
  onclose?: () => void
  constructor(public url: string) {
    FakeSocket.last = this
  }
  close() {}
  send(msg: object) {
    this.onmessage?.({ data: JSON.stringify(msg) })
  }
}

const chat = (seq: number, text: string, extra: object = {}) => ({
  id: `m${seq}`,
  type: 'chat.message',
  version: 1,
  seq,
  occurredAt: '2026-12-01T10:00:00Z',
  source: 'twitch',
  payload: { userId: '7', userLogin: 'fish', userName: '小魚', color: '#7DD3FC', text, badges: [], ...extra },
})
const look = (seq: number, opacity: number, zoom: number) => ({
  id: `l${seq}`,
  type: 'chat_window.changed',
  version: 1,
  seq,
  occurredAt: '',
  source: 'system',
  payload: { opacity, zoom },
})

beforeEach(() => vi.stubGlobal('WebSocket', FakeSocket))
afterEach(() => {
  vi.unstubAllGlobals()
  delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
})

it('reads the chat window kind, follows the saved look and shows chat as text only', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  expect(socket.url).toMatch(/\/ws\/overlay\?kind=chatwindow$/)
  socket.onopen?.()
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, '<img src=x onerror=alert(1)>')], 'chat_window.changed': [look(2, 40, 150)] } })
  await flushPromises()
  const win = w.get<HTMLElement>('.win')
  expect(win.element.style.getPropertyValue('--bg-alpha')).toBe('0.4')
  expect(win.element.style.zoom).toBe('1.5')
  expect(w.get('li').text()).toBe('小魚 <img src=x onerror=alert(1)>')
  expect(w.find('li img').exists()).toBe(false)
  socket.send(look(3, 100, 100))
  socket.send(chat(4, 'hi', { fragments: [{ type: 'text', text: 'hi ' }, { type: 'emote', text: 'Kappa', emoteId: '25' }] }))
  await flushPromises()
  expect(win.element.style.getPropertyValue('--bg-alpha')).toBe('1')
  expect(w.findAll('li')).toHaveLength(2)
  expect(w.findAll('li')[1].get('img').attributes('alt')).toBe('Kappa')
  // A broken emote image shows its name.
  await w.findAll('li')[1].get('img').trigger('error')
  expect(w.findAll('li')[1].text()).toBe('小魚 hi Kappa')
})

it('has no drag bar or close button outside the desktop window', () => {
  expect(mount(ChatWindow, { global: { plugins: [i18n] } }).find('.bar').exists()).toBe(false)
  ;(window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  expect(w.get('.bar').attributes()).toHaveProperty('data-tauri-drag-region')
  expect(w.get('.close').attributes('aria-label')).toBe(i18n.global.t('overlay.chatWindow.close'))
})
