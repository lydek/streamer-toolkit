// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { fadeOut, playSound, stopSounds } from './sound'
import { playToEnd } from './sound/queue'

afterEach(() => vi.restoreAllMocks())

describe('overlay sounds', () => {
  it('forgets a sound the browser refuses to play, and still stops one that plays', async () => {
    const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
    const play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockRejectedValue(new Error('NotAllowedError'))
    playSound('/sounds/a', 50)
    // The queue goes on at once.
    await expect(playToEnd({ url: '/sounds/b', volume: 50 })).resolves.toBeUndefined()
    await Promise.resolve()
    stopSounds()
    expect(pause).not.toHaveBeenCalled()

    play.mockResolvedValue(undefined)
    playSound('/sounds/c', 50)
    stopSounds()
    expect(pause).toHaveBeenCalledTimes(1)
  })

  it('fades a sound out, then stops it as if it had finished', async () => {
    vi.useFakeTimers()
    const pause = vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => {})
    vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined)
    const audio = playSound('/sounds/a', 80)
    const ended = vi.fn()
    audio.addEventListener('ended', ended)
    fadeOut(audio, 300)
    vi.advanceTimersByTime(150)
    expect(audio.volume).toBeGreaterThan(0)
    expect(audio.volume).toBeLessThan(0.8)
    expect(pause).not.toHaveBeenCalled()
    vi.advanceTimersByTime(200)
    expect(pause).toHaveBeenCalledTimes(1)
    expect(ended).toHaveBeenCalledTimes(1)
    // Ended: an emergency stop has nothing left of it, and a second fade does nothing.
    stopSounds()
    fadeOut(audio, 300)
    vi.advanceTimersByTime(400)
    expect(pause).toHaveBeenCalledTimes(1)
    vi.useRealTimers()
  })
})
