/** Sounds this page started that have not ended yet, so an emergency stop can silence them. */
const playing = new Set<HTMLAudioElement>()

/** Keeps track of `audio` until it ends or fails. */
function trackSound(audio: HTMLAudioElement) {
  playing.add(audio)
  const forget = () => playing.delete(audio)
  audio.addEventListener('ended', forget)
  audio.addEventListener('error', forget)
}

/** Plays `url` at `volume` (0–100). OBS lets browser sources play without a click; elsewhere a refusal only means silence. */
export function playSound(url: string, volume: number): HTMLAudioElement {
  const audio = new Audio(url)
  audio.volume = Math.min(Math.max(volume, 0), 100) / 100
  trackSound(audio)
  // Refused: ends as if it had finished, so it is no longer tracked.
  audio.play()?.catch(() => audio.dispatchEvent(new Event('ended')))
  return audio
}

/** Turns `audio` down over `ms`, then stops it as if it had finished. Does nothing once it has ended. */
export function fadeOut(audio: HTMLAudioElement, ms = 300) {
  if (!playing.has(audio)) return
  const from = audio.volume
  // Monotonic, so a clock change cannot push the volume past 1 (which throws).
  const began = performance.now()
  const timer = setInterval(() => {
    const left = Math.min(1, 1 - (performance.now() - began) / ms)
    if (left > 0) {
      audio.volume = from * left
      return
    }
    audio.pause()
    audio.dispatchEvent(new Event('ended'))
  }, 30)
  // Ended on its own, by an emergency stop or by the fade itself, or failed.
  for (const done of ['ended', 'error']) audio.addEventListener(done, () => clearInterval(timer), { once: true })
}

/** Emergency stop: silences every sound this page started; each ends as if it had finished. */
export function stopSounds() {
  for (const audio of [...playing]) {
    audio.pause()
    audio.dispatchEvent(new Event('ended'))
  }
}
