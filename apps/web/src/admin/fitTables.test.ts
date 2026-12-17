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

describe('after a DOM change', () => {
  function setup() {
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
    const frames: FrameRequestCallback[] = []
    vi.stubGlobal('requestAnimationFrame', (run: FrameRequestCallback) => frames.push(run))
    vi.stubGlobal('cancelAnimationFrame', () => {})
    let width = 500
    vi.spyOn(HTMLElement.prototype, 'offsetWidth', 'get').mockImplementation(() => width)
    vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(600)
    const page = mount(
      defineComponent(() => {
        const root = ref<HTMLElement>()
        useFittingTables(root)
        return () =>
          h('main', { ref: root }, [
            h('div', { class: 'tbl-wrap' }, [h('table', { class: 'table' }, [h('tbody', [h('tr', [h('td', '所有人')])])])]),
          ])
      }),
    )
    return {
      page,
      frames,
      resize: () => resized(),
      setWidth: (value: number) => (width = value),
      /** Lets the observer hear of the changes, then draws the frame it asked for. */
      async settle() {
        await new Promise((done) => setTimeout(done))
        frames.splice(0).forEach((run) => run(0))
      },
    }
  }
  afterEach(() => vi.restoreAllMocks())

  it('leaves a table alone when nothing changed inside it and its widths are the same', async () => {
    const { page, settle } = setup()
    const cell = page.get('td').element
    expect(cell.hasAttribute('data-short')).toBe(true)
    const removed = vi.spyOn(cell, 'removeAttribute')
    page.element.querySelector('.tbl-wrap')!.append(document.createElement('span'))
    await settle()
    expect(removed).not.toHaveBeenCalled()
    page.unmount()
  })

  it('measures once a frame, and marks rows that arrived', async () => {
    const { page, frames, settle } = setup()
    const body = page.get('tbody').element
    body.append(body.firstElementChild!.cloneNode(true))
    await new Promise((done) => setTimeout(done))
    body.append(body.firstElementChild!.cloneNode(true))
    await new Promise((done) => setTimeout(done))
    expect(frames).toHaveLength(1)
    body.querySelectorAll('[data-short]').forEach((cell) => cell.removeAttribute('data-short'))
    await settle()
    expect(body.querySelectorAll('td[data-short]')).toHaveLength(3)
    page.unmount()
  })

  it('measures again on a resize that moved the widths, and not on one that did not', () => {
    const { page, setWidth, resize } = setup()
    const removed = vi.spyOn(page.get('td').element, 'removeAttribute')
    resize()
    expect(removed).not.toHaveBeenCalled()
    setWidth(900)
    resize()
    expect(page.get('.tbl-wrap').attributes('data-fits')).toBeUndefined()
    page.unmount()
  })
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
