// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { ALERT_KINDS } from '../overlay/alerts/alerts'
import AlertEventsPage from './AlertEventsPage.vue'
import { client } from './api'
import { testRouter } from './testRouter'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
const t = i18n.global.t

const ok = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) }) as never

function page(slots: Record<string, string>, seconds: number | null) {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation((async (path: string) =>
    path === '/api/admin/alerts/seconds'
      ? ok(Object.fromEntries(ALERT_KINDS.map((k) => [k, { seconds, default_seconds: 9 }])))
      : ok({ sounds: [{ id: 's1', label: '叮咚', volume: 80 }], slots, built_in_volumes: {} })) as never)
  return mount(AlertEventsPage, { global: { plugins: [testRouter(), i18n, OpenVue] } })
}

afterEach(() => void vi.unstubAllEnvs())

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

  it('lists the kinds the Host does not have in dev mode only, and never sends them to it', async () => {
    const testButton = (w: ReturnType<typeof page>) => w.find(`button[aria-label="${t('alerts.testKind', { kind: t('alerts.kinds.hypetrain') })}"]`)
    const built = page({}, 6)
    await flushPromises()
    expect(testButton(built).exists()).toBe(false)
    built.unmount()
    vi.stubEnv('MODE', 'development')
    const post = vi.spyOn(client, 'POST').mockClear()
    const put = vi.spyOn(client, 'PUT').mockClear()
    const wrapper = page({}, 6)
    await flushPromises()
    await testButton(wrapper).trigger('click')
    const sound = wrapper.findAllComponents(Select).find((s) => s.props('inputId') === 'sound-slot-alert.hypetrain-input')!
    sound.vm.$emit('update:modelValue', 'silent')
    await flushPromises()
    expect(sound.props('modelValue')).toBe('silent')
    const volumeOf = (kind: string) => wrapper.get<HTMLInputElement>(`input[aria-label="${t('sound.volumeOf', { label: t(`alerts.kinds.${kind}`) })}"]`)
    // The built-in sound's own volume can be changed; it stays in memory.
    sound.vm.$emit('update:modelValue', 'default')
    await flushPromises()
    const volume = volumeOf('hypetrain')
    expect([volume.element.value, volume.element.disabled]).toEqual(['60', false])
    await volume.setValue(30)
    await volume.trigger('change')
    await flushPromises()
    expect(volume.element.value).toBe('30')
    // A file's volume is the sound library's, shared with whatever else plays it.
    sound.vm.$emit('update:modelValue', 's1')
    await flushPromises()
    expect(volumeOf('hypetrain').element.value).toBe('80')
    expect(volumeOf('hypetrain').element.disabled).toBe(true)
    expect(post).not.toHaveBeenCalled()
    expect(put).not.toHaveBeenCalled()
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
