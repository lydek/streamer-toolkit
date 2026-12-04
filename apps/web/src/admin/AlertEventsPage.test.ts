// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import Select from 'primevue/select'
import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { ALERT_KINDS } from '../overlay/alerts/alerts'
import AlertEventsPage from './AlertEventsPage.vue'
import { client } from './api'
import { testRouter } from './testRouter'

vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
const t = i18n.global.t

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) }) as never

function page(slots: Record<string, string>, seconds: number | null) {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation((async (path: string) =>
    path === '/api/admin/alerts/seconds'
      ? ok(Object.fromEntries(ALERT_KINDS.map((k) => [k, { seconds, default_seconds: 9 }])))
      : ok({ sounds: [], slots, built_in_volumes: {} })) as never)
  return mount(AlertEventsPage, { global: { plugins: [testRouter(), i18n, PrimeVue] } })
}

describe('AlertEventsPage', () => {
  it('tests one alert kind through the simulator, with its amount', async () => {
    const wrapper = page({}, 6)
    const post = vi.spyOn(client, 'POST').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    await flushPromises()
    await wrapper.get(`button[aria-label="${t('alerts.testKind', { kind: t('alerts.kinds.cheer') })}"]`).trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/simulate/alert', { body: { kind: 'cheer', amount: 100 } })
    wrapper.unmount()
  })

  it('puts a muted kind that lasted as long as its sound back to the default time', async () => {
    const put = vi.spyOn(client, 'PUT').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    const wrapper = page({ 'alert.cheer': 'silent' }, null)
    await flushPromises()
    expect(put.mock.calls).toEqual([['/api/admin/alerts/seconds/{kind}', { params: { path: { kind: 'cheer' } }, body: { seconds: 9 } }]])
    wrapper.unmount()
  })

  it('keeps as long as its sound when muting the kind fails to save', async () => {
    const put = vi.spyOn(client, 'PUT').mockResolvedValue({ error: { code: 'sound.save_failed' }, response: new Response(null, { status: 500 }) } as never)
    const wrapper = page({}, null)
    await flushPromises()
    const cheer = wrapper.findAllComponents(Select).find((s) => s.props('inputId') === 'sound-slot-alert.cheer-input')!
    cheer.vm.$emit('update:modelValue', 'silent')
    await flushPromises()
    expect(put.mock.calls.map((c) => c[0])).toEqual(['/api/admin/sounds/slots/{slot}'])
    wrapper.unmount()
  })
})
