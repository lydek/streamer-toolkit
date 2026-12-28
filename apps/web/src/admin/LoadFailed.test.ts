// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import LoadFailed from './LoadFailed.vue'

const t = i18n.global.t

it('says why the list could not be read and asks again when pressed', async () => {
  const retry = vi.fn()
  const w = mount(LoadFailed, { props: { message: '連不上', onRetry: retry }, global: { plugins: [i18n, OpenVue] } })
  expect(w.get('[role="alert"] > span').text()).toBe('連不上')
  await w.get('button').trigger('click')
  expect(w.get('button').text()).toBe(t('loadFailed.retry'))
  expect(retry).toHaveBeenCalledTimes(1)
})

it('asks once at a time, however often the button is pressed', async () => {
  let done!: () => void
  const retry = vi.fn(() => new Promise<void>((resolve) => (done = resolve)))
  const w = mount(LoadFailed, { props: { message: '連不上', onRetry: retry }, global: { plugins: [i18n, OpenVue] } })
  await w.get('button').trigger('click')
  await w.get('button').trigger('click')
  expect(retry).toHaveBeenCalledTimes(1)
  done()
  await flushPromises()
  await w.get('button').trigger('click')
  expect(retry).toHaveBeenCalledTimes(2)
})

it('offers no retry when asking again would give the same answer', () => {
  const w = mount(LoadFailed, { props: { message: '篩選條件不正確。', retryable: false }, global: { plugins: [i18n, OpenVue] } })
  expect(w.get('[role="alert"]').text()).toBe('篩選條件不正確。')
  expect(w.find('button').exists()).toBe(false)
})

it('hands the focus of the pressed button to the heading above once the list is read', async () => {
  const Part = {
    components: { LoadFailed },
    data: () => ({ failed: true }),
    template: `<section><h2>before</h2><LoadFailed v-if="failed" message="x" @retry="failed = false" /><h2>after</h2></section>`,
  }
  const w = mount(Part, { global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  w.get('button').element.focus()
  await w.get('button').trigger('click')
  await flushPromises()
  expect(document.activeElement).toBe(w.get('h2').element)
  w.unmount()
})
