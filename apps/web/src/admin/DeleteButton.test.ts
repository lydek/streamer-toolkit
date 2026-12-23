// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it } from 'vitest'
import { i18n } from '../i18n'
import DeleteButton from './DeleteButton.vue'

const t = i18n.global.t
enableAutoUnmount(afterEach)

const make = () => mount(DeleteButton, { props: { label: '刪除：小喇叭' }, attachTo: document.body, global: { plugins: [i18n, OpenVue] } })

it('asks on the first press, and takes the second one of a double click for no answer', async () => {
  const w = make()
  await w.get('button').trigger('click', { detail: 1 })
  // Wherever the page puts it, 確定刪除 may be what the second press lands on.
  const confirm = w.findAll('button').find((b) => b.text() === t('deleteButton.confirm'))!
  await confirm.trigger('click', { detail: 2 })
  expect(w.emitted('delete')).toBeUndefined()
  await confirm.trigger('click', { detail: 1 })
  expect(w.emitted('delete')).toHaveLength(1)
})

it('gives the trash can the focus back when the delete was refused, unless the focus moved on', async () => {
  const w = make()
  const refuse = async (meanwhile?: () => void) => {
    await w.get('button').trigger('click')
    await w.get('button').trigger('click')
    await w.setProps({ disabled: true })
    // jsdom keeps the focus on a disabled control; a browser drops it.
    ;(document.activeElement as HTMLElement).blur()
    meanwhile?.()
    await w.setProps({ disabled: false })
    await flushPromises()
  }
  await refuse()
  expect(document.activeElement).toBe(w.get('button').element)

  const other = document.body.appendChild(document.createElement('button'))
  await refuse(() => other.focus())
  expect(document.activeElement).toBe(other)
  other.remove()
})
