// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it } from 'vitest'
import { i18n } from '../i18n'
import AddSongs from './AddSongs.vue'
import { testRouter } from './testRouter'

// jsdom has no modal dialogs.
HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
  this.open = true
}
HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
  this.open = false
  this.dispatchEvent(new Event('close'))
}
enableAutoUnmount(afterEach)

it('draws the library only while it is open, and adds the songs ticked', async () => {
  const track = (id: string) => ({ id, title: id, duration_ms: null })
  const w = mount(AddSongs, {
    props: { playlist: { id: 'p', name: '開場', tracks: ['a'] }, tracks: ['a', 'b', 'c'].map(track) } as never,
    global: { plugins: [testRouter(), i18n, OpenVue] },
    attachTo: document.body,
  })
  expect(w.findAll('[role="option"]')).toHaveLength(0)
  await w.vm.open()
  await flushPromises()
  expect(w.findAll('[role="option"]').map((o) => o.text())).toEqual(['b', 'c'])
  expect(document.activeElement?.closest('.pick-list')).not.toBeNull()
  await w.findAll('[role="option"]')[1]!.trigger('click')
  await w.findAll('.sheet-actions button').at(-1)!.trigger('click')
  await flushPromises()
  expect(w.emitted('add')).toEqual([[['c']]])
  expect(w.findAll('[role="option"]')).toHaveLength(0)
})
