import { expect, it, vi } from 'vitest'
import { latestOnly } from './latest'

it('applies only the answer to the latest read, whatever order they come back in', async () => {
  const answers: { resolve: (v: string) => void; reject: (e: unknown) => void }[] = []
  const applied = vi.fn()
  const fail = vi.fn()
  const load = latestOnly(() => new Promise<string>((resolve, reject) => answers.push({ resolve, reject })), applied, fail)

  const [first, second, third] = [load(), load(), load()]
  answers[2].resolve('newest')
  answers[0].resolve('older')
  answers[1].reject(new Error('late'))
  await Promise.all([first, second, third])
  expect(applied.mock.calls).toEqual([['newest']])
  expect(fail).not.toHaveBeenCalled()
})

it('rejects when the latest read fails and nothing handles it', async () => {
  const load = latestOnly(() => Promise.reject(new Error('boom')), vi.fn())
  await expect(load()).rejects.toThrow('boom')
})

it('makes a superseded read wait for the newest, so what follows it finds the answer applied', async () => {
  const answers: ((v: string) => void)[] = []
  let shown = ''
  const load = latestOnly(() => new Promise<string>((resolve) => answers.push(resolve)), (v) => (shown = v))
  let seen: string | undefined
  const first = load().then(() => (seen = shown))
  const second = load()
  answers[0]('older')
  await new Promise((r) => setTimeout(r))
  expect(seen).toBeUndefined()
  answers[1]('newest')
  await Promise.all([first, second])
  expect(seen).toBe('newest')
})

it("leaves the newest read's failure to the newest", async () => {
  const answers: { resolve: (v: string) => void; reject: (e: unknown) => void }[] = []
  const load = latestOnly(() => new Promise<string>((resolve, reject) => answers.push({ resolve, reject })), vi.fn())
  const [first, second] = [load(), load()]
  answers[0].resolve('older')
  answers[1].reject(new Error('boom'))
  await expect(first).resolves.toBeUndefined()
  await expect(second).rejects.toThrow('boom')
})
