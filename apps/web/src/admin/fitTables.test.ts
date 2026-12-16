// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, test, vi } from 'vitest'
import { defineComponent, h, ref } from 'vue'
import { useFittingTables } from './fitTables'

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
