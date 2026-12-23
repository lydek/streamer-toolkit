import { expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { useSideScroll } from './sideScroll'

const row = () => ({ scrollLeft: 100, setPointerCapture: () => {} }) as unknown as HTMLElement
const pointer = (clientX: number, buttons: number) => ({ pointerType: 'mouse', button: 0, buttons, pointerId: 1, clientX }) as PointerEvent

it('drops a press let go outside the row', () => {
  const el = row()
  const { on } = useSideScroll(ref(el))
  on.pointerdown(pointer(50, 1))
  on.pointermove(pointer(10, 0))
  expect(el.scrollLeft).toBe(100)
})

it('swallows the click that ends a drag, never a keyboard one', () => {
  const { on, click } = useSideScroll(ref(row()))
  const press = (detail: number) => {
    on.pointerdown(pointer(50, 1))
    on.pointermove(pointer(10, 1))
    on.pointerup(pointer(10, 0))
    const e = { detail, preventDefault: vi.fn(), stopPropagation: vi.fn() }
    click(e as unknown as MouseEvent)
    return e.preventDefault.mock.calls.length
  }
  expect(press(1)).toBe(1)
  expect(press(0)).toBe(0)
})

it('lets a tap open a tab after a drag the browser took away, or after a drag no click followed', () => {
  const { on, click } = useSideScroll(ref(row()))
  const tap = () => {
    const e = { detail: 1, preventDefault: vi.fn(), stopPropagation: vi.fn() }
    click(e as unknown as MouseEvent)
    return e.preventDefault.mock.calls.length
  }
  on.pointerdown(pointer(50, 1))
  on.pointermove(pointer(10, 1))
  on.pointercancel(pointer(10, 0))
  expect(tap()).toBe(0)
  on.pointerdown(pointer(50, 1))
  on.pointermove(pointer(10, 1))
  on.pointerup(pointer(10, 0))
  on.pointerdown({ ...pointer(50, 1), pointerType: 'touch', pointerId: 2 })
  expect(tap()).toBe(0)
})
