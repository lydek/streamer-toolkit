// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import { i18n } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import type { Schemas } from './api'
import ShoutoutsPage from './ShoutoutsPage.vue'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn(), PUT: vi.fn(), DELETE: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
// The admin socket: the test pushes events by hand.
const live = vi.hoisted(() => ({ push: undefined as undefined | ((msg: Incoming) => void) }))
vi.mock('./home', async (original) => ({
  ...(await original<typeof import('./home')>()),
  useLiveEvents: (_: number, onMessage: (msg: Incoming) => void) => {
    live.push = onMessage
    return { value: { status: 'open', lastSeq: 0 } }
  },
}))

const ok = (data?: unknown, status = 200) => ({ data, response: new Response(null, { status }) })
const fail = (code: string, status: number) => ({ error: { code }, response: new Response(null, { status }) })
const clip = (n: number) => ({ id: `Clip${n}`, title: `<i>Clip ${n}</i>`, broadcasterName: 'Twitch', durationMs: 30_000, labels: [] as string[] })
const queue = (over: Partial<Schemas['ClipQueue']> = {}): Schemas['ClipQueue'] => ({
  queue: [{ entry: 'e2', ...clip(2) }],
  state: 'estimated_playing',
  sessionId: 's1',
  current: clip(1),
  elapsedMs: 12_400,
  media: 'embed',
  ...over,
})
const t = i18n.global.t

let current: Schemas['ClipQueue']
let settings: Schemas['ClipSettings']

beforeEach(() => {
  vi.useFakeTimers()
  current = queue()
  settings = { bufferSecs: 2, skipLabeled: true, videoMode: false }
  client.GET.mockImplementation(async (path: string) => {
    if (path === '/api/admin/clips') return ok(current)
    return path === '/api/admin/clips/settings' ? ok(settings) : ok([])
  })
  client.POST.mockResolvedValue(ok(undefined, 204))
  client.PUT.mockResolvedValue(ok(undefined, 204))
  client.DELETE.mockResolvedValue(ok(undefined, 204))
  toastAdd.mockReset()
})
afterEach(() => {
  vi.useRealTimers()
  vi.clearAllMocks()
})

async function page() {
  const router = createRouter({ history: createMemoryHistory(), routes: [{ path: '/shoutouts', component: ShoutoutsPage }] })
  await router.push('/shoutouts')
  const wrapper = mount(ShoutoutsPage, {
    global: { plugins: [router, i18n, PrimeVue], stubs: { ObsStatusLink: true } },
  })
  await flushPromises()
  return wrapper
}

const button = (wrapper: Awaited<ReturnType<typeof page>>, label: string) => wrapper.findAll('button').find((b) => b.text() === label)!
const skipSwitch = (wrapper: Awaited<ReturnType<typeof page>>) => wrapper.get('input[aria-labelledby="so-skip-labeled"]')
const videoSwitch = (wrapper: Awaited<ReturnType<typeof page>>) => wrapper.get('input[aria-labelledby="so-video-mode"]')

describe('ShoutoutsPage', () => {
  it('shows the estimated state, a falling remaining time and the queue as text', async () => {
    const wrapper = await page()
    const state = wrapper.get('[data-clip-state]').text()
    expect(state).toContain(t('shoutouts.state.estimated_playing'))
    expect(state).toContain(t('shoutouts.remaining', { s: 18 }))
    expect(state).toContain(t('shoutouts.media.embed'))
    expect(wrapper.text()).toContain('<i>Clip 1</i>')
    expect(wrapper.text()).toContain('<i>Clip 2</i>')
    expect(wrapper.find('i:not([class])').exists()).toBe(false)
    expect(wrapper.text()).toContain(t('shoutouts.queue', { n: 1 }))
    expect(wrapper.text()).not.toContain('成功')

    await vi.advanceTimersByTimeAsync(3000)
    expect(wrapper.get('[data-clip-state]').text()).toContain(t('shoutouts.remaining', { s: 15 }))
  })

  it('reloads on a clip.state event, without polling', async () => {
    const wrapper = await page()
    const calls = client.GET.mock.calls.length
    await vi.advanceTimersByTimeAsync(10_000)
    expect(client.GET.mock.calls.length).toBe(calls)

    current = queue({ state: 'stopped', elapsedMs: null })
    live.push!({ type: 'clip.state' } as Incoming)
    await flushPromises()
    expect(wrapper.get('[data-clip-state]').text()).toContain(t('shoutouts.state.stopped'))
    expect(button(wrapper, t('shoutouts.play')).attributes('disabled')).toBeUndefined()
    expect(button(wrapper, t('shoutouts.skip')).attributes('disabled')).toBeDefined()
  })

  it('adds a clip and shows refusals in words', async () => {
    const wrapper = await page()
    const input = wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`)
    await input.setValue(' https://clips.twitch.tv/Clip3 ')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/clips', { body: { input: 'https://clips.twitch.tv/Clip3' } })
    expect((input.element as HTMLInputElement).value).toBe('')

    client.POST.mockResolvedValueOnce(fail('clip.not_found', 404))
    await input.setValue('GoneClip')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('errors.clip.not_found'))
    expect((input.element as HTMLInputElement).value).toBe('GoneClip')
  })

  it('keeps the player on screen when a reload fails', async () => {
    const wrapper = await page()
    client.GET.mockResolvedValueOnce(fail('clip.not_found', 404))
    live.push!({ type: 'clip.state' } as Incoming)
    await flushPromises()
    expect(wrapper.get('[role="alert"]').text()).toBe(t('shoutouts.loadFailed'))
    expect(button(wrapper, t('shoutouts.stop')).attributes('disabled')).toBeUndefined()
  })

  it('keeps the address box usable and adds once while an add runs', async () => {
    const wrapper = await page()
    let finish!: () => void
    client.POST.mockReturnValueOnce(new Promise((resolve) => (finish = () => resolve(ok(undefined, 204)))))
    const input = wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`)
    await input.setValue('OneClip')
    await wrapper.get('form').trigger('submit')
    await wrapper.get('form').trigger('submit')
    expect(input.attributes('disabled')).toBeUndefined()
    finish()
    await flushPromises()
    expect(client.POST).toHaveBeenCalledTimes(1)
  })

  it('names the session for skip and replay, and offers only what the state allows', async () => {
    const wrapper = await page()
    expect(button(wrapper, t('shoutouts.play')).attributes('disabled')).toBeDefined()
    await button(wrapper, t('shoutouts.skip')).trigger('click')
    await button(wrapper, t('shoutouts.replay')).trigger('click')
    await button(wrapper, t('shoutouts.stop')).trigger('click')
    await flushPromises()
    expect(client.POST.mock.calls).toEqual([
      ['/api/admin/clips/skip', { body: { sessionId: 's1' } }],
      ['/api/admin/clips/replay', { body: { sessionId: 's1' } }],
      ['/api/admin/clips/stop'],
    ])

    current = queue({ state: 'idle', sessionId: null, current: null, elapsedMs: null, queue: [] })
    live.push!({ type: 'clip.state' } as Incoming)
    await flushPromises()
    for (const label of ['shoutouts.skip', 'shoutouts.stop', 'shoutouts.play', 'shoutouts.replay']) {
      expect(button(wrapper, t(label)).attributes('disabled'), label).toBeDefined()
    }
    expect(wrapper.text()).toContain(t('shoutouts.emptyQueue'))
  })

  it('removes one clip and clears the queue', async () => {
    const wrapper = await page()
    await button(wrapper, t('shoutouts.remove')).trigger('click')
    await button(wrapper, t('shoutouts.clear')).trigger('click')
    await flushPromises()
    expect(client.DELETE.mock.calls).toEqual([
      ['/api/admin/clips/{entry}', { params: { path: { entry: 'e2' } } }],
      ['/api/admin/clips'],
    ])
  })

  it('hints at labelled clips and saves the skip switch', async () => {
    current = queue({ current: { ...clip(1), labels: ['Gambling'] }, queue: [{ entry: 'e2', ...clip(2), labels: ['Gambling'] }] })
    const wrapper = await page()
    expect(wrapper.text().split(t('shoutouts.labeledHint')).length - 1).toBe(2)

    await skipSwitch(wrapper).setValue(false)
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/clips/settings', {
      body: { bufferSecs: 2, skipLabeled: false, videoMode: false },
    })
  })

  it('says the clip plays from its video file, drops the labelled hints and keeps the skip switch for fallbacks', async () => {
    settings = { ...settings, videoMode: true }
    const labeled = { ...clip(1), labels: ['Gambling'] }
    current = queue({ current: labeled, media: 'video', queue: [{ entry: 'e2', ...clip(2), labels: ['Gambling'] }] })
    const wrapper = await page()
    const state = wrapper.get('[data-clip-state]').text()
    expect(state).toContain(t('shoutouts.media.video'))
    expect(state).not.toContain(t('shoutouts.media.embed'))
    expect(wrapper.text()).not.toContain(t('shoutouts.labeledHint'))
    expect((skipSwitch(wrapper).element as HTMLInputElement).disabled, 'it still decides what a failed video does').toBe(false)

    current = queue({ current: labeled, media: 'resolving', state: 'loading', elapsedMs: null })
    live.push!({ type: 'clip.state', seq: 2 } as unknown as Incoming)
    await flushPromises()
    expect(wrapper.get('[data-clip-state]').text()).toBe(['Twitch', t('shoutouts.state.loading')].join(' · '))

    await videoSwitch(wrapper).setValue(false)
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/clips/settings', {
      body: { bufferSecs: 2, skipLabeled: true, videoMode: false },
    })
    expect((skipSwitch(wrapper).element as HTMLInputElement).disabled).toBe(false)
  })

  it('puts the switch back and says why when saving it fails', async () => {
    const wrapper = await page()
    client.PUT.mockResolvedValueOnce(fail('settings.save_failed', 500))
    await skipSwitch(wrapper).setValue(false)
    await flushPromises()
    expect(wrapper.get('.page-error').text()).toBe(t('errors.settings.save_failed'))
    expect((skipSwitch(wrapper).element as HTMLInputElement).checked).toBe(true)
  })

  it('shows why a labelled channel was skipped', async () => {
    const wrapper = await page()
    client.POST.mockResolvedValueOnce(fail('clip.content_labels', 409))
    await wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`).setValue('LabelledClip')
    await wrapper.get('form').trigger('submit')
    await flushPromises()
    expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('errors.clip.content_labels'))
  })
})
