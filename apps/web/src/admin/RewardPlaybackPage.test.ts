// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { type Schemas, client } from './api'
import RewardPlaybackPage from './RewardPlaybackPage.vue'
import { testRouter } from './testRouter'

const t = i18n.global.t
const ok = (data?: unknown) => Promise.resolve({ data, response: new Response(null, { status: data ? 200 : 204 }) })

let slots: Record<string, string>
let rules: Schemas['MediaRuleBody'][]
let put: ReturnType<typeof vi.fn>, post: ReturnType<typeof vi.fn>, del: ReturnType<typeof vi.fn>

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  slots = { 'reward.gone': 's1' }
  rules = [{ reward_id: 'r2', media_id: 'v1', position: 'full', volume: null }]
  vi.spyOn(client, 'GET').mockImplementation(((path: string) => {
    if (path === '/api/admin/checkin/rewards') {
      return ok([
        { id: 'r-checkin', title: '每日打卡' },
        { id: 'r1', title: '喝水提醒' },
        { id: 'r2', title: '丟枕頭' },
      ])
    }
    if (path === '/api/admin/checkin/settings') return ok({ reward_id: 'r-checkin' })
    if (path === '/api/admin/sounds') {
      return ok({ sounds: [{ id: 's1', label: '叮咚', duration_ms: 500, used_by: [] }], slots: { ...slots } })
    }
    if (path === '/api/admin/screen-tools/media') {
      return ok([
        { id: 'v1', title: '驚嚇', format: 'webm', duration_ms: 3000, url: '/media/v1', missing: false },
        { id: 'g1', title: '貓咪', format: 'gif', duration_ms: 2000, url: '/media/g1', missing: false },
      ])
    }
    if (path === '/api/admin/screen-tools/media-rules') return ok(structuredClone(rules))
    if (path === '/api/admin/overlays') return ok({ connected: false, sources: [] })
    if (path === '/api/admin/modules') return ok([])
    if (path === '/api/admin/rewards') return ok([])
    if (path === '/api/admin/redemptions/auto-settle') return ok(true)
    return ok({})
  }) as never)
  put = vi.fn((path: string, init?: { params?: { path?: Record<string, string> }; body?: Record<string, unknown> }) => {
    if (path === '/api/admin/sounds/slots/{slot}') {
      const slot = init!.params!.path!.slot
      const sound = init!.body!.sound as string | null
      if (sound) slots[slot] = sound
      else delete slots[slot]
      return ok()
    }
    if (path === '/api/admin/screen-tools/media-rules/{reward_id}') {
      const reward_id = init!.params!.path!.reward_id
      const body = init!.body as unknown as Schemas['MediaRuleInput']
      const rule = { reward_id, ...body, volume: body.volume ?? null }
      rules = [...rules.filter((r) => r.reward_id !== reward_id), rule]
      return ok(rule)
    }
    return ok()
  })
  post = vi.fn(() => ok())
  del = vi.fn(() => ok())
  vi.spyOn(client, 'PUT').mockImplementation(put as never)
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  vi.spyOn(client, 'DELETE').mockImplementation(del as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

async function mountPage() {
  const router = testRouter([{ path: '/reward-playback', component: RewardPlaybackPage }])
  await router.push('/reward-playback')
  const wrapper = mount(RewardPlaybackPage, {
    global: { plugins: [i18n, OpenVue, ToastService, router] },
    attachTo: document.body,
  })
  await flushPromises()
  return wrapper
}

it('shows each reward’s Twitch background color, and none for a reward shown by its ID', async () => {
  const get = vi.mocked(client.GET).getMockImplementation()!
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/rewards'
      ? ok([{ id: 'r1', title: '喝水提醒', background_color: '#9147FF' }, { id: 'gone', title: 'x', background_color: '#00FF00' }])
      : (get as (p: string) => unknown)(path)) as never)
  const wrapper = await mountPage()
  const swatch = wrapper.get('[data-reward="r1"] .swatch')
  expect(swatch.attributes('style')).toContain('background: rgb(145, 71, 255)')
  expect(swatch.attributes('aria-hidden')).toBe('true')
  expect(wrapper.find('[data-reward="r2"] .swatch').exists()).toBe(false)
  expect(wrapper.find('[data-reward="gone"] .swatch').exists()).toBe(false)
})

it('shows one table with check-in note, gone rewards, and unified OBS testing', async () => {
  const wrapper = await mountPage()
  expect(wrapper.findAll('table')).toHaveLength(1)

  const checkinRow = wrapper.get('[data-reward="r-checkin"]')
  expect(checkinRow.text()).toContain(t('rewardPlayback.checkinManaged'))
  expect(checkinRow.findAll('[role="combobox"]')).toHaveLength(0)

  const goneRow = wrapper.get('[data-reward="gone"]')
  expect(goneRow.text()).toContain('gone')
  const goneBtn = goneRow.get('button')
  expect(goneBtn.attributes('disabled')).toBeUndefined()
  await goneBtn.trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/sounds/{id}/play', { params: { path: { id: 's1' } } })

  const r1Row = wrapper.get('[data-reward="r1"]')
  expect(r1Row.get('button').attributes('disabled')).toBeDefined()

  const r2Row = wrapper.get('[data-reward="r2"]')
  await r2Row.get('button').trigger('click')
  await flushPromises()
  expect(post).toHaveBeenCalledWith('/api/admin/screen-tools/media-rules/{reward_id}/test', { params: { path: { reward_id: 'r2' } } })

  // Custom volume switch saves follow-master -> 100%.
  await r2Row.get('input[type="checkbox"]').setValue(false)
  await flushPromises()
  expect(put).toHaveBeenCalledWith('/api/admin/screen-tools/media-rules/{reward_id}', {
    params: { path: { reward_id: 'r2' } },
    body: { media_id: 'v1', position: 'full', volume: 100 },
  })

  // Dragged, the number follows the slider and nothing is saved until it is let go.
  put.mockClear()
  const volume = () => wrapper.get<HTMLInputElement>('[data-reward="r2"] .volume input[type="range"]')
  const said = () => wrapper.get('[data-reward="r2"] .volume output').text()
  volume().element.value = '40'
  await volume().trigger('input')
  expect([volume().element.value, said()]).toEqual(['40', '40%'])
  expect(put).not.toHaveBeenCalled()
  await volume().trigger('change')
  await flushPromises()
  expect(put).toHaveBeenLastCalledWith('/api/admin/screen-tools/media-rules/{reward_id}', {
    params: { path: { reward_id: 'r2' } },
    body: { media_id: 'v1', position: 'full', volume: 40 },
  })
  put.mockClear()

  // Refused, it goes back to the volume saved.
  put.mockImplementationOnce(() => Promise.resolve({ error: { code: 'media.not_found' }, response: new Response(null, { status: 404 }) }))
  volume().element.value = '80'
  await volume().trigger('input')
  await volume().trigger('change')
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  expect([volume().element.value, said()]).toEqual(['40', '40%'])
})

it('shows the stored file, position and volume again when saving another is refused', async () => {
  const wrapper = await mountPage()
  put.mockImplementation(() => Promise.resolve({ error: { code: 'media.not_found' }, response: new Response(null, { status: 404 }) }))
  const row = () => wrapper.get('[data-reward="r2"]')
  const menu = (label: string) => row().get(`[role="combobox"][aria-label="${label}"]`)
  for (const [label, other] of [
    [t('rewardPlayback.mediaFor', { reward: '丟枕頭' }), '貓咪'],
    [t('screenTools.rules.positionFor', { reward: '丟枕頭' }), t('screenTools.rules.positions.center')],
  ]) {
    const stored = menu(label).text()
    expect(stored).not.toBe(other)
    put.mockClear()
    await menu(label).trigger('click')
    const option = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent === other)!
    option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
    option.click()
    await flushPromises()
    expect(put).toHaveBeenCalledTimes(1)
    expect(menu(label).text()).toBe(stored)
  }
  const follows = row().get<HTMLInputElement>('input[type="checkbox"]')
  await follows.setValue(false)
  await flushPromises()
  expect(follows.element.checked).toBe(true)
})

it('shows the stored sounds again when saving others is refused', async () => {
  const wrapper = await mountPage()
  put.mockImplementation(() => Promise.resolve({ error: { code: 'sound.not_found' }, response: new Response(null, { status: 404 }) }))
  const menu = () => wrapper.get('[data-reward="r1"] .p-multiselect')
  const stored = menu().text()
  expect(stored).toContain(t('sound.silent'))
  await menu().trigger('click')
  const option = [...document.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent.includes('叮咚'))!
  option.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
  option.click()
  await wrapper.vm.$nextTick()
  // The pick shows while it is being saved.
  expect(menu().text()).toContain('叮咚')
  await flushPromises()
  expect(put).toHaveBeenCalledTimes(1)
  expect(menu().text()).toBe(stored)
  expect(option.getAttribute('aria-selected')).toBe('false')
})

it('builds the next save on what the last one stored, also when the rules cannot be read again', async () => {
  const wrapper = await mountPage()
  const get = vi.mocked(client.GET).getMockImplementation()!
  vi.mocked(client.GET).mockImplementation(((path: string) =>
    path === '/api/admin/screen-tools/media-rules'
      ? Promise.resolve({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
      : (get as (p: string) => unknown)(path)) as never)
  const row = () => wrapper.get('[data-reward="r2"]')
  await row().get('input[type="checkbox"]').setValue(false)
  await flushPromises()
  expect(row().get<HTMLInputElement>('input[type="checkbox"]').element.checked).toBe(false)
  const vm = wrapper.vm as unknown as { saveRule: (reward: string, patch: object) => Promise<unknown>; setMedia: (reward: string, id: string | null) => Promise<unknown> }
  await vm.saveRule('r2', { position: 'center' })
  expect(put.mock.lastCall![1].body).toEqual({ media_id: 'v1', position: 'center', volume: 100 })

  // A rule taken away is gone, and a new one is there.
  await vm.setMedia('r2', null)
  await flushPromises()
  expect(row().find('input[type="checkbox"]').exists()).toBe(false)
  await vm.setMedia('r1', 'v1')
  await flushPromises()
  expect(wrapper.find('[data-reward="r1"] input[type="checkbox"]').exists()).toBe(true)
})

it('shows the stored 自動處理兌換 again after two quick clicks are refused', async () => {
  const wrapper = await mountPage()
  const refuse: (() => void)[] = []
  put.mockImplementation(() => new Promise((r) => refuse.push(() => r({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) }))))
  const box = wrapper.get<HTMLInputElement>('#auto-settle')
  expect(box.element.checked).toBe(true)
  await box.setValue(false)
  await box.setValue(true)
  // One save at a time.
  expect(refuse).toHaveLength(1)
  refuse[0]()
  await flushPromises()
  refuse[1]()
  await flushPromises()
  expect(put.mock.calls.map(([, init]) => init.body)).toEqual([false, true])
  expect(box.element.checked).toBe(true)

  // Off is stored, then the click back on is refused: off stays.
  put.mockImplementationOnce(() => ok())
  await box.setValue(false)
  await flushPromises()
  await box.setValue(true)
  await flushPromises()
  refuse[2]()
  await flushPromises()
  expect(box.element.checked).toBe(false)
})

it('sends the sounds picked for a reward one after another, so the last pick is what stays', async () => {
  const wrapper = await mountPage()
  const answers: (() => void)[] = []
  put.mockImplementation(() => new Promise((r) => answers.push(() => r({ response: new Response(null, { status: 204 }) }))))
  const vm = wrapper.vm as unknown as { setSounds: (reward: string, ids: string[]) => Promise<unknown> }
  const both = Promise.all([vm.setSounds('r2', ['s1']), vm.setSounds('r2', [])])
  await flushPromises()
  expect(answers).toHaveLength(1)
  answers[0]()
  await flushPromises()
  answers[1]()
  await both
  expect(put.mock.calls.map(([, init]) => init.body)).toEqual([{ sound: 's1' }, { sound: null }])
  expect(wrapper.get('[data-reward="r2"] .p-multiselect').text()).toContain(t('sound.silent'))
})

it('serializes back-to-back media rule updates and still exposes legacy rules on the check-in reward', async () => {
  slots = { 'reward.r-checkin': 's1' }
  const wrapper = await mountPage()
  // Check-in reward with an existing saved sound still renders controls so it can be cleared.
  const checkinRow = wrapper.get('[data-reward="r-checkin"]')
  expect(checkinRow.text()).toContain(t('rewardPlayback.checkinManaged'))
  expect(checkinRow.findAll('[role="combobox"]').length).toBeGreaterThan(0)

  const answer = put.getMockImplementation() as (...args: unknown[]) => unknown
  let release = () => {}
  put.mockImplementationOnce((...args: unknown[]) => new Promise((r) => (release = () => r(answer(...args)))))
  const vm = wrapper.vm as unknown as { saveRule: (reward: string, patch: object) => Promise<unknown> }
  const both = Promise.all([vm.saveRule('r2', { position: 'center' }), vm.saveRule('r2', { volume: 50 })])
  await flushPromises()
  release()
  await both
  expect(put).toHaveBeenLastCalledWith('/api/admin/screen-tools/media-rules/{reward_id}', {
    params: { path: { reward_id: 'r2' } },
    body: { media_id: 'v1', position: 'center', volume: 50 },
  })
})
