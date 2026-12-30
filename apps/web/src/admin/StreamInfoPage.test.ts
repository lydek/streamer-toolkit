// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { setTwitchOverview, setServicesDown } from './status'
import StreamInfoPage from './StreamInfoPage.vue'
import { testRouter } from './testRouter'
import limits from '../api/limits.json'

const t = i18n.global.t
const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })
const refused = (code: string) => Promise.resolve({ error: { code }, response: new Response(null, { status: 400 }) })
let put: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  // jsdom has no ResizeObserver, which the tabs use.
  vi.stubGlobal('ResizeObserver', class { observe() {} unobserve() {} disconnect() {} })
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    path === '/api/admin/stream-info'
      ? ok({ title: '週二點歌夜', category: { id: '26936', name: 'Music' }, tags: ['中文'], language: 'zh' })
      : ok([{ id: '509658', name: 'Just Chatting' }])) as never)
  put = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
  toastAdd.mockReset()
  setServicesDown({ twitch: false, obs: false })
  setTwitchOverview(undefined)
})

const signIn = () =>
  setTwitchOverview({ client_id: 'cid', eventsub_connected: true, irc_connected: false, scopes: [], status: { state: 'signed_in', user_id: '1', login: 'me' } })

async function open() {
  const w = mount(StreamInfoPage, { global: { plugins: [testRouter(), i18n, OpenVue] }, attachTo: document.body })
  await flushPromises()
  return w
}
const update = (w: Awaited<ReturnType<typeof open>>) => w.findAll('button').find((b) => b.text() === t('streamInfo.update'))!

it('names the tag limits from limits.json', async () => {
  signIn()
  const w = await open()
  expect(w.get('#si-tags').attributes('placeholder')).toBe(`加標籤（最多 ${limits.streamInfo.tagsMax} 個）`)
  expect(w.find('#si-tags-hint').exists()).toBe(false)
  // Full: the box is off, and only now the row says why.
  for (let i = 1; i < limits.streamInfo.tagsMax; i++) {
    await w.get('#si-tags').setValue(`tag${i}`)
    await w.get('#si-tags').trigger('keydown', { key: 'Enter' })
  }
  expect(w.get('#si-tags').attributes('disabled')).toBeDefined()
  expect(w.get('#si-tags-hint').text()).toBe(`最多 ${limits.streamInfo.tagsMax} 個，每個最多 ${limits.streamInfo.tagMax} 字`)
})

it('keeps a tag with a space in the box and says why, also when saving', async () => {
  const w = await open()
  const box = w.get<HTMLInputElement>('#si-tags')
  await box.setValue('a b')
  await box.trigger('keydown', { key: 'Enter' })
  expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ severity: 'error', summary: t('streamInfo.tagSpace') }))
  await update(w).trigger('click')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(box.element.value).toBe('a b')
})

it("shows what Twitch has, and sends the changes", async () => {
  const w = await open()
  expect((w.get('#si-title').element as HTMLInputElement).value).toBe('週二點歌夜')
  expect((w.get('#si-category').element as HTMLInputElement).value).toBe('Music')
  expect(w.text()).toContain('中文')
  await w.get('#si-title').setValue('雜談')
  await w.get('#si-tags').setValue('唱歌')
  await w.get('#si-tags').trigger('keydown', { key: 'Enter' })
  await w.get(`[aria-label="${t('streamInfo.removeTag', { tag: '中文' })}"]`).trigger('click')
  await update(w).trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/stream-info', {
    body: { title: '雜談', category_id: '26936', tags: ['唱歌'], language: 'zh' },
  })
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'success', summary: t('streamInfo.updated') }))
})

it('moves on from a removed tag to the next one, not to its ×, and to the box after the last', async () => {
  const w = await open()
  const remove = (tag: string) => w.get<HTMLElement>(`[aria-label="${t('streamInfo.removeTag', { tag })}"]`)
  await w.get('#si-tags').setValue('唱歌')
  await w.get('#si-tags').trigger('keydown', { key: 'Enter' })
  // The second press of a double click lands on the tag that took the place.
  await remove('唱歌').trigger('click', { detail: 2 })
  remove('中文').element.focus()
  await remove('中文').trigger('click', { detail: 1 })
  await flushPromises()
  expect(w.findAll('.tag')).toHaveLength(1)
  expect(document.activeElement).toBe(w.get('.tag').element)
  remove('唱歌').element.focus()
  await remove('唱歌').trigger('click', { detail: 1 })
  await flushPromises()
  expect(document.activeElement).toBe(w.get('#si-tags').element)
})

it('says why Twitch refused, and stays put while it cannot load', async () => {
  put.mockImplementation(() => refused('stream_info.refused'))
  const w = await open()
  await update(w).trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('errors.stream_info.refused') }))

  vi.spyOn(client, 'GET').mockImplementation((() => refused('twitch.sign_in_required')) as never)
  const failed = await open()
  expect(failed.get('[role="alert"] > span').text()).toBe(t('errors.twitch.sign_in_required'))
  expect(update(failed).attributes('disabled')).toBeDefined()
})

it('saves a tag still in the box, and keeps a category typed but not picked from being saved', async () => {
  const w = await open()
  await w.get('#si-tags').setValue('唱歌')
  await w.get('#si-category').setValue('Mus')
  await w.get('#si-category').trigger('change')
  await update(w).trigger('click')
  await flushPromises()
  expect(put).not.toHaveBeenCalled()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('streamInfo.pickCategory') }))
  // Emptied: no category.
  await w.get('#si-category').setValue('')
  await update(w).trigger('click')
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/stream-info', {
    body: { title: '週二點歌夜', category_id: '', tags: ['中文', '唱歌'], language: 'zh' },
  })
})

it('fills the category list from the latest search only', async () => {
  const answers: Record<string, (v: unknown) => void> = {}
  vi.spyOn(client, 'GET').mockImplementation(((path: string, init?: { params: { query: { query: string } } }) =>
    path === '/api/admin/stream-info'
      ? ok({ title: 't', category: null, tags: [], language: 'zh' })
      : new Promise((resolve) => (answers[init!.params.query.query] = resolve))) as never)
  const w = await open()
  const box = w.findComponent({ name: 'AutoComplete' })
  box.vm.$emit('complete', { query: 'mu' })
  box.vm.$emit('complete', { query: 'music' })
  answers.music({ data: [{ id: '26936', name: 'Music' }], response: new Response(null, { status: 200 }) })
  await flushPromises()
  answers.mu({ data: [{ id: '1', name: 'Mummy' }], response: new Response(null, { status: 200 }) })
  await flushPromises()
  expect(box.props('suggestions')).toEqual([{ id: '26936', name: 'Music' }])
})

it('shows the synced dot only while the form is what Twitch has', async () => {
  const w = await open()
  const synced = () => w.text().includes(t('streamInfo.synced'))
  expect(synced()).toBe(true)
  await w.get('#si-title').setValue('雜談')
  expect(synced()).toBe(false)
  // A refused save leaves the change unsaved.
  put.mockImplementationOnce(() => refused('stream_info.refused'))
  await update(w).trigger('click')
  await flushPromises()
  expect(synced()).toBe(false)
  await update(w).trigger('click')
  await flushPromises()
  expect(synced()).toBe(true)
  setServicesDown({ twitch: true, obs: false })
  await flushPromises()
  expect(synced()).toBe(false)
})

it('shows no synced dot when loading failed', async () => {
  vi.spyOn(client, 'GET').mockImplementation((() => refused('twitch.sign_in_required')) as never)
  expect((await open()).text()).not.toContain(t('streamInfo.synced'))
})

it('compares the title as it is sent, without the spaces around it', async () => {
  const w = await open()
  await w.get('#si-title').setValue(' 雜談 ')
  await update(w).trigger('click')
  await flushPromises()
  expect(w.text()).toContain(t('streamInfo.synced'))
  await w.get('#si-title').setValue('雜談')
  expect(w.text()).toContain(t('streamInfo.synced'))
})

it('reads again once Twitch is signed in, clearing the error but keeping what was typed', async () => {
  const get = vi.spyOn(client, 'GET').mockImplementation((() => refused('twitch.sign_in_required')) as never)
  const w = await open()
  const titleBox = () => (w.get('#si-title').element as HTMLInputElement).value
  get.mockImplementation((() => ok({ title: '週二點歌夜', category: null, tags: [], language: 'zh' })) as never)
  signIn()
  await flushPromises()
  expect(w.find('[role="alert"]').exists()).toBe(false)
  expect(titleBox()).toBe('週二點歌夜')

  await w.get('#si-title').setValue('還沒存')
  setTwitchOverview(undefined)
  await flushPromises()
  signIn()
  await flushPromises()
  expect(titleBox()).toBe('還沒存')
})

it('lists a title and category per mode in dev mode only: the Host does not have them yet', async () => {
  const rows = async () => {
    const w = await open()
    await w.findAll('[role="tab"]').find((b) => b.text() === t('streamInfo.templates.heading'))!.trigger('click')
    await vi.dynamicImportSettled()
    return { n: w.findAll('tbody tr').length, empty: w.text().includes(t('streamInfo.templates.empty')), art: w.find('.cat-art').exists() }
  }
  expect(await rows()).toEqual({ n: 0, empty: true, art: false })
  vi.stubEnv('MODE', 'development')
  expect(await rows()).toEqual({ n: 3, empty: false, art: true })
})
