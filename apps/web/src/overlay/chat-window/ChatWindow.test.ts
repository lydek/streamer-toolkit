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
const SHOW = { time: false, badges: true, firstChat: true, redemptions: true, support: false }
const look = (seq: number, opacity: number, zoom: number, show: Partial<typeof SHOW> = {}) => ({
  id: `l${seq}`,
  type: 'chat_window.changed',
  version: 1,
  seq,
  occurredAt: '',
  source: 'system',
  payload: { opacity, zoom, style: 'default', show: { ...SHOW, ...show } },
})
const item = (seq: number, at: string, payload: object) => ({
  id: `i${seq}`,
  type: 'chat_window.item',
  version: 1,
  seq,
  occurredAt: at,
  source: 'twitch',
  payload,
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
  // After a reconnect it is tried again.
  socket.send({ type: 'snapshot', version: 1, seq: 5, payload: { 'chat.message': [chat(5, 'Kappa', { fragments: [{ type: 'emote', text: 'Kappa', emoteId: '25' }] })] } })
  await flushPromises()
  expect(w.get('li img').attributes('alt')).toBe('Kappa')
})

it('tries broken images again after 500 of them, so the list of them never grows all stream', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  const emotes = (seq: number, from: number, n: number) =>
    chat(seq, '', { fragments: Array.from({ length: n }, (_, i) => ({ type: 'emote', text: `E${from + i}`, emoteId: `${from + i}` })) })
  socket.send({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [emotes(1, 0, 501)] } })
  await flushPromises()
  const images = () => w.findAll('li')[0]!.findAll('img')
  const all = images()
  for (const image of all.slice(0, 500)) image.element.dispatchEvent(new Event('error'))
  socket.send(chat(2, 'hi'))
  await flushPromises()
  expect(images()).toHaveLength(1)
  await images()[0]!.trigger('error')
  socket.send(chat(3, 'hi'))
  await flushPromises()
  expect(images()).toHaveLength(501)
})

it('marks simulated messages and events', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.onopen?.()
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi'), { ...chat(2, 'test'), source: 'simulation' }] } })
  await flushPromises()
  expect(w.findAll('li').map((li) => li.find('.tag').exists())).toEqual([false, true])
  expect(w.get('.tag').text()).toBe(i18n.global.t('overlay.chatWindow.simulated'))
})

it('shows Twitch badges before the name, unless switched off', async () => {
  const url = 'https://static-cdn.jtvnw.net/badges/v1/mod/2'
  vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify([{ setId: 'moderator', id: '1', title: 'Moderator', url }]))))
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi', { twitchBadges: [{ setId: 'moderator', id: '1' }] })], 'chat_window.changed': [look(2, 70, 100)] } })
  await flushPromises()
  expect(w.get('li img').attributes()).toMatchObject({ src: url, alt: 'Moderator' })
  await w.get('li img').trigger('error')
  expect(w.get('li').text()).toBe('Moderator小魚 hi')
  socket.send(look(3, 70, 100, { badges: false }))
  await flushPromises()
  expect(w.get('li').text()).toBe('小魚 hi')
})

it('tags custom groups beside the badges, as text, under the same switch', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  const customRoles = [{ id: 'g1', name: '<b>常客</b>', color: '#ff8800' }]
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi', { customRoles })], 'chat_window.changed': [look(2, 70, 100)] } })
  await flushPromises()
  const tag = w.get<HTMLElement>('li .chat-role')
  expect(tag.text()).toBe('<b>常客</b>')
  expect(tag.element.style.borderColor).toBe('rgb(255, 136, 0)')
  socket.send(look(3, 70, 100, { badges: false }))
  await flushPromises()
  expect(w.find('li .chat-role').exists()).toBe(false)
})

it('tags at most three custom groups, then how many more', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const customRoles = Array.from({ length: 5 }, (_, i) => ({ id: `g${i}`, name: `組${i + 1}`, color: '#ff8800' }))
  FakeSocket.last.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi', { customRoles })], 'chat_window.changed': [look(2, 70, 100)] } })
  await flushPromises()
  expect(w.findAll('li .chat-role').map((c) => c.text())).toEqual(['組1', '組2', '組3', '+2'])
})

it('draws the style the look names, without a restart', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi')], 'chat_window.changed': [look(2, 0, 100)] } })
  await flushPromises()
  expect(w.get('.win').classes()).toContain('style-default')
  const next = look(3, 0, 100)
  socket.send({ ...next, payload: { ...next.payload, style: 'bubble' } })
  await flushPromises()
  expect(w.get('.win').classes()).toContain('style-bubble')
  expect(w.get<HTMLElement>('li').element.style.getPropertyValue('--user-color')).toBe('#7DD3FC')
  expect(w.get('li .text').text()).toBe('hi')
})

it('moves the window from anything but text', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [chat(1, 'hi')], 'chat_window.changed': [look(2, 70, 100, { time: true })] } })
  await flushPromises()
  // Tauri drags only when the element hit has the mark itself.
  const drags = (selector: string) => w.get(selector).attributes('data-tauri-drag-region') !== undefined
  for (const area of ['.win', '.lines', 'li', '.status']) expect(drags(area), area).toBe(true)
  for (const text of ['li time', 'li b', 'li .text', '.status span']) expect(drags(text), text).toBe(false)
})

it('shows the local time of a message, also just after midnight', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  // 00:05 in Asia/Taipei, the time zone vite.config.ts pins for tests.
  const message = { ...chat(1, 'hi'), occurredAt: '2026-12-01T16:05:00Z' }
  socket.send({ type: 'snapshot', version: 1, seq: 2, payload: { 'chat.message': [message], 'chat_window.changed': [look(2, 70, 100, { time: true })] } })
  await flushPromises()
  expect(w.get('li time').text()).toBe('00:05')
})

it('has no drag bar or close button outside the desktop window', () => {
  expect(mount(ChatWindow, { global: { plugins: [i18n] } }).find('.bar').exists()).toBe(false)
  ;(window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__ = {}
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  expect(w.get('.bar').attributes()).toHaveProperty('data-tauri-drag-region')
  expect(w.get('.close').attributes('aria-label')).toBe(i18n.global.t('overlay.chatWindow.close'))
})

it('shows redemptions and subs, cheers and raids among the chat by time, and the first chat tag, as chosen', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  const at = (min: number) => `2026-12-01T10:0${min}:00Z`
  socket.send({
    type: 'snapshot',
    version: 1,
    seq: 5,
    payload: {
      'chat.message': [{ ...chat(1, '早安', { firstChat: true }), occurredAt: at(1) }, { ...chat(4, '好耶'), occurredAt: at(4) }],
      'chat_window.changed': [look(2, 70, 100)],
      'chat_window.item': [
        item(3, at(2), { kind: 'redemption', userName: '<b>橘子</b>', rewardTitle: '喝水提醒' }),
        item(5, at(3), { kind: 'raid', userName: '貓', viewers: 12 }),
      ],
    },
  })
  await flushPromises()
  const texts = () => w.findAll('li').map((l) => l.text())
  expect(texts()).toEqual([
    `小魚${i18n.global.t('overlay.chatWindow.firstChat')} 早安`,
    '<b>橘子</b> 兌換了「喝水提醒」',
    '小魚 好耶',
  ])
  expect(w.find('li b b').exists()).toBe(false)
  // Subs, cheers and raids show once chosen; a later 第一次聊天 mark tags the message it names.
  socket.send(look(6, 70, 100, { support: true, time: true }))
  socket.send({ id: 'f', type: 'chat.first', version: 1, seq: 7, occurredAt: '', source: 'twitch', payload: { messageId: 'm4' } })
  socket.send(item(8, at(5), { kind: 'cheer', userName: null, bits: 100 }))
  await flushPromises()
  expect(w.findAll('li')).toHaveLength(5)
  expect(texts()[2]).toContain(i18n.global.t('alerts.text.raid', { name: '貓', viewers: 12 }))
  expect(texts()[3]).toContain(i18n.global.t('overlay.chatWindow.firstChat'))
  expect(texts()[4]).toContain(i18n.global.t('alerts.text.cheer', { name: i18n.global.t('alerts.anonymous'), bits: 100 }))
  expect(w.findAll('li time')).toHaveLength(5)
  expect(w.get('li time').text()).toMatch(/^\d\d:\d\d$/)
  // Turned off: the tag and the redemptions go.
  socket.send(look(9, 70, 100, { firstChat: false, redemptions: false }))
  await flushPromises()
  expect(w.find('.tag').exists()).toBe(false)
  expect(texts().some((t) => t.includes('喝水提醒'))).toBe(false)
})

it('takes its own events once, in seq order, as chat events are', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.send({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [] } })
  const redemption = item(2, '2026-12-01T10:00:00Z', { kind: 'redemption', userName: '貓', rewardTitle: '喝水' })
  socket.send(redemption)
  socket.send(redemption)
  await flushPromises()
  expect(w.findAll('li')).toHaveLength(1)
})

it('shows the connection state below the chat, where lines that do not fit cannot push it out', async () => {
  const w = mount(ChatWindow, { global: { plugins: [i18n] } })
  const socket = FakeSocket.last
  socket.send({ type: 'snapshot', version: 1, seq: 1, payload: { 'chat.message': [chat(1, 'hi')] } })
  await flushPromises()
  expect(w.get('.win').element.lastElementChild?.classList.contains('status')).toBe(true)
})
