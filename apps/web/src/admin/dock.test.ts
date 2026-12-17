import { flushPromises } from '@vue/test-utils'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const get = vi.hoisted(() => vi.fn())
vi.mock('./api', async (original) => ({
  ...(await original<typeof import('./api')>()),
  client: { GET: get, PUT: vi.fn() },
  api: (p: Promise<unknown>) => p,
}))

// The dock's state is shared for the whole window, so each case loads a fresh copy.
async function dockAfterLoad(saved: unknown) {
  vi.resetModules()
  get.mockResolvedValue(saved)
  const { useDock } = await import('./dock')
  const dock = useDock()
  const before = dock.open
  await flushPromises()
  return { before, dock }
}

beforeEach(() => get.mockReset())

describe('useDock', () => {
  it('opens a dock that was never saved, but only once the saved state has loaded', async () => {
    vi.stubGlobal('innerWidth', 1440)
    const { before, dock } = await dockAfterLoad(null)
    vi.unstubAllGlobals()
    expect(before).toBe(false)
    expect(dock.open).toBe(true)
  })

  it('leaves a dock that was never saved closed in a window under 1440px', async () => {
    vi.stubGlobal('innerWidth', 1280)
    const { dock } = await dockAfterLoad(null)
    vi.unstubAllGlobals()
    expect(dock.open).toBe(false)
  })

  it('keeps a saved "closed" closed, and the saved width', async () => {
    const { dock } = await dockAfterLoad({ open: false, width: 300 })
    expect(dock.open).toBe(false)
    expect(dock.width).toBe(300)
  })

  it('docks on the saved side, and on the right when none was saved', async () => {
    expect((await dockAfterLoad({ open: true, width: 300, side: 'left' })).dock.side).toBe('left')
    expect((await dockAfterLoad({ open: true, width: 300 })).dock.side).toBe('right')
  })

  it('saves the side with the rest of the docked state', async () => {
    await dockAfterLoad({ open: true, width: 300 })
    const { client } = await import('./api')
    const { setSide } = await import('./dock')
    await setSide('left')
    expect(client.PUT).toHaveBeenCalledWith('/api/admin/chat-dock', { body: { open: true, width: 300, side: 'left' } })
  })

  it('puts the old side back and throws when saving the side fails', async () => {
    const { dock } = await dockAfterLoad({ open: true, width: 300 })
    const { client } = await import('./api')
    vi.mocked(client.PUT).mockRejectedValueOnce(new Error('down'))
    const { setSide } = await import('./dock')
    await expect(setSide('left')).rejects.toThrow('down')
    expect(dock.side).toBe('right')
  })
})

describe('limits', () => {
  it('docks from 1100px and keeps the width within what the Host accepts (chat_dock.rs)', async () => {
    const { DOCK_WIDE_QUERY, clampWidth } = await import('./dock')
    expect(DOCK_WIDE_QUERY).toBe('(min-width: 1100px)')
    expect([clampWidth(100), clampWidth(900)]).toEqual([260, 640])
  })
})

describe('shownWidth', () => {
  it('shows the saved width while the pages keep 720px, else narrows it, never below the minimum', async () => {
    const { shownWidth } = await import('./dock')
    expect(shownWidth(560, 1700)).toBe(560)
    expect(shownWidth(560, 1100)).toBe(380)
    expect(shownWidth(560, 900)).toBe(260)
    expect(shownWidth(300, 1100)).toBe(300)
  })
})
