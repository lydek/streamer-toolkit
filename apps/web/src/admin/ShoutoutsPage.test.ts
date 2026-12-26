// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Incoming } from '../overlay/chat/chat'
import type { Schemas } from './api'
import { setTwitchOverview } from './status'
import ShoutoutsPage from './ShoutoutsPage.vue'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn(), PUT: vi.fn(), DELETE: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
// The admin socket: the test pushes events by hand.
const live = vi.hoisted(() => ({ push: undefined as undefined | ((msg: Incoming) => void) }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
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
  held: false,
  ...over,
})
const t = i18n.global.t

let current: Schemas['ClipQueue']
let settings: Schemas['ClipSettings']
let history: Schemas['ShoutoutInfo'][]
const shoutout = (over: Partial<Schemas['ShoutoutInfo']> = {}): Schemas['ShoutoutInfo'] => ({
  id: 'so1',
  at: '2026-11-30T13:37:00.000Z',
  channelLogin: 'nightowl_tw',
  channelName: '<b>nightowl</b>',
  clip: { id: 'Clip9', title: '<i>神操作</i>', durationMs: 30_000 },
  shoutoutError: null,
  raid: false,
  ...over,
})
const overview = (scopes: string[]) =>
  ({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes, status: { state: 'signed_in', user_id: '1', login: 'me' } }) as never

beforeEach(() => {
  // The tabs measure themselves; jsdom has no ResizeObserver.
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  vi.useFakeTimers()
  current = queue()
  settings = { bufferSecs: 2, skipLabeled: true }
  history = []
  setTwitchOverview(overview(['moderator:manage:shoutouts']))
  client.GET.mockImplementation(async (path: string) => {
    if (path === '/api/admin/clips') return ok(current)
    if (path === '/api/admin/shoutouts') return ok(history)
    if (path === '/api/admin/shoutouts/settings') return ok({ maxClipSecs: 60, clipDays: 90, autoOnRaid: false })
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
  const router = testRouter([{ path: '/shoutouts', component: ShoutoutsPage }])
  await router.push('/shoutouts')
  const wrapper = mount(ShoutoutsPage, {
    global: { plugins: [router, i18n, OpenVue], stubs: { ObsStatusLink: true } },
  })
  await flushPromises()
  return wrapper
}

const button = (wrapper: Awaited<ReturnType<typeof page>>, label: string) => wrapper.findAll('button').find((b) => b.text() === label)!
// The player's controls are icon buttons, found by their accessible name.
const control = (wrapper: Awaited<ReturnType<typeof page>>, label: string) => wrapper.get(`button[aria-label="${label}"]`)

describe('ShoutoutsPage', () => {
  it("suggests this stream's raiders, then channels shouted out before, and picking one only fills in its login", async () => {
    const base = client.GET.getMockImplementation()!
    const suggestions: Schemas['ShoutoutSuggestions'] = {
      raiders: [{ login: 'nightowl_tw', name: '<b>夜貓</b>', viewers: 12 }],
      past: [{ login: 'pianocat', name: 'PianoCat', count: 3, lastAt: '2026-11-30T12:00:00.000Z' }],
    }
    client.GET.mockImplementation(async (path: string) => (path === '/api/admin/shoutouts/suggestions' ? ok(suggestions) : base(path)))
    const wrapper = await page()
    const input = wrapper.get(`input[aria-label="${t('shoutouts.soChannel')}"]`)
    const texts = (selector: string) => [...document.body.querySelectorAll(selector)].map((e) => e.textContent ?? '')

    await input.trigger('focus')
    await flushPromises()
    expect(client.GET).toHaveBeenCalledWith('/api/admin/shoutouts/suggestions')
    expect(texts('.p-autocomplete-option-group')).toEqual([t('shoutouts.suggestRaiders'), t('shoutouts.suggestPast')])
    const [raider, past] = texts('.p-autocomplete-option')
    expect(raider, 'the name is text, not markup').toContain('<b>夜貓</b>')
    expect(raider).toContain('nightowl_tw')
    expect(raider).toContain(t('shoutouts.raidViewers', { n: 12 }))
    expect(past).toContain(t('shoutouts.soCount', { n: 3 }))
    expect(past, 'a name that only differs in case from the login shows once').not.toContain('pianocat')

    // Typing filters on the login or the name, ignoring case and a leading @.
    await input.setValue('@PIANO')
    await vi.advanceTimersByTimeAsync(300)
    expect(texts('.p-autocomplete-option')).toHaveLength(1)
    expect(texts('.p-autocomplete-option-group')).toEqual([t('shoutouts.suggestPast')])

    ;(document.body.querySelector('.p-autocomplete-option') as HTMLElement).click()
    await flushPromises()
    expect((input.element as HTMLInputElement).value).toBe('pianocat')
    expect(client.POST).not.toHaveBeenCalled()
    wrapper.unmount()
  })

  it('shows only the latest query and reads the suggestions again on each focus, keeping the text', async () => {
    const base = client.GET.getMockImplementation()!
    const past = [
      { login: 'pianocat', name: 'PianoCat', count: 1, lastAt: '2026-11-30T12:00:00.000Z' },
      { login: 'nightowl', name: 'NightOwl', count: 1, lastAt: '2026-11-29T12:00:00.000Z' },
    ]
    let answer: Schemas['ShoutoutSuggestions'] = { raiders: [], past }
    let release = () => {}
    client.GET.mockImplementation(async (path: string) => {
      if (path !== '/api/admin/shoutouts/suggestions') return base(path)
      const now = answer
      return new Promise((resolve) => (release = () => resolve(ok(now))))
    })
    const wrapper = await page()
    const input = wrapper.get(`input[aria-label="${t('shoutouts.soChannel')}"]`)
    const texts = (selector: string) => [...document.body.querySelectorAll(selector)].map((e) => e.textContent ?? '')

    // Typing while the read on focus is still out: the empty query answering late must not list everything.
    await input.trigger('focus')
    await input.setValue('piano')
    await vi.advanceTimersByTimeAsync(300)
    release()
    await flushPromises()
    expect(texts('.p-autocomplete-option')).toHaveLength(1)
    expect(texts('.p-autocomplete-option')[0]).toContain('PianoCat')

    // PianoCat raids meanwhile; focusing again with the text kept reads the suggestions again.
    await input.trigger('blur')
    answer = { raiders: [{ login: 'pianocat', name: 'PianoCat', viewers: 4 }], past: past.slice(1) }
    await input.trigger('focus')
    release()
    await flushPromises()
    expect(client.GET.mock.calls.filter(([path]) => path === '/api/admin/shoutouts/suggestions')).toHaveLength(2)
    expect(texts('.p-autocomplete-option-group')).toEqual([t('shoutouts.suggestRaiders')])
    expect(texts('.p-autocomplete-option')[0]).toContain(t('shoutouts.raidViewers', { n: 4 }))
    wrapper.unmount()
  })

  it('shows the estimated state, a falling remaining time and the queue as text', async () => {
    const wrapper = await page()
    const state = wrapper.get('[data-clip-state]').text()
    expect(state).toContain(t('shoutouts.state.estimated_playing'))
    expect(state).toContain(t('shoutouts.remaining', { s: 18 }))
    expect(wrapper.text()).toContain('<i>Clip 1</i>')
    expect(wrapper.text()).toContain('<i>Clip 2</i>')
    expect(wrapper.find('i:not([class])').exists()).toBe(false)
    expect(wrapper.get('[role="tab"] .count').text()).toBe('1')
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
    expect(control(wrapper, t('shoutouts.play')).attributes('disabled')).toBeUndefined()
    expect(control(wrapper, t('shoutouts.skip')).attributes('disabled')).toBeDefined()
  })

  it('adds a clip and shows refusals in words', async () => {
    const wrapper = await page()
    const input = wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`)
    await input.setValue(' https://clips.twitch.tv/Clip3 ')
    await wrapper.get('form[data-add-clip]').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/clips', { body: { input: 'https://clips.twitch.tv/Clip3' } })
    expect((input.element as HTMLInputElement).value).toBe('')

    client.POST.mockResolvedValueOnce(fail('clip.not_found', 404))
    await input.setValue('GoneClip')
    await wrapper.get('form[data-add-clip]').trigger('submit')
    await flushPromises()
    expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('errors.clip.not_found'))
    expect((input.element as HTMLInputElement).value).toBe('GoneClip')
  })

  it('keeps the player on screen when a reload fails', async () => {
    const wrapper = await page()
    client.GET.mockResolvedValueOnce(fail('clip.not_found', 404))
    live.push!({ type: 'clip.state' } as Incoming)
    await flushPromises()
    expect(wrapper.get('[role="alert"] > span').text()).toBe(t('shoutouts.loadFailed'))
    expect(control(wrapper, t('shoutouts.skip')).attributes('disabled')).toBeUndefined()
  })

  it('keeps the address box usable and adds once while an add runs', async () => {
    const wrapper = await page()
    let finish!: () => void
    client.POST.mockReturnValueOnce(new Promise((resolve) => (finish = () => resolve(ok(undefined, 204)))))
    const input = wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`)
    await input.setValue('OneClip')
    await wrapper.get('form[data-add-clip]').trigger('submit')
    await wrapper.get('form[data-add-clip]').trigger('submit')
    expect(input.attributes('disabled')).toBeUndefined()
    finish()
    await flushPromises()
    expect(client.POST).toHaveBeenCalledTimes(1)
  })

  it('names the session for skip and replay, and offers only what the state allows', async () => {
    const wrapper = await page()
    expect(wrapper.findAll('.controls button').map((b) => b.attributes('aria-label'))).toEqual([t('shoutouts.play'), t('shoutouts.replay'), t('shoutouts.skip')])
    expect(control(wrapper, t('shoutouts.play')).attributes('disabled')).toBeDefined()
    await control(wrapper, t('shoutouts.skip')).trigger('click')
    await control(wrapper, t('shoutouts.replay')).trigger('click')
    await flushPromises()
    expect(client.POST.mock.calls).toEqual([
      ['/api/admin/clips/skip', { body: { sessionId: 's1' } }],
      ['/api/admin/clips/replay', { body: { sessionId: 's1' } }],
    ])

    current = queue({ state: 'idle', sessionId: null, current: null, elapsedMs: null, queue: [] })
    live.push!({ type: 'clip.state' } as Incoming)
    await flushPromises()
    for (const label of ['shoutouts.skip', 'shoutouts.play', 'shoutouts.replay']) {
      expect(control(wrapper, t(label)).attributes('disabled'), label).toBeDefined()
    }
    expect(wrapper.text()).toContain(t('shoutouts.emptyQueue'))
  })

  it('marks a player a mode paused, and keeps play to end it', async () => {
    current = queue({ state: 'idle', sessionId: null, current: null, elapsedMs: null, queue: [], held: true })
    const wrapper = await page()
    expect(wrapper.text()).toContain(t('shoutouts.modePaused'))
    expect(control(wrapper, t('shoutouts.play')).attributes('disabled')).toBeUndefined()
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

    await wrapper.get('input[role="switch"]').setValue(false)
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/clips/settings', { body: { bufferSecs: 2, skipLabeled: false } })
  })

  it('explains the one-time OBS confirmation next to the skip switch', async () => {
    const wrapper = await page()
    const hint = wrapper.get('#so-skip-labeled-hint')
    expect(hint.text()).toBe(t('shoutouts.skipLabeledHint'))
    expect(wrapper.get('input[role="switch"]').attributes('aria-describedby')).toBe('so-skip-labeled-hint')
  })

  it('puts the switch back and says why when saving it fails', async () => {
    const wrapper = await page()
    client.PUT.mockResolvedValueOnce(fail('settings.save_failed', 500))
    await wrapper.get('input[role="switch"]').setValue(false)
    await flushPromises()
    expect(wrapper.get('.page-error').text()).toBe(t('errors.settings.save_failed'))
    expect((wrapper.get('input[role="switch"]').element as HTMLInputElement).checked).toBe(true)
  })

  it('sends a shoutout, says why Twitch refused it and lists it with its clip', async () => {
    const wrapper = await page()
    expect(wrapper.text()).toContain(t('shoutouts.emptyHistory'))
    client.POST.mockResolvedValueOnce(ok({ shoutout: shoutout({ shoutoutError: 'shoutout.cooldown' }), clipError: null }))
    history = [shoutout({ shoutoutError: 'shoutout.cooldown' })]
    await wrapper.get(`input[aria-label="${t('shoutouts.soChannel')}"]`).setValue(' @nightowl_tw ')
    await wrapper.get('form[data-shoutout]').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/shoutouts', { body: { channel: '@nightowl_tw' } })
    const summaries = toastAdd.mock.calls.map((c) => c[0].summary)
    expect(summaries).toContain(t('shoutouts.notSentReason', { reason: t('errors.shoutout.cooldown') }))
    expect(summaries).toContain(t('shoutouts.clipQueued'))

    const row = wrapper.get('[aria-labelledby="so-history"] tbody tr')
    expect(row.text()).toContain('<b>nightowl</b>')
    expect(row.text()).toContain('<i>神操作</i> · 0:30')
    expect(row.text()).toContain(t('shoutouts.notSent'))
    expect(row.find('b b, i:not([class])').exists()).toBe(false)
    await row.get('button').trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/shoutouts/{id}/replay', { params: { path: { id: 'so1' } } })
  })

  it('lists a shoutout without a clip and offers no replay for it', async () => {
    history = [shoutout({ clip: null })]
    const wrapper = await page()
    const row = wrapper.get('[aria-labelledby="so-history"] tbody tr')
    expect(row.text()).toContain(t('shoutouts.noClip'))
    expect(row.find('button').exists()).toBe(false)
  })

  it('without the shoutout permission only plays the clip and offers to add it', async () => {
    setTwitchOverview(overview([]))
    const wrapper = await page()
    expect(wrapper.get('[data-no-scope]').text()).toContain(t('shoutouts.noScope'))
    expect(button(wrapper, t('shoutouts.clipOnly'))).toBeTruthy()
    expect(wrapper.findAll('button').some((b) => b.text() === t('shoutouts.send'))).toBe(false)
  })

  it("reads this stream's SO again when a shoutout is kept or a new stream starts", async () => {
    const wrapper = await page()
    expect(wrapper.text()).not.toContain('nightowl')
    history = [shoutout({ clip: null })]
    live.push!({ type: 'clips.shoutouts' } as Incoming)
    await flushPromises()
    expect(wrapper.text()).toContain('<b>nightowl</b>')
    history = []
    live.push!({ type: 'stream.status' } as Incoming)
    await flushPromises()
    expect(wrapper.text()).not.toContain('nightowl')
  })

  it('saves the clip length and days for shoutouts', async () => {
    const wrapper = await page()
    const days = wrapper.get('#so-days')
    await days.setValue('7')
    await days.trigger('blur')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/shoutouts/settings', { body: { maxClipSecs: 60, clipDays: 7, autoOnRaid: false } })
  })

  it('keeps a pasted number of days whole', async () => {
    const wrapper = await page()
    const days = wrapper.get('#so-days')
    ;(days.element as HTMLInputElement).select()
    await days.trigger('paste', { clipboardData: { getData: () => '7.5' } })
    await days.trigger('blur')
    await flushPromises()
    // Rounded, not sent as 7.5 to a whole-number field.
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/shoutouts/settings', { body: { maxClipSecs: 60, clipDays: 8, autoOnRaid: false } })
  })

  it('saves the raid switch and marks raid shoutouts, reloading them on clip.state', async () => {
    const wrapper = await page()
    await wrapper.get('input[aria-labelledby="so-auto-raid"]').setValue(true)
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/shoutouts/settings', { body: { maxClipSecs: 60, clipDays: 90, autoOnRaid: true } })

    history = [shoutout({ raid: true })]
    live.push!({ type: 'clip.state', seq: 3 } as unknown as Incoming)
    await flushPromises()
    expect(wrapper.get('[aria-labelledby="so-history"] tbody tr').text()).toContain(t('shoutouts.raidTag'))
  })

  it('lists the moderator chat commands', async () => {
    const wrapper = await page()
    const commands = wrapper.get('[data-commands]').findAll('code').map((c) => c.text())
    expect(commands).toEqual([`!so ${t('shoutouts.account')}`, '!replay'])
  })

  it('shows why a labelled channel was skipped', async () => {
    const wrapper = await page()
    client.POST.mockResolvedValueOnce(fail('clip.content_labels', 409))
    await wrapper.get(`input[aria-label="${t('shoutouts.input')}"]`).setValue('LabelledClip')
    await wrapper.get('form[data-add-clip]').trigger('submit')
    await flushPromises()
    expect(toastAdd.mock.calls.at(-1)![0].summary).toBe(t('errors.clip.content_labels'))
  })
})
