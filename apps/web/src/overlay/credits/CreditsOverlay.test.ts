// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import CreditsOverlay from './CreditsOverlay.vue'

const t = i18n.global.t

let socket: { url: string; onmessage?: (e: { data: string }) => void }
beforeEach(() => {
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor(public url: string) {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    },
  )
})
enableAutoUnmount(afterEach)
afterEach(() => vi.unstubAllGlobals())

const credits = {
  startedAt: '2026-11-21T10:00:00.000Z',
  endedAt: null,
  total: 2,
  raids: [{ name: 'nightowl_tw', value: 12 }],
  subs: [{ name: '<img src=x onerror=alert(1)>', value: null }],
  bits: [],
  follows: [],
  redemptions: [],
  songs: [],
  chatters: [],
}
const send = (msg: object) => socket.onmessage!({ data: JSON.stringify(msg) })
const play = (seq: number, mode: string, background: string | null = null) =>
  send({ id: `p${seq}`, type: 'credits.play', version: 1, seq, occurredAt: '', source: 'system', payload: { mode, credits, background } })

it('rolls the list once per play, names as text, and only kinds with someone in them', async () => {
  const wrapper = mount(CreditsOverlay, { global: { plugins: [i18n] } })
  expect(socket.url).toContain('/ws/overlay?kind=credits')
  send({ type: 'snapshot', version: 1, seq: 1, payload: {} })
  await flushPromises()
  expect(wrapper.find('[data-credits]').exists()).toBe(false)

  play(2, 'rolling')
  await flushPromises()
  expect(wrapper.get('[data-credits]').classes()).toContain('rolling')
  expect(wrapper.find('.title').exists()).toBe(false)
  expect(wrapper.findAll('h2').map((h) => h.text())).toEqual([t('overlay.credits.kinds.raids'), t('overlay.credits.kinds.subs')])
  expect(wrapper.findAll('.name').map((n) => n.text())).toEqual([`nightowl_tw${t('overlay.credits.values.raids', { n: '12' })}`, '<img src=x onerror=alert(1)>'])
  expect(wrapper.find('.name img').exists()).toBe(false)

  await wrapper.get('.roll').trigger('animationend')
  expect(wrapper.find('[data-credits]').exists()).toBe(false)

  play(3, 'end')
  await flushPromises()
  expect(wrapper.get('[data-credits]').classes()).toContain('end')
  expect(wrapper.get('.title').text()).toBe(t('overlay.credits.title'))
  send({ id: 's', type: 'presentation.stopped', version: 1, seq: 4, occurredAt: '', source: 'system', payload: {} })
  await flushPromises()
  expect(wrapper.find('[data-credits]').exists(), 'the emergency stop clears it').toBe(false)

  play(3, 'end')
  await flushPromises()
  expect(wrapper.find('[data-credits]').exists(), 'an old event is not replayed').toBe(false)
})

it('shows the background the Host picked, or a plain color without one', async () => {
  const wrapper = mount(CreditsOverlay, { global: { plugins: [i18n] } })
  play(1, 'end')
  await flushPromises()
  expect(wrapper.find('.bg').exists()).toBe(false)
  play(2, 'rolling', '/media/credits/0190a1b2-0000-7000-8000-000000000001.png')
  await flushPromises()
  expect(wrapper.get('.bg').attributes('src')).toBe('/media/credits/0190a1b2-0000-7000-8000-000000000001.png')
})

it('stops playing when it reconnects after missing events, since a stop may have been one of them', async () => {
  const wrapper = mount(CreditsOverlay, { global: { plugins: [i18n] } })
  send({ type: 'snapshot', version: 1, seq: 1, payload: {} })
  play(2, 'end')
  await flushPromises()
  send({ type: 'snapshot', version: 1, seq: 2, payload: {} })
  await flushPromises()
  expect(wrapper.find('[data-credits]').exists(), 'nothing missed: keeps rolling').toBe(true)
  send({ type: 'snapshot', version: 1, seq: 5, payload: {} })
  await flushPromises()
  expect(wrapper.find('[data-credits]').exists()).toBe(false)
})
