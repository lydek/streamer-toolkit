// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { fadeOut, playTimeline, stopSounds } from './sound'
import { playToEnd } from './sound/queue'

class FakeParam {
  value = 1
  ramps: [number, number][] = []
  cancelScheduledValues = vi.fn()
  setValueAtTime = vi.fn()
  linearRampToValueAtTime = (value: number, at: number) => void this.ramps.push([value, at])
}
class FakeNode {
  gain = new FakeParam()
  connect<T>(to: T) {
    return to
  }
  disconnect = vi.fn()
}
class FakeSource extends FakeNode {
  buffer: unknown
  onended: (() => void) | null = null
  startedAt: number | undefined
  stopped = false
  start(when: number) {
    this.startedAt = when
  }
  stop() {
    this.stopped = true
  }
}
const audio = vi.hoisted(() => ({ blocked: false, pending: false, made: 0, sources: [] as unknown[], gains: [] as unknown[], decoded: 0 }))
class FakeContext {
  state = 'suspended'
  currentTime = 10
  destination = {}
  constructor() {
    audio.made++
  }
  resume() {
    // The one context is shared by every test, so a block has to suspend it again.
    this.state = audio.blocked ? 'suspended' : 'running'
    // A browser that has had no click leaves it pending for good.
    return audio.pending ? new Promise<void>(() => {}) : Promise.resolve()
  }
  createGain() {
    const g = new FakeNode()
    audio.gains.push(g)
    return g
  }
  createBufferSource() {
    const s = new FakeSource()
    audio.sources.push(s)
    return s
  }
  decodeAudioData() {
    audio.decoded++
    return Promise.resolve({})
  }
}

const sources = () => audio.sources as FakeSource[]
const point = (url: string, atMs: number, volume = 100) => ({ url, atMs, volume })
const settle = () => new Promise((r) => setTimeout(r))
const fetched = vi.fn()

beforeEach(() => {
  audio.blocked = false
  audio.pending = false
  audio.sources = []
  audio.gains = []
  audio.decoded = 0
  fetched.mockReset()
  fetched.mockImplementation((url: string) => Promise.resolve({ ok: url !== '/sounds/gone', arrayBuffer: () => Promise.resolve(new ArrayBuffer(1)) }))
  vi.stubGlobal('AudioContext', FakeContext)
  vi.stubGlobal('fetch', fetched)
})
afterEach(() => {
  stopSounds()
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

describe('playing a combo as a timeline', () => {
  it('starts each point on the audio clock at its own time, fetching and decoding a repeated sound once', async () => {
    const t = playTimeline([point('/sounds/a', 0, 20), point('/sounds/a', 75, 20), point('/sounds/a', 150, 50), point('/sounds/b', 250, 100)])
    await settle()
    const starts = sources().map((s) => s.startedAt!)
    // 75 ms apart exactly, however long the loading took, and the whole timeline after the same first start.
    expect(starts[1] - starts[0]).toBeCloseTo(0.075, 9)
    expect(starts[2] - starts[0]).toBeCloseTo(0.15, 9)
    expect(starts[3] - starts[0]).toBeCloseTo(0.25, 9)
    expect(starts[0]).toBeGreaterThan(10)
    expect((audio.gains as FakeNode[]).slice(1).map((g) => g.gain.value)).toEqual([0.2, 0.2, 0.5, 1])
    expect(fetched).toHaveBeenCalledTimes(2)
    expect(audio.decoded).toBe(2)
    t.stop()
  })

  it('uses one AudioContext for every timeline, made when the first plays', async () => {
    const before = audio.made
    const first = playTimeline([point('/sounds/a', 0)])
    const second = playTimeline([point('/sounds/b', 0)])
    await settle()
    expect(audio.made - before).toBeLessThanOrEqual(1)
    first.stop()
    second.stop()
    const third = playTimeline([point('/sounds/c', 0)])
    await settle()
    expect(audio.made - before).toBeLessThanOrEqual(1)
    third.stop()
  })

  it('ends with its last sound and lets go of the nodes it made, only its own', async () => {
    const ended = vi.fn()
    const other = playTimeline([point('/sounds/x', 0)])
    await settle()
    const t = playTimeline([point('/sounds/a', 0), point('/sounds/a', 100)])
    t.addEventListener('ended', ended)
    await settle()
    const mine = sources().slice(1)
    expect(mine).toHaveLength(2)
    mine[0].onended!()
    expect(ended).not.toHaveBeenCalled()
    expect(mine[0].disconnect).toHaveBeenCalled()
    mine[1].onended!()
    expect(ended).toHaveBeenCalledTimes(1)
    expect(t.ended).toBe(true)
    expect(sources()[0].stopped).toBe(false)
    other.stop()
  })

  it('skips a sound that cannot be loaded and plays the rest, and fails only when none can', async () => {
    const t = playTimeline([point('/sounds/gone', 0), point('/sounds/a', 100)])
    await settle()
    expect(sources()).toHaveLength(1)
    t.stop()

    const failed = vi.fn()
    const none = playTimeline([point('/sounds/gone', 0)])
    none.addEventListener('error', failed)
    await settle()
    expect(failed).toHaveBeenCalledTimes(1)
    expect(none.ended).toBe(false)
  })

  it('fails like a refused sound when the browser does not let the page play audio', async () => {
    audio.blocked = true
    const failed = vi.fn()
    const t = playTimeline([point('/sounds/a', 0)])
    t.addEventListener('error', failed)
    await settle()
    expect(failed).toHaveBeenCalledTimes(1)
    expect(sources()).toHaveLength(0)
  })

  it('gives up when the browser leaves the permission to play pending, so nothing queues behind it forever', async () => {
    vi.useFakeTimers()
    audio.blocked = true
    audio.pending = true
    const failed = vi.fn()
    const t = playTimeline([point('/sounds/a', 0)])
    t.addEventListener('error', failed)
    await vi.advanceTimersByTimeAsync(1000)
    expect(failed).not.toHaveBeenCalled()
    await vi.advanceTimersByTimeAsync(1500)
    expect(failed).toHaveBeenCalledTimes(1)
    expect(sources()).toHaveLength(0)

    const finished = vi.fn()
    void playToEnd({ timeline: [point('/sounds/a', 0)], durationMs: 100 }).then(finished)
    await vi.advanceTimersByTimeAsync(2500)
    expect(finished).toHaveBeenCalled()
    vi.useRealTimers()
  })

  it('an emergency stop cancels what is scheduled and a load still going', async () => {
    const ended = vi.fn()
    const t = playTimeline([point('/sounds/a', 0), point('/sounds/a', 500)])
    t.addEventListener('ended', ended)
    await settle()
    const scheduled = sources()

    // A second one is still fetching when the stop comes: nothing from it is ever scheduled.
    let release: (r: unknown) => void = () => {}
    fetched.mockImplementationOnce(() => new Promise((r) => (release = r)))
    const loading = playTimeline([point('/sounds/slow', 0)])
    await settle()
    stopSounds()
    expect(scheduled.every((s) => s.stopped)).toBe(true)
    expect(ended).toHaveBeenCalledTimes(1)
    expect(t.ended).toBe(false)
    expect(fetched.mock.calls.at(-1)![1].signal.aborted).toBe(true)
    release({ ok: true, arrayBuffer: () => Promise.resolve(new ArrayBuffer(1)) })
    await settle()
    expect(sources()).toHaveLength(scheduled.length)
    expect(loading.ended).toBe(false)
  })

  it('fades out on the audio clock, then stops as if it had finished', async () => {
    vi.useFakeTimers()
    const t = playTimeline([point('/sounds/a', 0), point('/sounds/a', 100)])
    await vi.advanceTimersByTimeAsync(10)
    const ended = vi.fn()
    t.addEventListener('ended', ended)
    fadeOut(t, 300)
    const fade = (audio.gains as FakeNode[])[0]
    expect(fade.gain.ramps).toEqual([[0, 10.3]])
    expect(ended).not.toHaveBeenCalled()
    vi.advanceTimersByTime(300)
    expect(ended).toHaveBeenCalledTimes(1)
    expect(sources().every((s) => s.stopped)).toBe(true)
    // Ended: a second fade does nothing.
    fadeOut(t, 300)
    expect(fade.gain.ramps).toHaveLength(1)
  })

  it('holds the sound queue until the timeline ends, and goes on when it cannot start', async () => {
    let done = false
    const run = playToEnd({ timeline: [point('/sounds/a', 0)], durationMs: 100 }).then(() => (done = true))
    await settle()
    expect(done).toBe(false)
    sources()[0].onended!()
    await run
    expect(done).toBe(true)

    audio.blocked = true
    await expect(playToEnd({ timeline: [point('/sounds/a', 0)], durationMs: 100 })).resolves.toBeUndefined()
  })
})
