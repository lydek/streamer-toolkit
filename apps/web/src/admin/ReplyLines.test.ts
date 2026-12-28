// @vitest-environment jsdom
import { enableAutoUnmount, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import { afterEach, expect, it } from 'vitest'
import { i18n } from '../i18n'
import { COMMAND_VARS } from './botVars'
import ReplyLines from './ReplyLines.vue'
import { knows } from './varBlocks'

enableAutoUnmount(afterEach)

function setup(lines: string[]) {
  const w = mount(ReplyLines, {
    props: {
      modelValue: lines,
      'onUpdate:modelValue': (next: string[]) => w.setProps({ modelValue: next }),
      known: knows(COMMAND_VARS),
      max: 10,
    },
    global: { plugins: [i18n, OpenVue] },
    attachTo: document.body,
  })
  const sentences = () => w.findAll('textarea').map((f) => f.element.value)
  /** Pastes `text` into sentence `i`; whether the component took it over from the browser. */
  const paste = async (i: number, text: string) => {
    const e = Object.assign(new Event('paste', { bubbles: true, cancelable: true }), { clipboardData: { getData: () => text } })
    w.findAll('textarea')[i]!.element.dispatchEvent(e)
    await w.vm.$nextTick()
    return e.defaultPrevented
  }
  return { w, sentences, paste }
}

it('adds and removes sentences, the last one staying', async () => {
  const { w, sentences } = setup(['甲'])
  expect(w.find('.remove').exists()).toBe(false)
  await w.get('.add').trigger('click')
  expect(sentences()).toEqual(['甲', ''])
  expect(w.findAll('.no').map((n) => n.text())).toEqual(['1', '2'])
  await w.vm.$nextTick()
  expect(document.activeElement).toBe(w.findAll('textarea')[1]!.element)
  await w.findAll('.remove')[0]!.trigger('click')
  expect(sentences()).toEqual([''])
})

it('makes a sentence of each pasted line, and leaves one line to the browser', async () => {
  const { sentences, paste } = setup(['甲', ''])
  expect(await paste(1, '乙\r\n\r\n 丙 \n一二三四五六七八九十多')).toBe(true)
  expect(sentences()).toEqual(['甲', '乙', '丙', '一二三四五六七八九十'])
  // Into a written sentence: after it, which keeps its text.
  expect(await paste(0, '丁\n戊')).toBe(true)
  expect(sentences().slice(0, 3)).toEqual(['甲', '丁', '戊'])
  expect(await paste(0, '己')).toBe(false)
  // Ten characters to the Host, the last one an emoji: whole.
  await paste(0, '一二三四五六七八九😀\n庚')
  expect(sentences()[1]).toBe('一二三四五六七八九😀')
})

it('never pushes a written sentence out when a paste does not fit', async () => {
  const { w, sentences, paste } = setup(Array.from({ length: 99 }, (_, i) => `${i}`))
  await paste(0, '甲\n乙\n丙')
  expect(sentences()).toHaveLength(100)
  expect(sentences().slice(0, 3)).toEqual(['0', '甲', '1'])
  expect(sentences().at(-1)).toBe('98')
  expect(w.get('.left').text()).toBe(i18n.global.t('bot.commands.pasteLeft', { n: 2, max: 100 }))
})

it('says what a full list left out until a sentence is removed', async () => {
  const { w, paste } = setup(Array.from({ length: 100 }, (_, i) => `${i}`))
  await paste(0, '甲\n乙')
  expect(w.get('.left').text()).toBe(i18n.global.t('bot.commands.pasteLeft', { n: 2, max: 100 }))
  await w.findAll('.remove')[5]!.trigger('click')
  expect(w.get('.left').text()).toBe('')
})

it('gives a removed sentence back where it was', async () => {
  const { w, sentences } = setup(['甲', '乙', '丙'])
  expect(w.find('.undo').exists()).toBe(false)
  await w.findAll('.remove')[1]!.trigger('click')
  expect(sentences()).toEqual(['甲', '丙'])
  await w.get('.undo').trigger('click')
  expect(sentences()).toEqual(['甲', '乙', '丙'])
  expect(w.find('.undo').exists()).toBe(false)
})

it('removes one sentence for a double click', async () => {
  const { w, sentences } = setup(['甲', '乙', '丙'])
  await w.findAll('.remove')[0]!.trigger('click', { detail: 1 })
  await w.findAll('.remove')[0]!.trigger('click', { detail: 2 })
  expect(sentences()).toEqual(['乙', '丙'])
})

it('says when a sentence takes no more', async () => {
  const { w } = setup(['一二三四五六七八九'])
  expect(w.get('.full').text()).toBe('')
  await w.get('textarea').setValue('一二三四五六七八九十')
  expect(w.get('.full').text()).toBe(i18n.global.t('varInput.full', { max: 10 }))
})
