// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import MicAvatarOverlay from './MicAvatarOverlay.vue'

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

const send = async (m: unknown) => {
  socket.onmessage!({ data: JSON.stringify(m) })
  await flushPromises()
}
const event = (type: string, seq: number, payload: unknown) => ({ id: `e${seq}`, type, version: 1, seq, occurredAt: '', source: 'system', payload })
const state = (seq: number, s: string) => event('mic-avatar.state', seq, { state: s })
const images = { talking: '/media/mic-avatar/t.png', idle: '/media/mic-avatar/i.png', afk: '/media/mic-avatar/a.png' }
const config = (seq: number, c: object) => event('mic-avatar.config', seq, { enabled: true, animation: 'bounce', images, ...c })
const snapshot = (seq: number, payload: object) => ({ type: 'snapshot', version: 1, seq, payload })

it('shows the picture of the state: idle from the snapshot, then talking and AFK, and ignores older events', async () => {
  const wrapper = mount(MicAvatarOverlay)
  expect(socket.url).toContain('/ws/overlay?kind=mic-avatar')
  // Nothing arrived yet: transparent.
  expect(wrapper.find('img').exists()).toBe(false)
  await send(snapshot(5, { 'mic-avatar.state': [state(4, 'idle')], 'mic-avatar.config': [config(5, {})] }))
  expect(wrapper.get('img').attributes('src')).toBe(images.idle)
  expect(wrapper.get('.stage').attributes('data-animation')).toBe('bounce')
  await send(state(6, 'talking'))
  expect(wrapper.get('img').attributes('src')).toBe(images.talking)
  await send(state(5, 'afk'))
  expect(wrapper.get('img').attributes('src')).toBe(images.talking)
  await send(state(7, 'afk'))
  expect(wrapper.get('img').attributes('src')).toBe(images.afk)
})

it('follows a new set and a new animation at once, and is transparent without a set or while the module is off', async () => {
  const wrapper = mount(MicAvatarOverlay)
  await send(snapshot(2, { 'mic-avatar.state': [state(1, 'idle')], 'mic-avatar.config': [config(2, {})] }))
  await send(config(3, { animation: 'fade', images: { ...images, idle: '/media/mic-avatar/new.png' } }))
  expect(wrapper.get('img').attributes('src')).toBe('/media/mic-avatar/new.png')
  expect(wrapper.get('.stage').attributes('data-animation')).toBe('fade')
  await send(config(4, { images: null }))
  expect(wrapper.find('img').exists()).toBe(false)
  await send(config(5, { enabled: false }))
  expect(wrapper.find('img').exists()).toBe(false)
  await send(config(6, {}))
  expect(wrapper.find('img').exists()).toBe(true)
})

it('starts over from a new snapshot after a reconnect', async () => {
  const wrapper = mount(MicAvatarOverlay)
  await send(snapshot(9, { 'mic-avatar.state': [state(9, 'talking')], 'mic-avatar.config': [config(8, {})] }))
  expect(wrapper.get('img').attributes('src')).toBe(images.talking)
  await send(snapshot(3, { 'mic-avatar.state': [state(3, 'idle')], 'mic-avatar.config': [config(2, { animation: 'cut' })] }))
  expect(wrapper.get('img').attributes('src')).toBe(images.idle)
  expect(wrapper.get('.stage').attributes('data-animation')).toBe('cut')
})
