// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, shallowRef } from 'vue'
import { HOLD_MS, useSteadyRows } from './steadyRows'

type Row = { id: string; text?: string }
const ids = (s: string): Row[] => [...s].map((id) => ({ id }))

function list(first: Row[], more?: () => boolean) {
  const source = shallowRef(first)
  const view = shallowRef('')
  let steady!: ReturnType<typeof useSteadyRows<Row>>
  const List = defineComponent(() => {
    steady = useSteadyRows(() => source.value, (r) => r.id, { more, view: () => view.value })
    const on = Object.fromEntries(Object.entries(steady.on).map(([k, f]) => [`on${k[0].toUpperCase()}${k.slice(1)}`, f]))
    return () => [h('button', 'pager'), h('input'), h('ul', on, steady.rows.value.map((r) => h('li', { key: r.id }, h('button', r.text ?? r.id))))]
  })
  const wrapper = mount(List, { attachTo: document.body })
  const pointer = (type: string, pointerType = 'mouse') => {
    const e = new Event(type, { bubbles: type !== 'pointerleave' })
    Object.assign(e, { pointerType })
    wrapper.get('ul').element.dispatchEvent(e)
  }
  const shows = async () => {
    await nextTick()
    return wrapper.findAll('li').map((li) => li.text()).join('')
  }
  return { wrapper, source, view, pointer, shows, drop: (id: string) => steady.drop(id) }
}

beforeEach(() => void vi.useFakeTimers())
afterEach(() => {
  vi.useRealTimers()
  document.body.innerHTML = ''
})

it('shows new rows at once while nobody uses the list', async () => {
  const { source, shows } = list(ids('abc'))
  source.value = ids('nab')
  expect(await shows()).toBe('nab')
})

it('keeps the rows in place under the pointer, with their newer data, until it leaves', async () => {
  const { source, pointer, shows } = list(ids('abc'))
  pointer('pointermove')
  source.value = [{ id: 'n' }, { id: 'a', text: 'A' }, { id: 'b' }]
  expect(await shows()).toBe('Abc')
  // One that then falls off the list keeps the newest data it had.
  source.value = ids('mn')
  expect(await shows()).toBe('Abc')
  pointer('pointerleave')
  expect(await shows()).toBe('mn')
})

it('catches up when the pointer rests, so a mouse left on the list hides nothing for long', async () => {
  const { source, pointer, shows } = list(ids('abc'))
  pointer('pointermove')
  source.value = ids('nab')
  await vi.advanceTimersByTimeAsync(HOLD_MS - 1)
  pointer('pointermove')
  await vi.advanceTimersByTimeAsync(HOLD_MS - 1)
  expect(await shows()).toBe('abc')
  await vi.advanceTimersByTimeAsync(1)
  expect(await shows()).toBe('nab')
})

it('adds a row after the last one, which pushes nothing', async () => {
  const { source, pointer, shows } = list(ids('abc'))
  pointer('pointermove')
  source.value = ids('abcd')
  expect(await shows()).toBe('abcd')
})

it('lets go of a row the page handled itself, before or after the list lost it', async () => {
  const { source, pointer, shows, drop } = list(ids('abcd'))
  pointer('pointermove')
  drop('b')
  expect(await shows()).toBe('abcd')
  source.value = ids('nacd')
  expect(await shows()).toBe('acd')
  source.value = ids('nad')
  expect(await shows()).toBe('acd')
  drop('c')
  expect(await shows()).toBe('ad')
})

it('has a row after the last one wait too, while something comes below the list', async () => {
  let below = true
  const { source, pointer, shows } = list(ids('ab'), () => !below)
  pointer('pointermove')
  source.value = ids('abc')
  expect(await shows()).toBe('ab')
  below = false
  source.value = ids('abd')
  expect(await shows()).toBe('abd')
})

it('shows what a search outside the rows finds at once, with the mouse still on them', async () => {
  const { wrapper, source, pointer, shows } = list(ids('abc'))
  pointer('pointermove')
  await wrapper.get('input').setValue('x')
  source.value = ids('xy')
  expect(await shows()).toBe('xy')
})

it('shows the answer to a search or another page at once, though the mouse came back to the rows before it', async () => {
  const { wrapper, source, view, pointer, shows } = list(ids('abcdef'))
  await wrapper.get('input').setValue('c')
  pointer('pointermove')
  // An event reads the old rows again meanwhile: they still keep their place.
  source.value = ids('nabcdef')
  expect(await shows()).toBe('abcdef')
  view.value = 'c'
  source.value = ids('c')
  expect(await shows()).toBe('c')
  pointer('pointermove')
  source.value = ids('nc')
  expect(await shows()).toBe('c')
  view.value = 'page 2'
  source.value = ids('uvwxyz')
  expect(await shows()).toBe('uvwxyz')
})

it('counts from the last time the page handled a row, not the first', async () => {
  const { source, pointer, shows, drop } = list(ids('ab'))
  pointer('pointermove')
  drop('a')
  await vi.advanceTimersByTimeAsync(1500)
  drop('a')
  await vi.advanceTimersByTimeAsync(1500)
  source.value = ids('b')
  expect(await shows()).toBe('b')
})

it('keeps a row the page handled that stayed listed, when newer ones push it off later', async () => {
  const { source, pointer, shows, drop } = list(ids('abc'))
  pointer('pointermove')
  drop('b')
  source.value = ids('abc')
  await vi.advanceTimersByTimeAsync(3000)
  source.value = ids('nma')
  expect(await shows()).toBe('abc')
})

it('shows another page of rows at once after a press outside the rows', async () => {
  const { wrapper, source, pointer, shows } = list(ids('abc'))
  // A finger lifted off the list still counts as using it: its click comes after.
  pointer('pointerdown', 'touch')
  pointer('pointerleave', 'touch')
  source.value = ids('nab')
  expect(await shows()).toBe('abc')
  await wrapper.get('li button').trigger('click')
  expect(await shows()).toBe('abc')
  await wrapper.get('button').trigger('click')
  source.value = ids('xyz')
  expect(await shows()).toBe('xyz')
})

it('holds the rows for the keyboard, until the focus leaves them', async () => {
  const { wrapper, source, shows } = list(ids('abc'))
  wrapper.get<HTMLElement>('li button').element.focus()
  await wrapper.get('li button').trigger('keyup', { key: 'Tab' })
  source.value = ids('nab')
  expect(await shows()).toBe('abc')
  wrapper.get<HTMLElement>('button').element.focus()
  expect(await shows()).toBe('nab')
})

it('keeps the rows in place while one of them is dragged, though a drag sends the pointer away', async () => {
  const { wrapper, source, pointer, shows } = list(ids('abc'))
  const drag = (type: string) => wrapper.get('li').element.dispatchEvent(new Event(type, { bubbles: true }))
  pointer('pointermove')
  drag('dragstart')
  pointer('pointerleave')
  source.value = ids('nabc')
  expect(await shows()).toBe('abc')
  // A long drag is use as well.
  vi.advanceTimersByTime(HOLD_MS - 1)
  drag('dragover')
  vi.advanceTimersByTime(HOLD_MS - 1)
  expect(await shows()).toBe('abc')
  drag('dragend')
  pointer('pointerleave')
  expect(await shows()).toBe('nabc')
})
