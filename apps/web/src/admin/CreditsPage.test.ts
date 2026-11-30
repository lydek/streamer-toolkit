// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import CreditsPage from './CreditsPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toasts = vi.hoisted(() => [] as { summary: string }[])
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: (m: { summary: string }) => toasts.push(m) }) }))

const CREDITS: Schemas['Credits'] = {
  startedAt: '2026-11-21T10:00:00.000Z',
  endedAt: '2026-11-21T12:00:00.000Z',
  total: 4,
  raids: [{ name: 'nightowl_tw', value: 12 }],
  subs: [
    { name: '阿凱', value: null },
    { name: '<b>莓莓</b>', value: null },
  ],
  bits: [{ name: '阿凱', value: 1100 }],
  follows: [],
  redemptions: [],
  songs: [{ name: '小魚', value: null }],
  chatters: [{ name: '小魚', value: 212 }],
}

function respond(data: Schemas['Credits'] | null) {
  vi.spyOn(client, 'GET').mockResolvedValue({ data, response: new Response(null, { status: 200 }) } as never)
}

const mountPage = async () => {
  const w = mount(CreditsPage, { global: { plugins: [testRouter(), i18n, PrimeVue] } })
  await flushPromises()
  return w
}
const section = (w: Awaited<ReturnType<typeof mountPage>>, kind: string) => w.get(`[aria-labelledby="credits-${kind}"]`)

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.stubGlobal('WebSocket', class { close() {} })
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('lists each kind with its count, names as plain text', async () => {
  respond(CREDITS)
  const w = await mountPage()
  expect(w.get('.status').text()).toBe(t('credits.totalLast', { n: 4 }))
  expect(section(w, 'raids').get('.names').text()).toBe('nightowl_tw（12 人）')
  expect(section(w, 'subs').get('.count').text()).toBe('2')
  expect(section(w, 'subs').get('.names').text()).toBe('阿凱、<b>莓莓</b>')
  expect(section(w, 'subs').find('b').exists()).toBe(false)
  expect(section(w, 'bits').get('.names').text()).toBe('阿凱（1,100）')
  expect(section(w, 'chatters').get('.names').text()).toBe('小魚（212 則）')
  expect(section(w, 'follows').get('.empty-cell').text()).toBe(t('credits.none'))
})

it('says live streams are this one, and shows an empty state before the first stream', async () => {
  respond({ ...CREDITS, endedAt: null })
  const live = await mountPage()
  expect(live.get('.status').text()).toBe(t('credits.total', { n: 4 }))
  live.unmount()

  respond(null)
  const none = await mountPage()
  expect(none.get('.status').text()).toBe(t('credits.noStream'))
  expect(none.findAll('.empty-cell')).toHaveLength(7)
})

it('plays either list on the overlay, and not before the first stream', async () => {
  respond(CREDITS)
  const post = vi.spyOn(client, 'POST').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
  const w = await mountPage()
  expect(w.find('.obs-status').exists()).toBe(true)
  const button = (label: string) => w.findAll('button').find((b) => b.text() === label)!
  await button(t('credits.playEnd')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/credits/play', { body: { mode: 'end' } })
  expect(toasts.at(-1)?.summary).toBe(t('credits.playingEnd'))
  await button(t('credits.playThanks')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/credits/play', { body: { mode: 'rolling' } })
  w.unmount()

  respond(null)
  const none = await mountPage()
  expect(none.findAll('button').find((b) => b.text() === t('credits.playEnd'))!.attributes('disabled')).toBeDefined()
})
