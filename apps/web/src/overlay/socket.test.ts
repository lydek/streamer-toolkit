import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { connectOverlaySocket } from './socket'

class FakeSocket {
  static all: FakeSocket[] = []
  onopen?: () => void
  onmessage?: (e: { data: string }) => void
  onclose?: () => void
  closed = false
  constructor(readonly url: string) {
    FakeSocket.all.push(this)
  }
  close() {
    this.closed = true
    this.onclose?.()
  }
}

beforeEach(() => {
  FakeSocket.all = []
  vi.useFakeTimers()
  vi.stubGlobal('WebSocket', FakeSocket)
  vi.stubGlobal('location', { host: 'localhost:1234' })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('connectOverlaySocket', () => {
  it('connects to its kind and hands over every parsed message', () => {
    const got: unknown[] = []
    connectOverlaySocket('polls', (m) => got.push(m))
    expect(FakeSocket.all[0]?.url).toBe('ws://localhost:1234/ws/overlay?kind=polls')
    FakeSocket.all[0]?.onmessage?.({ data: '{"type":"a","seq":1}' })
    expect(got).toEqual([{ type: 'a', seq: 1 }])
  })

  it('opens again 2 s after the connection closes', () => {
    connectOverlaySocket('polls', () => {})
    FakeSocket.all[0]?.onclose?.()
    vi.advanceTimersByTime(1999)
    expect(FakeSocket.all).toHaveLength(1)
    vi.advanceTimersByTime(1)
    expect(FakeSocket.all).toHaveLength(2)
  })

  it('stop() closes the socket and nothing opens again, also while a retry waits', () => {
    const stop = connectOverlaySocket('polls', () => {})
    FakeSocket.all[0]?.onclose?.()
    stop()
    vi.advanceTimersByTime(10_000)
    expect(FakeSocket.all).toHaveLength(1)

    const stop2 = connectOverlaySocket('polls', () => {})
    stop2()
    expect(FakeSocket.all[1]?.closed).toBe(true)
    vi.advanceTimersByTime(10_000)
    expect(FakeSocket.all).toHaveLength(2)
  })

  it('calls the hooks in order: onConnect for every attempt, then onOpen, then onClose', () => {
    const log: string[] = []
    connectOverlaySocket('chat', () => {}, {
      onConnect: () => log.push('connect'),
      onOpen: () => log.push('open'),
      onClose: () => log.push('close'),
    })
    FakeSocket.all[0]?.onopen?.()
    FakeSocket.all[0]?.onclose?.()
    vi.advanceTimersByTime(2000)
    expect(log).toEqual(['connect', 'open', 'close', 'connect'])
  })
})
