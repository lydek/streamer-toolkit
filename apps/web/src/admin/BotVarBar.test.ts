// @vitest-environment jsdom
import { RouterLinkStub, enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import BotVarBar from './BotVarBar.vue'
import DOMAIN from '../../../../crates/modules/bot/src/domain/mod.rs?raw'
import SHARED from '../../../../crates/core/src/template_vars.rs?raw'
import { COMMAND_VARS, TIMER_VARS, VAR_NAMES } from './botVars'

vi.mock('./api', async (original) => ({
  ...(await original<object>()),
  api: (answer: unknown) => answer,
  client: { GET: () => Promise.resolve([{ name: '抽獎次數' }, { name: '被抓包' }, { name: '壞}名' }]) },
}))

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
  const w = mount(BotVarBar, { props: { field: 'msg', vars: COMMAND_VARS, usable }, global: { plugins: [i18n, OpenVue], stubs: { RouterLink: true } }, attachTo: document.body })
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

it('links to the counters page, but not from a dialog, where leaving would drop what is typed', async () => {
  const links = async (inDialog: boolean) => {
    const w = mount(BotVarBar, { props: { field: 'msg', vars: COMMAND_VARS, inDialog }, global: { plugins: [i18n, OpenVue], stubs: { RouterLink: RouterLinkStub } }, attachTo: document.body })
    return { text: w.text(), count: w.findAllComponents(RouterLinkStub).length }
  }
  expect(await links(false)).toMatchObject({ count: 1 })
  expect(await links(true)).toEqual({ text: expect.stringContaining(t('bot.vars.toCounters')), count: 0 })
})

it('selects the sample part of random and pick for typing over', async () => {
  for (const [v, sample] of [['random', '1-100'], ['pick', '甲|乙']] as const) {
    const { field, chip } = setup('x')
    await chip(v).trigger('click')
    expect(field.value).toBe(`x{${VAR_NAMES[v]}:${sample}}`)
    expect(field.value.slice(field.selectionStart, field.selectionEnd)).toBe(sample)
    document.body.innerHTML = ''
  }
})

it('leaves the variable the caret is in, and a sample still selected, whole', async () => {
  const { field, chip } = setup('{觀眾}好')
  field.setSelectionRange(2, 2)
  await chip('random').trigger('click')
  await chip('args').trigger('click')
  expect(field.value).toBe('{觀眾}{隨機:1-100}{參數}好')
})

it('inserts nothing past the field’s limit, and disables what the field cannot use', async () => {
  const { field, chip } = setup('1234', 7, ['user'])
  const note = () => document.querySelector('.var-bar .full')!.textContent
  await chip('user').trigger('click')
  expect(field.value).toBe('1234')
  expect(note()).toBe(t('varInput.full', { max: 7 }))
  field.dispatchEvent(new Event('input'))
  await Promise.resolve()
  expect(note()).toBe('')
  expect(chip('args').attributes('disabled')).toBeDefined()
  expect(chip('user').attributes('disabled')).toBeUndefined()
})

// Ctrl+Z only takes back what the browser typed itself. jsdom has no `execCommand`; e2e/var-undo.e2e.ts is the real one.
it('types the variable in as the browser does, and saves again when that is undone', async () => {
  const { field, chip } = setup('哈啦')
  const typed: unknown[] = []
  document.execCommand = vi.fn((command: string, _: boolean, text: string) => {
    typed.push([command, text, document.activeElement, field.selectionStart, field.selectionEnd])
    return true
  })
  const change = vi.fn()
  field.addEventListener('change', change)
  field.setSelectionRange(1, 2)
  await chip('user').trigger('click')
  await chip('user').trigger('click')
  expect(typed[0]).toEqual(['insertText', '{觀眾}', field, 1, 2])
  change.mockClear()
  field.dispatchEvent(new InputEvent('input', { inputType: 'insertText' }))
  expect(change).not.toHaveBeenCalled()
  field.dispatchEvent(new InputEvent('input', { inputType: 'historyUndo' }))
  expect(change).toHaveBeenCalledTimes(1)
  delete (document as Partial<Document>).execCommand
})

it('searches the counters and puts in the picked one, whole', async () => {
  const field = document.body.appendChild(document.createElement('textarea'))
  field.id = 'f'
  field.value = '第  次'
  field.setSelectionRange(2, 2)
  const w = mount(BotVarBar, {
    props: { field: 'f', vars: TIMER_VARS },
    global: { plugins: [i18n, OpenVue], stubs: { RouterLink: true } },
    attachTo: document.body,
  })
  await w.get('.counter-menu').trigger('toggle')
  await flushPromises()
  const names = () => w.findAll('.names button').map((b) => b.text())
  expect(names()).toEqual(['抽獎次數', '被抓包'])
  const search = w.get('input[type="search"]')
  await search.setValue('沒有這個')
  expect(names()).toEqual([])
  await search.setValue('抽')
  expect(names()).toEqual(['抽獎次數'])
  await search.trigger('keydown', { key: 'Enter', isComposing: true })
  expect(field.value).toBe('第  次')
  // Enter takes the first match without submitting anything.
  const enter = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })
  search.element.dispatchEvent(enter)
  expect(enter.defaultPrevented).toBe(true)
  expect(field.value).toBe('第 {計數:抽獎次數} 次')
  field.remove()
})
