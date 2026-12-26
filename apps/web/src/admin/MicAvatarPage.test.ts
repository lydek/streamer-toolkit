// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import InputNumber from 'openvue/inputnumber'
import Select from 'openvue/select'
import Toast from 'openvue/toast'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import MicAvatarPage from './MicAvatarPage.vue'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const t = i18n.global.t
const client = vi.hoisted(() => {
  const call = () => vi.fn<(path: string) => Promise<never>>(async () => ({ data: undefined, response: new Response(null, { status: 204 }) }) as never)
  return { GET: call(), PUT: call(), POST: call(), DELETE: call() }
})
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => 'token') }))
vi.mock('./api', async (original) => ({ ...(await original<typeof import('./api')>()), client }))

const done = (data: unknown, status = 200) => ({ data, response: new Response(null, { status }) }) as never
const refused = (code: string, status: number) => ({ error: { code }, response: new Response(null, { status }) }) as never
const pic = (name: string) => ({ name, url: `/media/mic-avatar/${name}` })
const usual = { id: 's1', name: '平常', idle: pic('i1.png'), talk: pic('t1.gif'), afk: null }
const xmas = { id: 's2', name: '聖誕節', idle: pic('i2.png'), talk: null, afk: null }
let state: { sets: unknown[]; active: string | null }
let animation: string
let detect: { input: string | null; threshold: number; smoothing: number; afkMinutes: number }

type Fake = { sent: string[]; onopen?: () => void; onmessage?: (e: { data: string }) => void }
let sockets: Fake[] = []
let seq = 0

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
beforeEach(() => {
  vi.clearAllMocks()
  state = { sets: [usual, xmas], active: 's1' }
  detect = { input: null, threshold: 30, smoothing: 60, afkMinutes: 3 }
  animation = 'bounce'
  sockets = []
  seq = 0
  vi.stubGlobal(
    'WebSocket',
    class {
      readonly OPEN = 1
      readyState = 1
      sent: string[] = []
      onopen?: () => void
      onmessage?: (e: { data: string }) => void
      constructor() {
        sockets.push(this)
      }
      send(text: string) {
        this.sent.push(text)
      }
      close() {}
    },
  )
  client.GET.mockImplementation(async (path: string) =>
    done(path === '/api/admin/mic-avatar/sets' ? { ...state } : path === '/api/admin/mic-avatar/detect' ? { ...detect } : path === '/api/admin/mic-avatar/animation' ? { animation } : []),
  )
})
enableAutoUnmount(afterEach)

async function page() {
  const router = testRouter([{ path: '/mic-avatar', component: MicAvatarPage }])
  await router.push('/mic-avatar')
  const w = mount({ template: '<RouterView /><Toast />', components: { Toast } }, { attachTo: document.body, global: { plugins: [router, i18n, OpenVue, ToastService] } })
  await flushPromises()
  return w
}
const button = (w: Awaited<ReturnType<typeof page>>, label: string) => w.findAll('button').find((b) => b.text() === label)!
const png = (name = 'a.png') => new File(['x'], name, { type: 'image/png' })
async function choose(w: Awaited<ReturnType<typeof page>>, file: File) {
  const input = w.get('dialog[open] input[type="file"]')
  Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
  await input.trigger('change')
  await vi.waitFor(() => expect(w.find('dialog[open] .thumb:not(.blank)').exists()).toBe(true))
}

describe('跳跳 image sets', () => {
  it('lists the sets with the one in use marked, and a left-out picture showing the idle one', async () => {
    const w = await page()
    const rows = w.findAll('.list > li')
    expect(rows.map((r) => r.get('b').text())).toEqual([`平常 ${t('avatar.inUse')}`, '聖誕節'])
    expect(rows[0].classes()).toContain('on')
    expect(rows[0].find(`[aria-label="${t('avatar.mic.useLabel', { name: '平常' })}"]`).exists()).toBe(false)
    const spans = rows[1].findAll('.trio span').map((s) => s.attributes('style'))
    expect(spans).toHaveLength(3)
    expect(spans.every((s) => s?.includes('/media/mic-avatar/i2.png'))).toBe(true)
    expect(rows[0].findAll('.trio span')[1].attributes('style')).toContain('/media/mic-avatar/t1.gif')
  })

  it('shows the empty line when there is no set', async () => {
    state = { sets: [], active: null }
    const w = await page()
    expect(w.get('.none').text()).toBe(t('avatar.mic.noSets'))
  })

  it('says why the sets could not be read, and asks again', async () => {
    const answers = client.GET.getMockImplementation()!
    client.GET.mockImplementation(async (path: string) => (path === '/api/admin/mic-avatar/sets' ? refused('mic_avatar.unreadable', 500) : answers(path)))
    const w = await page()
    expect(w.get('[role="alert"] span').text()).toBe(t('errors.mic_avatar.unreadable'))
    client.GET.mockImplementation(answers)
    await w.get('[role="alert"] button').trigger('click')
    await flushPromises()
    expect(w.findAll('.list > li')).toHaveLength(2)
    expect(w.find('[role="alert"]').exists()).toBe(false)
  })

  it('says why the mic settings could not be read, though the sets answer after them, and asks again', async () => {
    let failing = true
    const answers = client.GET.getMockImplementation()!
    client.GET.mockImplementation(async (path: string) => {
      if (path === '/api/admin/mic-avatar/detect' && failing) return refused('request.failed', 500)
      if (path === '/api/admin/mic-avatar/sets') await new Promise((done) => setTimeout(done))
      return answers(path)
    })
    const w = await page()
    await vi.waitFor(() => expect(w.findAll('.list > li')).toHaveLength(2))
    expect(w.find('#av-threshold').exists()).toBe(false)
    expect(w.findAll('[role="alert"]')).toHaveLength(1)
    failing = false
    await w.get('[role="alert"] button').trigger('click')
    await flushPromises()
    expect(w.find('#av-threshold').exists()).toBe(true)
    expect(w.find('[role="alert"]').exists()).toBe(false)
  })

  it('switches the set in use', async () => {
    const w = await page()
    client.POST.mockImplementation(async () => {
      state.active = 's2'
      return done(undefined, 204)
    })
    await w.get(`[aria-label="${t('avatar.mic.useLabel', { name: '聖誕節' })}"]`).trigger('click')
    await flushPromises()
    expect(client.POST).toHaveBeenCalledWith('/api/admin/mic-avatar/sets/{id}/use', { params: { path: { id: 's2' } } })
    expect(w.findAll('.list > li').map((r) => r.classes().includes('on'))).toEqual([false, true])
  })

  it('says why a set could not be switched, even after the list reloads', async () => {
    const w = await page()
    client.POST.mockImplementation(async () => refused('mic_avatar.set_not_found', 404))
    await w.get(`[aria-label="${t('avatar.mic.useLabel', { name: '聖誕節' })}"]`).trigger('click')
    await flushPromises()
    expect(document.body.textContent).toContain(t('errors.mic_avatar.set_not_found'))
  })

  it('saves to the set it was opened on, even when another set is opened while its picture uploads', async () => {
    const w = await page()
    let upload!: (v: never) => void
    client.POST.mockImplementationOnce(async () => new Promise<never>((r) => (upload = r)))
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '平常' })}"]`).trigger('click')
    await choose(w, png('new-idle.png'))
    // The set already shows a picture, so wait for the chosen one to be read.
    await vi.waitFor(() => expect(w.get('dialog[open] .thumb').attributes('style')).toContain('data:'))
    await w.get('dialog[open] form').trigger('submit')
    await flushPromises()
    ;(w.get('dialog[open]').element as HTMLDialogElement).close()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '聖誕節' })}"]`).trigger('click')
    await flushPromises()
    expect(w.find('dialog[open]').exists()).toBe(true)
    upload(done(pic('new.png')))
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/mic-avatar/sets/{id}', {
      params: { path: { id: 's1' } },
      body: { name: '平常', idle: 'new.png', talk: 't1.gif', afk: null },
    })
    // The dialog opened afterwards is left as it is.
    expect((w.get('dialog[open] #jpset-name').element as HTMLInputElement).value).toBe('聖誕節')
  })

  it('adds a set: the idle picture is required, each picture is uploaded, then the set is saved', async () => {
    const w = await page()
    await button(w, t('avatar.addSet')).trigger('click')
    const save = w.get('dialog[open] button[type="submit"]')
    expect(save.attributes('disabled')).toBeDefined()
    client.POST.mockImplementation(async (path: string) =>
      path === '/api/admin/mic-avatar/pictures' ? done(pic('new.png')) : done({ ...xmas, id: 's3' }),
    )
    await w.get('#jpset-name').setValue('  夏天 ')
    await choose(w, png('idle.png'))
    expect(save.attributes('disabled')).toBeUndefined()
    await w.get('dialog[open] form').trigger('submit')
    await flushPromises()
    expect(client.POST).toHaveBeenNthCalledWith(1, '/api/admin/mic-avatar/pictures', expect.objectContaining({ params: { query: { name: 'idle.png' } } }))
    expect(client.POST).toHaveBeenNthCalledWith(2, '/api/admin/mic-avatar/sets', { body: { name: '夏天', idle: 'new.png', talk: null, afk: null } })
    expect(w.find('dialog[open]').exists()).toBe(false)
    expect(document.body.textContent).toContain(t('avatar.mic.added', { name: '夏天' }))
  })

  it('refuses a picture that is not an image or is over 5 MB, and a refused upload keeps the dialog open with the reason', async () => {
    const w = await page()
    await button(w, t('avatar.addSet')).trigger('click')
    const input = w.get('dialog[open] input[type="file"]')
    const send = async (file: File) => {
      Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
      await input.trigger('change')
    }
    await send(new File(['x'], 'a.svg', { type: 'image/svg+xml' }))
    expect(w.get('dialog[open] [role="alert"]').text()).toBe(t('avatar.mic.badType'))
    const big = png('big.png')
    Object.defineProperty(big, 'size', { value: 5 * 1024 * 1024 + 1 })
    await send(big)
    expect(w.get('dialog[open] [role="alert"]').text()).toBe(t('avatar.mic.tooBig', { mb: mb(limits.micAvatar.imageMaxBytes) }))
    expect(w.get('dialog[open]').text()).toContain(`每張最多 ${mb(limits.micAvatar.imageMaxBytes)} MB`)
    expect(client.POST).not.toHaveBeenCalled()
    const edge = png('edge.png')
    Object.defineProperty(edge, 'size', { value: 5 * 1024 * 1024 })
    await send(edge)
    expect(w.find('dialog[open] [role="alert"]').exists()).toBe(false)
    // Taken: a picked picture shows as a thumbnail and is sent only on save.
    await vi.waitFor(() => expect(w.find('dialog[open] .thumb:not(.blank)').exists()).toBe(true))

    client.POST.mockImplementation(async () => refused('mic_avatar.unsupported_image', 400))
    await choose(w, png('fake.png'))
    await w.get('dialog[open] form').trigger('submit')
    await flushPromises()
    expect(w.get('dialog[open] [role="alert"]').text()).toBe(t('errors.mic_avatar.unsupported_image'))
  })

  it('edits a set: a picture taken out is sent as null, and an unchanged one keeps its stored name', async () => {
    const w = await page()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '平常' })}"]`).trigger('click')
    expect((w.get('#jpset-name').element as HTMLInputElement).value).toBe('平常')
    await w.get(`[aria-label="${t('avatar.mic.removeLabel', { slot: t('avatar.mic.slot.talk') })}"]`).trigger('click')
    await w.get('dialog[open] form').trigger('submit')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/mic-avatar/sets/{id}', {
      params: { path: { id: 's1' } },
      body: { name: '平常', idle: 'i1.png', talk: null, afk: null },
    })
    expect(client.POST).not.toHaveBeenCalled()
  })

  it('cannot delete the set in use while another exists, but can once it is the only one', async () => {
    let w = await page()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '平常' })}"]`).trigger('click')
    expect(w.get('dialog[open] .delete').attributes('disabled')).toBeDefined()
    expect(w.get('#jpset-why').text()).toBe(t('avatar.mic.inUseWhy'))
    w.unmount()

    state = { sets: [usual], active: 's1' }
    w = await page()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '平常' })}"]`).trigger('click')
    expect(w.get('dialog[open] .delete').attributes('disabled')).toBeUndefined()
    expect(w.find('#jpset-why').exists()).toBe(false)
  })

  it('asks before deleting a set, and says so when the Host refuses', async () => {
    const w = await page()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '聖誕節' })}"]`).trigger('click')
    await w.get('dialog[open] .delete').trigger('click')
    expect(w.get('dialog[open] h2').text()).toBe(t('avatar.mic.deleteTitle'))
    expect(client.DELETE).not.toHaveBeenCalled()
    client.DELETE.mockImplementation(async () => refused('mic_avatar.set_in_use', 409))
    await button(w, t('avatar.delete')).trigger('click')
    await flushPromises()
    expect(w.get('dialog[open] [role="alert"]').text()).toBe(t('errors.mic_avatar.set_in_use'))

    client.DELETE.mockImplementation(async () => {
      state = { sets: [usual], active: 's1' }
      return done(undefined, 204)
    })
    await button(w, t('avatar.delete')).trigger('click')
    await flushPromises()
    expect(client.DELETE).toHaveBeenLastCalledWith('/api/admin/mic-avatar/sets/{id}', { params: { path: { id: 's2' } } })
    expect(w.findAll('.list > li')).toHaveLength(1)
    expect(document.body.textContent).toContain(t('avatar.mic.deleted', { name: '聖誕節' }))
  })

  it('says a refused save or delete in a toast once its dialog is closed', async () => {
    const w = await page()
    const dialog = () => w.get('dialog[open]')
    for (const [method, act] of [
      ['PUT', () => dialog().get('form').trigger('submit')],
      ['DELETE', async () => {
        await dialog().get('.delete').trigger('click')
        await button(w, t('avatar.delete')).trigger('click')
      }],
    ] as const) {
      let answer!: (v: never) => void
      client[method].mockImplementationOnce(async () => new Promise<never>((r) => (answer = r)))
      await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '聖誕節' })}"]`).trigger('click')
      await act()
      await flushPromises()
      ;(dialog().element as HTMLDialogElement).close()
      answer(refused('mic_avatar.set_in_use', 409))
      await flushPromises()
      expect(w.find('dialog [role="alert"]').exists()).toBe(false)
      expect(document.querySelectorAll('.p-toast-message-error')).toHaveLength(method === 'PUT' ? 1 : 2)
    }
  })

  it('leaves a dialog opened while a delete was on its way as it is', async () => {
    const w = await page()
    let answer!: (v: never) => void
    client.DELETE.mockImplementationOnce(async () => new Promise<never>((r) => (answer = r)))
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '聖誕節' })}"]`).trigger('click')
    await w.get('dialog[open] .delete').trigger('click')
    await button(w, t('avatar.delete')).trigger('click')
    await flushPromises()
    ;(w.get('dialog[open]').element as HTMLDialogElement).close()
    await w.get(`[aria-label="${t('avatar.mic.editLabel', { name: '平常' })}"]`).trigger('click')
    await w.get('#jpset-name').setValue('平常二')
    answer(done(undefined, 204))
    await flushPromises()
    expect((w.get('dialog[open] #jpset-name').element as HTMLInputElement).value).toBe('平常二')
  })
})

const input = (name: string, extra: object = {}) => ({ name, muted: false, volumeDb: 0, monitor: 'off', scenes: [], global: true, ...extra })
const obs = (inputs: object[]) => ({ scene: 'Main', scenes: [{ name: 'Main', items: [] }], inputs, streaming: false, recording: false })
const down = { scene: null, scenes: [], inputs: [], streaming: false, recording: false }
const send = (to: Fake, msg: object) => to.onmessage!({ data: JSON.stringify({ seq: ++seq, ...msg }) })
/** The page's own socket says hello, and the Host's snapshot comes back with OBS and 跳跳's state. */
async function hello(state: object, mic = 'idle') {
  sockets.forEach((s) => s.onopen?.())
  await flushPromises()
  const quiet = ['obs.status', 'presentation.queue', 'stream.status', 'bgm.player', 'counter.values', 'counter.marathon', 'screen.break', 'screen.warnings', 'screen.appearance', 'clip.state', 'chat.message']
  const payload = { ...Object.fromEntries(quiet.map((k) => [k, []])), 'obs.state': [{ payload: state }], 'mic-avatar.state': [{ payload: { state: mic } }] }
  send(sockets[0], { type: 'snapshot', version: 1, payload })
  await flushPromises()
}

describe('跳跳 mic', () => {
  it('asks the Host to read the mic while it shows, and shows the state the Host sends beside the meter', async () => {
    detect.input = 'Mic'
    const w = await page()
    await hello(obs([input('Mic'), input('Desktop')]))
    expect(sockets[0].sent).toEqual(['token', JSON.stringify({ action: 'subscribe', topic: 'mic-avatar' })])
    const label = () => w.get('.level output')
    expect(label().text()).toBe(t('avatar.mic.state.idle'))
    send(sockets[0], { type: 'mic-avatar.state', payload: { state: 'talking' } })
    await flushPromises()
    expect(label().text()).toBe(t('avatar.mic.state.talk'))
    expect(label().classes()).toContain('talking')
    send(sockets[0], { type: 'mic-avatar.state', payload: { state: 'afk' } })
    await flushPromises()
    expect(label().text()).toBe(t('avatar.mic.state.afk'))
    // The bar is the mixer's: -30 dB is half of -60 to 0, and the line sits at the threshold.
    sockets[1].onmessage!({ data: JSON.stringify({ type: 'obs.meters', seq: 0, payload: [{ name: 'Mic', peakDb: -30 }, { name: 'Desktop', peakDb: -3 }] }) })
    await flushPromises()
    expect(w.get('[role="meter"]').attributes('aria-valuenow')).toBe('50')
    expect((w.get('.meter i').element as HTMLElement).style.transform).toBe('scaleX(0.5)')
    expect((w.get('.meter b').element as HTMLElement).style.left).toContain('30%')
    expect(w.find('.banner').exists()).toBe(false)
  })

  it('shows a muted mic as an empty bar', async () => {
    detect.input = 'Mic'
    const w = await page()
    await hello(obs([input('Mic', { muted: true })]))
    sockets[1].onmessage!({ data: JSON.stringify({ type: 'obs.meters', seq: 0, payload: [{ name: 'Mic', peakDb: -3 }] }) })
    await flushPromises()
    expect(w.get('[role="meter"]').attributes('aria-valuenow')).toBe('0')
  })

  it('shows 0 for cleared away minutes, also when they were 0 already', async () => {
    const w = await page()
    await hello(obs([input('Mic')]))
    const minutes = () => w.get<HTMLInputElement>('#av-afk')
    for (let i = 0; i < 2; i++) {
      await minutes().setValue('')
      await minutes().trigger('blur')
      await flushPromises()
      expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/mic-avatar/detect', { body: expect.objectContaining({ afkMinutes: 0 }) })
      expect(minutes().element.value).toBe('0')
    }
  })

  it('saves the mic and each setting as they change, and never touches the mixer mic', async () => {
    const w = await page()
    await hello(obs([input('Mic'), input('Desktop')]))
    const picker = w.findAllComponents(Select).find((s) => s.props('inputId') === 'av-mic')!
    expect(picker.props('options')).toEqual(['Mic', 'Desktop'])
    picker.vm.$emit('update:modelValue', 'Desktop')
    await flushPromises()
    const body = { input: 'Desktop', threshold: 30, smoothing: 60, afkMinutes: 3 }
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/mic-avatar/detect', { body })
    const slider = w.get('#av-threshold')
    await slider.setValue(55)
    await slider.trigger('change')
    await w.get('#av-smoothing').setValue(0)
    await w.get('#av-smoothing').trigger('change')
    w.findAllComponents(InputNumber).find((n) => n.props('inputId') === 'av-afk')!.vm.$emit('update:modelValue', 0)
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/mic-avatar/detect', { body: { input: 'Desktop', threshold: 55, smoothing: 0, afkMinutes: 0 } })
    const paths = [...client.GET.mock.calls, ...client.PUT.mock.calls].map((c) => c[0])
    expect(paths.some((p) => p.includes('/mixer/mic'))).toBe(false)
    expect(w.text()).not.toContain('高通')
  })

  it('sends one save at a time, so an older save never lands after a newer one', async () => {
    const w = await page()
    await hello(obs([input('Mic')]))
    const answers: ((v: never) => void)[] = []
    const later = async () => new Promise<never>((r) => answers.push(r))
    client.PUT.mockImplementationOnce(later).mockImplementationOnce(later)
    await w.get('#av-threshold').setValue(55)
    await w.get('#av-threshold').trigger('change')
    await w.get('#av-smoothing').setValue(0)
    await w.get('#av-smoothing').trigger('change')
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledTimes(1)
    answers[0](done(undefined, 204))
    await flushPromises()
    expect(client.PUT).toHaveBeenCalledTimes(2)
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/mic-avatar/detect', { body: { input: null, threshold: 55, smoothing: 0, afkMinutes: 3 } })
  })

  it('shows the saved animation and saves a new one as it is picked, putting the saved one back when refused', async () => {
    animation = 'fade'
    const w = await page()
    const picker = w.findAllComponents(Select).find((s) => s.props('inputId') === 'av-animation')!
    expect(picker.props('modelValue')).toBe('fade')
    expect(picker.props('options')).toEqual(['bounce', 'fade', 'zoom', 'slide', 'cut'])
    picker.vm.$emit('update:modelValue', 'slide')
    await flushPromises()
    expect(client.PUT).toHaveBeenLastCalledWith('/api/admin/mic-avatar/animation', { body: { animation: 'slide' } })
    expect(picker.props('modelValue')).toBe('slide')
    client.PUT.mockImplementation(async () => refused('mic_avatar.invalid_animation', 400))
    picker.vm.$emit('update:modelValue', 'cut')
    await flushPromises()
    expect(document.body.textContent).toContain(t('errors.mic_avatar.invalid_animation'))
    expect(picker.props('modelValue')).toBe('fade')
  })

  it('keeps showing a chosen input OBS no longer has, and says it is missing', async () => {
    detect.input = 'Old mic'
    const w = await page()
    await hello(obs([input('Mic')]))
    const picker = w.findAllComponents(Select).find((s) => s.props('inputId') === 'av-mic')!
    expect(picker.props('options')).toEqual(['Old mic', 'Mic'])
    expect(w.text()).toContain(t('mixer.micMissing', { input: 'Old mic' }))
  })

  it('says OBS is not connected as a notice, not an error, and reads no levels', async () => {
    detect.input = 'Mic'
    const w = await page()
    // Before the first word from the Host the mic can be picked: nothing says OBS is down yet.
    expect(w.findAllComponents(Select)[0].props('disabled')).toBe(false)
    await hello(down)
    expect(w.get('.banner').text()).toContain(t('avatar.mic.obsDown'))
    expect(w.findAllComponents(Select)[0].props('disabled')).toBe(true)
    expect(w.find('[role="alert"]').exists()).toBe(false)
    expect(w.get('[role="meter"]').attributes('aria-valuenow')).toBe('0')
    expect(sockets).toHaveLength(1)
  })

  it('puts the saved values back and says why when a save is refused', async () => {
    const w = await page()
    await hello(obs([input('Mic')]))
    client.PUT.mockImplementation(async () => refused('mic_avatar.invalid_detect', 400))
    const picker = w.findAllComponents(Select).find((s) => s.props('inputId') === 'av-mic')!
    picker.vm.$emit('update:modelValue', 'Mic')
    await flushPromises()
    expect(document.body.textContent).toContain(t('errors.mic_avatar.invalid_detect'))
    expect(picker.props('modelValue')).toBeNull()
  })
})
