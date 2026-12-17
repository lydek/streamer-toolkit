// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, beforeAll, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import { ApiError } from './api'
import BulkRows from './BulkRows.vue'

const toastAdd = vi.hoisted(() => vi.fn())
vi.mock('openvue/usetoast', () => ({ useToast: () => ({ add: toastAdd }) }))

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.open = true
  }
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false
    this.dispatchEvent(new Event('close'))
  }
})
enableAutoUnmount(afterEach)
afterEach(() => toastAdd.mockReset())

const row = (id: string, enabled = true) => ({ id, enabled })
function open(picked: string[], items = [row('a'), row('b', false), row('c')]) {
  const selected = new Set(picked)
  const disable = vi.fn(() => Promise.resolve())
  const remove = vi.fn(() => Promise.resolve())
  const reload = vi.fn(() => Promise.resolve())
  const w = mount(BulkRows, {
    props: { items, disable, remove, reload, selected, 'onUpdate:selected': () => {} },
    global: { plugins: [i18n, OpenVue] },
    attachTo: document.body,
  })
  return { w, selected, disable, remove, reload }
}

it('shows nothing until a row on screen is ticked', () => {
  expect(open([]).w.find('.bulk').exists()).toBe(false)
  expect(open(['hidden']).w.find('.bulk').exists()).toBe(false)
  expect(open(['a', 'hidden']).w.get('[role="status"]').text()).toBe(i18n.global.t('bulkRows.picked', { n: 1 }))
})

it('turns off the ticked rows that are on, and nothing the search hides', async () => {
  const { w, disable, reload } = open(['a', 'b', 'hidden'])
  await w.get('[data-bulk-disable]').trigger('click')
  await flushPromises()
  expect(disable.mock.calls).toEqual([[row('a')]])
  expect(reload).toHaveBeenCalledTimes(1)
})

it('deletes only after the confirmation', async () => {
  const { w, remove } = open(['a', 'c'])
  await w.get('[data-bulk-delete]').trigger('click')
  await flushPromises()
  expect(remove).not.toHaveBeenCalled()
  await w.get('[data-bulk-confirm]').trigger('click')
  await flushPromises()
  expect(remove.mock.calls).toEqual([[row('a')], [row('c')]])
})

it('goes on past a row that fails, says so, and leaves that row ticked', async () => {
  const { w, selected, remove } = open(['a', 'c'])
  remove.mockRejectedValueOnce(new ApiError('bot.not_found'))
  await w.get('[data-bulk-delete]').trigger('click')
  await flushPromises()
  await w.get('[data-bulk-confirm]').trigger('click')
  await flushPromises()
  expect(remove).toHaveBeenCalledTimes(2)
  expect([...selected]).toEqual(['a'])
  expect(toastAdd).toHaveBeenCalledTimes(1)
})
