// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import PrimeVue from 'primevue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import BotVarBar from './BotVarBar.vue'
import { COMMAND_VARS } from './botVars'

const t = i18n.global.t
enableAutoUnmount(afterEach)
afterEach(() => {
  document.body.innerHTML = ''
})

function setup(value: string, maxlength = 500, usable?: ['user']) {
  const field = document.createElement('textarea')
  field.id = 'msg'
  field.maxLength = maxlength
  field.value = value
  document.body.append(field)
  const input = vi.fn()
  field.addEventListener('input', input)
  const w = mount(BotVarBar, { props: { field: 'msg', vars: COMMAND_VARS, usable }, global: { plugins: [i18n, PrimeVue] }, attachTo: document.body })
  return { field, input, chip: (v: string) => w.get(`[data-var="${v}"]`) }
}

it('puts the English variable at the caret, keeping the rest', async () => {
  const { field, input, chip } = setup('哈 啦')
  field.setSelectionRange(2, 2)
  expect(chip('user').text()).toBe(t('bot.vars.user'))
  await chip('user').trigger('click')
  expect(field.value).toBe('哈 {user}啦')
  expect(field.selectionStart).toBe(8)
  expect(input).toHaveBeenCalled()
})

it('selects the sample part of random, pick and count for typing over', async () => {
  for (const [v, sample] of [['random', '1-100'], ['pick', 'a|b'], ['count', 'name']] as const) {
    const { field, chip } = setup('x')
    await chip(v).trigger('click')
    expect(field.value).toBe(`x{${v}:${sample}}`)
    expect(field.value.slice(field.selectionStart, field.selectionEnd)).toBe(sample)
    document.body.innerHTML = ''
  }
})

it('inserts nothing past the field’s limit, and disables what the field cannot use', async () => {
  const { field, chip } = setup('1234', 8, ['user'])
  await chip('user').trigger('click')
  expect(field.value).toBe('1234')
  expect(chip('args').attributes('disabled')).toBeDefined()
  expect(chip('user').attributes('disabled')).toBeUndefined()
})
