import { expect, it } from 'vitest'
import { fakeSound } from './fakeSound'

const loudest = (path: string) => Math.max(...new Int16Array(fakeSound(path).buffer, 44).map(Math.abs))

it('gives each library sound an audible sound of its own, and a music track silence', () => {
  const ids = ['ding', 'cheer', 'water', 'clap']
  for (const id of ids) {
    expect(loudest(`/sounds/${id}`)).toBeGreaterThan(3_000)
    expect(fakeSound(`/sounds/${id}`)).toEqual(fakeSound(`/sounds/${id}`))
  }
  expect(new Set(ids.map((id) => fakeSound(`/sounds/${id}`).join())).size).toBe(ids.length)
  expect(loudest('/music/x')).toBe(0)
})
