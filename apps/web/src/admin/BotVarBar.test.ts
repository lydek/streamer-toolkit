// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import BotVarBar from './BotVarBar.vue'
import DOMAIN from '../../../../crates/modules/bot/src/domain/mod.rs?raw'
import SHARED from '../../../../crates/core/src/template_vars.rs?raw'
import { COMMAND_VARS, VAR_NAMES } from './botVars'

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
  const w = mount(BotVarBar, { props: { field: 'msg', vars: COMMAND_VARS, usable }, global: { plugins: [i18n, OpenVue] }, attachTo: document.body })
  return { field, input, chip: (v: string) => w.get(`[data-var="${v}"]`) }
}

it('inserts every variable by the name the Host fills in', () => {
  const shared = (name?: string) => SHARED.match(new RegExp(`pub const ${name}: &str = "([^"]+)"`))?.[1]
  const pairs = DOMAIN.matchAll(/: \[&str; 2\] = \[(?:"([^":]+):?"|var::(\w+)), "(\w+):?"\]/g)
  // The song requests' replies fill in these, by their Chinese name only.
  const songs = { title: shared('SONG'), artist: shared('ARTIST'), position: shared('POSITION'), words: shared('WORDS'), days: shared('DAYS') }
  expect({ ...Object.fromEntries([...pairs].map(([, zh, constant, en]) => [en, zh ?? shared(constant)])), ...songs }).toEqual(VAR_NAMES)
})

it('puts the variable by its Chinese name at the caret, keeping the rest', async () => {
  const { field, input, chip } = setup('哈 啦')
  field.setSelectionRange(2, 2)
  expect(chip('user').text()).toBe(t('bot.vars.user'))
  await chip('user').trigger('click')
  expect(field.value).toBe('哈 {觀眾}啦')
  expect(field.selectionStart).toBe(6)
  expect(input).toHaveBeenCalled()
})

it('selects the sample part of random, pick and count for typing over', async () => {
  for (const [v, sample] of [['random', '1-100'], ['pick', '甲|乙'], ['count', '名稱']] as const) {
    const { field, chip } = setup('x')
    await chip(v).trigger('click')
    expect(field.value).toBe(`x{${VAR_NAMES[v]}:${sample}}`)
    expect(field.value.slice(field.selectionStart, field.selectionEnd)).toBe(sample)
    document.body.innerHTML = ''
  }
})

it('inserts nothing past the field’s limit, and disables what the field cannot use', async () => {
  const { field, chip } = setup('1234', 7, ['user'])
  await chip('user').trigger('click')
  expect(field.value).toBe('1234')
  expect(chip('args').attributes('disabled')).toBeDefined()
  expect(chip('user').attributes('disabled')).toBeUndefined()
})
