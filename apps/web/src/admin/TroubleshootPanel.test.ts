// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import ToastService from 'openvue/toastservice'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { client } from './api'
import { setObsConnected } from './status'
import { testRouter } from './testRouter'
import TroubleshootPanel from './TroubleshootPanel.vue'

const t = i18n.global.t
const MISSING = ['channel.subscription.gift', 'channel.poll.begin', 'channel.poll.end', 'channel.new_kind']

const { invoke } = vi.hoisted(() => ({ invoke: vi.fn(async () => {}) }))
vi.mock('@tauri-apps/api/core', () => ({ invoke }))

const ok = (data: unknown) => Promise.resolve({ data, response: new Response(null, { status: 200 }) })

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
  vi.spyOn(client, 'GET').mockImplementation(((path: string) =>
    ok(
      path === '/api/admin/performance'
        ? null
        : path === '/api/admin/diagnostics/connections'
        ? { twitch_signed_in: true, twitch_latency_ms: 87, eventsub_connected: true, eventsub_subscriptions: 9, eventsub_missing: MISSING, obs_connected: false }
        : path === '/api/admin/obs'
        ? { host: '127.0.0.1', port: 4455, password_set: false, status: { state: 'error', reason: null } }
        : [{ at: '2026-11-22T09:00:00Z', level: 'WARN', code: 'obs.unreachable', message: 'OBS is not running' }],
    )) as never)
})
enableAutoUnmount(afterEach)
afterEach(() => {
  setObsConnected(undefined)
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('shows the connection checks and the log, and opens only the logs folder', async () => {
  const wrapper = mount(TroubleshootPanel, { global: { plugins: [testRouter(), i18n, OpenVue, ToastService] }, attachTo: document.body })
  await flushPromises()
  expect(wrapper.text()).toContain(t('troubleshoot.latency', { ms: 87 }))
  expect(wrapper.text()).toContain(t('troubleshoot.subscriptions', { n: 9 }))
  // Each kind once, by its everyday name; one without a name as Twitch calls it.
  const names = [t('troubleshoot.events.subscription'), t('troubleshoot.events.poll'), 'channel.new_kind']
  expect(wrapper.text()).toContain(t('troubleshoot.missing', { names: names.join('、') }))
  expect(wrapper.text()).toContain('obs.unreachable')
  // The address says which OBS it could not reach.
  expect(wrapper.text()).toContain(t('troubleshoot.obsDown', { address: '127.0.0.1:4455' }))
  // Only the failing row points to its settings.
  const fixes = wrapper.findAll('a.fix')
  expect(fixes.map((a) => a.attributes('href'))).toEqual(['/settings/connections#obs'])
  expect(fixes[0].text()).toBe(t('troubleshoot.fix'))
  expect(client.GET).toHaveBeenCalledWith('/api/admin/diagnostics/logs', { params: { query: { level: 'warn' } } })
  await wrapper.findAll('button').find((b) => b.text() === t('troubleshoot.openFolder'))!.trigger('click')
  expect(invoke).toHaveBeenCalledWith('open_logs_folder')
})

it('shows OBS as the live state has it, over the read from when the panel opened', async () => {
  setObsConnected(true)
  const wrapper = mount(TroubleshootPanel, { global: { plugins: [testRouter(), i18n, OpenVue, ToastService] }, attachTo: document.body })
  await flushPromises()
  // The read says OBS is down; the live state says it is up.
  expect(wrapper.find('a[href="/settings/connections#obs"]').exists()).toBe(false)
  setObsConnected(false)
  await flushPromises()
  expect(wrapper.find('a[href="/settings/connections#obs"]').exists()).toBe(true)
})

it('keeps the newest level when an older read answers last', async () => {
  const wrapper = mount(TroubleshootPanel, { global: { plugins: [testRouter(), i18n, OpenVue, ToastService] } })
  await flushPromises()
  const answers: ((code: string) => void)[] = []
  vi.spyOn(client, 'GET').mockImplementation((() =>
    new Promise((done) =>
      answers.push((code) =>
        done({ data: [{ at: '2026-11-22T09:00:00Z', level: 'ERROR', code, message: code }], response: new Response() }),
      ),
    )) as never)
  const select = wrapper.getComponent(Select)
  select.vm.$emit('update:modelValue', 'info')
  select.vm.$emit('update:modelValue', 'error')
  answers[1]('new.read')
  answers[0]('old.read')
  await flushPromises()
  expect(wrapper.text()).toContain('new.read')
  expect(wrapper.text()).not.toContain('old.read')
})
