import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { LoggedChat } from './chatLog'

const { get, put } = vi.hoisted(() => ({ get: vi.fn(), put: vi.fn() }))
vi.mock('./api', () => ({ api: (p: Promise<unknown>) => p, client: { GET: get, PUT: put } }))

beforeEach(() => {
  vi.resetModules()
  vi.resetAllMocks()
  vi.useFakeTimers()
})
afterEach(() => vi.useRealTimers())

describe('chat display requests', () => {
  it('drains a static page and retries its missing avatar without another message', async () => {
    const { wantAvatars, avatars } = await import('./chatDisplay')
    get.mockImplementation(async (_, { params }) => {
      const ids: string[] = params.query.ids.split(',')
      return Object.fromEntries(ids.filter(id => id !== '1' || get.mock.calls.length > 2).map(id => [id, id]))
    })
    wantAvatars(Array.from({ length: 201 }, (_, i) => ({ payload: { userId: String(i + 1) } }) as LoggedChat))
    await vi.runAllTimersAsync()
    expect(avatars.value.size).toBe(201)
    expect(get).toHaveBeenCalledTimes(3)
  })

  it('retries a missing avatar after about 2, 8 and 30 seconds, then gives up', async () => {
    const { wantAvatars } = await import('./chatDisplay')
    get.mockResolvedValue({})
    wantAvatars([{ payload: { userId: '7' } } as LoggedChat])
    await vi.advanceTimersByTimeAsync(300)
    expect(get).toHaveBeenCalledTimes(1)
    // Each retry is the wait after the previous reply, plus the 300 ms batching delay.
    await vi.advanceTimersByTimeAsync(2_000 + 300 - 1)
    expect(get).toHaveBeenCalledTimes(1)
    await vi.advanceTimersByTimeAsync(1)
    expect(get).toHaveBeenCalledTimes(2)
    await vi.advanceTimersByTimeAsync(8_000 + 300)
    expect(get).toHaveBeenCalledTimes(3)
    await vi.advanceTimersByTimeAsync(30_000 + 300)
    expect(get).toHaveBeenCalledTimes(4)
    await vi.advanceTimersByTimeAsync(120_000)
    expect(get).toHaveBeenCalledTimes(4)
  })

  it('stops asking once the avatar is found', async () => {
    const { wantAvatars, avatars } = await import('./chatDisplay')
    get.mockResolvedValueOnce({}).mockResolvedValue({ 7: 'u7' })
    wantAvatars([{ payload: { userId: '7' } } as LoggedChat])
    await vi.advanceTimersByTimeAsync(300 + 2_000 + 300)
    expect(avatars.value.get('7')).toBe('u7')
    await vi.advanceTimersByTimeAsync(120_000)
    expect(get).toHaveBeenCalledTimes(2)
  })

  it('keeps at most AVATAR_LIMIT avatars, the oldest dropped and asked again when that viewer chats', async () => {
    const { AVATAR_LIMIT, wantAvatars, avatars } = await import('./chatDisplay')
    get.mockImplementation(async (_, { params }) => Object.fromEntries(params.query.ids.split(',').map((id: string) => [id, `u${id}`])))
    const chat = (id: number) => ({ payload: { userId: String(id) } }) as LoggedChat
    wantAvatars(Array.from({ length: AVATAR_LIMIT + 1 }, (_, i) => chat(i + 1)))
    await vi.runAllTimersAsync()
    expect(avatars.value.size).toBe(AVATAR_LIMIT)
    expect(avatars.value.has('1')).toBe(false)
    expect(avatars.value.get(String(AVATAR_LIMIT + 1))).toBe(`u${AVATAR_LIMIT + 1}`)

    wantAvatars([chat(1)])
    await vi.runAllTimersAsync()
    expect(avatars.value.get('1')).toBe('u1')
    expect(avatars.value.size).toBe(AVATAR_LIMIT)
  })

  it('keeps a late reply from adding back avatars dropped while it was on its way', async () => {
    const { AVATAR_LIMIT, wantAvatars, avatars } = await import('./chatDisplay')
    let late!: () => void
    get.mockImplementation((_, { params }) => {
      const ids: string[] = params.query.ids.split(',')
      const found = Object.fromEntries(ids.map((id) => [id, `u${id}`]))
      // The first batch answers last.
      return ids[0] === '1' ? new Promise((resolve) => (late = () => resolve(found))) : Promise.resolve(found)
    })
    wantAvatars(Array.from({ length: AVATAR_LIMIT + 200 }, (_, i) => ({ payload: { userId: String(i + 1) } }) as LoggedChat))
    await vi.runAllTimersAsync()
    late()
    await vi.runAllTimersAsync()
    expect(avatars.value.size).toBe(AVATAR_LIMIT)
    expect(avatars.value.has('1')).toBe(false)
  })

  it('trims a cache to its limit, oldest first', async () => {
    const { trimOldest } = await import('./chatDisplay')
    const colors = new Map([['a', 1], ['b', 2], ['c', 3]])
    expect(trimOldest(colors, 2)).toEqual(['a'])
    expect([...colors.keys()]).toEqual(['b', 'c'])
    expect(trimOldest(colors, 2)).toEqual([])
  })

  it('ignores a badge response belonging to the previous account', async () => {
    const { loadBadges, badgeImages } = await import('./chatDisplay')
    let finish!: (v: unknown) => void
    get.mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    get.mockResolvedValueOnce([{ setId: 'subscriber', id: '1', title: 'B' }])
    loadBadges('A')
    loadBadges('B')
    await Promise.resolve()
    finish([{ setId: 'subscriber', id: '1', title: 'A' }])
    await Promise.resolve()
    expect(badgeImages.value.get('subscriber/1')?.title).toBe('B')
  })

  it('merges an early edit with the stored settings', async () => {
    const { DEFAULT_DISPLAY, saveChatDisplay } = await import('./chatDisplay')
    let finish!: (value: unknown) => void
    get.mockReturnValueOnce(new Promise(resolve => { finish = resolve }))
    const save = saveChatDisplay({ time: false })
    expect(put).not.toHaveBeenCalled()
    finish({ ...DEFAULT_DISPLAY, textSize: 120 })
    await save
    expect(put.mock.calls[0][1].body).toMatchObject({ time: false, textSize: 120 })
  })

  it.each([[80, 85], [140, 130], [150, 130], [110, 110]])('shows a saved text size of %i as %i and saves it that way', async (stored, shown) => {
    const { DEFAULT_DISPLAY, chatDisplay, loadChatDisplay, saveChatDisplay } = await import('./chatDisplay')
    get.mockResolvedValueOnce({ ...DEFAULT_DISPLAY, textSize: stored })
    await loadChatDisplay()
    expect(chatDisplay.value.textSize).toBe(shown)
    await saveChatDisplay({ time: false })
    expect(put.mock.calls[0][1].body).toMatchObject({ time: false, textSize: shown })
  })

  it('retries failed and empty badge reads while the account stays selected', async () => {
    const { loadBadges, badgeImages } = await import('./chatDisplay')
    get.mockRejectedValueOnce(new Error('offline')).mockResolvedValueOnce([])
      .mockResolvedValueOnce([{ setId: 'vip', id: '1', title: 'VIP' }])
    loadBadges('42')
    await vi.runAllTimersAsync()
    expect(badgeImages.value.get('vip/1')?.title).toBe('VIP')
    expect(get).toHaveBeenCalledTimes(3)
  })

  it('stops retrying the badge list after a few empty reads', async () => {
    const { loadBadges, badgeImages } = await import('./chatDisplay')
    get.mockResolvedValue([])
    loadBadges('42')
    await vi.runAllTimersAsync()
    expect(get).toHaveBeenCalledTimes(5)
    expect(badgeImages.value.size).toBe(0)
  })

  it('saves in order and a failed older write leaves the newer selection intact', async () => {
    const { DEFAULT_DISPLAY, chatDisplay, saveChatDisplay } = await import('./chatDisplay')
    let reject!: () => void
    put.mockReturnValueOnce(new Promise((_, fail) => { reject = fail }))
    put.mockResolvedValueOnce(undefined)
    get.mockResolvedValueOnce(null)
    const { loadChatDisplay } = await import('./chatDisplay')
    await loadChatDisplay()
    const first = saveChatDisplay({ ...DEFAULT_DISPLAY, time: false }).catch(() => {})
    const next = { ...DEFAULT_DISPLAY, time: false, badges: false }
    const second = saveChatDisplay(next)
    await Promise.resolve()
    await Promise.resolve()
    expect(put).toHaveBeenCalledTimes(1)
    reject()
    await Promise.all([first, second])
    expect(chatDisplay.value).toEqual(next)
    expect(put.mock.calls[1][1].body).toEqual(next)
  })
})
