// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { setTwitchOverview } from './status'
import { useObsSources } from './obsSources'
import { followConnection, stopWait } from './raidAfterCredits'
import RaidsPage from './RaidsPage.vue'
import { clearPicking, picking } from './scopes'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const refused = (code: string, status = 400) => Promise.resolve({ error: { code }, response: new Response(null, { status }) })
const overview = (scopes: string[]) => ({
  client_id: 'cid',
  eventsub_connected: true,
  irc_connected: false,
  scopes,
  status: { state: 'signed_in', user_id: '1', login: 'me' },
})
const ALL = ['channel:manage:raids', 'user:write:chat', 'user:read:follows']
const channel = (id: string, login: string, display_name: string, category: string, viewers: number) => ({ id, login, display_name, category, viewers })
let live: { channels: ReturnType<typeof channel>[]; excluded: number }

beforeEach(() => {
  live = { channels: [channel('88', 'nightowl_tw', '夜貓', 'Just Chatting', 32), channel('77', 'pianocat', '鋼琴貓', '', 9)], excluded: 0 }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(path === '/api/admin/raids/live' ? live : path === '/api/admin/modules' ? [] : { message: '揪團去 {頻道}！', exclude_days: 7 })) as never)
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: unknown }) => ok(init.body)) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  toastAdd.mockReset()
  setTwitchOverview(undefined)
  clearPicking()
})

/** `path`: '/raids' for what the page header says about the feature. */
async function open(scopes: string[], path = '/') {
  setTwitchOverview(overview(scopes) as never)
  const router = testRouter(['/raids', '/settings/:section'].map((path) => ({ path, component: { render: () => null } })))
  await router.push(path)
  const w = mount(RaidsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

it('keeps the message typed while the number of days is saving', async () => {
  const answers: (() => void)[] = []
  vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: object }) => {
    const body = { ...init.body }
    return new Promise((resolve) => answers.push(() => resolve({ data: body, response: new Response(null, { status: 200 }) })))
  }) as never)
  const w = await open(ALL)
  await w.get('#raid-exclude').trigger('blur')
  await flushPromises()
  await w.get('.message').setValue('走囉')
  answers[0]()
  await flushPromises()
  expect((w.get('.message').element as HTMLInputElement).value).toBe('走囉')
})

it('reads the message again before a raid that says it, and starts none while it cannot be read', async () => {
  let broken = true
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
    if (path === '/api/admin/raids/settings') return broken ? refused('twitch.sign_in_required', 409) : ok({ message: '揪團去 {頻道}！', exclude_days: 7 })
    return ok(path === '/api/admin/raids/live' ? live : [])
  }) as never)
  const post = vi.spyOn(client, 'POST').mockImplementation((() => ok({})) as never)
  const w = await open(ALL)
  expect(w.get('.load-failed span').text()).toBe(errorMessage('twitch.sign_in_required'))
  await w.get('#raid-channel').setValue('nightowl_tw')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).not.toHaveBeenCalled()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('twitch.sign_in_required') }))

  broken = false
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(w.find('.load-failed').exists()).toBe(false)
  expect(post).toHaveBeenCalledWith('/api/admin/raids', { body: { channel: 'nightowl_tw', announce: true } })
})

it('puts the days back when their box is cleared', async () => {
  const w = await open(ALL)
  const days = () => w.get<HTMLInputElement>('#raid-exclude')
  await days().setValue('')
  await days().trigger('blur')
  await flushPromises()
  expect(days().element.value).toBe('7')
  expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/raids/settings', { body: { message: '揪團去 {頻道}！', exclude_days: 7 } })
})

it('starts a raid with the chat message first, and cancels it', async () => {
  const post = vi.fn(() => ok({ display_name: '鋼琴貓', announce_error: null }))
  const del = vi.fn(() => ok())
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
  const w = await open(ALL)
  expect(w.find('.grant').exists()).toBe(false)
  expect(w.get('#raid-credits').attributes('disabled')).toBeDefined()
  expect((w.get('.message').element as HTMLInputElement).value).toBe('揪團去 {頻道}！')

  await w.get('#raid-channel').setValue(' pianocat ')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/raids', { body: { channel: 'pianocat', announce: true } })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'info', summary: t('raids.started') }))

  await w.get('#raid-announce').trigger('click')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenLastCalledWith('/api/admin/raids', { body: { channel: 'pianocat', announce: false } })

  await button(w, t('raids.cancel')).trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledWith('/api/admin/raids')
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'info', summary: t('raids.canceled') }))
})

it('says why an empty channel is not raided on Enter', async () => {
  const post = vi.fn(() => ok())
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(ALL)
  const report = vi.spyOn(w.get('#raid-channel').element as HTMLInputElement, 'reportValidity')
  await w.get('#raid-channel').trigger('keydown', { key: 'Enter' })
  expect(report).toHaveBeenCalled()
  expect(post).not.toHaveBeenCalled()
})

it('saves the message as it changes', async () => {
  const put = vi.fn(() => ok({ message: '出發 {頻道}', exclude_days: 7 }))
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const w = await open(ALL)
  await w.get('.message').trigger('focusin')
  await w.get('.message').setValue('出發 {頻道}')
  await w.get('.message').trigger('focusout')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/raids/settings', { body: { message: '出發 {頻道}', exclude_days: 7 } })
})

it('saves the message on screen before the raid posts it, and starts no raid when that save fails', async () => {
  let finish!: () => void
  const order: string[] = []
  const put = vi
    .fn()
    .mockImplementationOnce(
      (_: string, init: { body: unknown }) =>
        new Promise((resolve) => (finish = () => resolve({ data: init.body, response: new Response(null, { status: 200 }) }))),
    )
    .mockImplementation((_: string, init: { body: unknown }) => {
      order.push('put')
      return ok(init.body)
    })
  const post = vi.fn(() => {
    order.push('post')
    return ok({ display_name: '鋼琴貓', announce_error: null })
  })
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(ALL)
  await w.get('#raid-channel').setValue('pianocat')
  await w.get('.message').trigger('focusin')
  await w.get('.message').setValue('出發 {頻道}')
  await w.get('.message').trigger('focusout')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post, 'waits for the slow save').not.toHaveBeenCalled()
  finish()
  await flushPromises()
  expect(order.at(-1), 'posts after every save').toBe('post')
  expect(put).toHaveBeenLastCalledWith('/api/admin/raids/settings', { body: { message: '出發 {頻道}', exclude_days: 7 } })

  put.mockImplementationOnce(() => refused('raids.invalid_message'))
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledTimes(1)
})

it("says why Twitch refused the raid, and warns when the message did not go out", async () => {
  const post = vi.fn().mockReturnValueOnce(refused('raids.refused')).mockReturnValueOnce(ok({ display_name: '鋼琴貓', announce_error: 'chat.send_dropped' }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  const w = await open(ALL)
  await w.get('#raid-channel').setValue('pianocat')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('raids.refused') }))

  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(
    expect.objectContaining({ severity: 'warn', summary: t('raids.announceFailed', { reason: errorMessage('chat.send_dropped') }) }),
  )
})

it('disables raiding without its scope and the message without the chat one, and offers to grant them', async () => {
  const w = await open(['user:read:chat'], '/raids')
  expect(button(w, t('raids.start')).attributes('disabled')).toBeDefined()
  expect(button(w, t('raids.cancel')).attributes('disabled')).toBeDefined()
  expect(w.get('#raid-announce').attributes('disabled')).toBeDefined()
  // One notice, the page header's, asks for the feature's own permissions and the chat one together.
  expect(w.findAll('.perm')).toHaveLength(1)
  expect(w.get('.perm').text()).toContain(t('features.scopes.needed', { name: t('features.raids.name') }))
  await w.get('.perm button').trigger('click')
  expect([...picking.value!.pre].sort()).toEqual([...ALL].sort())
  clearPicking()

  const chatless = await open(['channel:manage:raids', 'user:read:follows'], '/raids')
  await chatless.get('#raid-channel').setValue('pianocat')
  expect(button(chatless, t('raids.start')).attributes('disabled')).toBeUndefined()
  expect(chatless.get('#raid-announce').attributes('disabled')).toBeDefined()
  expect(chatless.get('.message').attributes('disabled')).toBeDefined()
  expect(chatless.get('.perm').text()).toContain(t('features.scopes.needed', { name: t('raids.beforeItems.announce') }))
  await chatless.get('.perm button').trigger('click')
  expect(picking.value!.pre).toEqual(['user:write:chat'])
})

it('lists the live followed channels to choose from or pick at random', async () => {
  vi.spyOn(Math, 'random').mockReturnValue(0.9)
  const w = await open(ALL)
  const rows = w.findAll('.live li')
  expect(rows.map((r) => r.text())).toEqual([
    expect.stringContaining(t('raids.liveLine', { category: 'Just Chatting', n: 32 })),
    expect.stringContaining(t('raids.viewers', { n: 9 })),
  ])
  await rows[0]!.get('button').trigger('click')
  expect((w.get('#raid-channel').element as HTMLInputElement).value).toBe('nightowl_tw')

  await button(w, t('raids.pick')).trigger('click')
  await flushPromises()
  expect((w.get('#raid-channel').element as HTMLInputElement).value).toBe('pianocat')
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('raids.picked', { name: '鋼琴貓' }) }))
})

it('lists the live channels once the sign-in is known, which may be after the page opens', async () => {
  const w = await open([])
  expect(w.text()).not.toContain('夜貓')
  setTwitchOverview(overview(ALL) as never)
  await flushPromises()
  expect(w.text()).toContain('夜貓')
})

it('takes the live channels away with the sign-in, also those still being read', async () => {
  const w = await open(ALL)
  expect(w.text()).toContain('夜貓')
  setTwitchOverview(overview([]) as never)
  await flushPromises()
  expect(w.text()).not.toContain('夜貓')
  expect(w.find('.empty').exists()).toBe(false)

  let arrive!: () => void
  vi.mocked(client.GET).mockImplementationOnce((() => new Promise((resolve) => (arrive = () => resolve({ data: live, response: new Response(null, { status: 200 }) })))) as never)
  setTwitchOverview(overview(ALL) as never)
  await flushPromises()
  setTwitchOverview(overview([]) as never)
  await flushPromises()
  arrive()
  await flushPromises()
  expect(w.text()).not.toContain('夜貓')
})

it('reads the live channels again when asked after a failure', async () => {
  const get = vi.mocked(client.GET)
  const reads = get.getMockImplementation()!
  get.mockImplementation(((path: string, init: never) => (path === '/api/admin/raids/live' ? refused('internal', 500) : (reads as (...a: unknown[]) => never)(path, init))) as never)
  const w = await open(ALL)
  expect(w.get('.load-failed span').text()).toBe(errorMessage('internal'))
  get.mockImplementation(reads)
  await w.get('.load-failed button').trigger('click')
  await flushPromises()
  expect(w.find('.load-failed').exists()).toBe(false)
  expect(w.text()).toContain('夜貓')
})

it('says when nobody is live, and when everyone live was raided lately', async () => {
  live = { channels: [], excluded: 0 }
  expect((await open(ALL)).get('.empty').text()).toBe(t('raids.noneLive'))
  live = { channels: [], excluded: 2 }
  const w = await open(ALL)
  expect(w.get('.empty').text()).toBe(t('raids.allExcluded', { n: 2 }))
  await button(w, t('raids.pick')).trigger('click')
  await flushPromises()
  expect((w.get('#raid-channel').element as HTMLInputElement).value).toBe('')
})

it('disables the list without the follows scope', async () => {
  const get = vi.mocked(client.GET)
  const w = await open(['channel:manage:raids', 'user:write:chat'], '/raids')
  expect(get).not.toHaveBeenCalledWith('/api/admin/raids/live')
  // The page header's notice says why the list is empty.
  expect(w.find('.empty').exists()).toBe(false)
  expect(button(w, t('raids.pick')).attributes('disabled')).toBeDefined()
  expect(w.get('.perm').text()).toContain(t('features.scopes.needed', { name: t('features.raids.name') }))
})

it('plays 片尾名單 first and raids once it has rolled, or not at all when canceled before then', async () => {
  vi.useFakeTimers()
  try {
    // The credits overlay is in OBS; 1 raider makes a 8.4 s roll.
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      ok(
        path === '/api/admin/obs/sources'
          ? { connected: true, live_scene: null, sources: [{ overlay: '/overlay/credits/', scenes: ['結尾'] }] }
          : path === '/api/admin/raids/live'
            ? live
            : { message: '揪團去 {頻道}！', exclude_days: 7 },
      )) as never)
    const played = { startedAt: '', endedAt: null, total: 1, raids: [{ name: 'nightowl_tw', value: 12 }], subs: [], bits: [], follows: [], redemptions: [], songs: [], chatters: [] }
    // The raid request answers only on release(), so the test can act while it is out.
    let release = () => {}
    const post = vi.fn((path: string) =>
      path === '/api/admin/credits/play'
        ? ok(played)
        : new Promise((resolve) => (release = () => resolve(ok({ display_name: '鋼琴貓', announce_error: null })))),
    )
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    const del = vi.spyOn(client, 'DELETE')
    useObsSources(true)
    const w = await open(ALL)
    expect(w.text()).not.toContain(t('raids.creditsNotInObs'))
    await w.get('#raid-channel').setValue('pianocat')
    await w.get('#raid-credits').setValue(true)
    await button(w, t('raids.start')).trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/credits/play', { body: { mode: 'end' } })
    expect(post, 'waits for the roll').not.toHaveBeenCalledWith('/api/admin/raids', expect.anything())
    expect(w.get('.waiting').text()).toBe(t('raids.waiting', { name: 'pianocat' }))
    await vi.advanceTimersByTimeAsync(8_400)
    expect(post).toHaveBeenCalledWith('/api/admin/raids', { body: { channel: 'pianocat', announce: true } })
    // While the raid request is out, a cancel would race it and a second start would raid twice.
    expect(button(w, t('raids.cancel')).attributes('disabled')).toBeDefined()
    expect(button(w, t('raids.start')).attributes('disabled')).toBeDefined()
    await button(w, t('raids.cancel')).trigger('click')
    await flushPromises()
    expect(del).not.toHaveBeenCalled()
    release()
    await flushPromises()
    expect(w.find('.waiting').exists()).toBe(false)
    expect(button(w, t('raids.start')).attributes('disabled')).toBeUndefined()

    post.mockClear()
    await button(w, t('raids.start')).trigger('click')
    await flushPromises()
    await button(w, t('raids.cancel')).trigger('click')
    await vi.advanceTimersByTimeAsync(10_000)
    expect(post).not.toHaveBeenCalledWith('/api/admin/raids', expect.anything())
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('raids.waitCanceled') }))

    // An emergency stop while the credits are still being asked for: no wait begins.
    let play = () => {}
    post.mockImplementationOnce(() => new Promise((resolve) => (play = () => resolve(ok(played)))))
    post.mockClear()
    toastAdd.mockClear()
    await button(w, t('raids.start')).trigger('click')
    await flushPromises()
    stopWait()
    play()
    await flushPromises()
    expect(w.find('.waiting').exists()).toBe(false)
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('raids.waitCanceled') }))
    await vi.advanceTimersByTimeAsync(10_000)
    expect(post).not.toHaveBeenCalledWith('/api/admin/raids', expect.anything())

    // Without the socket that tells of a stop, no wait begins, and only the cancel is said.
    followConnection(false)
    toastAdd.mockClear()
    try {
      await button(w, t('raids.start')).trigger('click')
      await flushPromises()
      expect(w.find('.waiting').exists()).toBe(false)
      expect(toastAdd.mock.calls.map(([m]) => m.summary)).toEqual([t('raids.waitCanceled')])
    } finally {
      followConnection(true)
    }
  } finally {
    vi.useRealTimers()
  }
})

it('shows the saved days again after a refusal, though the message was changed since', async () => {
  let refuse = () => {}
  vi.spyOn(client, 'PUT').mockImplementation((() => new Promise((resolve) => (refuse = () => resolve(refused('raids.invalid'))))) as never)
  const w = await open(ALL)
  const days = () => w.get<HTMLInputElement>('#raid-exclude')
  await days().setValue('9')
  await days().trigger('blur')
  await flushPromises()
  await w.get('.message').setValue('走囉')
  refuse()
  await flushPromises()
  expect(days().element.value).toBe('7')
  expect((w.get('.message').element as HTMLInputElement).value).toBe('走囉')
})

it('says when the credits overlay is not in OBS and raids straight away', async () => {
  const post = vi.fn(() => ok({ display_name: '鋼琴貓', announce_error: null }))
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  useObsSources(true) // OBS not connected: the list cannot be in it
  const w = await open(ALL)
  expect(w.text()).toContain(t('raids.creditsNotInObs'))
  expect(w.get('#raid-credits').attributes('disabled')).toBeDefined()
  await w.get('#raid-channel').setValue('pianocat')
  await button(w, t('raids.start')).trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledTimes(1)
  expect(post).toHaveBeenCalledWith('/api/admin/raids', expect.anything())
})

it('keeps the message typed while the saved settings are read again after a refusal', async () => {
  vi.spyOn(client, 'PUT').mockImplementation((() => refused('raids.invalid')) as never)
  const w = await open(ALL)
  let answer = () => {}
  vi.spyOn(client, 'GET').mockImplementation((() => new Promise((resolve) => (answer = () => resolve(ok({ message: '舊的', exclude_days: 7 }))))) as never)
  await w.get('.message').setValue('')
  await w.get('.message').trigger('change')
  await flushPromises()
  await w.get('.message').setValue('走囉')
  answer()
  await flushPromises()
  expect((w.get('.message').element as HTMLInputElement).value).toBe('走囉')
})
