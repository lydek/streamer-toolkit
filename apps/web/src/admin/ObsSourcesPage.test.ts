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

    await chat().findAll('.others button').find((b) => b.text() === 'Chatting')!.trigger('click')
    await flushPromises()

    expect(w.text()).toContain(t('obsSources.inScene', { scene: 'Chatting' }))
    expect((chat().get('input[role="switch"]').element as HTMLInputElement).checked).toBe(true)
    expect(chat().findAll('.others button').map((b) => b.text())).toEqual([`Game${t('obsSources.live')}`])
    expect(document.activeElement?.id).toBe('obs-scene')
    expect(put).not.toHaveBeenCalled()
  })
})
