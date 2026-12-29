// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import { afterEach, expect, it } from 'vitest'
import { h, nextTick } from 'vue'
import { i18n } from '../i18n'
import { COMMAND_VARS, SONG_REPLY_VARS } from './botVars'
import VarBlocks from './VarBlocks.vue'
import { knows, variables } from './varBlocks'
import { randomRange } from './varValues'

enableAutoUnmount(afterEach)

const TEXT = '嗨 {觀眾}，擲出 {隨機:1-100}！'
const VIEWER = [2, 6] as const

function setup(value = TEXT, tag: 'input' | 'textarea' = 'textarea') {
  const w = mount(VarBlocks, {
    props: { value, known: knows(COMMAND_VARS) },
    slots: { default: () => h(tag) },
    global: { plugins: [i18n] },
    attachTo: document.body,
  })
  const field = w.get(tag).element
  field.value = value
  field.dispatchEvent(new Event('input', { bubbles: true }))
  const selection = () => [field.selectionStart, field.selectionEnd]
  const key = (name: string, at: number, extra: KeyboardEventInit = {}) => {
    field.focus()
    field.setSelectionRange(at, at)
    const e = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...extra })
    field.dispatchEvent(e)
    return e
  }
  /** A press, the browser placing the caret, then the click. */
  const click = (at: number) => {
    field.dispatchEvent(new MouseEvent('mousedown', { bubbles: true }))
    field.focus()
    field.setSelectionRange(at, at)
    field.dispatchEvent(new MouseEvent('click', { bubbles: true }))
  }
  return { w, field, selection, key, click }
}

it('marks each variable, and one the field cannot fill in as wrong', async () => {
  const { w } = setup('{觀眾} {user} {隨機:5-1} {隨機} {歌名} {觀重}')
  await nextTick()
  const marks = w.findAll('mark').map((m) => [m.text(), m.classes('bad')])
  expect(marks).toEqual([
    ['{觀眾}', false],
    ['{user}', false],
    ['{隨機:5-1}', true],
    ['{隨機}', true],
    ['{歌名}', true],
    ['{觀重}', true],
  ])
  // A song request's reply takes the Chinese name only.
  expect(knows(SONG_REPLY_VARS, false)('歌名')).toBe(true)
  expect(knows(SONG_REPLY_VARS, false)('title')).toBe(false)
})

it('draws the line where the Host does', () => {
  const ok = knows(COMMAND_VARS)
  expect(['隨機:-100-100', '隨機:-10--1', '隨機:0.5-2.5', '隨機:1000000000-999999999999999', '抽:甲|乙|'].map(ok)).toEqual([true, true, true, true, true])
  const wrong = ['隨機:5--5', '隨機:2.5-0.5', '隨機:1.-2', '隨機:.5-2', '隨機:+1-5', '隨機:-1-1000000000', '隨機:0.1234567-1', '抽:|', '抽:{觀眾']
  expect(wrong.map(ok)).toEqual(wrong.map(() => false))
  expect(randomRange('-1-2.50')).toEqual({ min: -1, max: 2.5, places: 2 })
  // Whole numbers go as far as the Host's 64 bits, signed or decimal ones only 9 digits.
  expect(randomRange('0-18446744073709551615')).toMatchObject({ places: 0 })
  expect(randomRange('0-18446744073709551616')).toBeNull()
  expect(randomRange('18446744073709551615-18446744073709551614')).toBeNull()
  expect(randomRange('-1000000000-0')).toBeNull()
  // The Host reads from a `{` to the first `}`, so a variable inside another one is never filled in.
  expect(variables('{抽:{觀眾}|x}', ok)).toEqual([{ start: 0, end: 7, ok: false }])
})

it('calls a counter there is not wrong, once it knows which there are', () => {
  const names = ['死亡']
  expect(['計數:死亡', '計數:測試', '計數:死亡 '].map(knows(COMMAND_VARS, true, names))).toEqual([true, false, false])
  expect(knows(COMMAND_VARS)('計數:測試')).toBe(true)
})

it('keeps the painted text the same as the field while it is typed in', async () => {
  const { w, field } = setup('', 'input')
  field.value = '謝謝 {觀眾}'
  field.dispatchEvent(new Event('input', { bubbles: true }))
  await nextTick()
  expect(w.get('.paint').element.textContent).toBe(field.value)
})

it('selects all of a variable on a click in it, and places the caret on a second one', () => {
  const { selection, click } = setup()
  click(4)
  expect(selection()).toEqual(VIEWER)
  click(4)
  expect(selection()).toEqual([4, 4])
  // Beside it, or in ordinary text: just the caret.
  for (const at of [VIEWER[0], VIEWER[1], 1]) {
    click(at)
    expect(selection()).toEqual([at, at])
  }
})

it('takes the whole variable on Backspace after it and Delete before it', () => {
  const { key, selection } = setup()
  // Selected and not prevented: the browser's own delete removes it, so undo works.
  expect(key('Backspace', VIEWER[1]).defaultPrevented).toBe(false)
  expect(selection()).toEqual(VIEWER)
  key('Delete', VIEWER[0])
  expect(selection()).toEqual(VIEWER)
})

it('leaves one letter to delete everywhere else', () => {
  const { key, selection } = setup(`${TEXT}{觀重}`)
  const end = TEXT.length + 4
  for (const [name, at, extra] of [
    ['Backspace', 4, {}],
    ['Delete', VIEWER[1], {}],
    ['Backspace', VIEWER[0], {}],
    // A wrong one is ordinary text, to be mended.
    ['Backspace', end, {}],
    ['Backspace', VIEWER[1], { isComposing: true }],
    ['Backspace', VIEWER[1], { ctrlKey: true }],
  ] as const) {
    key(name, at, extra)
    expect(selection()).toEqual([at, at])
  }
})
