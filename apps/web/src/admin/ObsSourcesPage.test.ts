// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import ObsSourcesPage from './ObsSourcesPage.vue'
import { testRouter } from './testRouter'

vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))
vi.mock('./liveState', async (original) => ({ ...(await original<object>()), useLiveEvents: () => ({ value: {} }) }))

const t = i18n.global.t

const sources = {
  connected: true,
  local: true,
  live_scene: 'Game',
  scenes: ['Opening', 'Game', 'Chatting'],
  sources: [{ name: 'Chat', overlay: '/overlay/chat/', scenes: ['Game', 'Chatting'] }],
}

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('OBS 來源', () => {
  it('leaves a switch as OBS has it when the change is refused', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? structuredClone(sources) : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    const post = vi.spyOn(client, 'POST').mockImplementation((() =>
      Promise.resolve({ error: { code: 'obs.request_failed' }, response: new Response(null, { status: 502 }) })) as never)
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, PrimeVue] }, attachTo: document.body })
    await flushPromises()
    const alerts = () => w.get(`input[aria-label="${t('obsSources.inSceneFor', { name: t('obsSources.names.alerts'), scene: 'Game' })}"]`)
    await alerts().trigger('change')
    await flushPromises()
    expect(post).toHaveBeenCalled()
    expect((alerts().element as HTMLInputElement).checked).toBe(false)
  })

  it('shows another scene from the list, moves focus to the picker and leaves the scene on air alone', async () => {
    vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? sources : [],
        response: new Response(null, { status: 200 }),
      })) as never)
    const put = vi.spyOn(client, 'PUT')
    const w = mount(ObsSourcesPage, { global: { plugins: [testRouter(), i18n, PrimeVue] }, attachTo: document.body })
    await flushPromises()
    const chat = () => w.findAll('tbody tr').find((r) => r.text().includes(t('obsSources.names.chat')))!
    expect(w.text()).toContain(t('obsSources.switchHint'))
    expect(w.get('#obs-scene').text()).toBe(`Game${t('obsSources.live')}`)

    await chat().findAll('.others button').find((b) => b.text() === 'Chatting')!.trigger('click')
    await flushPromises()

    expect(w.text()).toContain(t('obsSources.inScene', { scene: 'Chatting' }))
    expect((chat().get('input[role="switch"]').element as HTMLInputElement).checked).toBe(true)
    expect(chat().findAll('.others button').map((b) => b.text())).toEqual([`Game${t('obsSources.live')}`])
    expect(document.activeElement?.id).toBe('obs-scene')
    expect(put).not.toHaveBeenCalled()
  })
})
