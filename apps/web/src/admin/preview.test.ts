import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { previewUrl, stopPreview, togglePreview } from './preview'

class FakeAudio {
  static made: FakeAudio[] = []
  volume = 1
  paused = true
  onended: (() => void) | null = null
  onerror: (() => void) | null = null
  constructor(public src: string) {
    FakeAudio.made.push(this)
  }
  play() {
    this.paused = false
    return Promise.resolve()
  }
  pause() {
    this.paused = true
  }
}

beforeEach(() => {
  FakeAudio.made = []
  vi.stubGlobal('Audio', FakeAudio)
})
afterEach(() => {
  stopPreview()
  vi.unstubAllGlobals()
})

describe('preview', () => {
  it('plays one at a time, and a second press stops it', () => {
    togglePreview('/sounds/a', 40)
    expect(previewUrl.value).toBe('/sounds/a')
    expect(FakeAudio.made[0].volume).toBe(0.4)

    togglePreview('/music/b')
    expect(FakeAudio.made[0].paused).toBe(true)
    expect(previewUrl.value).toBe('/music/b')

    togglePreview('/music/b')
    expect(FakeAudio.made[1].paused).toBe(true)
    expect(previewUrl.value).toBeUndefined()
  })

  it('ends when the file ends, and a row only stops its own preview', () => {
    togglePreview('/sounds/a')
    stopPreview('/sounds/other')
    expect(previewUrl.value).toBe('/sounds/a')
    FakeAudio.made[0].onended!()
    expect(previewUrl.value).toBeUndefined()
  })
})

describe('timeline preview', () => {
  const made: { points: unknown; stopped: boolean; events: EventTarget; stop(): void }[] = []
  beforeEach(() => {
    made.length = 0
    vi.doMock('../overlay/sound', () => ({
      audioContext: () => ({}),
      playTimeline: (points: unknown) => {
        const events = new EventTarget()
        const playback = Object.assign(events, { points, stopped: false, events, stop: () => (playback.stopped = true) })
        made.push(playback)
        return playback
      },
    }))
    vi.resetModules()
  })
  afterEach(() => vi.doUnmock('../overlay/sound'))

  const load = async () => import('./preview')
  const POINTS = [{ url: '/sounds/a', atMs: 0, volume: 50 }]

  it('plays the points once the output is set, and a second press stops it', async () => {
    const { previewUrl, toggleTimelinePreview } = await load()
    toggleTimelinePreview('combo:c1', POINTS)
    expect(previewUrl.value).toBe('combo:c1')
    await Promise.resolve()
    await Promise.resolve()
    expect(made.map((m) => m.points)).toEqual([POINTS])
    toggleTimelinePreview('combo:c1', POINTS)
    expect(made[0].stopped).toBe(true)
    expect(previewUrl.value).toBeUndefined()
  })

  it('is replaced by any other preview, and ends with the timeline', async () => {
    const { previewUrl, toggleTimelinePreview, togglePreview, stopPreview } = await load()
    toggleTimelinePreview('combo:c1', POINTS)
    await new Promise((r) => setTimeout(r))
    togglePreview('/sounds/x')
    expect(made[0].stopped).toBe(true)
    expect(previewUrl.value).toBe('/sounds/x')
    stopPreview()

    toggleTimelinePreview('combo:c2', POINTS)
    await new Promise((r) => setTimeout(r))
    made[1].events.dispatchEvent(new Event('ended'))
    expect(previewUrl.value).toBeUndefined()
  })

  it('never starts when stopped while the output device is being chosen', async () => {
    const { toggleTimelinePreview, stopPreview } = await load()
    toggleTimelinePreview('combo:c1', POINTS)
    stopPreview('combo:c1')
    await new Promise((r) => setTimeout(r))
    expect(made).toEqual([])
  })
})
