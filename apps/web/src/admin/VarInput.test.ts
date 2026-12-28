// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import VarInput from './VarInput.vue'

enableAutoUnmount(afterEach)

it('says when the text is full, and when a variable no longer fits', async () => {
  const w = mount(VarInput, {
    props: { modelValue: '12345', chips: ['user'], 'onUpdate:modelValue': (v: string) => w.setProps({ modelValue: v }) },
    attrs: { maxlength: 8 },
    global: { plugins: [i18n, OpenVue] },
    attachTo: document.body,
  })
  await w.get('input').trigger('focusin')
  expect(w.get('.full').text()).toBe('')
  await w.get('.chips button').trigger('click')
  expect(w.get('input').element.value).toBe('12345')
  expect(w.get('.full').text()).toBe(i18n.global.t('varInput.full', { max: 8 }))
  await w.get('input').setValue('1234')
  expect(w.get('.full').text()).toBe('')
  await w.get('input').setValue('12345678')
  expect(w.get('.full').text()).toBe(i18n.global.t('varInput.full', { max: 8 }))
})

it('describes the field with its warning while there is one', async () => {
  const w = mount(VarInput, {
    props: { modelValue: '{nope}', chips: ['user'] },
    attrs: { 'aria-describedby': 'own' },
    global: { plugins: [i18n, OpenVue] },
  })
  expect(w.get('input').attributes('aria-describedby')).toBe('own')
  await w.get('input').trigger('focusin')
  expect(w.get('input').attributes('aria-describedby')).toBe(`own ${w.get('.warn').attributes('id')}`)
  await w.setProps({ modelValue: '{user}' })
  expect(w.get('input').attributes('aria-describedby')).toBe('own')
})

it.each(['pointerup', 'pointercancel'])('closes once the press that took the focus ends with %s', async (end) => {
  const w = mount(VarInput, { props: { modelValue: '', chips: ['user'] }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  await w.get('input').trigger('focusin')
  document.dispatchEvent(new Event('pointerdown'))
  await w.get('input').trigger('focusout')
  expect(w.find('.pop').exists()).toBe(true)
  document.dispatchEvent(new Event(end))
  await vi.waitFor(() => expect(w.find('.pop').exists()).toBe(false))
})
