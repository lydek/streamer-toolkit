// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest'
import { navOpened } from './page'
import { router } from './router'

vi.mock('./features', async (original) => ({ ...(await original<typeof import('./features')>()), modulesLoaded: () => Promise.resolve() }))
const close = vi.hoisted(() => vi.fn(() => Promise.resolve(true)))
vi.mock('./drawer', async (original) => {
  const mod = await original<typeof import('./drawer')>()
  return { ...mod, useDrawer: () => ({ ...mod.useDrawer(), close }) }
})
afterEach(() => (navOpened.path = ''))

it('forgets how a page was to be opened when it never opens: it is the current one, or a drawer stays', async () => {
  const go = (path: string) => {
    navOpened.path = path
    return router.push(path)
  }
  await go('/viewers')
  // Taken by the page itself once it is there (FullPage.vue).
  expect(navOpened.path).toBe('/viewers')
  await go('/viewers')
  expect(navOpened.path).toBe('')

  close.mockResolvedValueOnce(false)
  await go('/commands')
  expect(router.currentRoute.value.path).toBe('/viewers')
  expect(navOpened.path).toBe('')

  // One overtaken by another leaves that one's.
  const first = go('/commands')
  await Promise.all([first, go('/timers')])
  expect(navOpened.path).toBe('/timers')
})
