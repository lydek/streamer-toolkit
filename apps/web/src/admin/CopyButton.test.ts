// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import CopyButton from './CopyButton.vue'

const { toastAdd } = vi.hoisted(() => ({ toastAdd: vi.fn() }))
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))
const { t } = i18n.global

beforeEach(() => {
  vi.useFakeTimers()
  toastAdd.mockReset()
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

const button = () => mount(CopyButton, { props: { text: 'ABCD', name: t('copy.code') }, global: { plugins: [i18n, OpenVue] } })

it('copies the text and ticks for a moment', async () => {
  const writeText = vi.fn(async () => {})
  vi.stubGlobal('navigator', { clipboard: { writeText } })
  const w = button()
  await w.get('button').trigger('click')
  await flushPromises()
  expect(writeText).toHaveBeenCalledWith('ABCD')
  expect(w.find('.pi-check').exists()).toBe(true)
  expect(w.get('[role="status"]').text()).toBe(t('copy.done', { name: t('copy.code') }))
  await vi.advanceTimersByTimeAsync(1500)
  expect(w.find('.pi-check').exists()).toBe(false)
  expect(toastAdd).not.toHaveBeenCalled()
})

it('says so when it could not copy, without the tick', async () => {
  vi.stubGlobal('navigator', { clipboard: { writeText: () => Promise.reject(new Error('busy')) } })
  const w = button()
  await w.get('button').trigger('click')
  await flushPromises()
  expect(toastAdd).toHaveBeenCalledWith(expect.objectContaining({ severity: 'error', summary: t('chat.copyFailed') }))
  expect(w.find('.pi-check').exists()).toBe(false)
})
