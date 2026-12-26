// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import RewardPicker from './RewardPicker.vue'

const t = i18n.global.t
const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: data === undefined ? 204 : 200 }) })
let post: ReturnType<typeof vi.fn>
let checkinOn = true

beforeEach(() => {
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      {
        '/api/admin/rewards': [
          { id: 'r1', title: '喝水', cost: 100, manageable: true },
          { id: 'r2', title: '跳舞', cost: 5000, manageable: false },
        ],
        '/api/admin/sounds': { sounds: [], slots: { 'reward.r1': 's9', 'reward.r2': 'silent' }, volume: 100 },
        '/api/admin/modules': [{ id: 'checkin', enabled: checkinOn, closed: false }],
        '/api/admin/checkin/settings': { reward_id: 'r2', command: '打卡', reset_hour: 6, time_zone: 'Asia/Taipei', allowed: 'everyone' },
      }[path],
    )) as never)
  post = vi.fn((path: string) =>
    path.includes('media-rules')
      ? Promise.resolve({ error: { code: 'media.not_found' }, response: new Response(null, { status: 404 }) })
      : ok(undefined),
  )
  vi.spyOn(client, 'POST').mockImplementation(post as never)
  toastAdd.mockReset()
})
enableAutoUnmount(afterEach)

describe('RewardPicker', () => {
  it("plays only a reward's local effect, and says when it has none", async () => {
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    const play = (title: string) => wrapper.findAll('button').find((b) => b.attributes('aria-label') === t('dock.rewards.playLabel', { title }))!
    await play('喝水').trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/sounds/{id}/play', { params: { path: { id: 's9' } } })
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: expect.anything() }))
    // Nothing but the sound and the media test: no redemption or other record.
    expect(post.mock.calls.every(([path]) => path === '/api/admin/sounds/{id}/play' || path.includes('media-rules'))).toBe(true)

    // It closes once done, and gives the focus back to its button.
    expect(wrapper.find('.panel').exists()).toBe(false)
    expect(document.activeElement).toBe(wrapper.get('button').element)
    post.mockClear()
    await wrapper.get('button').trigger('click')
    await flushPromises()
    await play('跳舞').trigger('click')
    await flushPromises()
    expect(post).not.toHaveBeenCalledWith('/api/admin/sounds/{id}/play', expect.anything())
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('dock.rewards.none', { title: '跳舞' }) }))
  })

  it('lists every reward with its cost, those made on Twitch too', async () => {
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    expect(wrapper.findAll('li .name').map((r) => r.text())).toEqual(['喝水100', '跳舞5000'])
  })

  it('Esc and a click elsewhere close it, a click inside does not', async () => {
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    const open = async () => {
      await wrapper.get('button').trigger('click')
      await flushPromises()
    }
    await open()
    await wrapper.get('input').trigger('click')
    expect(wrapper.find('.panel').exists()).toBe(true)
    await wrapper.get('input').trigger('keydown', { key: 'Escape' })
    expect(wrapper.find('.panel').exists()).toBe(false)
    expect(document.activeElement).toBe(wrapper.get('button').element)
    await open()
    document.body.click()
    await flushPromises()
    expect(wrapper.find('.panel').exists()).toBe(false)
  })

  it('ignores what an earlier open was still reading', async () => {
    const late: ((r: unknown) => void)[] = []
    const get = vi.mocked(client.GET).getMockImplementation() as unknown as (path: string) => unknown
    vi.mocked(client.GET).mockImplementation(((path: string) =>
      path === '/api/admin/rewards' && late.length < 2 ? new Promise((resolve) => late.push(resolve)) : get(path)) as never)
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    for (let i = 0; i < 3; i++) await wrapper.get('button').trigger('click')
    late[1]!(await ok([{ id: 'r1', title: '喝水', cost: 100, manageable: true }]))
    await flushPromises()
    late[0]!({ error: { code: 'internal' }, response: new Response(null, { status: 500 }) })
    await flushPromises()
    expect(wrapper.find('[role="alert"]').exists()).toBe(false)
    expect(wrapper.findAll('.list li')).toHaveLength(1)
  })

  it('reads the rewards and their effects again each time it opens', async () => {
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    const reads = () => vi.mocked(client.GET).mock.calls.filter((c) => (c[0] as string) === '/api/admin/rewards').length
    await wrapper.get('button').trigger('click')
    await flushPromises()
    await wrapper.get('button').trigger('click')
    await wrapper.get('button').trigger('click')
    await flushPromises()
    expect(reads()).toBe(2)
  })

  it('simulates the check-in reward with a stamp card for the viewer named, only while check-ins are on', async () => {
    const wrapper = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    await wrapper.get('button').trigger('click')
    await flushPromises()
    await wrapper.get('input').setValue('小魚')
    const simulate = (title: string) =>
      wrapper.findAll('button').find((b) => b.attributes('aria-label') === t('dock.rewards.simulateLabel', { title }))!
    await simulate('跳舞').trigger('click')
    await flushPromises()
    expect(post).toHaveBeenCalledWith('/api/admin/simulate/checkin', { body: { stamps: 1, userName: '小魚' } })
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: expect.anything() }))
    wrapper.unmount()

    checkinOn = false
    post.mockClear()
    const off = mount(RewardPicker, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
    await off.get('button').trigger('click')
    await flushPromises()
    await off.findAll('button').find((b) => b.attributes('aria-label') === t('dock.rewards.simulateLabel', { title: '跳舞' }))!.trigger('click')
    await flushPromises()
    expect(post).not.toHaveBeenCalledWith('/api/admin/simulate/checkin', expect.anything())
    expect(toastAdd).toHaveBeenLastCalledWith(expect.objectContaining({ summary: t('dock.rewards.none', { title: '跳舞' }) }))
    checkinOn = true
  })
})
