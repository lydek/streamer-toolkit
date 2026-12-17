// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import { useDrawer } from './drawer'
import MixerPage from './MixerPage.vue'
import { FOLLOW_LIVE, setMixPick } from './mixer'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
const ok = () => Promise.resolve({ data: undefined, response: new Response(null, { status: 204 }) })

// The page's own admin socket first; the meters get one of their own once OBS is there.
let sockets: { onmessage?: (e: { data: string }) => void }[] = []
let seq = 0
const send = (msg: object) => sockets[0]!.onmessage!({ data: JSON.stringify({ seq: ++seq, ...msg }) })
const input = (name: string, scenes: string[], extra: object = {}) => ({ name, muted: false, volumeDb: -6, monitor: 'off', scenes, ...extra })
const state = (live: string) => ({
  scene: live,
  scenes: [
    { name: 'Game', items: [] },
    { name: 'Chat', items: [] },
  ],
  inputs: [input('Mic', [], { global: true }), input('Game audio', ['Game']), input('Discord', ['Chat'], { muted: true })],
  streaming: false,
  recording: false,
})
function snapshot(obs: object) {
  send({
    type: 'snapshot',
    payload: {
      'obs.status': [],
      'obs.state': [{ payload: obs }],
      'presentation.queue': [],
      'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
      'chat.message': [],
    },
  })
}

let put: ReturnType<typeof vi.fn>

async function page() {
  const wrapper = mount(MixerPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}
const names = (el: Element | undefined) => [...(el?.querySelectorAll('.mix-name b') ?? [])].map((b) => b.textContent)

beforeEach(() => {
  seq = 0
  sockets = []
  setMixPick(FOLLOW_LIVE)
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      close() {}
    },
  )
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  put = vi.fn(ok)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  const data = (d: unknown) => Promise.resolve({ data: d, response: new Response(null, { status: 200 }) })
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    data(path === '/api/admin/mixer/mic' ? { input: 'Mic' } : [{ name: 'Game audio', peakDb: -30 }, { name: 'Discord', peakDb: -6 }])) as never)
  toastAdd.mockReset()
})

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('MixerPage', () => {
  it('shows OBS levels apart from the faders, empty while muted, and saves the mic choice', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    // The Host pushes the levels on the meters' own socket.
    expect(sockets).toHaveLength(2)
    const levels = [{ name: 'Game audio', peakDb: -30 }, { name: 'Discord', peakDb: -6 }]
    sockets[1]!.onmessage!({ data: JSON.stringify({ type: 'obs.meters', seq: 0, payload: levels }) })
    await flushPromises()
    const cover = (input: string) =>
      (wrapper.findAll('.mix-row').find((r) => r.get('.mix-name b').text() === input)!.get('.mix-meter i').element as HTMLElement).style.transform
    expect(cover('Game audio')).toBe('scaleX(0.5)')
    // Discord is muted: its level does not show.
    expect(cover('Discord')).toBe('scaleX(1)')
    expect(cover('Mic')).toBe('scaleX(1)')
    expect(wrapper.get('.mix-name .pi-microphone').element.closest('b')!.textContent).toBe('Mic')

    const micPicker = wrapper.findAllComponents(Select).find((s) => s.props('inputId') === 'mix-mic')!
    micPicker.vm.$emit('update:modelValue', 'Game audio')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/mixer/mic', { body: { input: 'Game audio' } })
    expect(wrapper.get('.mix-name .pi-microphone').element.closest('b')!.textContent).toBe('Game audio')
    micPicker.vm.$emit('update:modelValue', 'Mic')
    await flushPromises()
  })

  it('adds a filter box to the scene and mic lists once they hold more than 15 entries', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    const filters = () => wrapper.findAllComponents(Select).filter((s) => ['mix-scene', 'mix-mic'].includes(s.props('inputId') as string)).map((s) => s.props('filter'))
    expect(filters()).toEqual([false, false])
    snapshot({
      ...state('Game'),
      scenes: Array.from({ length: 20 }, (_, i) => ({ name: `Scene ${i}`, items: [] })),
      inputs: Array.from({ length: 20 }, (_, i) => input(`Input ${i}`, [])),
    })
    await flushPromises()
    expect(filters()).toEqual([true, true])
  })

  it('draws each source kind, and reddens the row of the chosen mic while it is muted', async () => {
    const wrapper = await page()
    const obs = state('Game')
    obs.scenes[0].items = [{ source: 'Folder', kind: 'group', children: [{ source: 'Game audio', kind: 'ffmpeg_source' }] }] as never[]
    snapshot(obs)
    await flushPromises()
    const row = (name: string) => wrapper.findAll('.mix-row').find((r) => r.get('.mix-name b').text() === name)!
    expect(row('Game audio').get('.mix-name .pi').classes()).toContain('pi-video')
    // A muted input that is not the mic stays as it is.
    expect(row('Discord').classes()).not.toContain('mic-off')
    expect(row('Mic').classes()).not.toContain('mic-off')
    send({ type: 'obs.state', payload: { ...obs, inputs: [input('Mic', [], { global: true, muted: true })] } })
    await flushPromises()
    expect(row('Mic').classes()).toContain('mic-off')
    send({ type: 'obs.state', payload: obs })
    await flushPromises()
    expect(row('Mic').classes()).not.toContain('mic-off')
  })

  it('lists the live scene inputs first, follows the live scene, and keeps a picked one', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    const list = () => wrapper.element.querySelector('.mix-list')!
    const off = () => wrapper.element.querySelector('.mix-off .mix-list') ?? undefined
    expect(names(list())).toEqual(['Mic', 'Game audio'])
    expect(names(off())).toEqual(['Discord'])
    expect(wrapper.text()).toContain(t('mixer.global'))
    // The picker says what it follows from the start, not an empty field.
    expect(wrapper.findComponent(Select).get('.p-select-label').text()).toBe(t('mixer.followLive', { scene: 'Game' }))

    send({ type: 'obs.state', payload: state('Chat') })
    await flushPromises()
    expect(names(list())).toEqual(['Mic', 'Discord'])

    // Picked: stays on Game while the live scene changes, until 「跟著直播中」 is picked again.
    wrapper.findComponent(Select).vm.$emit('update:modelValue', 'Game')
    send({ type: 'obs.state', payload: state('Chat') })
    await flushPromises()
    expect(names(list())).toEqual(['Mic', 'Game audio'])
    wrapper.findComponent(Select).vm.$emit('update:modelValue', FOLLOW_LIVE)
    await flushPromises()
    expect(names(list())).toEqual(['Mic', 'Discord'])
  })

  it('keeps the fader top at 0 dB while OBS is above it, and marks the number', async () => {
    const wrapper = await page()
    const loud = state('Game')
    loud.inputs[1] = input('Game audio', ['Game'], { volumeDb: 6 })
    snapshot(loud)
    await flushPromises()
    const fader = wrapper.get(`[aria-label="${t('mixer.volume', { input: 'Game audio' })}"]`).element as HTMLInputElement
    expect(fader.max).toBe('1000')
    expect(fader.value).toBe('1000')
    const field = wrapper.get(`[aria-label="${t('mixer.volumeDb', { input: 'Game audio' })}"]`)
    expect((field.element as HTMLInputElement).value).toBe('6.0')
    expect(field.classes()).toContain('boost')
    expect(wrapper.get(`[aria-label="${t('mixer.volumeDb', { input: 'Mic' })}"]`).classes()).not.toContain('boost')

    // Dragged away and back to the top: the browser sends no change, so OBS's level shows again.
    for (const pos of ['500', '1000']) {
      fader.value = pos
      fader.dispatchEvent(new Event('input'))
      await flushPromises()
    }
    expect((field.element as HTMLInputElement).value).toBe('6.0')
    expect(put).not.toHaveBeenCalled()
  })

  it('applies a typed dB on Enter or on leaving the field, and keeps it while OBS and the meter update', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    const field = wrapper.get(`[aria-label="${t('mixer.volumeDb', { input: 'Game audio' })}"]`)
    const value = () => (field.element as HTMLInputElement).value
    const sent = () => put.mock.calls.filter((c) => c[0] === '/api/admin/obs/input').map((c) => c[1].body.volume_db)

    // Leaving the field untouched sends nothing.
    await field.trigger('blur')
    await field.setValue('+6')
    sockets[1]!.onmessage!({ data: JSON.stringify({ type: 'obs.meters', seq: 0, payload: [{ name: 'Game audio', peakDb: -12 }] }) })
    send({ type: 'obs.state', payload: state('Game') })
    await flushPromises()
    expect(value()).toBe('+6')
    expect(sent()).toEqual([])
    await field.trigger('keydown', { key: 'Enter' })
    await flushPromises()
    await field.trigger('blur')
    expect(sent()).toEqual([6])

    await field.setValue('40')
    await field.trigger('blur')
    await flushPromises()
    // Not a number: back to OBS's value, nothing sent.
    await field.setValue('loud')
    await field.trigger('blur')
    await flushPromises()
    expect(sent()).toEqual([6, 26])
    expect(value()).toBe('-6.0')
  })

  it('applies a level still being typed when the drawer or page is left, and holds it open on a failure', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    const field = wrapper.get(`[aria-label="${t('mixer.volumeDb', { input: 'Game audio' })}"]`)
    // Esc and ✕ close without a blur.
    await field.setValue('3')
    expect(await useDrawer().close()).toBe(true)
    expect(put).toHaveBeenCalledWith('/api/admin/obs/input', { body: { input: 'Game audio', volume_db: 3 } })

    put.mockImplementationOnce(() => Promise.resolve({ error: { code: 'obs.not_connected' }, response: new Response(null, { status: 409 }) }))
    await field.setValue('4')
    expect(await useDrawer().close()).toBe(false)
    await flushPromises()
    expect(wrapper.get('[role="alert"]').text()).toBe(errorMessage('obs.not_connected'))
    expect((field.element as HTMLInputElement).value).toBe('-6.0')
    expect(await useDrawer().close()).toBe(true)
  })

  it('sends mute, fader and monitoring changes for the input', async () => {
    const wrapper = await page()
    snapshot(state('Game'))
    await flushPromises()
    await wrapper.get(`[aria-label="${t('mixer.mute', { input: 'Mic' })}"]`).trigger('click')
    const fader = wrapper.get(`[aria-label="${t('mixer.volume', { input: 'Game audio' })}"]`)
    // Position 631 on OBS's curve is -12 dB.
    await fader.setValue('631')
    await fader.trigger('change')
    // The floor is silent.
    await fader.setValue('0')
    await fader.trigger('change')
    const monitor = wrapper.findAllComponents(Select).find((s) => s.props('ariaLabel') === t('mixer.monitorOf', { input: 'Mic' }))
    monitor!.vm.$emit('update:modelValue', 'monitor_only')
    await flushPromises()
    expect(put.mock.calls.filter((c) => c[0] === '/api/admin/obs/input').map((c) => c[1].body)).toEqual([
      { input: 'Mic', muted: true },
      { input: 'Game audio', volume_db: -12 },
      { input: 'Game audio', volume_db: -100 },
      { input: 'Mic', monitor: 'monitor_only' },
    ])
  })
})
