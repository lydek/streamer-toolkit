// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import SoundsPage from './SoundsPage.vue'
import { testRouter } from './testRouter'

vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const stubBrowser = () => vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))

describe('SoundsPage', () => {
  it('shows where each sound is used and saves its volume when the slider is let go', async () => {
    stubBrowser()
    const sound = { id: 's1', label: 'Ding', volume: 80, used_by: ['checkin.full'] }
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: [sound], slots: {}, built_in_volumes: {}, volume: 100 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    const put = vi
      .spyOn(client, 'PUT')
      .mockResolvedValue({ data: { ...sound, volume: 40 }, response: new Response(null, { status: 200 }) } as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, PrimeVue] } })
    await flushPromises()
    expect(wrapper.get('li.sound .used').text()).toBe(i18n.global.t('sound.where.checkinFull'))
    await wrapper.get('#sound-volume-s1').setValue('40')
    await flushPromises()
    expect(put.mock.calls).toEqual([
      ['/api/admin/sounds/{id}', { params: { path: { id: 's1' } }, body: { label: 'Ding', volume: 40 } }],
    ])
    wrapper.unmount()
    vi.restoreAllMocks()
  })

  it('shows the master volume and saves it on release', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation((async (path: string) => ({
      data: path === '/api/admin/sounds' ? { sounds: [], slots: {}, built_in_volumes: {}, volume: 80 } : [],
      response: new Response(null, { status: 200 }),
    })) as never)
    const put = vi.spyOn(client, 'PUT').mockResolvedValue({ data: undefined, response: new Response(null, { status: 204 }) } as never)
    const wrapper = mount(SoundsPage, { global: { plugins: [testRouter(), i18n, PrimeVue] } })
    await flushPromises()
    const slider = wrapper.get<HTMLInputElement>('#sound-master')
    expect(slider.element.value).toBe('80')
    await slider.setValue('60')
    await flushPromises()
    expect(put.mock.calls).toEqual([['/api/admin/sounds/volume', { body: { volume: 60 } }]])
    wrapper.unmount()
  })
})
