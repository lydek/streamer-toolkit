// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import HealthOverlay from './HealthOverlay.vue'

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
const health = (seq: number, hp: number | null) => ({ id: `h${seq}`, type: 'avatar.health', version: 1, seq, occurredAt: '', source: 'system', payload: { hp } })

it('shows the current health at once from the snapshot, then each change, and nothing without a number', async () => {
  const wrapper = mount(HealthOverlay)
  expect(socket.url).toContain('/ws/overlay?kind=health')
  await send({ type: 'snapshot', version: 1, seq: 3, payload: { 'avatar.health': [health(3, 72)] } })
  expect(wrapper.get('[data-health]').text()).toBe('72 / 100')
  expect(wrapper.get('[role="meter"]').attributes('aria-valuenow')).toBe('72')
  // An older event than the snapshot changes nothing.
  await send(health(2, 10))
  expect(wrapper.get('[data-health]').text()).toBe('72 / 100')
  await send(health(4, 0))
  expect(wrapper.get('[data-health]').text()).toBe('0 / 100')
  await send(health(5, null))
  expect(wrapper.find('[data-health]').exists()).toBe(false)
})
