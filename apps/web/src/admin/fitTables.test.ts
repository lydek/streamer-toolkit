// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, test, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { shortColumns, useFittingTables } from './fitTables'

afterEach(() => vi.unstubAllGlobals())

test('marks a card while its table fits, and unmarks it when the table outgrows it', () => {
  let resized = () => {}
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(run: () => void) {
        resized = run
      }
      observe() {}
      disconnect() {}
    },
  )
  let tableWidth = 500
  vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(() => tableWidth)
  vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(600)
  const page = mount(
    defineComponent(() => {
      const root = ref<HTMLElement>()
      useFittingTables(root)
      return () => h('main', { ref: root }, [h('div', { class: 'tbl-wrap' }, [h('table', { class: 'table' })])])
    }),
  )
  const card = page.get('.tbl-wrap')
  expect(card.attributes('data-fits')).toBeDefined()
  tableWidth = 900
  resized()
  expect(card.attributes('data-fits')).toBeUndefined()
  page.unmount()
  vi.restoreAllMocks()
})

describe('shortColumns', () => {
  it('names the columns whose longest value is short, and leaves out columns with no text', () => {
    const rows = [
      ['!discord', '歡迎加入 Discord：discord.gg/xxx', '所有人', ''],
      ['!歌單', '歌單在這裡', ' 訂閱者 ', ''],
    ]
    expect([...shortColumns(rows)]).toEqual([0, 2])
  })

  it('is empty for a table with no rows', () => {
    expect(shortColumns([]).size).toBe(0)
  })
})
