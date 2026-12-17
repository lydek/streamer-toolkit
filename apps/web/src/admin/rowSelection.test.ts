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
