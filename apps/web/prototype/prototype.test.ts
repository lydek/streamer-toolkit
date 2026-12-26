import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import { type Page, addPages, overlayMessages } from './pages'
import { zipOf } from './pages/image-sizes/zip'
import { connect, disconnect, handle, publish, register, startFlow } from './world'

const old = () => Promise.resolve({ render: () => null })
const next = () => Promise.resolve({ render: () => null })
const app = () => createRouter({ history: createMemoryHistory(), routes: [{ path: '/modes', component: old }] })
const page = (dir: string, route: string, copies?: Record<string, string>): Page => ({
  dir,
  meta: { route, fate: 'prototype', copies },
  component: next,
})

describe('page folders', () => {
  it('replaces the app route a page names and adds a route the app lacks', () => {
    const router = app()
    addPages(router, [page('a', '/modes'), page('b', '/lab')])
    expect(router.resolve('/modes').matched[0].components?.default).toBe(next)
    expect(router.resolve('/lab').matched[0].components?.default).toBe(next)
  })

  it('refuses two pages on one route, a copy whose app route is gone and a folder without Page.vue', () => {
    expect(() => addPages(app(), [page('a', '/lab'), page('b', '/lab')])).toThrow('both take /lab')
    expect(() => addPages(app(), [page('a', '/gone', { 'Page.vue': 'x' })])).toThrow('no route /gone')
    expect(() => addPages(app(), [{ ...page('a', '/lab'), component: undefined }])).toThrow('no Page.vue')
  })
})

describe('page fakes', () => {
  const ask = (method: string, path: string, body?: unknown) =>
    handle(method, path, new Request(`http://x${path}`, { method, body: body === undefined ? undefined : JSON.stringify(body) }))

  it('answers the operations faked, and leaves a spelled-out path to itself', async () => {
    register({
      a: { default: { '/api/admin/counters/{id}/reset': { post: () => undefined } } },
      b: { default: { '/api/admin/counters/{id}': { delete: (id) => void expect(id).toBe('c1') } } },
    })
    expect((await ask('POST', '/api/admin/counters/c1/reset'))?.status).toBe(204)
    expect((await ask('DELETE', '/api/admin/counters/c1'))?.status).toBe(204)
    // `/api/admin/counters/viewers` is in the contract, so it is not the counter `viewers`.
    expect(await ask('DELETE', '/api/admin/counters/viewers')).toBeUndefined()
    expect(await ask('GET', '/api/admin/counters')).toBeUndefined()
  })

  it('refuses two pages faking one operation', () => {
    const fake = { default: { '/api/admin/counters': { get: () => [] } } }
    expect(() => register({ a: fake, b: fake })).toThrow('a second time')
  })

  it('hands a handler the path parameter decoded', async () => {
    const seen: string[] = []
    register({ a: { default: { '/api/admin/counters/{id}/reset': { post: (id) => void seen.push(id) } } } })
    await ask('POST', `/api/admin/counters/${encodeURIComponent('計數 1/2')}/reset`)
    expect(seen).toEqual(['計數 1/2'])
  })

  it('hands a handler the body of a DELETE too', async () => {
    const seen: unknown[] = []
    register({ a: { default: { '/api/admin/obs/sources/extra': { delete: (_id, body) => (seen.push(body), { kept: 'Wheel' }) } } } })
    const body = { overlay: '/overlay/wheel/', keep: 'Wheel', remove: ['Wheel 2'] }
    expect((await ask('DELETE', '/api/admin/obs/sources/extra', body))?.status).toBe(200)
    expect(seen).toEqual([body])
  })

  it('refuses two pages seeding one list of the first message', () => {
    const seed = { snapshot: () => ({ 'counter.values': [] }) }
    expect(() => register({ a: seed, b: seed })).toThrow('b and a both seed counter.values')
    expect(() => register({ a: seed, b: { snapshot: () => ({ 'songs.queue': [] }) } })).not.toThrow()
  })
})

describe('published events', () => {
  const heard: { id: string; type: string; seq: number; payload: unknown }[] = []
  const socket = { deliver: (message: unknown) => void heard.push(message as (typeof heard)[number]), drop() {} }
  beforeEach(() => {
    heard.length = 0
    register({})
    connect(socket)
    heard.length = 0
  })
  afterEach(() => disconnect(socket))

  it('number themselves, and take an id and a seq a caller must match', () => {
    const first = publish('chat.removed', { a: 1 })
    const second = publish('chat.removed', { a: 2 })
    expect(heard.map((e) => e.id)).toEqual([first, second])
    expect(heard[1].seq).toBe(heard[0].seq + 1)
    expect(publish('chat.message', { a: 3 }, { id: 'mine' })).toBe('mine')
    expect(heard[2]).toMatchObject({ id: 'mine', type: 'chat.message', payload: { a: 3 }, seq: heard[1].seq + 1 })
    // An event the Host gives a seq of its own leaves the counter alone.
    expect(publish('obs.meters', { a: 4 }, { seq: 0 })).toBe('e0')
    expect(heard[3].seq).toBe(0)
    publish('chat.removed', { a: 5 })
    expect(heard[4].seq).toBe(heard[2].seq + 1)
  })

  it('flow in at the rate asked for, each fake at its own pace, until stopped', () => {
    vi.useFakeTimers()
    try {
      const got: string[] = []
      register({ chat: { flow: { every: 1, arrive: (i) => void got.push(`chat ${i}`) } }, songs: { flow: { every: 50, arrive: (i) => void got.push(`song ${i}`) } } })
      startFlow(200)
      vi.advanceTimersByTime(1000)
      expect(got.filter((x) => x.startsWith('chat'))).toEqual(Array.from({ length: 200 }, (_, i) => `chat ${i + 1}`))
      expect(got.filter((x) => x.startsWith('song'))).toEqual(['song 1', 'song 2', 'song 3', 'song 4'])
      startFlow(0)
      vi.advanceTimersByTime(1000)
      expect(got).toHaveLength(204)
      // Not left running at some rate nobody asked for.
      expect(() => startFlow(NaN)).toThrow()
    } finally {
      startFlow(0)
      vi.useRealTimers()
    }
  })
})

it('has fakes run no app code before they are installed, but for modules that import nothing themselves', () => {
  const fakes = import.meta.glob<string>('./pages/*/fake.ts', { query: '?raw', import: 'default', eager: true })
  const app = import.meta.glob<string>('../src/admin/*.ts', { query: '?raw', import: 'default', eager: true })
  // A static import (never past the next one's line), a dynamic one, or an eager glob that does not read plain text.
  const RUNS = [
    /^(?:import|export) (?!type\b)(?:(?:(?!^(?:import|export)\b)[^;'"])*?from )?['"]([^'"]+)['"]/gm,
    /\bimport\(\s*['"]([^'"]+)['"]/g,
    /\bimport\.meta\.glob(?:<[^>]*>)?\(\s*['"]([^'"]+)['"]\s*,\s*\{(?![^}]*query)[^}]*eager: true/g,
  ]
  const runs = (code: string) => RUNS.flatMap((re) => [...code.matchAll(re)].map((m) => m[1]!))
  expect(runs("import './a'\nimport type { B } from './b'\nexport { c } from './c'\nconst d = await import('./d')")).toEqual(['./a', './c', './d'])
  expect(runs("export const N = 3\nimport type { B } from './b'\nimport {\n  c,\n} from './c'\nvoid import('./d')\nconst e = await import(\n  \"./e\"\n)")).toEqual(['./c', './d', './e'])
  expect(runs("import.meta.glob('./f/*.ts', { eager: true })\nimport.meta.glob<string>('./g', { query: '?raw', eager: true })\nimport.meta.glob('./h')")).toEqual(['./f/*.ts'])
  const taken = Object.values(fakes).flatMap(runs).filter((from) => from.includes('/src/'))
  expect(taken.length).toBeGreaterThan(0)
  for (const from of taken) {
    const code = app[`${from.replace('../../../', '../')}.ts`]
    expect([from, code && runs(code)]).toEqual([from, []])
  }
})

describe('page strings', () => {
  it('replace a compiled message whole and keep the rest of its group', () => {
    const text = (...items: string[]) => ({ type: 0, body: { items } })
    const app = { mixer: { inScene: text('in ', 'name', ' now'), other: text('kept') } }
    expect(overlayMessages(app, { mixer: { inScene: text('here') } })).toEqual({ mixer: { inScene: text('here'), other: text('kept') } })
    expect(app.mixer.inScene.body.items).toHaveLength(3)
  })
})

describe('the sizes zip', () => {
  it('is a stored zip of every file, with their checksums', async () => {
    const bytes = new TextEncoder().encode('123456789')
    const zip = new DataView(await zipOf([{ name: 'a.png', bytes }, { name: 'b.png', bytes }]).arrayBuffer())
    expect(zip.getUint32(0, true)).toBe(0x04034b50)
    expect(zip.getUint32(14, true)).toBe(0xcbf43926) // CRC-32 of "123456789"
    expect(zip.getUint32(zip.byteLength - 22, true)).toBe(0x06054b50)
    expect(zip.getUint16(zip.byteLength - 12, true)).toBe(2)
  })
})
