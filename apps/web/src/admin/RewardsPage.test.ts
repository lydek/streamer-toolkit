// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import RewardsPage from './RewardsPage.vue'
import { setTwitchOverview } from './status'
import { testRouter } from './testRouter'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const refused = (code: string, status = 403) => Promise.resolve({ error: { code }, response: new Response(null, { status }) })

const reward = (id: string, title: string, manageable: boolean, more: object = {}) => ({
  id,
  title,
  prompt: '',
  cost: 1000,
  background_color: '#9146FF',
  is_enabled: true,
  is_paused: false,
  is_user_input_required: false,
  skip_queue: false,
  cooldown_seconds: null,
  max_per_stream: null,
  max_per_user_per_stream: null,
  manageable,
  ...more,
})
const GETS: Record<string, unknown> = {
  '/api/admin/rewards': [
    reward('r-own', '喝水提醒', true, { cooldown_seconds: 600, max_per_user_per_stream: 3, is_paused: true }),
    reward('r-dash', 'Hydrate!', false),
  ],
  '/api/admin/checkin/settings': { reward_id: 'r-own' },
  '/api/admin/song-rules': { rules: { reward_id: 'r-own', random_reward_id: 'r-gone' } },
  '/api/admin/avatar/interactions': [
    { id: 'i1', name: '砸鐵砧', steps: [], triggers: [{ kind: 'reward', reward_id: 'r-own', title: '喝水提醒' }] },
    { id: 'i2', name: '轉圈', steps: [], triggers: [{ kind: 'follow' }] },
  ],
  '/api/admin/counters': [],
  '/api/admin/sounds': { sounds: [{ id: 's1', label: '喝水' }], slots: { 'reward.r-own': 's1' } },
  '/api/admin/screen-tools/media': [{ id: 'm1', title: '驚嚇' }],
  '/api/admin/screen-tools/media-rules': [{ reward_id: 'r-own', media_id: 'm1', position: 'center' }],
}
let patch: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(GETS[path])) as never)
  patch = vi.fn(() => ok())
  vi.spyOn(client, 'PATCH').mockImplementation(patch as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
  toastAdd.mockReset()
  setTwitchOverview(undefined)
})

const signIn = () =>
  setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: [], status: { state: 'signed_in', user_id: '1', login: 'me' } })

async function open() {
  const w = mount(RewardsPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const row = (w: Awaited<ReturnType<typeof open>>, id: string) => w.get(`[data-reward="${id}"]`)

it('lists the rewards, what uses each, and leaves those made in the Twitch dashboard read-only', async () => {
  const w = await open()
  const own = row(w, 'r-own')
  expect(own.text()).toContain(t('rewards.minutes', { n: 10 }))
  expect(own.text()).toContain(t('rewards.perUser', { n: 3 }))
  expect(own.findAll('.used span').map((s) => s.text())).toEqual([
    t('rewards.used.checkin'),
    t('rewards.used.songs'),
    t('rewards.used.avatar', { name: '砸鐵砧' }),
    t('rewards.used.sound', { name: '喝水' }),
    t('rewards.used.media', { name: '驚嚇' }),
  ])
  expect(own.get('[role="combobox"]').text()).toBe(t('rewards.state.paused'))
  const dash = row(w, 'r-dash')
  expect(dash.text()).toContain(t('rewards.readOnly'))
  expect(dash.text()).toContain(t('rewards.dashboardOnly'))
  expect(dash.text()).toContain(t('rewards.unused'))
  expect(dash.find('[role="combobox"]').exists()).toBe(false)
})

const pick = async (w: Awaited<ReturnType<typeof open>>, state: 'on' | 'paused' | 'off') => {
  row(w, 'r-own').findComponent({ name: 'Select' }).vm.$emit('update:modelValue', state)
  await flushPromises()
}

it('turns one of its own rewards on, pauses it or turns it off on Twitch, and says why Twitch refused', async () => {
  const w = await open()
  const body = () => patch.mock.lastCall![1].body
  await pick(w, 'on')
  expect(patch).toHaveBeenCalledWith('/api/admin/rewards/{id}', { params: { path: { id: 'r-own' } }, body: { is_enabled: true, is_paused: false } })
  await pick(w, 'paused')
  expect(body()).toEqual({ is_enabled: true, is_paused: true })

  patch.mockImplementation(() => refused('twitch.scope_required'))
  await pick(w, 'off')
  expect(patch).toHaveBeenLastCalledWith('/api/admin/rewards/{id}', { params: { path: { id: 'r-own' } }, body: { is_enabled: false } })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.twitch.scope_required') }))
})

it('puts the state back when Twitch refuses the change', async () => {
  let answer!: (r: unknown) => void
  patch.mockImplementation(() => new Promise((resolve) => (answer = resolve)))
  const w = await open()
  const shown = () => row(w, 'r-own').get('[role="combobox"]').text()
  await pick(w, 'off')
  // Shown at once; a second pick waits for the answer to the first.
  expect(shown()).toBe(t('rewards.state.off'))
  await pick(w, 'on')
  expect(patch).toHaveBeenCalledTimes(1)
  answer(await refused('twitch.scope_required'))
  await flushPromises()
  expect(shown()).toBe(t('rewards.state.paused'))
})

it('locks each reward on its own while its change is saved', async () => {
  const answers: ((r: unknown) => void)[] = []
  patch.mockImplementation(() => new Promise((resolve) => answers.push(resolve)))
  const was = GETS['/api/admin/rewards']
  GETS['/api/admin/rewards'] = [reward('r-own', '喝水提醒', true), reward('r-two', '伸展', true)]
  const w = await open()
  const select = (id: string) => row(w, id).findComponent({ name: 'Select' })
  const locked = () => ['r-own', 'r-two'].map((id) => select(id).props('disabled'))
  for (const id of ['r-own', 'r-two']) select(id).vm.$emit('update:modelValue', 'off')
  await flushPromises()
  expect(patch).toHaveBeenCalledTimes(2)
  expect(locked()).toEqual([true, true])
  answers[0]!(await ok())
  await flushPromises()
  expect(locked()).toEqual([false, true])
  answers[1]!(await ok())
  await flushPromises()
  expect(locked()).toEqual([false, false])
  GETS['/api/admin/rewards'] = was
})

describe('adding, editing and deleting', () => {
  beforeAll(() => {
    // jsdom has no modal dialogs.
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
    HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
      this.open = false
      this.dispatchEvent(new Event('close'))
    }
  })
  const button = (w: Awaited<ReturnType<typeof open>>, label: string) => w.findAll('button').find((b) => b.text() === label)!

  it('adds a reward, refusing a title already on the channel before sending', async () => {
    const post = vi.fn(() => ok({ id: 'r-new' }))
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    const w = await open()
    await button(w, t('rewards.add')).trigger('click')
    await w.get('#rwd-name').setValue('hydrate!')
    await w.get('#rwd-cost').setValue('200')
    await w.get('#rwd-cost').trigger('blur')
    expect(w.text()).toContain(t('rewards.dialog.titleTaken'))
    expect((w.get('#rwd-name').element as HTMLInputElement).validationMessage).toBe(t('rewards.dialog.titleTaken'))
    await w.get('#rwd-form').trigger('submit')
    expect(post).not.toHaveBeenCalled()

    await w.get('#rwd-name').setValue('丟枕頭')
    await w.get('#rwd-form').trigger('submit')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/rewards', {
      body: {
        title: '丟枕頭', prompt: '', cost: 200, background_color: '#9146FF', is_user_input_required: false,
        skip_queue: false, cooldown_seconds: 0, max_per_stream: 0, max_per_user_per_stream: 0,
      },
    })
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('rewards.dialog.added') }))
  })

  it('edits one of its own rewards, and deletes it after saying what uses it', async () => {
    const del = vi.fn(() => ok())
    vi.spyOn(client, 'DELETE').mockImplementation(del as never)
    const w = await open()
    expect(w.find(`[aria-label="${t('rewards.editLabel', { name: 'Hydrate!' })}"]`).exists()).toBe(false)
    await w.get(`[aria-label="${t('rewards.editLabel', { name: '喝水提醒' })}"]`).trigger('click')
    expect((w.get('#rwd-name').element as HTMLInputElement).value).toBe('喝水提醒')
    await w.get('#rwd-prompt').setValue('提醒主播喝水')
    await w.get('#rwd-form').trigger('submit')
    await flushPromises()
    expect(patch).toHaveBeenCalledWith('/api/admin/rewards/{id}', {
      params: { path: { id: 'r-own' } },
      body: expect.objectContaining({ title: '喝水提醒', prompt: '提醒主播喝水', cooldown_seconds: 600, max_per_user_per_stream: 3 }),
    })

    await w.get(`[aria-label="${t('rewards.editLabel', { name: '喝水提醒' })}"]`).trigger('click')
    await button(w, t('rewards.dialog.delete')).trigger('click')
    expect(w.get('.reward-dialog ul').text()).toContain(t('rewards.used.checkin'))
    await button(w, t('rewards.dialog.delete')).trigger('click')
    await flushPromises()
    expect(del).toHaveBeenCalledWith('/api/admin/rewards/{id}', { params: { path: { id: 'r-own' } } })
  })

  it('says a refusal in a toast once its dialog is closed', async () => {
    let answer!: (r: unknown) => void
    patch.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)))
    const w = await open()
    await w.get(`[aria-label="${t('rewards.editLabel', { name: '喝水提醒' })}"]`).trigger('click')
    await w.get('#rwd-form').trigger('submit')
    ;(w.get('.reward-dialog').element as HTMLDialogElement).close()
    answer(await refused('internal', 500))
    await flushPromises()
    expect(w.find('.reward-dialog [role="alert"]').exists()).toBe(false)
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('internal') }))
  })

  it('cannot add one past Twitch’s 50 rewards', async () => {
    const many = Array.from({ length: 50 }, (_, i) => reward(`r-${i}`, `獎勵 ${i}`, false))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(path === '/api/admin/rewards' ? many : GETS[path])) as never)
    const w = await open()
    expect(button(w, t('rewards.add')).attributes('disabled')).toBeDefined()
    expect(w.text()).toContain(t('rewards.full', { max: 50 }))
  })
})

describe('taking over a reward made in the Twitch dashboard', () => {
  beforeAll(() => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
  })

  it('asks for a new name, then says what still uses the original', async () => {
    const post = vi.fn(() => ok({ id: 'r-new', moved: ['checkin'], not_moved: ['sound'], pause_failed: true }))
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    const w = await open()
    await row(w, 'r-dash').get('button').trigger('click')
    expect(w.get('#tk-title').text()).toBe(t('rewards.takeover.title', { name: 'Hydrate!' }))
    // Prefilled with the original's name, which Twitch would refuse.
    expect((w.get('#tk-name').element as HTMLInputElement).value).toBe('Hydrate!')
    expect(w.get('#tk-help').text()).toBe(t('rewards.takeover.help'))
    const refused = () => (w.get('#tk-name').element as HTMLInputElement).validationMessage
    expect(refused()).toBe(t('rewards.takeover.sameName'))
    await w.get('#tk-name').setValue('喝水提醒')
    // Another reward's name, typed: now the line says why it is refused.
    expect(w.get('#tk-help').text()).toBe(t('rewards.takeover.sameName'))
    expect(refused()).toBe(t('rewards.takeover.sameName'))

    await w.get('#tk-name').setValue('Hydrate! 2')
    await w.get('#tk-form').trigger('submit')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/rewards/{id}/takeover', { params: { path: { id: 'r-dash' } }, body: { title: 'Hydrate! 2' } })
    expect(toastAdd).toHaveBeenCalledWith(
      expect.objectContaining({ severity: 'warn', summary: t('rewards.takeover.partly', { name: 'Hydrate!', uses: t('rewards.takeover.uses.sound') }) }),
    )
    // The original was paused but the new one is not: viewers can redeem it now, so it says so.
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'warn', summary: t('rewards.takeover.notPaused', { name: 'Hydrate! 2' }) }))
  })

  it('names the reward it made, whatever is typed before the answer', async () => {
    let answer = () => {}
    vi.spyOn(client, 'POST').mockImplementation((() =>
      new Promise((resolve) => (answer = () => resolve(ok({ id: 'r-new', moved: [], not_moved: [], pause_failed: true }) as never)))) as never)
    const w = await open()
    await row(w, 'r-dash').get('button').trigger('click')
    await w.get('#tk-name').setValue('Hydrate! 2')
    await w.get('#tk-form').trigger('submit')
    await w.get('#tk-name').setValue('Hydrate! 3')
    answer()
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('rewards.takeover.notPaused', { name: 'Hydrate! 2' }) }))
  })
})

describe('opened from the home drawer’s 新增獎勵 (?new=1)', () => {
  beforeAll(() => {
    HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
      this.open = true
    }
  })
  async function openAt(path: string) {
    const router = testRouter()
    await router.push(path)
    const w = mount(RewardsPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    return { w, router }
  }
  const dialogOpen = (w: Awaited<ReturnType<typeof open>>) => (w.get('dialog.reward-dialog').element as HTMLDialogElement).open

  it('opens the add dialog once the list is read, focused from the add button, and drops the query', async () => {
    const { w, router } = await openAt('/rewards?new=1')
    expect(dialogOpen(w)).toBe(true)
    expect(router.currentRoute.value.query).toEqual({})
  })

  it('does not open it for another value, when the channel is full, or when the list cannot be read', async () => {
    expect(dialogOpen((await openAt('/rewards?new=yes')).w)).toBe(false)
    const fifty = Array.from({ length: 50 }, (_, i) => reward(`r${i}`, `R${i}`, true))
    vi.spyOn(client, 'GET').mockImplementation(((path: string) => ok(path === '/api/admin/rewards' ? fifty : GETS[path])) as never)
    expect(dialogOpen((await openAt('/rewards?new=1')).w)).toBe(false)
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      path === '/api/admin/rewards' ? refused('twitch.scope_required') : ok(GETS[path])) as never)
    const failed = (await openAt('/rewards?new=1')).w
    expect(dialogOpen(failed)).toBe(false)
    expect(failed.text()).toContain(t('errors.twitch.scope_required'))
  })
})

it('shows the reward used for random requests', async () => {
  GETS['/api/admin/song-rules'] = { rules: { reward_id: null, random_reward_id: 'r-own' } }
  try {
    const w = await open()
    expect(row(w, 'r-own').findAll('.used span').map((s) => s.text())).toContain(t('rewards.used.random_song'))
  } finally {
    GETS['/api/admin/song-rules'] = { rules: { reward_id: 'r-own', random_reward_id: 'r-gone' } }
  }
})

it('reads the rewards again once Twitch is signed in, clearing the error', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    path === '/api/admin/rewards' ? refused('twitch.sign_in_required') : ok(GETS[path])) as never)
  const w = await open()
  expect(w.get('[role="alert"] > span').text()).toBe(t('errors.twitch.sign_in_required'))
  expect(w.get('[role="alert"] button').text()).toBe(t('loadFailed.retry'))
  get.mockImplementation(((path: string) => ok(GETS[path])) as never)
  signIn()
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  expect(w.find('[data-reward="r-own"]').exists()).toBe(true)
})

it('names every sound of a reward that has several', async () => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/sounds'
        ? { sounds: [{ id: 's1', label: '喝水' }, { id: 's2', label: '鼓掌' }], slots: { 'reward.r-own': ['s1', 's2'] } }
        : GETS[path],
    )) as never)
  const w = await open()
  expect(row(w, 'r-own').text()).toContain(t('rewards.used.sound', { name: '喝水' }))
  expect(row(w, 'r-own').text()).toContain(t('rewards.used.sound', { name: '鼓掌' }))
})

it('in dev mode opens a reward’s drawer, drawn ahead of the Host: an action taken off there is saved nowhere', async () => {
  vi.stubEnv('MODE', 'development')
  const writes = (['PUT', 'POST', 'DELETE'] as const).map((method) => vi.spyOn(client, method).mockImplementation((() => ok()) as never))
  const w = await open()
  const own = row(w, 'r-own')
  expect(own.find('.used').exists()).toBe(false)
  expect(own.get('.count').text()).toBe(t('rewards.drawer.count', { count: 5 }))
  await own.get('button.name').trigger('click')
  await flushPromises()
  const drawer = w.get('.reward-drawer')
  expect(drawer.findAll('[data-binding]')).toHaveLength(5)
  await drawer.get('[data-binding="r-own:checkin"] button[aria-expanded]').trigger('click')
  await drawer.findAll('button').find((b) => b.text() === t('rewards.drawer.unbind'))!.trigger('click')
  await flushPromises()
  expect(own.get('.count').text()).toBe(t('rewards.drawer.count', { count: 4 }))
  for (const write of [patch, ...writes]) expect(write).not.toHaveBeenCalled()
})

it('in dev mode puts the picker for a new action back to its prompt once the action is added', async () => {
  vi.stubEnv('MODE', 'development')
  const w = await open()
  await row(w, 'r-own').get('button.name').trigger('click')
  await flushPromises()
  const drawer = w.get('.reward-drawer')
  // A counter can be bound more than once, so it stays among the options.
  for (const count of [6, 7]) {
    await drawer.get('.add .p-select').trigger('click')
    await flushPromises()
    const option = drawer.findAll('.add [role="option"]').find((o) => o.text() === t('rewards.drawer.kind.counter'))!
    await option.trigger('mousedown')
    await option.trigger('click')
    await flushPromises()
    expect(drawer.findAll('[data-binding]')).toHaveLength(count)
    expect(drawer.get('.add .p-select-label').text()).toBe(t('rewards.drawer.add'))
  }
})

it('in dev mode tells a reward’s sound combos from its sounds', async () => {
  vi.stubEnv('MODE', 'development')
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/sounds'
        ? { sounds: [{ id: 's1', kind: 'file', label: '喝水' }, { id: 'c1', kind: 'combo', label: '連拍三下', steps: [] }], slots: { 'reward.r-own': ['s1', 'c1'] } }
        : GETS[path],
    )) as never)
  const w = await open()
  await row(w, 'r-own').get('button.name').trigger('click')
  await flushPromises()
  const binding = (id: string) => w.get(`.reward-drawer [data-binding="r-own:sound:${id}"]`)
  expect(binding('s1').get('b').text()).toBe(t('rewards.drawer.kind.sound'))
  expect(binding('c1').get('b').text()).toBe(t('rewards.drawer.kind.soundCombo'))
  expect(binding('c1').text()).toContain('連拍三下')
})

it('in dev mode names the pickers of the drawer, and its state takes no second pick while one saves', async () => {
  vi.stubEnv('MODE', 'development')
  const w = await open()
  await row(w, 'r-own').get('button.name').trigger('click')
  await flushPromises()
  const drawer = w.get('.reward-drawer')
  await drawer.get('[data-binding="r-own:media"] button[aria-expanded]').trigger('click')
  expect(drawer.get('[data-binding="r-own:media"] [role="combobox"]').attributes('aria-label')).toBe(t('rewards.drawer.choose.media'))

  let saved!: (answer: unknown) => void
  patch.mockReturnValue(new Promise((resolve) => (saved = resolve)))
  const state = () => drawer.get(`[role="combobox"][aria-label="${t('rewards.state.heading')}"]`)
  await state().trigger('click')
  await flushPromises()
  const off = drawer.findAll('.state [role="option"]').find((o) => o.text() === t('rewards.state.off'))!
  await off.trigger('mousedown')
  await off.trigger('click')
  await flushPromises()
  expect(patch).toHaveBeenCalledOnce()
  expect(state().attributes('aria-disabled')).toBe('true')
  saved(await ok())
  await flushPromises()
  expect(state().attributes('aria-disabled')).toBe('false')
})
