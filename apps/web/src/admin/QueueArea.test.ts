// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import type { Schemas } from './api'
import QueueArea from './QueueArea.vue'

vi.mock('primevue/usetoast', () => ({ useToast: () => ({ add: vi.fn() }) }))

const sound = (name: string): Schemas['Subject'] => ({ kind: 'sound', sound: name, viewer: 'fan' })
const playing = (subject: Schemas['Subject']) => ({ subject, problem: null, showMs: 1000, stage: 'sound', startedAt: new Date().toISOString() }) as Schemas['Playing']
const waiting = (subject: Schemas['Subject']) => ({ subject, onAir: true, showMs: 1000, stage: 'sound' }) as Schemas['Waiting']

it('keeps a row when the item in it starts playing', async () => {
  const wrapper = mount(QueueArea, {
    props: { status: { current: playing(sound('a')), waiting: [waiting(sound('b'))], gapMs: 0 } },
    global: { plugins: [i18n, PrimeVue] },
  })
  const next = wrapper.findAll('li')[1].element
  await wrapper.setProps({ status: { current: playing(sound('b')), waiting: [], gapMs: 0 } })
  expect(wrapper.findAll('li')[0].element).toBe(next)
  wrapper.unmount()
})
