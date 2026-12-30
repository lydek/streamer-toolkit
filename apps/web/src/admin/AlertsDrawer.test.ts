// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { i18n } from '../i18n'
import AlertsDrawer from './AlertsDrawer.vue'
import { client } from './api'
import { HOME_DRAWER } from './homeDrawer'
import { testRouter } from './testRouter'

const t = i18n.global.t
const notify = vi.fn()

function open() {
  return mount(AlertsDrawer, {
    props: { title: '通知' },
    global: {
      plugins: [testRouter(), i18n, OpenVue],
      provide: { [HOME_DRAWER as symbol]: { notice: ref(), busy: ref(false), run: (action: () => Promise<unknown>) => action(), notify, failed: vi.fn() } },
      stubs: { AppDrawer: { template: '<div><slot name="actions" /></div>' }, RecentAlerts: true, ObsStatusLink: true },
    },
  })
}

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllEnvs()
  notify.mockReset()
})

it('offers the kinds the Host does not have in dev mode only, and never sends them to it', async () => {
  const post = vi.spyOn(client, 'POST').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
  const kind = (w: ReturnType<typeof open>, name: string) => w.findAll('.kinds button').find((b) => b.text() === t(`alerts.kinds.${name}`))
  expect(kind(open(), 'hypetrain')).toBeUndefined()

  vi.stubEnv('MODE', 'development')
  const w = open()
  const send = async (name: string) => {
    await kind(w, name)!.trigger('click')
    await w.get('form').trigger('submit')
    await flushPromises()
  }
  await send('hypetrain')
  expect(post).not.toHaveBeenCalled()
  expect(notify).toHaveBeenLastCalledWith(t('home.unbuilt'), false)

  await send('raid')
  expect(post).toHaveBeenCalledExactlyOnceWith('/api/admin/simulate/alert', { body: expect.objectContaining({ kind: 'raid' }) })
  expect(notify).toHaveBeenLastCalledWith(t('simulate.alertSent'), false)
})
