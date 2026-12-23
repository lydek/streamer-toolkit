// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import SelectButton from 'openvue/selectbutton'
import CardStylePage from './CardStylePage.vue'
import { useDrawer } from './drawer'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const t = i18n.global.t

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const style: Schemas['CardStyleBody'] = {
  preset: 'simple',
  background_color: '#181624',
  background_image: null,
  stamp_color: '#d8b7ff',
  stamp_image: null,
  per_row: 10,
  title: '#觀眾#',
  description: '累計 #次數# 次',
  animation: 'slide',
  show_repeat: false,
}
let put: ReturnType<typeof vi.fn>, post: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/checkin/settings'
        ? { card_slots: 10 }
        : path === '/api/admin/checkin/packs'
          ? []
          : structuredClone(style),
    )) as never)
  put = vi.fn((_: string, init: { body: Schemas['CardStyleBody'] }) => ok(init.body))
  post = vi.fn((path: string, init?: { body?: File }) => {
    if (path === '/api/admin/checkin/images') return ok({ name: 'img.png', url: '/checkin/img.png' })
    if (path === '/api/admin/checkin/packs') {
      return init?.body?.name === 'bad.zip'
        ? Promise.resolve({ error: { code: 'card_pack.script', detail: 'fx/run.js' }, response: new Response(null, { status: 400 }) })
        : ok({ id: '0190a1b2-0000-7000-8000-000000000001', name: '星星' })
    }
    return ok()
  })
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  toastAdd.mockReset()
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('switches to the journal colors, uploads a stamp image, saves and tests in OBS', async () => {
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  wrapper.findComponent(SelectButton).vm.$emit('update:modelValue', 'journal')
  await flushPromises()
  const input = wrapper.get<HTMLInputElement>('#cs-stamp-image')
  Object.defineProperty(input.element, 'files', { value: [new File(['x'], 'stamp.png')] })
  await input.trigger('change')
  await flushPromises()
  await wrapper.get('#cs-title').setValue('#觀眾# 打卡成功')

  await wrapper.findAll('button').find((b) => b.text() === t('cardStyle.test'))!.trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/checkin/card-style', {
    body: { ...style, preset: 'journal', background_color: '#fbf6ee', stamp_color: '#c0392b', stamp_image: 'img.png', title: '#觀眾# 打卡成功' },
  })
  expect(post).toHaveBeenCalledWith('/api/admin/checkin/card-style/test')
  expect(wrapper.get('img.thumb').attributes('src')).toBe('/checkin/img.png')
})

it('puts on the card only the picture chosen last, and none once it is removed', async () => {
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const answers: ((name: string) => void)[] = []
  post.mockImplementation(() => new Promise((r) => answers.push((name) => r({ data: { name }, response: new Response(null, { status: 200 }) }))))
  const input = wrapper.get<HTMLInputElement>('#cs-bg-image')
  const choose = async () => {
    Object.defineProperty(input.element, 'files', { value: [new File(['x'], 'bg.png')], configurable: true })
    await input.trigger('change')
  }
  await choose()
  await choose()
  answers[1]!('b.png')
  await flushPromises()
  answers[0]!('a.png')
  await flushPromises()
  expect(wrapper.get('img.thumb').attributes('src')).toBe('/checkin/b.png')

  await choose()
  await wrapper.findAll('button').find((b) => b.text() === t('cardStyle.removeImage'))!.trigger('click')
  answers[2]!('c.png')
  await flushPromises()
  expect(wrapper.find('img.thumb').exists()).toBe(false)
})

it('installs an animation pack as a preset and names the file a refused one holds', async () => {
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const input = wrapper.get<HTMLInputElement>('#cs-pack')
  Object.defineProperty(input.element, 'files', { value: [new File(['PK'], 'stars.zip')], configurable: true })
  await input.trigger('change')
  await flushPromises()
  expect(wrapper.text()).toContain('星星')
  const options = wrapper.findComponent(SelectButton).props('options') as { value: string }[]
  expect(options.map((o) => o.value)).toContain('pack:0190a1b2-0000-7000-8000-000000000001')

  Object.defineProperty(input.element, 'files', { value: [new File(['PK'], 'bad.zip')], configurable: true })
  await input.trigger('change')
  await flushPromises()
  expect(wrapper.get('[role="alert"]').text()).toBe(
    t('cardStyle.uploadFailed', { file: 'bad.zip', reason: t('errors.card_pack.script', { detail: 'fx/run.js' }) }),
  )
})

it('explains the pack format and saves the sample of the built-in style picked', async () => {
  const get = vi.mocked(client.GET)
  const download = vi.fn()
  vi.stubGlobal('showSaveFilePicker', undefined)
  vi.stubGlobal('URL', Object.assign(URL, { createObjectURL: () => 'blob:x', revokeObjectURL() {} }))
  vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    download(this.download)
  })
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) { this.open = true }
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) { this.open = false }
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const button = (label: string) => wrapper.findAll('button').find((b) => b.text() === label)!
  expect(wrapper.text()).toContain(t('cardStyle.imageHint', { mb: mb(limits.checkin.cardImageMaxBytes) }))
  expect(wrapper.text()).toContain(t('cardStyle.packs.uploadHint', { mb: mb(limits.checkin.cardPackMaxBytes) }))
  await button(t('cardStyle.packs.help')).trigger('click')
  expect(wrapper.get<HTMLDialogElement>('dialog').element.open).toBe(true)
  expect(wrapper.get('dialog').text()).toContain(`zip 最多 ${mb(limits.checkin.cardPackMaxBytes)} MB`)

  wrapper.findComponent(SelectButton).vm.$emit('update:modelValue', 'journal')
  await flushPromises()
  await button(t('cardStyle.packs.sample')).trigger('click')
  await flushPromises()
  expect(get).toHaveBeenCalledWith('/api/admin/checkin/packs/sample', { params: { query: { preset: 'journal' } }, parseAs: 'blob' })
  expect(download).toHaveBeenCalledWith('checkin-pack-journal.zip')
})

it('picks the cells per row with a 1–20 slider, kept as a number', async () => {
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const slider = wrapper.get<HTMLInputElement>('#cs-per-row')
  expect([slider.element.type, slider.element.min, slider.element.max]).toEqual(['range', '1', '20'])
  await slider.setValue('7')
  expect(wrapper.get('output[for="cs-per-row"]').text()).toBe('7')
})

it('keeps what is typed while the style is saving', async () => {
  let answer = () => {}
  put.mockImplementation((_: string, init: { body: Schemas['CardStyleBody'] }) => {
    const sent = structuredClone({ ...init.body })
    return new Promise((resolve) => (answer = () => resolve(ok(sent))))
  })
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await wrapper.get('#cs-title').setValue('first')
  await wrapper.findAll('button').find((b) => b.text() === t('cardStyle.test'))!.trigger('click')
  await wrapper.get('#cs-title').setValue('second')
  answer()
  await flushPromises()
  expect(wrapper.get<HTMLInputElement>('#cs-title').element.value).toBe('second')
})

it('waits for the save on its way when leaving, then saves what was changed meanwhile, even back to what it was', async () => {
  const answers: (() => void)[] = []
  put.mockImplementation((_: string, init: { body: Schemas['CardStyleBody'] }) => {
    const sent = structuredClone({ ...init.body })
    return new Promise((resolve) => answers.push(() => resolve(ok(sent))))
  })
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  await wrapper.get('#cs-title').setValue('first')
  await wrapper.get('form').trigger('submit')
  await wrapper.get('#cs-title').setValue(style.title)
  const left = vi.fn()
  void useDrawer().close().then(left)
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  expect(left).not.toHaveBeenCalled()
  answers[0]()
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(2)
  expect(put.mock.calls[1][1].body.title).toBe(style.title)
  expect(left).not.toHaveBeenCalled()
  answers[1]()
  await flushPromises()
  expect(left).toHaveBeenCalled()
})

it('asks before deleting an animation pack, and leaves the one that takes its place alone', async () => {
  const packs = ['1', '2'].map((n) => ({ id: `0190a1b2-0000-7000-8000-00000000000${n}`, name: `包${n}` }))
  const answers = vi.mocked(client.GET).getMockImplementation()!
  vi.mocked(client.GET).mockImplementation(((path: string) => (path === '/api/admin/checkin/packs' ? ok(packs) : (answers as (p: string) => unknown)(path))) as never)
  let answer!: (r: unknown) => void
  const del = vi.spyOn(client, 'DELETE').mockReturnValue(new Promise((resolve) => (answer = resolve)) as never)
  const wrapper = mount(CardStylePage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  const names = () => wrapper.findAll('.pack-name').map((n) => n.text())
  // The first button of the first pack, where the pointer stays.
  const press = async () => {
    await wrapper.get('.pack-list li button').trigger('click')
    await flushPromises()
  }
  await press()
  await press()
  // On its way, it cannot be asked again.
  expect(wrapper.get<HTMLButtonElement>('.pack-list li button').element.disabled).toBe(true)
  answer(await ok())
  await flushPromises()
  await press()
  expect(names()).toEqual(['包2'])
  expect(del).toHaveBeenCalledTimes(1)
  expect(del).toHaveBeenCalledWith('/api/admin/checkin/packs/{id}', { params: { path: { id: packs[0]!.id } } })
})
