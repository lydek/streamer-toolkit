// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../i18n'
import MusicPlayer from './MusicPlayer.vue'

afterEach(() => vi.useRealTimers())

it('shows the position again after a drag that ends where it started', async () => {
  vi.useFakeTimers()
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  const payload = { state: 'paused', track: { id: 't1', title: 'Lo-fi', url: '/music/t1', durationMs: 60_000 }, positionMs: 5_000, volume: 50, shuffle: false, trackCount: 1, trackIndex: 0, playlist: 'p1' }
  const wrapper = mount(MusicPlayer, {
    props: { event: { payload, occurredAt: new Date().toISOString() } as never, playlists: [] },
    global: { plugins: [i18n, OpenVue] },
  })
  const bar = wrapper.get<HTMLInputElement>('#player-position')
  bar.element.value = '30000'
  await bar.trigger('input')
  expect(bar.element.value).toBe('30000')
  // Dragged back and let go: the browser sends no `change`.
  await bar.trigger('pointerup')
  vi.runOnlyPendingTimers()
  await nextTick()
  expect(bar.element.value).toBe('5000')
  wrapper.unmount()
})
