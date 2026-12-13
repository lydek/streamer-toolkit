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

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { client } = vi.hoisted(() => ({ client: { GET: vi.fn(), POST: vi.fn(), PUT: vi.fn() } }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))
const live = vi.hoisted(() => ({ state: undefined as undefined | { value: unknown } }))
vi.mock('./liveState', async (original) => ({
  ...(await original<typeof import('./liveState')>()),
  useLiveEvents: () => live.state,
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
  ...over,
})

let saved: Schemas['Mode'][]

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
  live.state = shallowRef({ status: 'open', lastSeq: 0, obsState: obs() })
  setObsConnected(true)
  client.GET.mockReset().mockImplementation(async (path: string) =>
    ok(
      {
        '/api/admin/modes': { modes: saved },
        '/api/admin/music': { playlists: [{ id: 'p1', name: 'Chill', tracks: [] }] },
        '/api/admin/mixer/mic': { input: null },
        '/api/admin/modules': [],
      }[path] ?? null,
    ),
  )
  client.PUT.mockReset().mockImplementation(async (_: string, { body }: { body: Schemas['Mode'][] }) => {
    saved = body.map((m, i) => ({ ...m, id: m.id || `new${i}` }))
    return ok({ modes: saved })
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
  it('starts empty and saves only what was chosen', async () => {
    const w = await page()
    expect(w.get('.empty').text()).toBe(t('modes.empty'))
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
        },
      ],
    })
    expect(w.get('.grid').text()).toContain('隱藏 1 個來源')
    expect(w.get('.grid').text()).toContain('Mic −12 dB · Desktop 靜音 · 背景音樂「Chill」')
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
    expect(add.element.parentElement!.title).toBe(t('modes.full'))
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
})
