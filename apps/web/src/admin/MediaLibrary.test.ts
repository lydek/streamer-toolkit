// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeAll, beforeEach, expect, it, onTestFinished, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import { measureUnmeasured } from './media'
import MediaLibrary from './MediaLibrary.vue'
import MediaThumb from './MediaThumb.vue'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const t = i18n.global.t

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
let items: Schemas['MediaItem'][]
let post: ReturnType<typeof vi.fn>, put: ReturnType<typeof vi.fn>, del: ReturnType<typeof vi.fn>

const gif: Schemas['MediaItem'] = { id: 'g1', title: '貓咪跳舞', format: 'gif', duration_ms: 5000, url: '/media/g1', missing: false }
const video: Schemas['MediaItem'] = { id: 'v1', title: '驚嚇', format: 'webm', duration_ms: null, url: '/media/v1', missing: false }

beforeAll(() => {
  // The stills are read once their rows are near the window; here every row is.
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      constructor(private seen: (entries: { isIntersecting: boolean }[]) => void) {}
      observe() {
        this.seen([{ isIntersecting: true }])
      }
      disconnect() {}
    },
  )
  // OpenVue's Select reads it.
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.open = false
  }
})
beforeEach(() => {
  items = [structuredClone(gif)]
  vi.spyOn(client, 'GET').mockImplementation((() => ok(structuredClone(items))) as never)
  post = vi.fn((_: string, init: { params: { query: { name: string } } }) => {
    const added = { ...video, title: init.params.query.name }
    items.push(added)
    return ok(added)
  })
  put = vi.fn((_: string, init: { params: { path: { id: string } }; body: Schemas['MediaUpdate'] }) => {
    const item = items.find((i) => i.id === init.params.path.id)
    if (item && init.body.duration_ms) item.duration_ms = init.body.duration_ms
    return ok(item ?? { ...video, ...init.body, id: init.params.path.id })
  })
  del = vi.fn((_: string, init: { params: { path: { id: string } } }) => {
    items = items.filter((i) => i.id !== init.params.path.id)
    return ok()
  })
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
})
enableAutoUnmount(afterEach)
afterEach(() => vi.restoreAllMocks())

it('saves the lengths it can read and leaves the rest for next time', async () => {
  const measure = vi.fn(async (url: string) => (url === '/media/v1' ? 3200 : undefined))
  const saved = await measureUnmeasured([gif, video, { ...video, id: 'v2', url: '/media/v2' }, { ...video, id: 'v3', missing: true }], measure)
  expect(saved).toBe(true)
  expect(measure).toHaveBeenCalledTimes(2)
  expect(put).toHaveBeenCalledTimes(1)
  expect(put).toHaveBeenCalledWith('/api/admin/screen-tools/media/{id}', {
    params: { path: { id: 'v1' } },
    body: { title: '驚嚇', duration_ms: 3200 },
  })
})

it('imports files, sets a GIF length and deletes after a second press', async () => {
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.text()).toContain('貓咪跳舞')
  expect(wrapper.text()).toContain(`每個最多 ${mb(limits.media.maxBytes)} MB`)

  const input = wrapper.get<HTMLInputElement>('#media-file')
  Object.defineProperty(input.element, 'files', { value: [new File(['GIF89a'], 'dance.gif')] })
  await input.trigger('change')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/screen-tools/media', expect.objectContaining({ params: { query: { name: 'dance.gif' } } }))
  expect(wrapper.emitted('imported')).toEqual([[1]])
  expect(wrapper.text()).toContain('dance.gif')

  const seconds = () => wrapper.get<HTMLInputElement>('[data-media="g1"] .seconds input')
  // Cleared, it goes back to the number saved.
  await seconds().setValue('')
  await seconds().trigger('blur')
  await flushPromises()
  expect(seconds().element.value).toBe('5')
  expect(put).not.toHaveBeenCalled()
  // Refused, too.
  put.mockImplementationOnce(() => Promise.resolve({ error: { code: 'media.not_found' }, response: new Response(null, { status: 404 }) }))
  await seconds().setValue('9')
  await seconds().trigger('blur')
  await flushPromises()
  expect(wrapper.emitted('error')).toHaveLength(1)
  expect(seconds().element.value).toBe('5')
  put.mockClear()
  // Enter says the number, and leaving says it again: one save.
  await seconds().setValue('8')
  await seconds().trigger('keydown', { code: 'Enter' })
  await seconds().trigger('blur')
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  expect(put).toHaveBeenCalledWith('/api/admin/screen-tools/media/{id}', {
    params: { path: { id: 'g1' } },
    body: { title: '貓咪跳舞', duration_ms: 8000 },
  })

  await wrapper.get(`[data-media="g1"] button[aria-label="${t('screenTools.media.delete', { title: '貓咪跳舞' })}"]`).trigger('click')
  expect(del).not.toHaveBeenCalled()
  await wrapper.findAll('[data-media="g1"] button').find((b) => b.text() === t('screenTools.media.confirmDelete'))!.trigger('click')
  await flushPromises()
  expect(del).toHaveBeenCalledTimes(1)
  expect(wrapper.find('[data-media="g1"]').exists()).toBe(false)
})

it('moves focus to the cancel button of the row asked about, and back to its delete button on cancel', async () => {
  items = [structuredClone(gif), structuredClone(video)]
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const deleteBtn = () => wrapper.get(`[data-media="v1"] button[aria-label="${t('screenTools.media.delete', { title: '驚嚇' })}"]`)
  await deleteBtn().trigger('click')
  await flushPromises()
  const row = wrapper.get('[data-media="v1"]').element
  expect(document.activeElement?.textContent).toBe(t('screenTools.media.cancel'))
  expect(row.contains(document.activeElement)).toBe(true)
  await wrapper.findAll('[data-media="v1"] button').find((b) => b.text() === t('screenTools.media.cancel'))!.trigger('click')
  await flushPromises()
  expect(document.activeElement).toBe(deleteBtn().element)
})

it('gives the focus to the search box when the row asked about went off with its page', async () => {
  items = Array.from({ length: 30 }, (_, i) => ({ ...structuredClone(gif), id: `m${i}`, title: `檔案${i}` }))
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await wrapper.get(`[data-media="m0"] button[aria-label="${t('screenTools.media.delete', { title: '檔案0' })}"]`).trigger('click')
  await wrapper.get('[data-page="1"]').trigger('click')
  // Still drawn, for its question.
  await wrapper.findAll('[data-media="m0"] button').find((b) => b.text() === t('screenTools.media.cancel'))!.trigger('click')
  await flushPromises()
  expect(wrapper.find('[data-media="m0"]').exists()).toBe(false)
  expect(document.activeElement).toBe(wrapper.get('.shown-search').element)
})

it('deletes nothing on a double click, asks for one delete at a time, and keeps the focus when it is refused', async () => {
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const buttons = () => wrapper.findAll<HTMLButtonElement>('[data-media="g1"] td.end button')
  const confirm = () => buttons().find((b) => b.text() === t('screenTools.media.confirmDelete'))!
  await buttons()[0]!.trigger('click', { detail: 1 })
  // At the row's end, 取消 is where the trash can was.
  expect(buttons().at(-1)!.text()).toBe(t('screenTools.media.cancel'))
  await confirm().trigger('click', { detail: 2 })
  expect(del).not.toHaveBeenCalled()

  let answer!: (r: unknown) => void
  del.mockReturnValueOnce(new Promise((resolve) => (answer = resolve)))
  await confirm().trigger('click', { detail: 1 })
  expect(buttons()[0]!.element.disabled).toBe(true)
  ;(document.activeElement as HTMLElement).blur()
  answer({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
  await flushPromises()
  expect(wrapper.emitted('error')).toHaveLength(1)
  expect(buttons()[0]!.element.disabled).toBe(false)
  expect(document.activeElement).toBe(buttons()[0]!.element)
})

it('goes to the next file after a delete, not to its button, and to 新增檔案 when none is left', async () => {
  items = [structuredClone(gif), structuredClone(video)]
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const remove = async (id: string) => {
    const button = () => wrapper.get<HTMLElement>(`[data-media="${id}"] td.end button`)
    await button().trigger('click', { detail: 1 })
    await flushPromises()
    await wrapper.findAll(`[data-media="${id}"] button`).find((b) => b.text() === t('screenTools.media.confirmDelete'))!.trigger('click', { detail: 1 })
    await flushPromises()
  }
  await remove('g1')
  expect(document.activeElement).toBe(wrapper.get('[data-media="v1"]').element)
  await remove('v1')
  expect(document.activeElement).toBe(wrapper.findAll('button').find((b) => b.text() === t('screenTools.media.file'))!.element)
})

it('draws the first files of a long library and finds the rest by name', async () => {
  items = Array.from({ length: 20 }, (_, i) => ({ ...gif, id: `g${i}`, title: `素材${i}` }))
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.findAll('[data-media]')).toHaveLength(10)
  await wrapper.get('input[type="search"]').setValue('素材19')
  expect(wrapper.findAll('[data-media]').map((r) => r.attributes('data-media'))).toEqual(['g19'])
})

it('deletes only the ticked files that are on screen', async () => {
  items = Array.from({ length: 20 }, (_, i) => ({ ...gif, id: `g${i}`, title: `素材${i}` }))
  const wrapper = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await wrapper.get('[data-select-all] input').setValue(true)
  expect(wrapper.get('.bulk-float [role="status"]').text()).toBe(t('bulk.selected', { n: 10 }))
  await wrapper.get('input[type="search"]').setValue('素材3')
  expect(wrapper.get('.bulk-float [role="status"]').text()).toBe(t('bulk.selectedAway', { n: 10, m: 9 }))
  await wrapper.get('[data-bulk-delete]').trigger('click')
  await wrapper.get('[data-bulk-confirm]').trigger('click')
  await flushPromises()
  expect(del.mock.calls.map((c) => (c[1] as { params: { path: { id: string } } }).params.path.id)).toEqual(['g3'])
})

it('sorts by name, type or length, and narrows to one type until a file of another comes in', async () => {
  items = [
    { ...video, id: 'v2', title: '片段 10', duration_ms: 9000 },
    { ...gif, id: 'g2', title: '片段 2', duration_ms: 2000 },
    { ...video, id: 'v3', title: '片段 1', format: 'mp4', duration_ms: 4000 },
  ]
  const w = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const ids = () => w.findAll('[data-media]').map((r) => r.attributes('data-media'))
  const sortBy = (key: string) => w.findAll('thead button').find((b) => b.text().includes(t(`screenTools.media.${key}`)))!.trigger('click')
  // Numbers in a name count as numbers.
  expect(ids()).toEqual(['v3', 'g2', 'v2'])
  await sortBy('length')
  expect(ids()).toEqual(['v2', 'v3', 'g2'])
  await sortBy('type')
  expect(ids()).toEqual(['g2', 'v3', 'v2'])

  const type = w.findAllComponents(Select).find((s) => s.props('ariaLabel') === t('screenTools.media.type'))!
  type.vm.$emit('update:modelValue', 'gif')
  await flushPromises()
  expect(ids()).toEqual(['g2'])
  // A webm comes in while only GIFs show: everything shows, or the import would look failed.
  const input = w.get<HTMLInputElement>('#media-file')
  Object.defineProperty(input.element, 'files', { value: [new File(['x'], 'new.webm')] })
  await input.trigger('change')
  await flushPromises()
  expect(ids()).toHaveLength(4)
})

it('shows a still per file that plays it large, and an icon for a file that is gone', async () => {
  vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue()
  items = [structuredClone(video), { ...gif, missing: true }]
  const w = mount(MediaLibrary, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const still = w.get('[data-media="v1"] button.thumb')
  expect(still.get('video').attributes('src')).toBe('/media/v1')
  expect(w.get('[data-media="g1"] .thumb').element.tagName).toBe('SPAN')
  await still.trigger('click')
  await flushPromises()
  expect(w.get('.media-player video').attributes('src')).toBe('/media/v1')
})

it('draws the still of a file that is back', async () => {
  const wrapper = mount(MediaThumb, { props: { item: { ...video, missing: true } }, global: { plugins: [i18n] } })
  expect(wrapper.find('video').exists()).toBe(false)
  await wrapper.setProps({ item: video })
  await flushPromises()
  await wrapper.get('video').trigger('error')
  expect(wrapper.find('video').exists()).toBe(false)
  // The list read again says the same of it: not tried once more.
  await wrapper.setProps({ item: { ...video } })
  await flushPromises()
  expect(wrapper.find('video').exists()).toBe(false)
  // Gone and back again, it is tried again.
  await wrapper.setProps({ item: { ...video, missing: true } })
  await wrapper.setProps({ item: video })
  await flushPromises()
  expect(wrapper.find('video').exists()).toBe(true)
})

/** The images made during this test, of the size given. */
function madeImages(width = 0, height = 0) {
  const images: HTMLImageElement[] = []
  const RealImage = Image
  onTestFinished(() => void vi.stubGlobal('Image', RealImage))
  vi.stubGlobal('Image', function () {
    const image = new RealImage()
    Object.defineProperties(image, { naturalWidth: { value: width }, naturalHeight: { value: height } })
    images.push(image)
    return image
  })
  return images
}

it.each([
  ['a large one small', 1920, 1080, [240, 135]],
  ['a tall one within the same height', 1080, 1920, [76, 135]],
  ['a small one as it is', 100, 50, [100, 50]],
])('keeps the still of a GIF: %s', async (_, width, height, size) => {
  const drawImage = vi.fn()
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ drawImage } as never)
  const images = madeImages(width, height)
  const w = mount(MediaThumb, { props: { item: gif }, global: { plugins: [i18n] } })
  await flushPromises()
  images[0]!.dispatchEvent(new Event('load'))
  const canvas = w.get('canvas').element
  expect([canvas.width, canvas.height]).toEqual(size)
  // All of the frame, not its corner.
  expect(drawImage.mock.calls).toEqual([[images[0], 0, 0, ...size]])
})

it('leaves the still of a GIF that is back alone when the read before it fails late', async () => {
  const images = madeImages()
  const w = mount(MediaThumb, { props: { item: gif }, global: { plugins: [i18n] } })
  await flushPromises()
  await w.setProps({ item: { ...gif, missing: true } })
  await w.setProps({ item: gif })
  await flushPromises()
  expect(images).toHaveLength(2)
  images[0]!.dispatchEvent(new Event('error'))
  await flushPromises()
  expect(w.find('canvas').exists()).toBe(true)
  images[1]!.dispatchEvent(new Event('error'))
  await flushPromises()
  expect(w.find('canvas').exists()).toBe(false)
})
