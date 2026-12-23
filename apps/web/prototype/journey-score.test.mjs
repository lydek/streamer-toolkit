// @vitest-environment node
import { afterEach, expect, it, vi } from 'vitest'
import { mkdtempSync, mkdirSync, readdirSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { CASES, LISTS, changeAnswers } from './journey-cases.mjs'
import { checkOut, clearShots } from './journey-out.mjs'
import { judge, keysFor, secondsFor } from './journey-score.mjs'

const step = (n, more = {}) => ({ n, label: `s${n}`, from: '/', to: '/', width: 40, height: 40, responded: true, offScreen: false, iconOnly: false, ...more })

it('passes a short path with feedback', () => {
  expect(judge({ when: 'live', steps: [step(1), step(2)] })).toMatchObject({ verdict: '順手', pages: 0, major: [], minor: [] })
})

it('allows more steps off stream than on stream', () => {
  const steps = [1, 2, 3, 4].map((n) => step(n))
  expect(judge({ when: 'live', steps }).verdict).toBe('難用')
  expect(judge({ when: 'setup', steps }).verdict).toBe('順手')
})

it('flags a step without feedback and a way back', () => {
  const { major, pages } = judge({ when: 'setup', steps: [step(1, { to: '/a' }), step(2, { from: '/a', responded: false })] })
  expect(pages).toBe(2)
  expect(major).toEqual(['走回頭路：/ → /a → /', '操作後 1 秒內畫面沒有變化：第 2 步「s2」'])
})

it('rates small, hidden and icon-only targets as minor', () => {
  const { verdict, minor } = judge({ when: 'live', steps: [step(1, { width: 20, offScreen: true, iconOnly: true })] })
  expect(verdict).toBe('可改善')
  expect(minor).toHaveLength(3)
})

it('tells a target under a notification from one off screen', () => {
  expect(judge({ when: 'live', steps: [step(1, { underToast: true })] }).minor).toEqual(['被通知蓋住：第 1 步「s1」'])
})

it('never calls an unfinished path usable', () => {
  // The step it stopped at has no answer and no next page.
  expect(judge({ when: 'live', steps: [step(1), step(2, { to: undefined, responded: undefined })], error: 'timeout' })).toMatchObject({ verdict: '走不完', pages: 0, major: [] })
})

it('counts typing and scrolling', () => {
  expect(keysFor('ab晴')).toBe(5)
  expect(secondsFor(step(1, { text: 'ab' }))).toBeGreaterThan(secondsFor(step(1)))
  expect(secondsFor(step(1, { offScreen: true }))).toBeGreaterThan(secondsFor(step(1)))
})

it('holds icons to a lower contrast than text', () => {
  expect(judge({ when: 'live', steps: [step(1, { contrast: 4 })] }).minor).toHaveLength(1)
  expect(judge({ when: 'live', steps: [step(1, { contrast: 4, iconOnly: true })] }).minor).toEqual(['只有圖示，沒有文字：第 1 步「s1」'])
})

it('names every case once', () => {
  expect(new Set(CASES.map((c) => c.name)).size).toBe(CASES.length)
})

afterEach(() => vi.unstubAllGlobals())

/** A page whose fake Host answers `rows()`, changed as a case asks for. */
function host(data, rows, settings = {}) {
  vi.stubGlobal('window', {})
  vi.stubGlobal('location', { href: 'http://localhost/' })
  changeAnswers({ data, settings, lists: { '/list': { '': 5 } } })
  window.fetch = async () => Response.json(rows())
  return async (path, init) => (await window.fetch(path, init)).json()
}

it('fills a list up with rows of their own id', async () => {
  const rows = await host('大量', () => [{ id: 'a', name: 'A' }])('/list')
  expect(rows).toHaveLength(5)
  expect(rows[0]).toEqual({ id: 'a', name: 'A' })
  expect(new Set(rows.map((r) => r.id)).size).toBe(5)
})

it('empties a list but keeps what is added later', async () => {
  const rows = [{ id: 'a' }]
  const get = host('空', () => rows)
  expect(await get('/list')).toEqual([])
  rows.push({ id: 'b' })
  expect(await get('/list')).toEqual([{ id: 'b' }])
})

it('answers a setting itself and leaves everything else alone', async () => {
  const get = host('一般', () => ['as is'], { '/text-size': 150 })
  expect(await get('/text-size')).toBe(150)
  expect(await get('/text-size', { method: 'PUT' })).toEqual(['as is'])
  expect(await get('/list')).toEqual(['as is'])
})

it('counts the songs that are there', async () => {
  const rows = { songs: [{ id: 'a', youtube_url: 'x' }, { id: 'b' }], more: [{ id: 'c', youtube_url: 'y' }], total: 128, linked: 96, found: [{ id: 'b' }] }
  const answer = async (data) => {
    vi.stubGlobal('window', {})
    vi.stubGlobal('location', { href: 'http://localhost/' })
    changeAnswers({ data, settings: {}, lists: LISTS })
    window.fetch = async () => Response.json(rows)
    return () => window.fetch('/api/admin/song-list').then((r) => r.json())
  }
  const empty = await answer('空')
  expect(await empty()).toEqual({ songs: [], more: [], total: 0, linked: 0, found: [] })
  rows.songs.push({ id: 'new', youtube_url: 'z' })
  expect(await empty()).toMatchObject({ songs: [{ id: 'new' }], total: 1, linked: 1 })
  const many = await (await answer('大量'))()
  expect(many.songs).toHaveLength(300)
  expect(many.total).toBe(301)
})

it('starts a poll at once with nothing running', async () => {
  vi.stubGlobal('location', { search: '?contest=none', href: 'http://localhost/' })
  vi.resetModules()
  const { default: polls } = await import('./pages/polls/fake.ts')
  expect(polls['/api/admin/polls'].get()).toEqual({ poll: null, prediction: null })
  const started = polls['/api/admin/polls'].post('', { title: '下一首', choices: ['晴天', '小幸運'], seconds: 60 })
  expect(started.poll).toMatchObject({ title: '下一首', status: 'active' })
})

it('removes only pictures of its own, and never writes into a folder of something else', () => {
  const out = mkdtempSync(join(tmpdir(), 'journeys-'))
  try {
    mkdirSync(join(out, 'shots'))
    for (const file of ['next-song-1-2.jpg', 'case-3.jpg', 'holiday.jpg', 'next-song.jpg']) writeFileSync(join(out, 'shots', file), '')
    expect(() => checkOut(out)).toThrow('--out')
    writeFileSync(join(out, 'journeys.json'), '[]')
    checkOut(out)
    clearShots(out, ['next-song'])
    expect(readdirSync(join(out, 'shots')).sort()).toEqual(['holiday.jpg', 'next-song.jpg'])
  } finally {
    rmSync(out, { recursive: true, force: true })
  }
})
