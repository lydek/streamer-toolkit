import { expect, it, vi } from 'vitest'
import { ref } from 'vue'
import { useRowSelection } from './rowSelection'

const of = (...ids: string[]) => ref(ids.map((id) => ({ id })))

it('counts and selects only the rows drawn', () => {
  const rows = of('a', 'b', 'c')
  const s = useRowSelection(() => rows.value)
  s.setAll(true)
  expect(s.all.value).toBe(true)
  rows.value = [{ id: 'b' }]
  expect(s.picked.value).toEqual(['b'])
  s.toggle('b', false)
  expect(s.picked.value).toEqual([])
  expect(s.all.value).toBe(false)
})

it('has nothing selected in an empty list', () => {
  const s = useRowSelection(() => [])
  expect(s.all.value).toBe(false)
})

it('deletes the picked rows one by one, keeps a refused one ticked and reports it', async () => {
  const rows = of('a', 'b', 'c', 'd')
  const s = useRowSelection(() => rows.value)
  for (const id of ['a', 'b', 'c']) s.toggle(id, true)
  const asked: string[] = []
  const onFailure = vi.fn()
  await s.removeEach(async (id) => {
    asked.push(id)
    if (id === 'b') throw new Error('in use')
  }, onFailure)
  expect(asked).toEqual(['a', 'b', 'c'])
  expect(onFailure).toHaveBeenCalledWith(1, expect.objectContaining({ message: 'in use' }))
  expect(s.picked.value).toEqual(['b'])
  expect(s.busy.value).toBe(false)
})

it('does not report when every row went', async () => {
  const rows = of('a')
  const s = useRowSelection(() => rows.value)
  s.setAll(true)
  const onFailure = vi.fn()
  await s.removeEach(async () => {}, onFailure)
  expect(onFailure).not.toHaveBeenCalled()
})

it('counts the ticks on rows not drawn, and select-all leaves them alone', () => {
  const items = of('a', 'b', 'c', 'd').value
  const rows = ref(items.slice(0, 2))
  const s = useRowSelection(
    () => rows.value,
    () => items,
  )
  s.setAll(true)
  expect(s.away.value).toBe(0)
  rows.value = items.slice(2)
  expect(s.picked.value).toEqual([])
  expect(s.away.value).toBe(2)
  s.setAll(true)
  expect(s.picked.value).toEqual(['c', 'd'])
  expect(s.away.value).toBe(2)
  s.setAll(false)
  expect(s.away.value).toBe(2)
  s.clear()
  expect(s.away.value).toBe(0)
})

it('does not count a ticked row that is gone from the list', () => {
  const items = of('a', 'b')
  const s = useRowSelection(
    () => [],
    () => items.value,
  )
  s.toggle('a', true)
  expect(s.away.value).toBe(1)
  items.value = [{ id: 'b' }]
  expect(s.away.value).toBe(0)
})

it('says how far a delete is, and stops after the request on its way', async () => {
  const rows = of('a', 'b', 'c', 'd')
  const s = useRowSelection(() => rows.value)
  s.setAll(true)
  const asked: string[] = []
  const seen: unknown[] = []
  await s.removeEach(
    async (id) => {
      asked.push(id)
      seen.push(s.progress.value)
      if (id === 'b') s.stop()
    },
    () => {},
  )
  expect(asked).toEqual(['a', 'b'])
  expect(seen).toEqual([
    { done: 0, total: 4 },
    { done: 1, total: 4 },
  ])
  expect(s.progress.value).toBeUndefined()
  expect(s.busy.value).toBe(false)
  expect(s.picked.value).toEqual(['c', 'd'])
})
