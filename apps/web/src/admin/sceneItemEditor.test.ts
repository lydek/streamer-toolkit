// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { expect, it, vi } from 'vitest'
import { computed, nextTick, ref } from 'vue'
import { client } from './api'
import { alignedCorner } from './relativeAlign'
import type { ItemRow } from './scenes'
import { i18n } from '../i18n'
import { ALIGNS, type ItemEditor, RESET, anchoredAt, extentOf, onCanvas, snapped, turnedInPlace, useItemEditor } from './sceneItemEditor'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

it('puts an item inside the canvas at the part pressed', () => {
  const at = ALIGNS.map((a) => {
    const { side, cross, ox, oy } = onCanvas(a)
    const { left, top } = alignedCorner({ width: 100, height: 50 }, { left: 0, top: 0, width: 1000, height: 500 }, side, cross, { x: ox, y: oy }, true)
    return [left, top]
  })
  expect(at).toEqual([[0, 0], [450, 0], [900, 0], [0, 225], [450, 225], [900, 225], [0, 450], [450, 450], [900, 450]])
})

it('keeps an item where it is when its anchor point changes, also turned or flipped', () => {
  const now = { x: 1480, y: 720, align: 'top_left' as const, width: 400, height: 280 }
  const at = (tr: Partial<typeof RESET>) => {
    const { x, y, align } = anchoredAt('center', now, { ...RESET, ...tr })
    // And back again.
    const back = anchoredAt('top_left', { ...now, x, y, align }, { ...RESET, ...tr })
    expect([back.x, back.y]).toEqual([expect.closeTo(1480), expect.closeTo(720)])
    return [x, y]
  }
  expect(at({})).toEqual([1680, 860])
  expect(at({ rotation: 90 })).toEqual([expect.closeTo(1340), expect.closeTo(920)])
  expect(at({ flip_h: true })).toEqual([1280, 860])
  expect(at({ flip_h: true, bounds: 'stretch' })).toEqual([1680, 860])
})

it('turns and flips an item in place', () => {
  const now = { x: 1480, y: 720, align: 'top_left' as const, width: 600, height: 200 }
  const quarter = { ...RESET, rotation: 90 }
  const { x, y } = turnedInPlace(now, RESET, quarter)
  const box = extentOf({ ...now, x, y }, quarter)
  expect([box.left, box.top, box.width, box.height].map(Math.round)).toEqual([1680, 520, 200, 600])
  expect(turnedInPlace(now, RESET, { ...RESET, flip_h: true })).toEqual({ x: 2080, y: 720, align: 'top_left' })
})

it('snaps a dragged box to the nearest line in reach', () => {
  const edges = [0, 1920, 1480]
  expect(snapped(12, 400, edges, 960, 40)).toBe(0)
  // Its end against another item's start, its middle on the canvas's.
  expect(snapped(1070, 400, edges, 960, 40)).toBe(1080)
  expect(snapped(745, 400, edges, 960, 40)).toBe(760)
  expect(snapped(300, 400, edges, 960, 40)).toBe(300)
})

it('keeps both of two sides cropped before OBS answers', async () => {
  const data = (path: string) =>
    path === '/api/admin/obs/transform' ? RESET : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 0, y: 0, align: 'top_left', width: 400, height: 300 }] }
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => Promise.resolve({ data: structuredClone(data(path)), response: new Response() })) as never)
  const put = vi.spyOn(client, 'PUT').mockResolvedValue({ response: new Response(null, { status: 204 }) } as never)
  const item = { id: 2, obsId: 2, scene: 'Game', source: 'Cam', kind: 'source', enabled: true } as unknown as ItemRow
  let editor!: ItemEditor
  mount(
    {
      setup() {
        editor = useItemEditor({
          state: computed(() => ({ scenes: [] }) as never),
          target: computed(() => 'Game'),
          current: computed(() => ({ items: [] })),
          rows: computed(() => [item]),
          siblings: () => [item],
          report: () => {},
        })
        return () => null
      },
    },
    { global: { plugins: [i18n] } },
  )
  editor.open.value = 2
  await flushPromises()
  void editor.transform(item, (now) => ({ crop: { ...now.crop, top: 10 } }))
  void editor.transform(item, (now) => ({ crop: { ...now.crop, left: 10 } }))
  await flushPromises()
  expect(put.mock.calls.at(-1)![1]).toMatchObject({ body: { transform: { crop: { top: 10, right: 0, bottom: 0, left: 10 } } } })
  // Before a drag: only what is not known yet is read, and what was changed here stays.
  const reads = vi.mocked(client.GET).mock.calls.length
  await editor.readTurns([item, { ...item, id: 3, obsId: 3 }])
  expect(vi.mocked(client.GET).mock.calls.length).toBe(reads + 1)
  expect(editor.transforms.value.get(3)).toEqual(RESET)
  expect(editor.transforms.value.get(2)!.crop.top).toBe(10)
})

it('turns an item by the size its crop left, and forgets the places of another scene', async () => {
  let width = 200
  let answer: (() => void) | undefined
  let held = false
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
    const data = path === '/api/admin/obs/transform' ? RESET : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, x: 0, y: 0, align: 'top_left', width, height: 100 }] }
    const got = { data: structuredClone(data), response: new Response() }
    return held && path !== '/api/admin/obs/transform' ? new Promise((done) => (answer = () => done(got))) : Promise.resolve(got)
  }) as never)
  const put = vi.spyOn(client, 'PUT').mockResolvedValue({ response: new Response(null, { status: 204 }) } as never)
  put.mockClear()
  const item = { id: 2, obsId: 2, scene: 'Game', source: 'Cam', kind: 'source', enabled: true } as unknown as ItemRow
  const target = ref('Game')
  let editor!: ItemEditor
  mount(
    {
      setup() {
        editor = useItemEditor({
          state: computed(() => ({ scenes: [] }) as never),
          target: computed(() => target.value),
          current: computed(() => ({ items: [] })),
          rows: computed(() => [item]),
          siblings: () => [item],
          report: () => {},
        })
        return () => null
      },
    },
    { global: { plugins: [i18n] } },
  )
  editor.open.value = 2
  await flushPromises()
  width = 100
  held = true
  void editor.transform(item, { crop: { ...RESET.crop, right: 100 } })
  void editor.transform(item, { rotation: 90 })
  await flushPromises()
  // The turn waits for the new size.
  expect(put).toHaveBeenCalledTimes(1)
  answer!()
  await flushPromises()
  expect(put.mock.calls[1]![1]).toMatchObject({ body: { transform: { rotation: 90 }, placement: { x: expect.closeTo(100), y: expect.closeTo(0) } } })

  target.value = 'Break'
  await nextTick()
  expect(editor.placements.value.size).toBe(0)
  expect(editor.canvas.value).toBeUndefined()
})

it('drops what waits, and the ratio left free, once the scene was left, also when it is back', async () => {
  // What OBS has of item 2 in each scene, and the changes it has not answered.
  const at: Record<string, { x: number; y: number; width: number; height: number }> = {
    Game: { x: 0, y: 0, width: 400, height: 300 },
    Break: { x: 0, y: 0, width: 200, height: 100 },
  }
  const answers: (() => void)[] = []
  vi.spyOn(client, 'GET').mockImplementation(((path: string, init: { params: { query: { scene: string } } }) => {
    const data = path === '/api/admin/obs/transform' ? RESET : { canvas: { width: 1920, height: 1080 }, items: [{ item: 2, align: 'top_left', ...at[init.params.query.scene] }] }
    return Promise.resolve({ data: structuredClone(data), response: new Response() })
  }) as never)
  const put = vi.spyOn(client, 'PUT').mockImplementation(((_: string, init: { body: { scene: string; placement?: object; size?: object } }) =>
    new Promise((done) =>
      answers.push(() => {
        Object.assign(at[init.body.scene]!, init.body.placement, init.body.size)
        done({ response: new Response(null, { status: 204 }) })
      }),
    )) as never)
  put.mockClear()
  const target = ref('Game')
  const item = computed(() => ({ id: 2, obsId: 2, scene: target.value, source: 'Cam', kind: 'source', enabled: true }) as unknown as ItemRow)
  let editor!: ItemEditor
  mount(
    {
      setup() {
        editor = useItemEditor({
          state: computed(() => ({ scenes: [] }) as never),
          target: computed(() => target.value),
          current: computed(() => ({ items: [] })),
          rows: computed(() => [item.value]),
          siblings: () => [item.value],
          report: () => {},
        })
        return () => null
      },
    },
    { global: { plugins: [i18n] } },
  )
  await flushPromises()
  editor.toggleRatio(item.value)
  void editor.place(item.value, { x: 30 })
  void editor.place(item.value, { y: 40 })
  await flushPromises()
  target.value = 'Break'
  await flushPromises()
  target.value = 'Game'
  await flushPromises()
  answers[0]!()
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  // Read before OBS had it, so read once more.
  expect(editor.placements.value.get(2)).toMatchObject({ x: 30, y: 0 })

  target.value = 'Break'
  await flushPromises()
  void editor.resize(item.value, 'width', 400)
  await flushPromises()
  expect(put.mock.calls[1]![1]).toMatchObject({ body: { scene: 'Break', size: { width: 400, height: 200 } } })
})

/** An editor whose first change OBS refuses; `answer` sends what OBS has, asked for after that. */
function refusedOnce(fields: Record<string, unknown>) {
  let send!: (fields: object) => void
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    new Promise((r) => {
      if (path === '/api/admin/obs/source') send = (fields) => r({ data: { fields }, response: new Response() })
    })) as never)
  vi.spyOn(client, 'PUT')
    .mockResolvedValueOnce({ error: { code: 'obs.failed' }, response: new Response(null, { status: 502 }) } as never)
    .mockResolvedValue({ response: new Response(null, { status: 204 }) } as never)
  const item = { id: 2, obsId: 2, scene: 'Game', source: 'Title', kind: 'text', enabled: true } as unknown as ItemRow
  let editor!: ItemEditor
  mount(
    {
      setup() {
        editor = useItemEditor({
          state: computed(() => ({ scenes: [] }) as never),
          target: computed(() => 'Game'),
          current: computed(() => ({ items: [] })),
          rows: computed(() => [item]),
          siblings: () => [item],
          report: () => {},
        })
        return () => null
      },
    },
    { global: { plugins: [i18n] } },
  )
  editor.sources.value = new Map([['Title', { fields } as never]])
  return { item, editor, answer: (now: object) => send(now), shown: () => editor.sources.value.get('Title')!.fields }
}

it('keeps a field changed while the one before it was refused', async () => {
  const { item, editor, answer, shown } = refusedOnce({ text: 'old', url: 'old' })
  void editor.setField(item, 'text', 'new')
  void editor.setField(item, 'url', 'new')
  await flushPromises()
  // Read before the second change reached OBS.
  answer({ text: 'old', url: 'old' })
  await flushPromises()
  expect(shown()).toEqual({ text: 'old', url: 'new' })
})

it('keeps a field set back to the value refused before', async () => {
  const { item, editor, answer, shown } = refusedOnce({ shutdown: false })
  for (const on of [true, false, true]) void editor.setField(item, 'shutdown', on)
  await flushPromises()
  answer({ shutdown: false })
  await flushPromises()
  expect(shown()).toEqual({ shutdown: true })
})

it('reads a source when its tab opens, but not while a change is on its way', async () => {
  const { item, editor, answer, shown } = refusedOnce({ text: 'old' })
  const all = () => (vi.mocked(client.GET).mock.calls as unknown[][]).filter(([path]) => path === '/api/admin/obs/source').length
  const before = all()
  const reopen = async () => {
    editor.editorTab.value = 'layout'
    await flushPromises()
    editor.editorTab.value = 'source'
    await flushPromises()
  }
  editor.open.value = item.id
  await reopen()
  expect(all() - before).toBe(1)
  answer({ text: 'old' })
  await flushPromises()

  let sent!: () => void
  vi.mocked(client.PUT)
    .mockReset()
    .mockReturnValue(new Promise((r) => (sent = () => r({ response: new Response(null, { status: 204 }) } as never))) as never)
  void editor.setField(item, 'text', 'new')
  await reopen()
  expect(all() - before).toBe(1)
  expect(shown()).toEqual({ text: 'new' })
  sent()
  await flushPromises()
  await reopen()
  expect(all() - before).toBe(2)
})

it('goes back to what OBS has when a field is refused twice', async () => {
  const { item, editor, answer, shown } = refusedOnce({ text: 'old', css: 'old' })
  vi.mocked(client.PUT).mockResolvedValueOnce({ error: { code: 'obs.failed' }, response: new Response(null, { status: 502 }) } as never)
  void editor.setField(item, 'text', 'first')
  void editor.setField(item, 'text', 'second')
  void editor.setField(item, 'css', 'new')
  await flushPromises()
  // Asked for after the second refusal; the first one's answer no longer counts.
  answer({ text: 'old', css: 'old' })
  await flushPromises()
  expect(shown()).toEqual({ text: 'old', css: 'new' })
})

it('puts back what changed along with a refused field', async () => {
  const { item, editor, answer, shown } = refusedOnce({ res_type: 0, resolution: '', device: 'a' })
  void editor.setField(item, 'resolution', '1920x1080', { res_type: 1 })
  void editor.setField(item, 'device', 'b')
  await flushPromises()
  answer({ res_type: 0, resolution: '', device: 'a' })
  await flushPromises()
  expect(shown()).toEqual({ res_type: 0, resolution: '', device: 'b' })
})
