// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../../i18n'
import SongsOverlay from './SongsOverlay.vue'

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

type Shown = { title: string; artist: string; viewer: string | null }
const song = (title: string, viewer: string | null = null, artist = ''): Shown => ({ title, artist, viewer })
const queue = (seq: number, singing: Shown | null, next: Shown[]) => ({
  id: `q${seq}`,
  type: 'songs.queue',
  version: 1,
  seq,
  occurredAt: '',
  source: 'system',
  payload: { singing, next },
})
const send = async (msg: unknown) => {
  socket.onmessage!({ data: JSON.stringify(msg) })
  await flushPromises()
}

it('shows the song being sung and the next ones from the snapshot, as text, and follows changes', async () => {
  const w = mount(SongsOverlay, { global: { plugins: [i18n] } })
  expect(socket.url).toContain('/ws/overlay?kind=songs')
  await send({
    type: 'snapshot',
    version: 1,
    seq: 3,
    payload: { 'songs.queue': [queue(3, song('<b>晴天</b>', '<i>小魚</i>', '周杰倫'), [song('Lemon'), song('小幸運', '橘子')])] },
  })
  expect(w.get('h1').text()).toBe(t('overlay.songs.singing'))
  expect(w.get('.singing .title').text()).toBe('<b>晴天</b>')
  expect(w.get('.singing .artist').text()).toBe('周杰倫')
  expect(w.get('.singing .viewer').text()).toBe('<i>小魚</i>')
  expect(w.find('.singing b, .singing i').exists()).toBe(false)
  expect(w.get('h2').text()).toBe(t('overlay.songs.next'))
  expect(w.findAll('.next .title').map((s) => s.text())).toEqual(['Lemon', '小幸運'])
  expect(w.get('.next li:last-child .viewer').text()).toBe('橘子')
  expect(w.find('.next .artist').exists()).toBe(false)

  // An older event is ignored; a newer one replaces what shows.
  await send(queue(2, null, []))
  expect(w.find('[data-songs]').exists()).toBe(true)
  await send(queue(4, null, [song('Lemon')]))
  expect(w.find('h1').exists()).toBe(false)
  expect(w.findAll('.next li')).toHaveLength(1)
})

it('is empty with nothing queued, and before the Host has said anything', async () => {
  const w = mount(SongsOverlay, { global: { plugins: [i18n] } })
  await send({ type: 'snapshot', version: 1, seq: 1, payload: { 'songs.queue': [] } })
  expect(w.find('[data-songs]').exists()).toBe(false)
  await send(queue(2, null, []))
  expect(w.find('[data-songs]').exists()).toBe(false)
})

it('shows a hint for a song chat named for a while, the latest replacing the one before', async () => {
  vi.useFakeTimers()
  try {
    const w = mount(SongsOverlay, { global: { plugins: [i18n] } })
    await send({ type: 'snapshot', version: 1, seq: 1, payload: { 'songs.queue': [] } })
    vi.setSystemTime(new Date(2026, 11, 5, 12, 0))
    const daysBack = (days: number) => new Date(2026, 11, 5 - days, 20, 0).toISOString()
    const hint = (seq: number, title: string, days: number) => ({
      id: `h${seq}`,
      type: 'songs.hint',
      version: 1,
      seq,
      occurredAt: '',
      source: 'system',
      payload: { title, artist: '', sungAt: daysBack(days) },
    })
    await send(hint(2, '<b>Lemon</b>', 3))
    expect(w.get('[data-hint]').text()).toBe(t('overlay.songs.hint', { title: '<b>Lemon</b>', days: 3 }))
    expect(w.find('[data-hint] b').exists()).toBe(false)
    // Nothing queued: only the hint shows.
    expect(w.find('[data-songs]').exists()).toBe(false)
    vi.advanceTimersByTime(5000)
    await send(hint(3, '晴天', 0))
    expect(w.get('[data-hint]').text()).toBe(t('overlay.songs.hintToday', { title: '晴天' }))
    vi.advanceTimersByTime(5000)
    await flushPromises()
    expect(w.find('[data-hint]').exists()).toBe(true)
    vi.advanceTimersByTime(3000)
    await flushPromises()
    expect(w.find('[data-hint]').exists()).toBe(false)
  } finally {
    vi.useRealTimers()
  }
})
