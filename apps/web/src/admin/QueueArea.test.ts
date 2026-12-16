// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import QueueArea from './QueueArea.vue'

vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const sound = (name: string): Schemas['Subject'] => ({ kind: 'sound', sound: name, viewer: 'fan' })
const playing = (subject: Schemas['Subject']) => ({ subject, problem: null, showMs: 1000, stage: 'sound', startedAt: new Date().toISOString() }) as Schemas['Playing']
const waiting = (subject: Schemas['Subject']) => ({ subject, onAir: true, showMs: 1000, stage: 'sound' }) as Schemas['Waiting']

it('keeps a row when the item in it starts playing', async () => {
  const wrapper = mount(QueueArea, {
    props: { stage: 'sound', status: { stage: 'sound', current: playing(sound('a')), waiting: [waiting(sound('b'))], gapMs: 0 } },
    global: { plugins: [i18n, OpenVue] },
  })
  const next = wrapper.findAll('li')[1].element
  await wrapper.setProps({ status: { stage: 'sound', current: playing(sound('b')), waiting: [], gapMs: 0 } })
  expect(wrapper.findAll('li')[0].element).toBe(next)
  wrapper.unmount()
})

it('skips and clears only its own overlay', async () => {
  const calls: [string, unknown][] = []
  const { client } = await import('./api')
  const post = vi.spyOn(client, 'POST').mockImplementation(((path: string, init: unknown) => {
    calls.push([path, init])
    return Promise.resolve({ data: path.endsWith('skip') ? { skipped: true } : { cancelled: 1 }, response: { ok: true } })
  }) as never)
  const wrapper = mount(QueueArea, {
    props: { stage: 'checkin', status: { stage: 'checkin', current: playing(sound('a')), waiting: [waiting(sound('b'))], gapMs: 0 } },
    global: { plugins: [i18n, OpenVue] },
  })
  expect(wrapper.find('h3').text()).toBe('打卡')
  const buttons = wrapper.findAll('button')
  await buttons.find((b) => b.text() === '清空排隊')!.trigger('click')
  await buttons.find((b) => b.text() === '跳過')!.trigger('click')
  expect(calls).toEqual([
    ['/api/admin/queue/clear', { params: { query: { stage: 'checkin' } } }],
    ['/api/admin/queue/skip', { params: { query: { stage: 'checkin' } } }],
  ])
  post.mockRestore()
  wrapper.unmount()
})
