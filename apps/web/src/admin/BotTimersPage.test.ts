// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import BotTimersPage from './BotTimersPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const timer = (id: string, nextAt: string | null, enabled = true) => ({
  id,
  name: '喝水提醒',
  message: '大家記得喝水 <b>💧</b>',
  every_minutes: 30,
  min_chat_lines: 5,
  enabled,
  next_at: nextAt,
})

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  toastAdd.mockReset()
})

async function open(list: unknown[]) {
  vi.spyOn(client, 'GET').mockImplementation((() => ok(list)) as never)
  const w = mount(BotTimersPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}

it('shows each timed message as text with when it is next due, or that it waits for the stream', async () => {
  const in12 = new Date(Date.now() + 12 * 60_000).toISOString()
  const w = await open([timer('t1', in12), timer('t2', null), timer('t3', null, false)])
  expect(w.get('[data-timer="t1"] .message').text()).toBe('大家記得喝水 <b>💧</b>')
  expect(w.find('[data-timer="t1"] .message b').exists()).toBe(false)
  expect(w.get('[data-timer="t1"]').text()).toContain(t('bot.minutes', { n: 30 }))
  expect(w.get('[data-timer="t1"]').text()).toContain(t('bot.timers.lines', { n: 5 }))
  expect(w.get('[data-timer="t1"] [data-next]').text()).toBe(t('bot.timers.inMinutes', { n: 12 }))
  expect(w.get('[data-timer="t2"] [data-next]').text()).toBe(t('bot.timers.offline'))
  expect(w.get('[data-timer="t3"] [data-next]').text()).toBe('—')
})

it('adds a timed message, and says why the Host refused one', async () => {
  const post = vi.fn((): Promise<unknown> => Promise.resolve({ error: { code: 'bot.invalid_timer' }, response: new Response(null, { status: 400 }) }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open([])
  expect(w.text()).toContain(t('bot.timers.empty'))
  await w.findAll('button').find((b) => b.text() === t('bot.timers.add'))!.trigger('click')
  await w.get('#timer-name').setValue('Discord 宣傳')
  await w.get('#timer-message').setValue('輸入 !discord 看連結')
  await w.get('#timer-form').trigger('submit')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/bot/timers', {
    body: { name: 'Discord 宣傳', message: '輸入 !discord 看連結', every_minutes: 15, min_chat_lines: 10, enabled: true },
  })
  expect(w.get('.timer-dialog [role="alert"]').text()).toBe(errorMessage('bot.invalid_timer'))
})

it('focuses the row of a timed message just added', async () => {
  const rows = [timer('t1', null)]
  const post = vi.fn(() => {
    rows.push(timer('t2', null))
    return ok(timer('t2', null))
  })
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(rows)
  vi.spyOn(client, 'GET').mockImplementation((() => ok([...rows])) as never)
  await w.findAll('button').find((b) => b.text() === t('bot.timers.add'))!.trigger('click')
  await w.get('#timer-name').setValue('新的')
  await w.get('#timer-message').setValue('內容')
  await w.get('#timer-form').trigger('submit')
  await flushPromises()
  expect(document.activeElement).toBe(w.get('[data-timer="t2"] td:last-child button').element)
})

it('turns a timed message off from its switch', async () => {
  const put = vi.fn(() => ok(timer('t1', null, false)))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open([timer('t1', null)])
  await w.get(`[aria-label="${t('bot.timers.enableLabel', { name: '喝水提醒' })}"]`).trigger('change')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/bot/timers/{id}', {
    params: { path: { id: 't1' } },
    body: { name: '喝水提醒', message: '大家記得喝水 <b>💧</b>', every_minutes: 30, min_chat_lines: 5, enabled: false },
  })
})

it('puts a timed message switch back to what is saved when the save fails', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => Promise.resolve({ error: { code: 'bot.invalid_timer' }, response: new Response(null, { status: 422 }) })) as never)
  const w = await open([timer('t1', null)])
  const input = w.get<HTMLInputElement>(`[aria-label="${t('bot.timers.enableLabel', { name: '喝水提醒' })}"]`)
  await input.setValue(false)
  await flushPromises()
  expect(input.element.checked).toBe(true)
  expect(input.attributes('aria-checked')).toBe('true')
})

it('saves a timer whose values are not among the choices unchanged', async () => {
  const put = vi.fn(() => ok({}))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const saved = { id: 't9', name: '舊的', message: 'hi', every_minutes: 45, min_chat_lines: 0, enabled: true, next_at: null }
  const w = await open([saved])
  await w.get(`button[aria-label="${t('bot.timers.editLabel', { name: '舊的' })}"]`).trigger('click')
  const options = w.findAllComponents(Select).map((s) => (s.props('options') as { value: number }[]).map((o) => o.value))
  expect(options).toEqual([[5, 10, 15, 30, 45, 60], [0, 3, 5, 10, 20]])
  // Each list is named by its field, not by the value it shows.
  expect(w.findAll('[role="combobox"]').map((c) => c.attributes('aria-label'))).toEqual([t('bot.timers.every'), t('bot.timers.minLines')])
  await w.get('#timer-form').trigger('submit')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/bot/timers/{id}', {
    params: { path: { id: 't9' } },
    body: { name: '舊的', message: 'hi', every_minutes: 45, min_chat_lines: 0, enabled: true },
  })
})

it('closes the dialog of a timed message that was saved though the list cannot be read again, and says so', async () => {
  vi.spyOn(client, 'POST').mockImplementation((() => ok(timer('t2', null))) as never)
  const w = await open([])
  await w.findAll('button').find((b) => b.text() === t('bot.timers.add'))!.trigger('click')
  await w.get('#timer-name').setValue('喝水')
  await w.get('#timer-message').setValue('喝水')
  vi.mocked(client.GET).mockImplementation((() => Promise.resolve({ error: { code: 'settings.save_failed' }, response: new Response(null, { status: 500 }) })) as never)
  await w.get('.timer-dialog form').trigger('submit')
  await flushPromises()
  expect(w.get('.timer-dialog').attributes('open')).toBeUndefined()
  expect(w.text()).toContain(t('errors.settings.save_failed'))
})
