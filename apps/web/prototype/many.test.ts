import { afterEach, describe, expect, it, vi } from 'vitest'
import { MAX_AMOUNT, amountOf, login, person, withAmount, word } from './many'

async function load(search: string) {
  vi.resetModules()
  vi.stubGlobal('location', { search })
  return await import('./many')
}

afterEach(() => vi.unstubAllGlobals())

describe('the amount in the URL', () => {
  it.each([
    ['', null],
    ['?t=chat:default', null],
    ['?many=0', null],
    ['?data=few', null],
    ['?many', 30],
    ['?data=many', 30],
    ['?many=abc', 30],
    ['?many=10', 10],
    ['?many=300', 300],
    ['?many=12.9', 12],
    ['?many=-5', 1],
    ['?many=99999', 2000],
  ])('%s asks for %s', (search, expected) => {
    expect(amountOf(search)).toBe(expected)
  })

  it('is written into a URL clamped, keeping the path and the other queries', () => {
    const href = 'http://localhost/admin/viewers?tab=roles&data=many'
    expect(withAmount(href, 300)).toBe('http://localhost/admin/viewers?tab=roles&many=300')
    expect(withAmount(href, 5000)).toBe('http://localhost/admin/viewers?tab=roles&many=2000')
    expect(withAmount(href, NaN)).toBe('http://localhost/admin/viewers?tab=roles&many=30')
    expect(withAmount(href, null)).toBe('http://localhost/admin/viewers?tab=roles')
  })
})

describe('grow', () => {
  it('leaves every list as it is without the query', async () => {
    const { grow } = await load('')
    const list = [1, 2]
    expect(grow(list, Infinity, (i) => i)).toBe(list)
  })

  it('fills a list up to the amount, keeping what was there first', async () => {
    const { grow } = await load('?many=5')
    expect(grow([9, 8], Infinity, (i) => i)).toEqual([9, 8, 2, 3, 4])
    expect(grow([9, 8, 7, 6, 5, 4], Infinity, (i) => i)).toHaveLength(6)
  })

  it('stops at the list\'s own limit', async () => {
    const { grow } = await load('?many=1000')
    expect(grow([9], 3, (i) => i)).toEqual([9, 1, 2])
  })
})

describe('the generated names', () => {
  it.each([
    ['person', person],
    ['login', login],
    ['word', word],
  ])('%s gives a different one for each index', (_, make) => {
    const all = Array.from({ length: 400 }, (_, i) => make(i))
    expect(new Set(all).size).toBe(all.length)
  })

  it('keeps logins within what Twitch allows', () => {
    for (let i = 0; i < MAX_AMOUNT; i++) expect(login(i)).toMatch(/^[a-z0-9_]{4,25}$/)
  })
})
