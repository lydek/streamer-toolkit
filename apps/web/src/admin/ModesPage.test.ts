// @vitest-environment jsdom
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { shallowRef } from 'vue'
import { errorMessage, i18n } from '../i18n'
import type { Schemas } from './api'
import ModesPage from './ModesPage.vue'
import { setObsConnected } from './status'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn(), PUT: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
const live = vi.hoisted(() => ({ state: undefined as undefined | { value: unknown }, push: undefined as undefined | ((msg: unknown) => void) }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: (_: number, onMessage: (msg: unknown) => void) => {
    live.push = onMessage
    return live.state
  },
}))

const t = i18n.global.t
const ok = (data?: unknown) => ({ data, response: new Response(null, { status: 200 }) })

const item = (source: string, enabled = true, children?: Schemas['SceneItem'][]): Schemas['SceneItem'] => ({
  id: 1,
  source,
  enabled,
  locked: false,
  kind: children ? 'group' : 'browser_source',
  children,
})
const input = (name: string, global: boolean): Schemas['Input'] => ({ name, muted: false, volumeDb: 0, monitor: 'off', global, scenes: [] })
const obs = (): Schemas['StreamingState'] => ({
  scene: 'Sing',
  scenes: [
    // Two items share a name: they are one row.
    { name: 'Sing', items: [item('Chat'), item('Chat'), item('Cameras', true, [item('Face')])] },
    { name: 'Talk', items: [item('Chat')] },
  ],
  inputs: [input('Mic', true), input('Desktop', true), input('Game', false)],
  streaming: false,
  recording: false,
  studioMode: false,
  preview: null,
  transitions: [],
  transition: null,
})
const mode = (over: Partial<Schemas['Mode']> = {}): Schemas['Mode'] => ({
  id: 'm1',
  name: 'Singing',
  icon: 'microphone',
  scene: 'Sing',
  sources: [],
  audio: [],
  music: null,
  break_card: null,
  chat: null,
  clips: null,
  rewards: null,
  ...over,
})

let saved: Schemas['Mode'][]
let active: string | null
let modules: Schemas['ModuleState'][]

beforeAll(() => {
  // jsdom has no <dialog> methods and no matchMedia (OpenVue's Select reads it).
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})

let wrapper: VueWrapper | undefined
afterEach(() => {
  wrapper?.unmount()
  wrapper = undefined
  setObsConnected(undefined)
})

beforeEach(() => {
  saved = []
  active = null
  modules = []
  toastAdd.mockClear()
  client.POST.mockReset().mockResolvedValue(ok({ failed: [] }))
  live.state = shallowRef({ status: 'open', lastSeq: 0, obsState: obs() })
  setObsConnected(true)
  client.GET.mockReset().mockImplementation(async (path: string) =>
    ok(
      {
        '/api/admin/modes': { modes: saved, active },
        '/api/admin/music': { playlists: [{ id: 'p1', name: 'Chill', tracks: [] }] },
        '/api/admin/mixer/mic': { input: null },
        '/api/admin/modules': modules,
      }[path] ?? null,
    ),
  )
  client.PUT.mockReset().mockImplementation(async (_: string, { body }: { body: Schemas['Mode'][] }) => {
    saved = body.map((m, i) => ({ ...m, id: m.id || `new${i}` }))
    return ok({ modes: saved, active })
  })
})

async function page() {
  const router = testRouter([{ path: '/modes', component: ModesPage }])
  await router.push('/modes')
  wrapper = mount({ template: '<RouterView />' }, { attachTo: document.body, global: { plugins: [router, i18n, OpenVue] } })
  await flushPromises()
  return wrapper
}

const button = (w: VueWrapper, label: string) => w.findAll('button').find((b) => b.text() === label)!
const select = (w: VueWrapper, label: string) => w.findAllComponents(Select).find((s) => s.props('ariaLabel') === label)!
const buttons = (w: VueWrapper, name: string) => w.findAllComponents(SelectButton).filter((s) => s.attributes('aria-label') === name)
const shown = (w: VueWrapper, name: string) => buttons(w, name)[0]!
const submit = async (w: VueWrapper) => {
  await w.get('#mode-form').trigger('submit')
  await flushPromises()
}

describe('模式', () => {
  it('does not let a late 擷取 overwrite a mode opened for editing meanwhile', async () => {
    saved = [mode()]
    let mic = () => {}
    const answer = client.GET.getMockImplementation()!
    client.GET.mockImplementation((path: string) =>
      path === '/api/admin/mixer/mic' ? new Promise((done) => (mic = () => done(ok({ input: 'Mic' })))) : answer(path),
    )
    const w = await page()
    await button(w, t('modes.fromObs')).trigger('click')
    const late = mic
    await button(w, t('modes.edit')).trigger('click')
    late()
    await flushPromises()
    expect((w.get('#mode-name').element as HTMLInputElement).value).toBe('Singing')
  })

  it('starts empty and saves only what was chosen', async () => {
    const w = await page()
    expect(w.get('.tbl-wrap > .empty').text(), 'on a card, as every empty list').toBe(t('modes.empty'))
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('  Singing ')
    shown(w, 'Chat').vm.$emit('update:modelValue', 'off')
    select(w, 'Mic').vm.$emit('update:modelValue', 'on')
    select(w, 'Desktop').vm.$emit('update:modelValue', 'mute')
    select(w, t('modules.names.bgm')).vm.$emit('update:modelValue', 'p1')
    await flushPromises()
    await w.get(`input[aria-label="${t('modes.volumeOf', { name: 'Mic' })}"]`).setValue('-12')
    await submit(w)
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/modes', {
      body: [
        {
          id: '',
          name: 'Singing',
          icon: 'microphone',
          scene: 'Sing',
          sources: [{ group: null, name: 'Chat', shown: false }],
          audio: [
            { input: 'Mic', volume_db: -12 },
            { input: 'Desktop', volume_db: null },
          ],
          music: { action: 'play', playlist: 'p1', name: 'Chill' },
          break_card: null,
          chat: null,
          clips: null,
          rewards: null,
        },
      ],
    })
    expect(w.get('.grid').text()).toContain('隱藏 1 個來源')
    expect(w.get('.grid').text()).toContain('Mic −12 dB · Desktop 靜音 · 背景音樂「Chill」')
  })

  it('saves the break card and the message, and greys the card while 畫面工具 is off', async () => {
    saved = [mode({ break_card: { action: 'show', minutes: 10 }, chat: 'brb' })]
    const w = await page()
    expect(w.get('.grid').text()).toContain(t('modes.line.cardShow', { n: 10 }))
    expect(w.get('.grid').text()).toContain(t('modes.line.chat', { text: 'brb' }))
    await w.get('button.edit').trigger('click')
    await flushPromises()
    const field = (label: string) => w.get(`input[aria-label="${label}"]`)
    await field(t('modes.minutesLabel')).setValue('5')
    await field(t('modes.chatText')).setValue(' back soon ')
    await submit(w)
    expect(saved[0]).toMatchObject({ break_card: { action: 'show', minutes: 5 }, chat: 'back soon' })

    await w.get('button.edit').trigger('click')
    await flushPromises()
    select(w, t('modes.rest')).vm.$emit('update:modelValue', 'off')
    await w.get('#mode-chat').setValue(false)
    await submit(w)
    expect(saved[0]).toMatchObject({ break_card: { action: 'hide' }, chat: null })
  })

  it('saves what it pauses, and says so on its card', async () => {
    saved = [mode({ clips: 'resume' })]
    const w = await page()
    expect(w.get('.grid').text()).toContain(t('modes.line.clips.resume'))
    await w.get('button.edit').trigger('click')
    await flushPromises()
    expect(select(w, t('modes.clips')).props('modelValue')).toBe('on')
    select(w, t('modes.clips')).vm.$emit('update:modelValue', 'off')
    select(w, t('modes.rewards')).vm.$emit('update:modelValue', 'on')
    await submit(w)
    expect(saved[0]).toMatchObject({ clips: 'pause', rewards: 'resume' })
  })

  it('greys the break card while 畫面工具 is off, keeping the saved choice', async () => {
    saved = [mode({ break_card: { action: 'hide' } })]
    modules = [{ id: 'screen-tools', enabled: false } as Schemas['ModuleState']]
    const { reloadModules } = await import('./features')
    await reloadModules()
    const w = await page()
    await w.get('button.edit').trigger('click')
    await flushPromises()
    expect(select(w, t('modes.rest')).props()).toMatchObject({ modelValue: 'off', disabled: true })
    await submit(w)
    expect(saved[0]!.break_card).toEqual({ action: 'hide' })
    modules = []
    await reloadModules()
  })

  it('lists a same-named source once and keeps each scene’s choices while open', async () => {
    const w = await page()
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    expect(buttons(w, 'Chat')).toHaveLength(1)
    shown(w, 'Chat').vm.$emit('update:modelValue', 'on')
    select(w, t('mixer.scene')).vm.$emit('update:modelValue', 'Talk')
    await flushPromises()
    expect(shown(w, 'Chat').props('modelValue')).toBe('keep')
    select(w, t('mixer.scene')).vm.$emit('update:modelValue', 'Sing')
    await flushPromises()
    expect(shown(w, 'Chat').props('modelValue')).toBe('on')
  })

  it('flags what is gone and keeps it when only other fields change', async () => {
    saved = [
      mode({
        scene: 'Sing',
        sources: [{ group: 'Cameras', name: 'Old cam', shown: true }],
        audio: [{ input: 'Old mic', volume_db: null }],
        music: { action: 'play', playlist: 'gone', name: 'Old list' },
      }),
    ]
    const w = await page()
    const card = w.get('.grid').text()
    for (const [kind, name] of [['source', 'Old cam'], ['input', 'Old mic'], ['playlist', 'Old list']])
      expect(card).toContain(t(`modes.missing.${kind}`, { name }))
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    expect(shown(w, t('modes.goneLabel', { name: 'Cameras／Old cam' })).props('modelValue')).toBe('on')
    await w.get('#mode-name').setValue('Renamed')
    await submit(w)
    expect(client.PUT.mock.calls[0]![1].body[0]).toEqual({ ...saved[0], name: 'Renamed' })
  })

  it('without OBS keeps saved modes readable, but not their scene, sources or audio', async () => {
    saved = [mode({ sources: [{ group: null, name: 'Chat', shown: true }], audio: [{ input: 'Mic', volume_db: -6 }] })]
    live.state = shallowRef({ status: 'open', lastSeq: 0, obsState: { ...obs(), scene: null, scenes: [], inputs: [] } })
    setObsConnected(false)
    const w = await page()
    expect(w.get('.banner').text()).toContain(t('modes.obsDown'))
    expect(button(w, t('modes.add')).attributes('disabled')).toBeDefined()
    expect(button(w, t('modes.fromObs')).attributes('disabled')).toBeDefined()
    expect(w.get('.grid').text()).not.toContain(t('modes.gone'))
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    expect(select(w, t('mixer.scene')).props()).toMatchObject({ modelValue: 'Sing', disabled: true })
    expect(shown(w, 'Chat').props('disabled')).toBe(true)
    expect(select(w, 'Mic').props('disabled')).toBe(true)
    await w.get('#mode-name').setValue('Renamed')
    await submit(w)
    expect(client.PUT.mock.calls[0]![1].body[0]).toEqual({ ...saved[0], name: 'Renamed' })
  })

  it('refuses a taken name and a sixth mode', async () => {
    saved = [mode()]
    const w = await page()
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('Singing')
    await submit(w)
    expect(client.PUT).not.toHaveBeenCalled()
    expect((w.get('#mode-name').element as HTMLInputElement).validationMessage).toBe(t('modes.sameName'))
    wrapper!.unmount()

    saved = [1, 2, 3, 4, 5].map((n) => mode({ id: `m${n}`, name: `${n}` }))
    const full = await page()
    const add = button(full, t('modes.add'))
    expect(add.attributes('disabled')).toBeDefined()
    expect(add.element.parentElement!.title).toBe(t('modes.full', { max: limits.modes.maxModes }))
    expect(button(full, t('modes.fromObs')).attributes('disabled')).toBeDefined()
  })

  it('forgets a taken name when the dialog opens again', async () => {
    saved = [mode()]
    const w = await page()
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('Singing')
    await submit(w)
    await button(w, t('features.cancel')).trigger('click')
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    expect((w.get('#mode-name').element as HTMLInputElement).validationMessage).toBe('')
    await submit(w)
    expect(client.PUT).toHaveBeenCalled()
  })

  it('prefills the volume with what OBS has now, and leaves it empty for a sound OBS lacks', async () => {
    const now = obs()
    now.inputs = [{ ...input('Mic', true), volumeDb: -20.04 }]
    live.state = shallowRef({ status: 'open', lastSeq: 0, obsState: now })
    saved = [mode({ audio: [{ input: 'Old mic', volume_db: null }] })]
    const w = await page()
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    select(w, 'Mic').vm.$emit('update:modelValue', 'on')
    select(w, t('modes.goneLabel', { name: 'Old mic' })).vm.$emit('update:modelValue', 'on')
    await flushPromises()
    const box = (name: string) => w.get(`input[aria-label="${t('modes.volumeOf', { name })}"]`).element as HTMLInputElement
    expect(box('Mic').value).toBe('-20')
    expect(box('Old mic').value).toBe('')
    expect(box('Old mic').required).toBe(true)
  })

  it('keeps the sound chosen for a new mode when OBS disconnects', async () => {
    const w = await page()
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('Quiet')
    select(w, 'Desktop').vm.$emit('update:modelValue', 'mute')
    ;(live.state as { value: unknown }).value = { status: 'open', lastSeq: 0 }
    await submit(w)
    expect(saved[0]!.audio).toEqual([{ input: 'Desktop', volume_db: null }])
  })

  it('never saves an emptied volume as 0 dB once OBS is gone', async () => {
    const w = await page()
    await button(w, t('modes.add')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('Quiet')
    select(w, 'Desktop').vm.$emit('update:modelValue', 'on')
    await flushPromises()
    await w.get(`input[aria-label="${t('modes.volumeOf', { name: 'Desktop' })}"]`).setValue('')
    ;(live.state as { value: unknown }).value = { status: 'open', lastSeq: 0 }
    await submit(w)
    expect(client.PUT).not.toHaveBeenCalled()
    expect(w.text()).toContain(errorMessage('modes.invalid_volume'))
  })

  it('leaves a mode opened meanwhile alone when an earlier save or delete is refused, and says so in a toast', async () => {
    saved = [mode(), mode({ id: 'm2', name: 'Talking' })]
    const w = await page()
    const dialog = () => w.get('.mode-dialog').element as HTMLDialogElement
    const edit = async (name: string) => {
      await w.get(`[aria-label="${t('modes.editOf', { name })}"]`).trigger('click')
      await flushPromises()
    }
    const send = {
      save: () => w.get('#mode-form').trigger('submit'),
      delete: async () => {
        await button(w, t('modes.delete')).trigger('click')
        await button(w, t('modes.delete')).trigger('click')
      },
    }
    for (const act of ['save', 'delete'] as const) {
      toastAdd.mockClear()
      let answer!: (r: unknown) => void
      client.PUT.mockImplementationOnce(() => new Promise((resolve) => (answer = resolve)))
      await edit('Singing')
      await send[act]()
      await flushPromises()
      dialog().close()
      await edit('Talking')
      answer({ error: { code: 'modes.no_scene' }, response: new Response(null, { status: 400 }) })
      await flushPromises()
      expect(dialog().open).toBe(true)
      expect(w.find('.mode-dialog [role="alert"]').exists()).toBe(false)
      expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: errorMessage('modes.no_scene') }))
      dialog().close()
      await flushPromises()
    }
  })

  it('asks before deleting, then moves to the next card', async () => {
    saved = [mode(), mode({ id: 'm2', name: 'Talking' })]
    const w = await page()
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    await button(w, t('modes.delete')).trigger('click')
    expect(client.PUT).not.toHaveBeenCalled()
    await button(w, t('modes.delete')).trigger('click')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/modes', { body: [mode({ id: 'm2', name: 'Talking' })] })
    expect(document.activeElement?.getAttribute('aria-label')).toBe(t('modes.editOf', { name: 'Talking' }))
  })

  it('applies a mode, lists what failed, and re-reads the one in use when told', async () => {
    saved = [mode(), mode({ id: 'm2', name: 'Talking' })]
    const w = await page()
    const apply = () => w.findAll('.grid > li')[1]!.findAll('button')[0]!
    await apply().trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/modes/{id}/apply', { params: { path: { id: 'm2' } } })
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'success', summary: t('modes.applied', { name: 'Talking' }) }))

    client.POST.mockResolvedValue(ok({ failed: [{ step: 'source', name: 'Cam', code: 'obs.not_found' }] }))
    await apply().trigger('click')
    await flushPromises()
    const list = `${t('modes.failed.source', { name: 'Cam' })}（${t('errors.obs.not_found')}）`
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'warn', summary: t('modes.appliedPartly', { name: 'Talking', list }) }))

    expect(w.find('.grid > li.on').exists()).toBe(false)
    active = 'm2'
    live.push!({ type: 'modes.changed' })
    await flushPromises()
    expect(w.get('.grid > li.on').text()).toContain('Talking')
    expect(w.get('.grid > li.on').text()).toContain(t('modes.inUse'))
    // The one in use can be applied again.
    expect(apply().attributes('disabled')).toBeUndefined()
  })

  it('keeps the apply button focusable while applying, and ignores a second press', async () => {
    saved = [mode()]
    const w = await page()
    let done!: (v: unknown) => void
    client.POST.mockReturnValue(new Promise((r) => (done = r)))
    const apply = button(w, t('modes.apply'))
    await apply.trigger('click')
    await apply.trigger('click')
    expect(apply.attributes('disabled')).toBeUndefined()
    expect(apply.attributes('aria-disabled')).toBe('true')
    expect(client.POST).toHaveBeenCalledTimes(1)
    // Another user of the same state, as the top bar is.
    w.unmount()
    const other = button(await page(), t('modes.apply'))
    await other.trigger('click')
    expect(other.attributes('aria-disabled')).toBe('true')
    expect(client.POST).toHaveBeenCalledTimes(1)
    done(ok({ failed: [] }))
    await flushPromises()
  })

  it('without OBS cannot apply, and with background music off keeps the saved choice', async () => {
    saved = [mode({ music: { action: 'stop' } })]
    modules = [{ id: 'bgm', enabled: false } as Schemas['ModuleState']]
    const { reloadModules } = await import('./features')
    await reloadModules()
    const w = await page()
    await button(w, t('modes.edit')).trigger('click')
    await flushPromises()
    expect(select(w, t('modules.names.bgm')).props()).toMatchObject({ modelValue: 'stop', disabled: true })
    ;(live.state as { value: unknown }).value = { status: 'open', lastSeq: 0 }
    await flushPromises()
    expect(button(w, t('modes.apply')).attributes('disabled')).toBeDefined()
    modules = []
    await reloadModules()
  })

  it('starts from what was on air at the click, also when OBS drops while the mic is read', async () => {
    const w = await page()
    let answer!: (v: unknown) => void
    client.GET.mockReturnValueOnce(new Promise((done) => (answer = done)))
    await button(w, t('modes.fromObs')).trigger('click')
    ;(live.state as { value: unknown }).value = { status: 'open', lastSeq: 0 }
    answer(ok({ input: null }))
    await flushPromises()
    await w.get('#mode-name').setValue('Now')
    await submit(w)
    expect(saved[0]!.scene).toBe('Sing')
    expect(saved[0]!.audio.map((a) => a.input)).toEqual(['Mic', 'Desktop'])
  })

  it('starts from what is on air: each source, and the devices and mixer mic as they are', async () => {
    const now = obs()
    now.scenes[0]!.items = [item('Chat'), item('Chat', false), item('Logo', false), item('Cameras', true, [item('Face', false)])]
    now.inputs = [
      { ...input('Mic', false), muted: false, volumeDb: -6.04 },
      { ...input('Desktop', true), muted: true },
      input('Game', false),
    ]
    live.state = shallowRef({ status: 'open', lastSeq: 0, obsState: now })
    client.GET.mockImplementation(async (path: string) =>
      ok(
        {
          '/api/admin/modes': { modes: saved, active: null },
          '/api/admin/music': { playlists: [] },
          '/api/admin/mixer/mic': { input: 'Mic' },
          '/api/admin/modules': [],
        }[path] ?? null,
      ),
    )
    const w = await page()
    await button(w, t('modes.fromObs')).trigger('click')
    await flushPromises()
    // Groups are open, and two items of one name that differ leave it alone.
    expect(shown(w, 'Cameras／Face').props('modelValue')).toBe('off')
    expect(shown(w, 'Chat').props('modelValue')).toBe('keep')
    await button(w, t('features.cancel')).trigger('click')
    expect(client.PUT).not.toHaveBeenCalled()

    await button(w, t('modes.fromObs')).trigger('click')
    await flushPromises()
    await w.get('#mode-name').setValue('Now')
    await submit(w)
    expect(client.PUT.mock.calls[0]![1].body[0]).toMatchObject({
      scene: 'Sing',
      sources: [
        { group: null, name: 'Logo', shown: false },
        { group: null, name: 'Cameras', shown: true },
        { group: 'Cameras', name: 'Face', shown: false },
      ],
      // OBS's devices first, then the mixer's mic.
      audio: [
        { input: 'Desktop', volume_db: null },
        { input: 'Mic', volume_db: -6 },
      ],
      music: null,
    })
  })
})
