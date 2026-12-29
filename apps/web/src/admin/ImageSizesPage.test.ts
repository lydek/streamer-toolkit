// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, onTestFinished, vi } from 'vitest'
import { errorMessage, i18n } from '../i18n'
import { client } from './api'
import ImageSizesPage from './ImageSizesPage.vue'
import { IMAGE_SIZES_MAX_BYTES, zipName } from './imageSizes'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const t = i18n.global.t

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const image = (px: number, tooLarge = false) => ({ px, bytes: 2048, data_url: 'data:image/png;base64,AA==', too_large: tooLarge })

// Each card's size and KB badge.
const badges = (w: { findAll: (s: string) => { text: () => string }[] }, selector = '.kb') => w.findAll(`[data-size] ${selector}`).map((b) => b.text())

beforeEach(() => {
  // jsdom draws nothing; the sample cards then have no picture.
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null)
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'POST').mockResolvedValue({
    data: { images: [image(72, true), image(36), image(18)] },
    response: new Response(null, { status: 200 }),
  } as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

async function page() {
  const wrapper = mount(ImageSizesPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return wrapper
}

async function pick(wrapper: Awaited<ReturnType<typeof page>>, file: File) {
  const input = wrapper.find('input[type="file"]')
  Object.defineProperty(input.element, 'files', { value: [file], configurable: true })
  await input.trigger('change')
  await flushPromises()
}

it('shows only the latest choice when an earlier answer comes back later', async () => {
  const wrapper = await page()
  let slow: (answer: unknown) => void = () => {}
  vi.mocked(client.POST).mockImplementationOnce(() => new Promise((r) => (slow = r)) as never)
  vi.mocked(client.POST).mockResolvedValueOnce({
    data: { images: [image(36)] },
    response: new Response(null, { status: 200 }),
  } as never)
  const input = wrapper.find('input[type="file"]')
  Object.defineProperty(input.element, 'files', { value: [new File(['png'], 'logo.png', { type: 'image/png' })], configurable: true })
  await input.trigger('change')
  await wrapper.findAll('[aria-labelledby="is-kind"] button')[1]!.trigger('click')
  await flushPromises()
  slow({ data: { images: [image(72)] }, response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(wrapper.findAll('[data-size]').map((c) => c.attributes('data-size'))).toEqual(['36'])
  expect(badges(wrapper)).toEqual([t('imageSizes.kb', { kb: '2.0' })])
})

it('sends the picture with the chosen size and fit, and shows each size on dark and light with the over-limit one in red', async () => {
  const wrapper = await page()
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  expect(client.POST).toHaveBeenCalledWith(
    '/api/admin/image-sizes',
    expect.objectContaining({ params: { query: { kind: 'badge', fit: 'pad', zip: false } } }),
  )
  expect(wrapper.findAll('[data-size]').map((c) => c.attributes('data-size'))).toEqual(['72', '36', '18'])
  expect(wrapper.findAll('[data-size] .chat.dark img')).toHaveLength(3)
  expect(wrapper.findAll('[data-size] .chat.light img')).toHaveLength(3)
  expect(wrapper.findAll('[data-size="72"] .kb.bad')).toHaveLength(1)
  expect(wrapper.findAll('.kb.bad')).toHaveLength(1)
  expect(badges(wrapper)).toEqual(Array(3).fill(t('imageSizes.kb', { kb: '2.0' })))
  expect(wrapper.text()).toContain(t('imageSizes.tooLarge'))

  // A new choice works the same picture out again.
  await wrapper.findAll('[aria-labelledby="is-fit"] button').find((b) => b.text() === t('imageSizes.fits.crop'))!.trigger('click')
  await flushPromises()
  expect(client.POST).toHaveBeenLastCalledWith(
    '/api/admin/image-sizes',
    expect.objectContaining({ params: { query: { kind: 'badge', fit: 'crop', zip: false } } }),
  )
})

it('saves one size as a PNG through the shared save helper', async () => {
  // No save picker here, so saveFile falls back to a download link for a blob URL.
  let blob: Blob | undefined
  const real = { createObjectURL: URL.createObjectURL, revokeObjectURL: URL.revokeObjectURL }
  onTestFinished(() => void Object.assign(URL, real))
  Object.assign(URL, { createObjectURL: (b: Blob) => ((blob = b), 'blob:x'), revokeObjectURL() {} })
  const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
  const wrapper = await page()
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  await wrapper.get(`[data-size="36"] [aria-label="${t('imageSizes.downloadOne', { px: 36 })}"]`).trigger('click')
  await flushPromises()
  expect((click.mock.contexts[0] as HTMLAnchorElement).download).toBe('badge-36px.png')
  expect(blob!.type).toBe('image/png')
  // `AA==` is the single byte 0.
  expect([...new Uint8Array(await blob!.arrayBuffer())]).toEqual([0])
})

it('names the size limit from limits.json', async () => {
  const wrapper = await page()
  expect(wrapper.text()).toContain(t('imageSizes.dropAll', { mb: mb(limits.imageSizes.maxBytes) }))
})

it('refuses a picture over 10 MB without sending it', async () => {
  const wrapper = await page()
  const big = new File(['x'], 'big.png', { type: 'image/png' })
  Object.defineProperty(big, 'size', { value: IMAGE_SIZES_MAX_BYTES + 1 })
  await pick(wrapper, big)
  expect(client.POST).not.toHaveBeenCalled()
  expect(wrapper.find('[role="alert"]').text()).toContain(errorMessage('image_sizes.too_large'))
})

it('sends a picture of exactly 10 MB', async () => {
  const wrapper = await page()
  const edge = new File(['x'], 'edge.png', { type: 'image/png' })
  Object.defineProperty(edge, 'size', { value: IMAGE_SIZES_MAX_BYTES })
  await pick(wrapper, edge)
  expect(client.POST).toHaveBeenCalled()
  expect(wrapper.find('[role="alert"]').exists()).toBe(false)
})

it("drops the last picture's sizes for a picked square until the new picture is read, and says when it is not", async () => {
  const wrapper = await page()
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  await wrapper.findAll('[aria-labelledby="is-fit"] button').find((b) => b.text() === t('imageSizes.fits.manual'))!.trigger('click')
  await flushPromises()
  // The browser has not read the picture's size yet (jsdom never does): nothing to show or download.
  expect(wrapper.findAll('[data-size]')).toHaveLength(0)
  const download = wrapper.findAll('button').find((b) => b.text() === t('imageSizes.download'))!
  expect(download.attributes('disabled')).toBeDefined()

  const big = new File(['x'], 'big.png', { type: 'image/png' })
  Object.defineProperty(big, 'size', { value: IMAGE_SIZES_MAX_BYTES + 1 })
  await pick(wrapper, big)
  expect(wrapper.find('[role="alert"]').text()).toContain(errorMessage('image_sizes.too_large'))
})

it('a number box shows the frame it made, not what was typed outside the picture or cleared', async () => {
  // jsdom reads no picture: this one is 200 × 100, so the frame starts as x 50, y 0, 100 × 100.
  vi.stubGlobal('Image', class {
    onload = () => {}
    naturalWidth = 200
    naturalHeight = 100
    set src(_: string) {
      this.onload()
    }
  })
  const wrapper = await page()
  await wrapper.findAll('[aria-labelledby="is-fit"] button').find((b) => b.text() === t('imageSizes.fits.manual'))!.trigger('click')
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  await vi.waitFor(() => expect(wrapper.find('#crop-x').exists()).toBe(true))
  const shown = (f: string) => (wrapper.get(`#crop-${f}`).element as HTMLInputElement).value
  const type = async (f: string, value: string) => {
    await wrapper.get(`#crop-${f}`).setValue(value)
    await wrapper.get(`#crop-${f}`).trigger('blur')
    await flushPromises()
  }
  // Twice: the second time the frame is at the edge already, so its number does not change.
  for (let i = 0; i < 2; i++) {
    await type('x', '999')
    expect(shown('x')).toBe('100')
  }
  await type('y', '5')
  expect(shown('y')).toBe('0')
  await type('w', '')
  expect(shown('w')).toBe('100')
})

it('names the zip after the picture and the size', () => {
  expect(zipName('my.logo.png', 'badge')).toBe('my.logo-badge.zip')
  expect(zipName('.png', 'points')).toBe('image-points.zip')
})

it('shows a sample card a size before a picture is picked, with nothing to download', async () => {
  const wrapper = await page()
  const sizes = () => wrapper.findAll('[data-size]').map((c) => c.attributes('data-size'))
  expect(sizes()).toEqual(['72', '36', '18'])
  expect(badges(wrapper, '.sample')).toEqual(Array(3).fill(t('imageSizes.sample')))
  expect(wrapper.find(`[data-size] [aria-label="${t('imageSizes.downloadOne', { px: 36 })}"]`).exists()).toBe(false)
  await wrapper.findAll('[aria-labelledby="is-kind"] button')[1]!.trigger('click')
  await flushPromises()
  expect(sizes()).toEqual(['112', '56', '28'])
  expect(client.POST).not.toHaveBeenCalled()
})

it('pads with a chosen color, and keeps the last results showing while new ones are made', async () => {
  const wrapper = await page()
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  expect(wrapper.findAll('[data-size] .kb')).toHaveLength(3)
  let answer: (a: unknown) => void = () => {}
  vi.mocked(client.POST).mockImplementationOnce(() => new Promise((r) => (answer = r)) as never)
  await wrapper.findAll('[aria-labelledby="is-bg"] button').find((b) => b.text() === t('imageSizes.bgs.color'))!.trigger('click')
  await flushPromises()
  expect(vi.mocked(client.POST).mock.lastCall![1]).toMatchObject({ params: { query: { bg: '1f2937' } } })
  // Still the last results, marked busy, not a loading line in their place.
  expect(wrapper.findAll('[data-size] .kb')).toHaveLength(3)
  expect(wrapper.get('.results').attributes('aria-busy')).toBe('true')
  answer({ data: { images: [image(36)] }, response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(wrapper.get('.results').attributes('aria-busy')).toBe('false')
})

it('opens the kind asked for in the address, and the badge without one or with a wrong one', async () => {
  for (const [query, pressed] of [
    ['?kind=points', 'points'],
    ['?kind=badge', 'badge'],
    ['', 'badge'],
    ['?kind=nope', 'badge'],
  ] as const) {
    const router = testRouter()
    await router.push(`/image-sizes${query}`)
    const wrapper = mount(ImageSizesPage, { global: { plugins: [router, i18n, OpenVue] }, attachTo: document.body })
    await flushPromises()
    const on = wrapper.findAll('[aria-labelledby="is-kind"] [aria-pressed="true"]').map((b) => b.text())
    expect(on, query || 'none').toEqual([t(`imageSizes.kindsShort.${pressed}`)])
    wrapper.unmount()
  }
})

it('makes the pictures again while a color is being picked, one request at a time, ending with the last color', async () => {
  const wrapper = await page()
  await pick(wrapper, new File(['png'], 'logo.png', { type: 'image/png' }))
  await wrapper.findAll('[aria-labelledby="is-bg"] button').find((b) => b.text() === t('imageSizes.bgs.color'))!.trigger('click')
  await flushPromises()
  const asked = () => vi.mocked(client.POST).mock.calls.map((c) => (c[1] as { params: { query: { bg?: string } } }).params.query.bg)
  vi.mocked(client.POST).mockClear()
  let answer: (a: unknown) => void = () => {}
  vi.mocked(client.POST).mockImplementationOnce(() => new Promise((r) => (answer = r)) as never)
  const color = wrapper.get<HTMLInputElement>('input[type="color"]')
  // The picker is open: only `input` comes.
  for (const c of ['#ff0000', '#00ff00', '#0000ff']) {
    color.element.value = c
    await color.trigger('input')
  }
  expect(asked()).toEqual(['ff0000'])
  answer({ data: { images: [image(36)] }, response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(asked()).toEqual(['ff0000', '0000ff'])
})
