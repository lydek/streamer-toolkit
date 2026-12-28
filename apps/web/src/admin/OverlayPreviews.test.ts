// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import OverlayPreviews from './OverlayPreviews.vue'
import { testRouter } from './testRouter'

enableAutoUnmount(afterEach)
afterEach(() => void vi.restoreAllMocks())

it('frames every themed overlay as a sandboxed preview and posts it a change of look', async () => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    Promise.resolve({
      data: path.endsWith('card-style') ? undefined : { selected: 'default', error: null },
      response: new Response(null, { status: 200 }),
    })) as never)
  const wrapper = mount(OverlayPreviews, {
    props: { appearance: { theme: 'dark', textSize: 100 } },
    global: { plugins: [testRouter(), i18n, OpenVue] },
    attachTo: document.body,
  })
  await flushPromises()

  const frames = wrapper.findAll('iframe')
  expect(frames.map((f) => new URL(f.element.src).pathname.split('/')[2]).sort()).toEqual(
    ['alerts', 'break', 'chat', 'checkin', 'counter', 'leaderboard', 'marathon', 'polls', 'songs', 'warnings'],
  )
  for (const frame of frames) {
    expect(frame.attributes('sandbox')).toBe('allow-scripts')
    expect(frame.attributes('loading')).toBe('lazy')
    expect(new URL(frame.element.src).searchParams.has('preview')).toBe(true)
  }

  const posted = vi.spyOn(frames[0]!.element.contentWindow!, 'postMessage')
  await frames[0]!.trigger('load')
  const snapshot = posted.mock.calls[0]![0] as { type: string; payload: Record<string, { source: string }[]> }
  expect(snapshot.type).toBe('snapshot')
  // Each frame gets something to show; the alert and the card come after it.
  const shown = Object.keys(snapshot.payload).filter((type) => snapshot.payload[type]!.length)
  expect(shown.sort()).toEqual(
    ['chat.message', 'counter.marathon', 'counter.values', 'leaderboard.update', 'screen.appearance', 'screen.break', 'screen.warnings', 'songs.queue', 'twitch.contest'],
  )
  expect(snapshot.payload['chat.message']!.every((m) => m.source === 'simulation')).toBe(true)
  expect(posted.mock.calls.slice(1).map(([m]) => m)).toEqual([expect.objectContaining({ type: 'alert', source: 'simulation' })])

  await wrapper.setProps({ appearance: { theme: 'cream', textSize: 100 } })
  expect(posted).toHaveBeenLastCalledWith(expect.objectContaining({ type: 'screen.appearance', payload: { theme: 'cream', textSize: 100 } }), '*')
})
