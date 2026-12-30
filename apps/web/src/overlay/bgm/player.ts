import type { components } from '../../api/schema'

export type BgmPlayer = components['schemas']['BgmPlayerPayload']
export type BgmTest = components['schemas']['BgmTestPayload']

/** The audio only seeks when it is further off than this, so a volume change does not make it skip. */
const DRIFT_MS = 1000

/** Where the track is at `now`: the Host's position at `occurredAt`, plus the time since while its clock runs; 0 when `occurredAt` cannot be read. */
export function positionMs(p: BgmPlayer, occurredAt: string, now = Date.now()): number {
  const running = p.state === 'playing' && p.onAir
  const at = p.positionMs + (running ? Math.max(0, now - Date.parse(occurredAt)) : 0)
  return Math.min(at, p.track?.durationMs ?? 0) || 0
}

function release(audio: HTMLAudioElement) {
  audio.pause()
  audio.removeAttribute('src')
  // Without this the element keeps the track it had loaded.
  audio.load()
}

/** Makes `audio` play what the Host's player says, from where it says. */
export function follow(audio: HTMLAudioElement, p: BgmPlayer, occurredAt: string) {
  audio.volume = Math.min(Math.max(p.volume, 0), 100) / 100
  if (!p.track || p.state === 'stopped') {
    release(audio)
    return
  }
  // The attribute, not `audio.src`, which is the absolute URL.
  if (audio.getAttribute('src') !== p.track.url) audio.src = p.track.url
  const target = positionMs(p, occurredAt) / 1000
  // An unreadable time leaves the audio where it is rather than sending it back to the start.
  const known = !Number.isNaN(Date.parse(occurredAt))
  if (known && Math.abs(audio.currentTime - target) * 1000 > DRIFT_MS) audio.currentTime = target
  // OBS lets browser sources play without a click; elsewhere a refusal only means silence.
  if (p.state === 'playing') audio.play()?.catch(() => {})
  else audio.pause()
}

/**
 * Plays `bgm.test` tracks on `audio`, an element of their own, so the player's audio and position stay as they are.
 * A test ends after its time, when another starts, or as soon as the player plays: the two never sound together.
 */
export function testPlayer(audio: HTMLAudioElement) {
  let timer: ReturnType<typeof setTimeout> | undefined
  function stop() {
    clearTimeout(timer)
    release(audio)
  }
  return {
    play(t: BgmTest) {
      stop()
      audio.volume = Math.min(Math.max(t.volume, 0), 100) / 100
      audio.src = t.track.url
      audio.currentTime = 0
      audio.play()?.catch(() => {})
      timer = setTimeout(stop, t.durationMs)
    },
    /** Called with every player status. */
    player(p: BgmPlayer) {
      if (p.state === 'playing') stop()
    },
    stop,
  }
}
