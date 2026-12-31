// @vitest-environment jsdom
import { enableAutoUnmount, flushPromises, mount } from '@vue/test-utils'
import OpenVue from 'openvue/config'
import Select from 'openvue/select'
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest'
import { i18n } from '../i18n'
import SortTh from './SortTh.vue'
import TablePager from './TablePager.vue'
import { limitQuery, nextSort, sortQuery } from './tableSort'

const t = i18n.global.t
const global = { plugins: [i18n, OpenVue] }
const columns = [
  { value: 'time', label: '時間', first: 'desc' as const },
  { value: 'viewer', label: '觀眾', first: 'asc' as const },
]
const sort = { by: 'time', order: 'desc' as const }
const pager = (props: { page?: number; size?: number; total: number }) =>
  mount(TablePager, { attachTo: document.body, global, props: { page: 0, size: 50, sort, columns, ...props } })

beforeAll(() => {
  // OpenVue's Select reads it.
  vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }))
})
enableAutoUnmount(afterEach)

describe('tableSort', () => {
  it('starts a new column in its own direction and turns the sorted one around', () => {
    expect(nextSort(sort, 'viewer', 'asc')).toEqual({ by: 'viewer', order: 'asc' })
    expect(nextSort(sort, 'time', 'desc')).toEqual({ by: 'time', order: 'asc' })
    expect(nextSort({ by: 'time', order: 'asc' }, 'time', 'desc')).toEqual(sort)
  })

  it('sends nothing for the endpoint’s own order and page size', () => {
    expect(sortQuery(sort, sort)).toEqual({})
    expect(sortQuery({ by: 'time', order: 'asc' }, sort)).toEqual({ sort: 'time', order: 'asc' })
    expect(sortQuery({ by: 'viewer', order: 'desc' }, sort)).toEqual({ sort: 'viewer', order: 'desc' })
    expect(limitQuery(50)).toBeUndefined()
    expect(limitQuery(25)).toBe(25)
  })
})

describe('TablePager page list', () => {
  it.each([[2500, false], [2550, true]])('filters the pages only past fifty: %i rows', (total, filter) => {
    const select = pager({ total }).findAllComponents(Select).at(-1)!
    expect(select.props('filter')).toBe(filter)
  })

  it('finds a page by its own number, not by the number of pages', async () => {
    const select = pager({ total: 3000 }).findAllComponents(Select).at(-1)!
    await select.get('[role="combobox"]').trigger('click')
    await flushPromises()
    const search = select.get('input[role="searchbox"]')
    expect(search.attributes('placeholder')).toBe(t('pager.jump'))
    await search.setValue('60')
    await flushPromises()
    expect(select.findAll('[role="option"]').map((o) => o.text())).toEqual([t('redemption.page', { page: 60, pages: 60 })])
  })

  it('goes on naming the page in use after the list was filtered and closed', async () => {
    const select = pager({ total: 3000, page: 0 }).findAllComponents(Select).at(-1)!
    const box = select.get('[role="combobox"]')
    await box.trigger('click')
    await flushPromises()
    const search = select.get('input[role="searchbox"]')
    await search.setValue('60')
    vi.useFakeTimers()
    await search.trigger('keydown', { code: 'Escape' })
    await vi.runAllTimersAsync()
    vi.useRealTimers()
    expect(box.text()).toBe(t('redemption.page', { page: 1, pages: 60 }))
  })
})

describe('SortTh', () => {
  const th = (column: string, order: 'asc' | 'desc' = 'desc') =>
    mount(SortTh, { props: { column, sort: { by: 'time', order }, first: 'asc' as const }, slots: { default: '欄' } })

  it('says how the sorted column is sorted, by aria-sort and its icon', () => {
    expect(th('time').attributes('aria-sort')).toBe('descending')
    expect(th('time').find('.pi-sort-amount-down').exists()).toBe(true)
    expect(th('time', 'asc').attributes('aria-sort')).toBe('ascending')
    expect(th('time', 'asc').find('.pi-sort-amount-up').exists()).toBe(true)
    expect(th('viewer').attributes('aria-sort')).toBeUndefined()
    expect(th('viewer').text()).toBe('欄')
  })

  it('asks for the next sort when pressed', async () => {
    const w = th('viewer')
    await w.get('button').trigger('click')
    expect(w.emitted('sort')).toEqual([[{ by: 'viewer', order: 'asc' }]])
  })
})

describe('TablePager', () => {
  const select = (w: ReturnType<typeof pager>, label: string) =>
    w.findAllComponents({ name: 'Select' }).find((s) => s.attributes('aria-label') === label || s.html().includes(label))!

  it('draws nothing without rows, and no paging controls while one page is all there can be', () => {
    expect(pager({ total: 0 }).find('nav').exists()).toBe(false)
    const few = pager({ total: 25 })
    expect(few.find('[data-page]').exists()).toBe(false)
    expect(few.find('[data-sort-by]').exists()).toBe(true)
  })

  it('stays when a large page size leaves one page, so a smaller one can be chosen again', () => {
    const w = pager({ total: 60, size: 100 })
    expect(w.find('[data-page-size]').exists()).toBe(true)
    expect(w.text()).toContain(t('redemption.page', { page: 1, pages: 1 }))
  })

  it('turns to the previous and the next page, and stops at either end', async () => {
    const w = pager({ total: 120 })
    expect(w.text()).toContain(t('redemption.page', { page: 1, pages: 3 }))
    expect(w.get('[data-page="-1"]').attributes('disabled')).toBeDefined()
    await w.get('[data-page="1"]').trigger('click')
    expect(w.emitted('page')).toEqual([[1]])
    await w.setProps({ page: 2 })
    expect(w.get('[data-page="1"]').attributes('disabled')).toBeDefined()
    await w.get('[data-page="-1"]').trigger('click')
    expect(w.emitted('page')).toEqual([[1], [1]])
  })

  it('jumps to a page, and asks for another page size', () => {
    const w = pager({ total: 312 })
    const jump = select(w, t('pager.jump'))
    expect(jump.props('options')).toHaveLength(7)
    jump.vm.$emit('update:modelValue', 6)
    expect(w.emitted('page')).toEqual([[6]])
    const size = select(w, t('pager.size'))
    expect((size.props('options') as { value: number }[]).map((o) => o.value)).toEqual([25, 50, 100])
    size.vm.$emit('update:modelValue', 100)
    expect(w.emitted('size')).toEqual([[100]])
  })

  it('sorts from the narrow layout’s list and direction button', async () => {
    const w = pager({ total: 120 })
    select(w, t('pager.sortBy')).vm.$emit('update:modelValue', 'viewer')
    await w.get('[data-sort-order]').trigger('click')
    expect(w.emitted('sort')).toEqual([[{ by: 'viewer', order: 'asc' }], [{ by: 'time', order: 'asc' }]])
  })
})
