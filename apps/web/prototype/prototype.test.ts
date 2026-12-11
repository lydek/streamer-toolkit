import { describe, expect, it } from 'vitest'
import { createMemoryHistory, createRouter } from 'vue-router'
import { type Page, addPages } from './pages'
import { handle, register } from './world'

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
})
