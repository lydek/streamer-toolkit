// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import ConnectionsDrawer from './ConnectionsDrawer.vue'
import { useDrawer } from './drawer'
import { HOME_DRAWER } from './homeDrawer'
import { testRouter } from './testRouter'

enableAutoUnmount(afterEach)
afterEach(async () => {
  await useDrawer().close()
  vi.restoreAllMocks()
})

async function open(obs: { state: string; reason: string | null }) {
  const live = (o: typeof obs) => ({ status: 'open', lastSeq: 0, obs: o }) as never
  const w = mount(ConnectionsDrawer, {
    props: { live: live(obs) },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: vi.fn(), notify: vi.fn(), failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="now" /></div>' }, TwitchSignIn: true },
    },
  })
  await useDrawer().open('connections')
  await flushPromises()
  return { w, becomes: (o: typeof obs) => w.setProps({ live: live(o) }) }
}
const saved = () =>
  vi.spyOn(client, 'GET').mockImplementation((() =>
    Promise.resolve({ data: { host: '192.168.1.5', port: 4460 }, response: new Response(null, { status: 200 }) })) as never)

it('says where OBS is looked for and why it does not connect, until it does', async () => {
  saved()
  const { w, becomes } = await open({ state: 'reconnecting', reason: 'obs.unreachable' })
  expect(w.text()).toContain('192.168.1.5:4460')
  expect(w.text()).toContain(errorMessage('obs.unreachable'))
  expect(w.get('a.edit').attributes('href')).toContain('/settings/connections')
  await becomes({ state: 'connected', reason: null })
  expect(w.text()).not.toContain('192.168.1.5')
})

it('looks for no address while OBS is connected or not used', async () => {
  const get = saved()
  const { w, becomes } = await open({ state: 'connected', reason: null })
  await becomes({ state: 'reconnecting', reason: 'obs.unused' })
  await flushPromises()
  expect(get).not.toHaveBeenCalled()
  expect(w.text()).toContain(errorMessage('obs.unused'))
})
