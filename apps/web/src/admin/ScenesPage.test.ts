// @vitest-environment jsdom
import { invoke } from '@tauri-apps/api/core'
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import InputNumber from 'openvue/inputnumber'
import Menu from 'openvue/menu'
import Select from 'openvue/select'
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import ScenesPage from './ScenesPage.vue'
import { OVERLAYS, useObsSources } from './obsSources'
import { kindKey } from './scenes'
import { setServicesDown } from './status'
import { testRouter } from './testRouter'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const t = i18n.global.t
const ok = () => Promise.resolve({ data: undefined, response: new Response(null, { status: 204 }) })
const fail = (code: string, status: number) =>
  Promise.resolve({ error: { code }, response: new Response(null, { status }) })

// The page's `/ws/overlay` socket; tests push messages through it.
let socket: { onmessage?: (e: { data: string }) => void }
let seq = 0
const send = (msg: object) => socket.onmessage!({ data: JSON.stringify({ seq: ++seq, ...msg }) })
const empty = { scene: null, scenes: [], inputs: [], streaming: false, recording: false }
const item = (id: number, source: string, kind: string, enabled = true, locked = false) => ({
  id,
  source,
  kind,
  enabled,
  locked,
})
const connected = (live = 'Game', items = [item(2, 'Chat overlay', 'browser_source'), item(1, 'Capture', 'spout_capture', false)]) => ({
  scene: live,
  scenes: [
    { name: 'Opening', items: [] },
    { name: 'Game', items },
  ],
  inputs: [],
  streaming: false,
  recording: false,
})
function snapshot(state: object) {
  send({
    type: 'snapshot',
    payload: {
      'obs.status': [],
      'obs.state': [{ payload: state }],
      'presentation.queue': [],
      'stream.status': [], 'bgm.player': [], 'counter.values': [], 'counter.marathon': [], 'screen.break': [], 'screen.warnings': [], 'screen.appearance': [], 'clip.state': [], 'leaderboard.update': [], 'twitch.contest': [], 'songs.queue': [],
      'chat.message': [],
    },
  })
}

// A transform OBS has not changed.
const unturned = { rotation: 0, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }

let put: ReturnType<typeof vi.fn>

async function page() {
  const wrapper = mount(ScenesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

beforeEach(() => {
  seq = 0
  vi.stubGlobal(
    'WebSocket',
    class {
      onmessage?: (e: { data: string }) => void
      constructor() {
        // eslint-disable-next-line @typescript-eslint/no-this-alias
        socket = this
      }
      close() {}
    },
  )
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  put = vi.fn(ok)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  toastAdd.mockReset()
})

enableAutoUnmount(afterEach)
afterEach(() => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

describe('ScenesPage', () => {
  it('in studio mode puts a picked scene in the preview, and transitions with the transition picked', async () => {
    const post = vi.fn(ok)
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    const wrapper = await page()
    snapshot({ ...connected(), studioMode: true, preview: 'Opening', transitions: ['Cut', 'Fade'], transition: 'Fade' })
    await flushPromises()
    expect(wrapper.text()).toContain(t('scene.studioNote'))
    expect(wrapper.get('.studio-bar .preview b').text()).toBe('Opening')
    expect(wrapper.get('.studio-bar .live b').text()).toBe('Game')
    const buttons = wrapper.findAll('ul button')
    expect(buttons.map((b) => b.attributes('aria-pressed'))).toEqual(['true', 'false'])
    await buttons[1].trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/preview', { body: { scene: 'Game' } })
    await wrapper.findAll('button').find((b) => b.text() === t('scene.transition'))!.trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/obs/transition', { body: { transition: 'Fade' } })
  })

  it('puts the studio mode switch back when OBS refuses it', async () => {
    put.mockImplementation(() => fail('obs.not_connected', 409))
    const wrapper = await page()
    snapshot({ ...connected(), studioMode: false, preview: null, transitions: [], transition: null })
    await flushPromises()
    await wrapper.get('#studio-mode').setValue(true)
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(wrapper.get<HTMLInputElement>('#studio-mode').element.checked).toBe(false)
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error' }))
  })

  it('in studio mode edits the preview scene: its items, placements and changes, not the scene on air', async () => {
    const get = vi.fn((_path: string, init?: { params?: { query?: { scene?: string } } }) =>
      Promise.resolve({
        data: { canvas: { width: 1920, height: 1080 }, items: init?.params?.query?.scene === 'Opening' ? [{ item: 9, x: 0, y: 0, align: 'top_left' }] : [] },
        response: new Response(null, { status: 200 }),
      }),
    )
    vi.spyOn(client, 'GET').mockImplementation(get as never)
    const wrapper = await page()
    const live = connected()
    live.scenes[0].items = [item(9, 'Logo', 'image_source')] as never[]
    snapshot({ ...live, studioMode: true, preview: 'Opening', transitions: [], transition: null })
    await flushPromises()
    expect(wrapper.get('#scene-items').text()).toBe(t('scene.items', { scene: 'Opening' }))
    expect(wrapper.get('.items-head .stag').text()).toBe(t('scene.preview'))
    expect(get).toHaveBeenLastCalledWith('/api/admin/obs/placements', { params: { query: { scene: 'Opening' } } })
    await wrapper.get('tbody tr input[role="switch"]').trigger('change')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', expect.objectContaining({ body: expect.objectContaining({ scene: 'Opening', item: 9 }) }))
  })

  it('shows a group with its items under it, folds it, and changes an item inside it through the group', async () => {
    const get = vi.fn((_path: string, init?: { params?: { query?: { scene?: string } } }) =>
      Promise.resolve({
        data: {
          canvas: { width: 1920, height: 1080 },
          // The group's item has the same ID as the scene's capture; each keeps its own place.
          items: init?.params?.query?.scene === 'Cam set' ? [{ item: 1, x: 5, y: 6, align: 'top_left' }] : [{ item: 1, x: 70, y: 80, align: 'top_left' }],
        },
        response: new Response(null, { status: 200 }),
      }),
    )
    vi.spyOn(client, 'GET').mockImplementation(get as never)
    const wrapper = await page()
    const group = { ...item(3, 'Cam set', 'group', false), children: [item(1, 'Webcam', 'dshow_input'), item(2, 'Frame', 'image_source')] }
    snapshot(connected('Game', [group, item(1, 'Capture', 'spout_capture')] as never))
    await flushPromises()
    const rows = () => wrapper.findAll('tbody tr').filter((r) => !r.classes('editor'))
    expect(rows().map((r) => [r.get('.num').text(), r.get('.item-name').text()])).toEqual([
      ['1', 'Cam set'],
      ['1.1', 'Webcam'],
      ['1.2', 'Frame'],
      ['2', 'Capture'],
    ])
    // The group is hidden: its items fade.
    expect(rows()[1].classes()).toEqual(expect.arrayContaining(['child', 'faded']))
    expect(get).toHaveBeenCalledWith('/api/admin/obs/placements', { params: { query: { scene: 'Cam set' } } })
    expect(rows()[1].get('.geo').text()).toBe('5, 6')
    expect(rows()[3].get('.geo').text()).toBe('70, 80')

    await wrapper.get(`[aria-label="${t('scene.showItem', { item: 'Webcam' })}"]`).trigger('change')
    await wrapper.get(`[aria-label="${t('scene.backward', { item: 'Webcam' })}"]`).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', { body: { scene: 'Cam set', item: 1, enabled: false } })
    // Moved inside the group: position 1 of its two items.
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', { body: { scene: 'Cam set', item: 1, position: 1 } })
    // The last item of the group cannot go further back, even with an item below the group.
    expect(wrapper.get(`[aria-label="${t('scene.backward', { item: 'Frame' })}"]`).attributes('disabled')).toBeDefined()

    await wrapper.get(`[aria-label="${t('scene.foldGroup', { group: 'Cam set' })}"]`).trigger('click')
    expect(rows().map((r) => r.get('.item-name').text())).toEqual(['Cam set', 'Capture'])
  })

  it('reads positions again when scenes or items change, not when only a fader moves', async () => {
    const get = vi.fn(() => Promise.resolve({ data: { canvas: { width: 1920, height: 1080 }, items: [] }, response: new Response(null, { status: 200 }) }))
    vi.spyOn(client, 'GET').mockImplementation(get as never)
    await page()
    snapshot(connected())
    await flushPromises()
    const reads = () => get.mock.calls.filter((c) => (c as unknown[])[0] === '/api/admin/obs/placements').length
    const before = reads()
    send({ type: 'obs.state', payload: { ...connected(), inputs: [{ name: 'Mic', muted: false, volumeDb: -12 }] } })
    await flushPromises()
    expect(reads()).toBe(before)
    send({ type: 'obs.state', payload: connected('Game', [item(2, 'Chat overlay', 'browser_source')]) })
    await flushPromises()
    expect(reads()).toBe(before + 1)
  })

  it('keeps the position read for another scene when an older move answers late', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((_path: string, init?: { params?: { query?: { scene?: string } } }) =>
      Promise.resolve({
        data: {
          canvas: { width: 1920, height: 1080 },
          items: [init?.params?.query?.scene === 'Opening' ? { item: 2, x: 500, y: 600, align: 'top_left' } : { item: 2, x: 40, y: 30, align: 'top_left' }],
        },
        response: new Response(null, { status: 200 }),
      })) as never)
    let answer!: () => void
    put.mockImplementationOnce(() => new Promise((r) => (answer = () => r({ data: undefined, response: new Response(null, { status: 204 }) }))))
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    // No comparison bar outside studio mode.
    expect(wrapper.find('.studio-bar').exists()).toBe(false)
    const x = wrapper.get(`input[aria-label="${t('scene.x', { item: 'Chat overlay' })}"]`)
    await x.setValue('100')
    await x.trigger('blur')
    // Another scene with an item 2 goes on air before the move is answered.
    const other = connected('Opening')
    other.scenes[0].items = [item(2, 'Logo', 'image_source')] as never[]
    send({ type: 'obs.state', payload: other })
    await flushPromises()
    answer()
    await flushPromises()
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toBe('500, 600')
  })

  it('shows and changes where an item sits, and says when it is off the canvas', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: {
          canvas: { width: 1920, height: 1080 },
          items: [
            { item: 2, x: 40, y: 30, align: 'top_left' },
            { item: 1, x: 2000, y: 10, align: 'center' },
          ],
        },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    // The row shows where it sits; its name opens the editor (one at a time) with the fields.
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toBe('40, 30')
    const opener = (name: string) => wrapper.findAll('.item-name').find((b) => b.text() === name)!
    await opener('Capture').trigger('click')
    expect(wrapper.get('tr.editor').text()).toContain(t('scene.outside'))
    await opener('Chat overlay').trigger('click')
    expect(wrapper.findAll('tr.editor')).toHaveLength(1)
    expect(wrapper.get('tr.editor').text()).not.toContain(t('scene.outside'))
    const x = wrapper.get(`input[aria-label="${t('scene.x', { item: 'Chat overlay' })}"]`)
    await x.setValue('100')
    await x.trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, placement: { x: 100, y: 30, align: 'top_left' } },
    })
    // The editor stays as it was (no rebuild), and the row's summary follows.
    expect(wrapper.find('tr.editor').exists()).toBe(true)
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toBe('100, 30')
    // OBS sends no event for a moved item: the next change keeps the X just saved.
    const y = wrapper.get(`input[aria-label="${t('scene.y', { item: 'Chat overlay' })}"]`)
    await y.setValue('80')
    await y.trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, placement: { x: 100, y: 80, align: 'top_left' } },
    })
  })

  it('moves an item to the front, the back, a typed place or below another, and by dragging', async () => {
    const wrapper = await page()
    const four = ['A', 'B', 'C', 'D'].map((n, i) => item(10 + i, n, 'browser_source'))
    snapshot(connected('Game', four))
    await flushPromises()
    // The row menu's entries, as OpenVue's popup Menu gets them.
    const pick = async (name: string, label: string) => {
      await wrapper.get(`button[aria-label="${t('scene.moreMoves', { item: name })}"]`).trigger('click')
      const menu = wrapper.findAllComponents(Menu).find((m) => m.props('model')?.some((i) => i.label === label))!
      menu.props('model')!.find((i) => i.label === label)!.command!({} as never)
      await flushPromises()
    }
    // C to the front, B to the back (front to back from 0: B is 1, C is 2).
    await pick('C', t('scene.toFront'))
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 12, position: 0 } })
    await pick('B', t('scene.toBack'))
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 11, position: 3 } })
    // A typed place is counted from 1.
    await wrapper.findAll('.item-name').find((b) => b.text() === 'A')!.trigger('click')
    const index = wrapper.get('input#index-10')
    await index.setValue('3')
    await index.trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 10, position: 2 } })
    // It stays shown until OBS reports the new order, not the old place for a moment.
    expect((index.element as HTMLInputElement).value).toBe('3')
    // Dragging D onto the top half of B lands it right above B.
    const rows = () => wrapper.findAll('tbody tr[data-item]')
    const b = rows().find((r) => r.attributes('data-item') === '11')!
    vi.spyOn(b.element, 'getBoundingClientRect').mockReturnValue({ top: 0, height: 20 } as DOMRect)
    await rows().find((r) => r.attributes('data-item') === '13')!.trigger('dragstart')
    await b.trigger('dragover', { clientY: 5 })
    await b.trigger('drop')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 13, position: 1 } })
  })

  it('gives the order box back to OBS when it never reports the place asked for', async () => {
    vi.useFakeTimers()
    const wrapper = await page()
    const order = (...names: string[]) => snapshot(connected('Game', names.map((n) => item(n.charCodeAt(0), n, 'browser_source'))))
    order('A', 'B', 'C')
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'A')!.trigger('click')
    const index = wrapper.get<HTMLInputElement>('input#index-65')
    await index.setValue('3')
    await index.trigger('blur')
    await flushPromises()
    expect(index.element.value).toBe('3')
    await vi.advanceTimersByTimeAsync(1600)
    expect(index.element.value).toBe('1')
    order('B', 'A', 'C')
    await flushPromises()
    expect(index.element.value).toBe('2')
  })

  it('resizes an item keeping its ratio unless 等比例 is turned off, and shows the size in its row', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: { ...unturned, canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40, y: 30, align: 'top_left', width: 400, height: 600 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const geo = () => wrapper.findAll('tbody tr')[0].get('.geo')
    // The position, and the size on a line of its own under it.
    expect([geo().element.firstChild!.textContent, geo().get('span').text()]).toEqual(['40, 30', '400 × 600'])
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    const width = () => wrapper.get(`input[aria-label="${t('scene.width', { item: 'Chat overlay' })}"]`)
    await width().setValue('200')
    await width().trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, size: { width: 200, height: 300 } } })
    expect(geo().get('span').text()).toBe('200 × 300')
    await wrapper.findAll('button').find((b) => b.text() === t('scene.ratio'))!.trigger('click')
    await width().setValue('250')
    await width().trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, size: { width: 250, height: 300 } } })
  })

  it('sends nothing when a number field showing a rounded value is only focused and left', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/transform'
            ? { rotation: 12.34567, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
            : path === '/api/admin/obs/source'
              ? { family: 'browser', fields: {} }
              : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40.44, y: -0.04, align: 'top_left', width: 640.4, height: 360.6 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    const leave = async () => {
      for (const input of wrapper.findAll('tr.editor input.p-inputnumber-input')) {
        await input.trigger('focus')
        await input.trigger('blur')
      }
      await flushPromises()
    }
    await leave()
    await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
    await flushPromises()
    await leave()
    expect(put.mock.calls).toEqual([])
  })

  it('puts the number back in every number field that is cleared, and sends nothing', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params?: { query?: { input?: string } } }) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/transform'
            ? { rotation: 15, flip_h: false, flip_v: false, crop: { top: 1, right: 2, bottom: 3, left: 4 }, bounds: 'none' }
            : path === '/api/admin/obs/source'
              ? init?.params?.query?.input === 'Capture'
                ? { family: 'text', fields: { text: 'hi', font: { face: 'Arial', size: 48 } }, url_hidden: false }
                : { family: 'browser', fields: { width: 400, height: 600 }, url_hidden: false }
              : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40, y: 30, align: 'top_left', width: 640, height: 360 }, { item: 1, x: 0, y: 0, align: 'top_left', width: 10, height: 10 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const fields = () => wrapper.findAll<HTMLInputElement>('tr.editor input.p-inputnumber-input')
    const values = () => fields().map((f) => f.element.value)
    const clearAll = async (name: string, tab: string, shown: string[]) => {
      const item = wrapper.findAll('.item-name').find((b) => b.text() === name)!
      if (item.attributes('aria-expanded') !== 'true') await item.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t(`scene.tabs.${tab}`))!.trigger('click')
      await flushPromises()
      expect(values()).toEqual(shown)
      for (const i of shown.keys()) {
        await fields()[i]!.setValue('')
        await fields()[i]!.trigger('blur')
        await flushPromises()
      }
      expect(values(), `${name} ${tab}`).toEqual(shown)
    }
    // X, Y, width, height; rotation and the crop (top, bottom, left, right); the order.
    const layout = ['40', '30', '640', '360', '15', '1', '3', '4', '2', '1']
    await clearAll('Chat overlay', 'layout', layout)
    // With an item picked to align to, the offsets come first.
    ;(wrapper.vm as unknown as { rel: { ref: string } }).rel.ref = '1'
    await flushPromises()
    await clearAll('Chat overlay', 'layout', ['0', '0', ...layout])
    await clearAll('Chat overlay', 'source', ['400', '600'])
    await clearAll('Capture', 'source', ['48'])
    expect(put.mock.calls).toEqual([])
  })

  it('takes a typed limit on a field whose shown value is outside it', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: { ...unturned, canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40, y: 30, align: 'top_left', width: 0.4, height: 0.4 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    const width = wrapper.get(`input[aria-label="${t('scene.width', { item: 'Chat overlay' })}"]`)
    await width.setValue('1')
    await width.trigger('blur')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, size: { width: 1, height: 1 } } })
  })

  it('keeps a locked item where it is: its fields are off, its order still changes, and 解鎖 unlocks it', async () => {
    vi.spyOn(client, 'GET').mockImplementation((() =>
      Promise.resolve({
        data: { ...unturned, canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40, y: 30, align: 'top_left', width: 400, height: 600 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected('Game', [item(2, 'Chat overlay', 'browser_source', true, true), item(1, 'Capture', 'spout_capture')]))
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    const editor = wrapper.get('tr.editor')
    expect(editor.text()).toContain(t('scene.lockedNote'))
    for (const label of [t('scene.x', { item: 'Chat overlay' }), t('scene.width', { item: 'Chat overlay' })])
      expect(editor.get(`input[aria-label="${label}"]`).attributes('disabled')).toBeDefined()
    expect(editor.get('input#index-2').attributes('disabled')).toBeUndefined()
    await editor.findAll('button').find((b) => b.text() === t('scene.unlock'))!.trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, locked: false } })
  })

  it('aligns an item once below another, centred, with an offset, keeping its own align point, also turned', async () => {
    let rotation = 0
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/transform'
            ? { rotation, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
            : {
                canvas: { width: 1920, height: 1080 },
                items: [
                  { item: 2, x: 0, y: 0, align: 'top_left', width: 100, height: 50 },
                  { item: 1, x: 100, y: 200, align: 'top_left', width: 300, height: 100 },
                ],
              },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    const vm = wrapper.vm as unknown as { rel: { ref: string; side: string; cross: string; ox: number; oy: number } }
    Object.assign(vm.rel, { ref: '1', side: 'bottom', cross: 'middle', ox: 0, oy: 10 })
    await flushPromises()
    await wrapper.findAll('tr.editor button').find((b) => b.text() === t('scene.moveThere'))!.trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, placement: { x: 200, y: 310, align: 'top_left' } },
    })
    // Turned: both take the room they take turned (100 × 50 covers 50 × 100).
    rotation = 90
    await wrapper.findAll('tr.editor button').find((b) => b.text() === t('scene.moveThere'))!.trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, placement: { x: 75, y: 510, align: 'top_left' } },
    })
  })

  it('aligns only to the reference chosen for this item, and never to a reference that is gone', async () => {
    // The transform reads wait until released, as a slow OBS would.
    let held: (() => void)[] = []
    let rotation = 0
    const release = () => {
      held.forEach((answer) => answer())
      held = []
    }
    vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
      const answer = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
      if (path === '/api/admin/obs/transform')
        return new Promise((resolve) => {
          held.push(() => resolve(answer({ rotation, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' })))
        })
      return Promise.resolve(
        answer({
          canvas: { width: 1920, height: 1080 },
          items: [
            { item: 2, x: 0, y: 0, align: 'top_left', width: 100, height: 50 },
            { item: 1, x: 100, y: 200, align: 'top_left', width: 300, height: 100 },
          ],
        }),
      )
    }) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const vm = wrapper.vm as unknown as { rel: { ref: string; side: string } }
    const openItem = async (name: string) => {
      await wrapper.findAll('.item-name').find((b) => b.text() === name)!.trigger('click')
      await flushPromises()
    }
    const apply = async () => {
      await flushPromises()
      await wrapper.findAll('tr.editor button').find((b) => b.text() === t('scene.moveThere'))!.trigger('click')
      await flushPromises()
    }

    // The canvas's own places are the nine buttons.
    const onCanvas = async (at: string) => {
      await wrapper.get(`tr.editor [role="group"] button[aria-label="${t(`scene.aligns.${at}`)}"]`).trigger('click')
      await flushPromises()
    }

    // Chosen for Chat overlay, then Capture opened: Capture has no reference picked.
    await openItem('Chat overlay')
    Object.assign(vm.rel, { ref: '1', side: 'bottom' })
    await openItem('Capture')
    expect(vm.rel.ref).toBeNull()

    // A reference not in the list: said so, nothing moves.
    await openItem('Chat overlay')
    vm.rel.ref = '99'
    put.mockClear()
    await apply()
    expect(put).not.toHaveBeenCalled()
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('scene.relativeMissing') }))

    // Another item opened while the reads were out, even switching back before they answer: nothing moves.
    vm.rel.ref = '1'
    await apply()
    await openItem('Capture')
    release()
    await flushPromises()
    expect(put).not.toHaveBeenCalled()
    await openItem('Chat overlay')
    vm.rel.ref = '1'
    await apply()
    await openItem('Capture')
    await openItem('Chat overlay')
    release()
    await flushPromises()
    expect(put).not.toHaveBeenCalled()

    // A turned item's answer arriving after another item opened: nothing said, nothing moves.
    rotation = 90
    toastAdd.mockClear()
    vm.rel.ref = '1'
    await apply()
    await openItem('Capture')
    release()
    await flushPromises()
    expect(toastAdd).not.toHaveBeenCalled()
    expect(put).not.toHaveBeenCalled()
    rotation = 0
    await openItem('Chat overlay')

    // Applied twice before the reads answer: only the latest choice moves the item.
    vm.rel.ref = '1'
    await apply()
    await onCanvas('bottom')
    // The first one's reads answer, then the second's.
    release()
    await flushPromises()
    release()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, placement: { x: 910, y: 1030, align: 'top_left' } },
    })
    put.mockClear()

    // The reference removed while the reads were out: said so, nothing moves (Chat overlay is open).
    vm.rel.ref = '1'
    toastAdd.mockClear()
    await apply()
    snapshot(connected('Game', [item(2, 'Chat overlay', 'browser_source')]))
    await flushPromises()
    release()
    await flushPromises()
    expect(put).not.toHaveBeenCalled()
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('scene.relativeMissing') }))
  })

  it('drags an item on the map, asking OBS once when it is let go, and puts it at the canvas parts', async () => {
    let at = { item: 2, x: 40, y: 30, align: 'top_left', width: 400, height: 600 }
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/transform' ? unturned : { canvas: { width: 1920, height: 1080 }, items: [at] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    await flushPromises()
    expect(wrapper.get('tr.editor figcaption').text()).toBe(t('scene.canvasSize', { width: 1920, height: 1080 }))
    // One canvas pixel is one screen pixel here.
    Object.assign(wrapper.get('tr.editor svg').element, { getScreenCTM: () => ({ a: 1 }) })
    const x = () => wrapper.get<HTMLInputElement>(`input[aria-label="${t('scene.x', { item: 'Chat overlay' })}"]`).element.value
    const drag = async (to: number) => {
      const grab = wrapper.get('tr.editor rect.grab')
      Object.assign(grab.element, { setPointerCapture() {} })
      await grab.trigger('pointerdown', { button: 0, isPrimary: true, clientX: 0, clientY: 0 })
      for (const clientX of [to / 4, to / 2, to]) await grab.trigger('pointermove', { clientX, clientY: 0 })
      // A second finger or a pen on it neither moves it nor lets it go.
      await grab.trigger('pointerdown', { pointerId: 2, button: 0, isPrimary: true, clientX: 600, clientY: 0 })
      await grab.trigger('pointermove', { pointerId: 2, clientX: 700, clientY: 0 })
      await grab.trigger('pointerup', { pointerId: 2 })
      expect(x()).toBe(String(40 + to))
      expect(put).not.toHaveBeenCalled()
      await grab.trigger('pointerup')
      await flushPromises()
    }
    await drag(100)
    expect(put.mock.calls).toEqual([['/api/admin/obs/item', { body: { scene: 'Game', item: 2, placement: { x: 140, y: 30, align: 'top_left' } } }]])
    expect(x()).toBe('140')

    // Refused: the position is read again and shows what OBS has.
    at = { ...at, x: 140 }
    put.mockClear()
    put.mockImplementation(() => fail('obs.command_failed', 502))
    const grab = () => wrapper.get('tr.editor rect.grab')
    Object.assign(wrapper.get('tr.editor svg').element, { getScreenCTM: () => ({ a: 1 }) })
    Object.assign(grab().element, { setPointerCapture() {} })
    await grab().trigger('pointerdown', { button: 0, isPrimary: true, clientX: 0, clientY: 0 })
    await grab().trigger('pointermove', { clientX: 200, clientY: 0 })
    await grab().trigger('pointerup')
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'error' }))
    expect(x()).toBe('140')
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toContain('140, 30')

    put.mockClear()
    put.mockImplementation(ok)
    const places = wrapper.findAll(`tr.editor [role="group"][aria-label="${t('scene.toCanvas')}"] button`)
    expect(places).toHaveLength(9)
    // 400 × 600 on 1920 × 1080: each press moves it to that part, from where the one before left it.
    for (const button of places) {
      await button.trigger('click')
      await flushPromises()
    }
    expect(put.mock.calls.map((c) => [c[1].body.placement.x, c[1].body.placement.y])).toEqual(
      [0, 240, 480].flatMap((y) => [0, 760, 1520].map((px) => [px, y])),
    )
  })

  it('turns, flips and resets an item in place, sending the part changed and the new position as one change', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/transform'
            ? { rotation: 0, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
            : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 40, y: 30, align: 'top_left', width: 400, height: 600 }] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    await flushPromises()
    // 400 × 600 from 40, 30: its middle stays at 240, 330.
    const at = (x: number, y: number) => ({ x: expect.closeTo(x), y: expect.closeTo(y), align: 'top_left' })
    const button = (label: string) => wrapper.findAll('tr.editor button').find((b) => b.text() === label)!
    await button('90°').trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, transform: { rotation: 90 }, placement: at(540, 130) } })
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toContain('90°')
    await button(t('scene.flip_h')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, transform: { flip_h: true }, placement: at(540, 530) } })
    const placementReads = () => vi.mocked(client.GET).mock.calls.filter((c) => c[0] === '/api/admin/obs/placements').length
    const before = placementReads()
    await button(t('scene.resetTransform')).trigger('click')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/item', {
      body: { scene: 'Game', item: 2, transform: unturned, placement: at(40, 30) },
    })
    expect(put).toHaveBeenCalledTimes(3)
    // Crop and bounding box change the size on the canvas: the positions and sizes are read again.
    expect(placementReads()).toBe(before + 1)
  })

  it('keeps the turn of the scene now edited when an older read answers late', async () => {
    let lateAnswer!: () => void
    const transform = (rotation: number) => ({ rotation, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' })
    const reply = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
    vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params?: { query?: { scene?: string } } }) => {
      if (path !== '/api/admin/obs/transform')
        return Promise.resolve(reply({ canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 0, y: 0, align: 'top_left', width: 400, height: 600 }] }))
      if (init?.params?.query?.scene === 'Game') return new Promise((r) => (lateAnswer = () => r(reply(transform(0)))))
      return Promise.resolve(reply(transform(90)))
    }) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const openTransform = async (name: string) => {
      await wrapper.findAll('.item-name').find((b) => b.text() === name)!.trigger('click')
      await flushPromises()
    }
    await openTransform('Chat overlay')
    // Another scene goes on air whose item 2 is turned 90°; then the first read answers.
    const other = connected('Opening')
    other.scenes[0].items = [item(2, 'Logo', 'image_source')] as never[]
    send({ type: 'obs.state', payload: other })
    await flushPromises()
    // The other scene starts with its editors closed.
    expect(wrapper.find('tr.editor').exists()).toBe(false)
    await openTransform('Logo')
    lateAnswer()
    await flushPromises()
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).toContain('90°')
  })

  it('drops a late transform read once another scene is edited, with a group there', async () => {
    let lateAnswer!: () => void
    const transform = { rotation: 45, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
    const reply = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      path === '/api/admin/obs/transform'
        ? new Promise((r) => (lateAnswer = () => r(reply(transform))))
        : Promise.resolve(reply({ canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 0, y: 0, align: 'top_left', width: 400, height: 600 }] }))) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Chat overlay')!.trigger('click')
    await flushPromises()
    // The other scene's item 2 is a group, and its editor is closed: nothing is read for it.
    const other = connected('Opening')
    other.scenes[0].items = [item(2, 'Cam set', 'group')] as never[]
    send({ type: 'obs.state', payload: other })
    await flushPromises()
    lateAnswer()
    await flushPromises()
    expect(wrapper.findAll('tbody tr')[0].get('.geo').text()).not.toContain('45°')
  })

  it("reads a source's settings under 來源設定, saying where only OBS can change them", async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params?: { query?: { input?: string } } }) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/source'
            ? init?.params?.query?.input === 'Capture'
              ? { family: 'other', fields: {}, url_hidden: false }
              : { family: 'browser', fields: { width: 400 }, url_hidden: true }
            : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const openSource = async (name: string) => {
      await wrapper.findAll('.item-name').find((b) => b.text() === name)!.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
      await flushPromises()
    }
    await openSource('Chat overlay')
    expect(wrapper.get('tr.editor').text()).toContain(t('scene.sourceShared', { source: 'Chat overlay' }))
    expect(wrapper.get('tr.editor').text()).toContain(t('scene.sourceUrlHidden'))
    await openSource('Capture')
    expect(wrapper.get('tr.editor').text()).toContain(t('scene.sourceInObs'))
    // The open row shows another source now (an item with the same ID): that source's settings are read.
    send({ type: 'obs.state', payload: connected('Game', [item(1, 'Other overlay', 'browser_source')]) })
    await flushPromises()
    expect(client.GET).toHaveBeenCalledWith('/api/admin/obs/source', { params: { query: { input: 'Other overlay' } } })
    expect(wrapper.get('tr.editor').text()).toContain(t('scene.sourceUrlHidden'))
  })

  it("changes an image source's file with the one 換檔案 picks, in the desktop app and with OBS on this computer only", async () => {
    let local = true
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/source'
            ? { family: 'image', fields: { file: 'D:/old.png' }, url_hidden: false }
            : path === '/api/admin/obs/sources'
              ? { local, sources: [] }
              : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const put = vi.spyOn(client, 'PUT').mockImplementation(ok as never)
    const open = async () => {
      const wrapper = await page()
      snapshot(connected('Game', [item(1, 'Logo', 'image_source')]))
      await flushPromises()
      await wrapper.findAll('.item-name').find((b) => b.text() === 'Logo')!.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
      await flushPromises()
      return { wrapper, pick: () => wrapper.findAll('tr.editor button').find((b) => b.text() === t('scene.src.pickFile')) }
    }
    const browser = await open()
    expect(browser.wrapper.get('tr.editor').text()).toContain(t('scene.src.file'))
    expect(browser.pick()).toBeUndefined()
    browser.wrapper.unmount()
    Object.assign(window, { __TAURI_INTERNALS__: {} })
    try {
      const { wrapper, pick } = await open()
      vi.mocked(invoke).mockResolvedValueOnce(null)
      await pick()!.trigger('click')
      await flushPromises()
      expect(put).not.toHaveBeenCalled()
      vi.mocked(invoke).mockResolvedValueOnce('D:\\new.png')
      await pick()!.trigger('click')
      await flushPromises()
      expect(invoke).toHaveBeenCalledWith('pick_image_file')
      expect(put).toHaveBeenCalledWith('/api/admin/obs/source', { body: { input: 'Logo', fields: { file: 'D:\\new.png' } } })
      wrapper.unmount()
      local = false
      const remote = await open()
      expect(remote.wrapper.get('tr.editor').text()).toContain(t('scene.src.fileRemote'))
      expect(remote.pick()).toBeUndefined()
    } finally {
      delete (window as { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__
    }
  })

  it("changes a browser source's CSS and refreshes it, and a text source's color, one field at a time", async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params?: { query?: { input?: string } } }) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/source'
            ? init?.params?.query?.input === 'Capture'
              ? { family: 'text', fields: { text: 'hi', color: 0xffffff }, url_hidden: false }
              : { family: 'browser', fields: { url: 'http://127.0.0.1:47810/overlay/chat/', width: 400, height: 600, css: '' }, url_hidden: false }
            : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const post = vi.fn(ok)
    vi.spyOn(client, 'POST').mockImplementation(post as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const openSource = async (name: string) => {
      await wrapper.findAll('.item-name').find((b) => b.text() === name)!.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
      await flushPromises()
    }
    await openSource('Chat overlay')
    const placementReads = () => vi.mocked(client.GET).mock.calls.filter((c) => (c[0] as string) === '/api/admin/obs/placements').length
    const reads = placementReads()
    const css = wrapper.get(`textarea[aria-label="${t('scene.src.css')}"]`)
    await css.setValue('body { color: red; }')
    await css.trigger('change')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/source', { body: { input: 'Chat overlay', fields: { css: 'body { color: red; }' } } })
    // A source change may resize it on the canvas: positions and sizes are read again.
    expect(placementReads()).toBeGreaterThan(reads)
    // Refused: the source is read again, so the form shows what OBS has.
    const sourceReads = () => vi.mocked(client.GET).mock.calls.filter((c) => (c[0] as string) === '/api/admin/obs/source').length
    const readsBefore = sourceReads()
    put.mockImplementationOnce(() => Promise.resolve({ error: { code: 'obs.command_failed' }, response: new Response(null, { status: 502 }) }))
    await css.setValue('body { color: blue; }')
    await css.trigger('change')
    await flushPromises()
    expect(sourceReads()).toBe(readsBefore + 1)
    await wrapper.findAll('tr.editor button').find((b) => b.text() === t('scene.src.refresh'))!.trigger('click')
    await flushPromises()
    expect(post).toHaveBeenLastCalledWith('/api/admin/obs/source/refresh', { body: { input: 'Chat overlay' } })
    await openSource('Capture')
    const color = wrapper.get<HTMLInputElement>(`input[type="color"]`)
    const colors = () => put.mock.calls.map((c) => c[1].body.fields.color).filter((c) => c !== undefined)
    // The picker is open (only `input` comes): the first color goes out at once, then the last one, not those between.
    let sent!: () => void
    put.mockImplementationOnce(() => new Promise((r) => (sent = () => r({ data: undefined, response: new Response(null, { status: 204 }) }))))
    const toasts = toastAdd.mock.calls.length
    for (const c of ['#00ff00', '#0000ff', '#ff0000']) {
      color.element.value = c
      await color.trigger('input')
    }
    await flushPromises()
    expect(colors()).toEqual([0x00ff00])
    expect(color.element.value, 'the box keeps the color picked last').toBe('#ff0000')
    sent()
    await flushPromises()
    expect(colors()).toEqual([0x00ff00, 0x0000ff])
    expect(toastAdd, 'nothing said while picking').toHaveBeenCalledTimes(toasts)
    await color.trigger('change')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/source', { body: { input: 'Capture', fields: { color: 0x0000ff } } })
    expect(toastAdd).toHaveBeenCalledTimes(toasts + 1)

    // The font's size changed before its face is saved: the size goes out after, with the new face.
    let release!: () => void
    put.mockImplementationOnce(() => new Promise((r) => (release = () => r({ data: undefined, response: new Response(null, { status: 204 }) }))))
    const face = wrapper.get(`input[aria-label="${t('scene.src.fontFace')}"]`)
    // Typing sends nothing; leaving the field saves the name.
    await face.setValue('Noto Sans TC')
    const fonts = () => put.mock.calls.filter((c) => c[1].body.fields.font).map((c) => c[1].body.fields.font)
    expect(fonts()).toEqual([])
    await face.trigger('blur')
    // The picker reports leaving the field a moment later.
    await vi.waitFor(() => expect(fonts()).toEqual([{ face: 'Noto Sans TC' }]))
    const size = wrapper.findAllComponents(InputNumber).find((c) => c.props('ariaLabel') === t('scene.src.fontSize'))!
    size.vm.$emit('update:modelValue', 48)
    await flushPromises()
    expect(fonts()).toEqual([{ face: 'Noto Sans TC' }])
    release()
    await flushPromises()
    expect(fonts()).toEqual([{ face: 'Noto Sans TC' }, { face: 'Noto Sans TC', size: 48 }])
  })

  it("keeps a change made while the source is read again, rather than the read's older fields", async () => {
    let late!: () => void
    let reads = 0
    vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params?: { query?: { input?: string } } }) => {
      const reply = (data: unknown) => ({ data, response: new Response(null, { status: 200 }) })
      if (path !== '/api/admin/obs/source') return Promise.resolve(reply({ canvas: { width: 1920, height: 1080 }, items: [] }))
      if (init?.params?.query?.input === 'Capture') return Promise.resolve(reply({ family: 'text', fields: { text: 'hi' }, url_hidden: false }))
      const old = reply({ family: 'browser', fields: { url: 'http://127.0.0.1:47810/overlay/chat/', css: 'old' }, url_hidden: false })
      // The second read of the overlay answers only after the change below.
      return ++reads === 2 ? new Promise((r) => (late = () => r(old))) : Promise.resolve(old)
    }) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const openSource = async (name: string) => {
      await wrapper.findAll('.item-name').find((b) => b.text() === name)!.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
      await flushPromises()
    }
    await openSource('Chat overlay')
    await openSource('Capture')
    await openSource('Chat overlay')
    const css = () => wrapper.get(`textarea[aria-label="${t('scene.src.css')}"]`)
    await css().setValue('new')
    await css().trigger('change')
    await flushPromises()
    late()
    await flushPromises()
    expect((css().element as HTMLTextAreaElement).value).toBe('new')
  })

  it('lists capture choices from OBS, showing the window only for a specific window', async () => {
    let mode = 'any'
    const get = vi.fn((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/source'
            ? { family: 'game', fields: { capture_mode: mode }, url_hidden: false }
            : path === '/api/admin/obs/source/options'
              ? [{ name: 'My Game', value: 'game.exe:My Game' }]
              : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      }),
    )
    vi.spyOn(client, 'GET').mockImplementation(get as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const openSource = async () => {
      await wrapper.findAll('.item-name').find((b) => b.text() === 'Capture')!.trigger('click')
      await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
      await flushPromises()
    }
    await openSource()
    const labels = () => wrapper.findAllComponents(Select).map((c) => c.props('ariaLabel'))
    expect(labels()).toContain(t('scene.src.capture_mode'))
    expect(labels()).not.toContain(t('scene.src.window'))
    // Closing and opening the editor again reads the source again.
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Capture')!.trigger('click')
    mode = 'window'
    await openSource()
    const window = wrapper.findAllComponents(Select).find((c) => c.props('ariaLabel') === t('scene.src.window'))!
    window.vm.$emit('show')
    await flushPromises()
    expect(get).toHaveBeenCalledWith('/api/admin/obs/source/options', { params: { query: { input: 'Capture', property: 'window' } } })
    window.vm.$emit('update:modelValue', 'game.exe:My Game')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/source', { body: { input: 'Capture', fields: { window: 'game.exe:My Game' } } })
  })

  it('switches a video capture to its custom mode when a resolution is picked, or OBS ignores it', async () => {
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data:
          path === '/api/admin/obs/source'
            ? { family: 'video_capture', fields: { res_type: 0 }, url_hidden: false }
            : path === '/api/admin/obs/source/options'
              ? []
              : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('.item-name').find((b) => b.text() === 'Capture')!.trigger('click')
    await wrapper.findAll('.editor-tabs button').find((b) => b.text() === t('scene.tabs.source'))!.trigger('click')
    await flushPromises()
    wrapper.findAllComponents(Select).find((c) => c.props('ariaLabel') === t('scene.src.resolution'))!.vm.$emit('update:modelValue', '1920x1080')
    await flushPromises()
    expect(put).toHaveBeenLastCalledWith('/api/admin/obs/source', { body: { input: 'Capture', fields: { res_type: 1, resolution: '1920x1080' } } })
  })

  it('moves an item forward or back, counted front to back, and keeps the ends from going further', async () => {
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const forward = (name: string) => wrapper.get(`button[aria-label="${t('scene.forward', { item: name })}"]`)
    const back = (name: string) => wrapper.get(`button[aria-label="${t('scene.backward', { item: name })}"]`)
    expect(forward('Chat overlay').attributes('disabled')).toBeDefined()
    expect(back('Capture').attributes('disabled')).toBeDefined()
    await back('Chat overlay').trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, position: 1 } })
  })

  it('greys out everything that would reach OBS while it is down', async () => {
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const off = () => ['#studio-mode', '[data-item] input[role="switch"]', '.scene-list button', `[aria-label="${t('scene.lockItem', { item: 'Capture' })}"]`].map((s) => wrapper.get(s).attributes('disabled') !== undefined)
    expect(off()).toEqual([false, false, false, false])
    setServicesDown({ twitch: false, obs: true })
    await flushPromises()
    expect(off()).toEqual([true, true, true, true])
    expect(wrapper.get('[data-item]').attributes('draggable')).toBe('false')
    setServicesDown({ twitch: false, obs: false })
  })

  it('offers the leaderboard in the overlay menu until its source has a row of its own, and never an unbuilt overlay', async () => {
    const goals = OVERLAYS.find((o) => o.id === 'goals')!
    goals.path = '/overlay/goals/'
    onTestFinished(() => void (goals.path = undefined))
    const board = { name: 'Board', overlay: '/overlay/leaderboard/?board=checkins&period=month', scenes: ['Opening'], indirect: [] }
    let sources: unknown[] = []
    vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
      Promise.resolve({
        data: path === '/api/admin/obs/sources' ? { local: true, sources } : { canvas: { width: 1920, height: 1080 }, items: [] },
        response: new Response(null, { status: 200 }),
      })) as never)
    const wrapper = await page()
    snapshot(connected())
    const labels = async () => {
      useObsSources(true)
      await flushPromises()
      return wrapper.findAllComponents(Menu).flatMap((m) => (m.props('model') ?? []).map((i) => String(i.label)))
    }
    const generic = t('scene.overlayOption', { name: t('scene.leaderboard'), size: '400 × 500' })
    expect(await labels()).toContain(generic)
    expect((await labels()).filter((l) => l.includes(t('obsSources.names.goals')))).toEqual([])
    sources = [board]
    const after = await labels()
    expect(after).not.toContain(generic)
    expect(after.filter((l) => l.includes('400 × 500'))).toHaveLength(1)
  })

  it('says OBS is not connected and links to its settings', async () => {
    const wrapper = await page()
    snapshot(empty)
    await flushPromises()
    expect(wrapper.text()).toContain(t('scene.notConnected'))
    expect(wrapper.get('a').attributes('href')).toContain('/settings/connections#obs')
    expect(wrapper.find('table').exists()).toBe(false)
  })

  it('lists scenes with the one on air pressed, and switches through the Host', async () => {
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const buttons = wrapper.findAll('ul button')
    expect(buttons.map((b) => [b.get('.name').text(), b.attributes('aria-pressed')])).toEqual([
      ['Opening', 'false'],
      ['Game', 'true'],
    ])
    // The scene on air carries the same 直播中 pill as the item table's heading.
    expect(buttons[1].get('.stag.live').text()).toBe(t('scene.onAir'))

    await buttons[0].trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/scene', { body: { scene: 'Opening' } })
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'success', summary: t('scene.switched', { scene: 'Opening' }) }))
    // The view follows OBS, not the click.
    expect(wrapper.get('[aria-pressed="true"] .name').text()).toBe('Game')
    send({ type: 'obs.state', payload: connected('Opening') })
    await flushPromises()
    expect(wrapper.get('[aria-pressed="true"] .name').text()).toBe('Opening')
    expect(wrapper.text()).toContain(t('scene.noItems'))
  })

  it('shows the items front to back and asks OBS to change one', async () => {
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    const rows = wrapper.findAll('tbody tr')
    // A known kind reads as its name; another shows as OBS names it.
    expect(rows.map((r) => [r.get('.num').text(), r.get('th .item-name').text(), r.get('.kind-cell').text()])).toEqual([
      ['1', 'Chat overlay', t('scene.kinds.browser')],
      ['2', 'Capture', 'spout_capture'],
    ])

    const show = () => wrapper.get(`[aria-label="${t('scene.showItem', { item: 'Capture' })}"]`)
    const checked = () => show().element.closest('.p-toggleswitch')!.classList.contains('p-toggleswitch-checked')
    expect(checked()).toBe(false)
    await show().trigger('change')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 1, enabled: true } })
    send({ type: 'obs.state', payload: connected('Game', [item(2, 'Chat overlay', 'browser_source'), item(1, 'Capture', 'spout_capture', true)]) })
    await flushPromises()
    expect(checked()).toBe(true)

    const lock = wrapper.get(`[aria-label="${t('scene.lockItem', { item: 'Chat overlay' })}"]`)
    expect(lock.attributes('aria-pressed')).toBe('false')
    await lock.trigger('click')
    await flushPromises()
    expect(put).toHaveBeenCalledWith('/api/admin/obs/item', { body: { scene: 'Game', item: 2, locked: true } })
  })

  it('reports a refused command and puts the switch back where OBS has it', async () => {
    put.mockImplementation(() => fail('obs.not_found', 404))
    const wrapper = await page()
    snapshot(connected())
    await flushPromises()
    await wrapper.findAll('ul button')[0].trigger('click')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ summary: t('errors.obs.not_found') }))

    const show = () => wrapper.get(`[aria-label="${t('scene.showItem', { item: 'Capture' })}"]`)
    await show().trigger('change')
    await flushPromises()
    expect(toastAdd).toHaveBeenCalledTimes(2)
    expect(show().element.closest('.p-toggleswitch')!.classList).not.toContain('p-toggleswitch-checked')
  })
})

describe('kindKey', () => {
  it('shares one name across versioned kinds and leaves unknown ones alone', () => {
    expect(kindKey('text_gdiplus_v3')).toBe('scene.kinds.text')
    expect(kindKey('scene')).toBe('scene.kinds.scene')
    expect(kindKey('obs-shaderfilter')).toBeNull()
  })
})
