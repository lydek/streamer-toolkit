// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { expect, it } from 'vitest'
import { i18n } from '../i18n'
import LoadFailed from './LoadFailed.vue'

const t = i18n.global.t

it('says why the list could not be read and asks again when pressed', async () => {
  const w = mount(LoadFailed, { props: { message: '連不上' }, global: { plugins: [i18n, OpenVue] } })
  expect(w.get('[role="alert"] > span').text()).toBe('連不上')
  await w.get('button').trigger('click')
  expect(w.get('button').text()).toBe(t('loadFailed.retry'))
  expect(w.emitted('retry')).toHaveLength(1)
})

it('offers no retry when asking again would give the same answer', () => {
  const w = mount(LoadFailed, { props: { message: '篩選條件不正確。', retryable: false }, global: { plugins: [i18n, OpenVue] } })
  expect(w.get('[role="alert"]').text()).toBe('篩選條件不正確。')
  expect(w.find('button').exists()).toBe(false)
})
