import type { components } from '../../api/schema'
import { playSound, playTimeline } from '../sound'

export type PlaySound = components['schemas']['PlaySound']
/** What a `sound.play` event carries: one sound, or a combo's timeline. */
export type PlayCue = components['schemas']['SoundCue']

/** shortcut: beyond this many waiting sounds the oldest is dropped, like the alert queue; raise it if streams reach it. */
const WAITING_MAX = 100

/**
 * Plays sounds one at a time in the order they come; `play` resolves when one has finished (or failed). `test` marks a
 * sound from the test button. `clear` drops the waiting ones; `clearTests` drops the waiting test sounds and says
 * whether the one playing is a test sound.
 */
export function soundQueue<T = PlaySound>(play: (s: T) => Promise<void>) {
  const waiting: { sound: T; test: boolean }[] = []
  let current: (typeof waiting)[number] | undefined
  async function run() {
    for (current = waiting.shift(); current; current = waiting.shift()) await play(current.sound).catch(() => {})
  }
  const enqueue = (sound: T, test = false) => {
    if (waiting.length === WAITING_MAX) waiting.shift()
    waiting.push({ sound, test })
    if (!current) void run()
  }
  const clearTests = () => {
    waiting.splice(0, waiting.length, ...waiting.filter((w) => !w.test))
    return current?.test ?? false
  }
  return Object.assign(enqueue, { clear: () => void waiting.splice(0), clearTests })
}

/** Plays `s` to its end; a sound that fails or is refused ends at once, so the next one is never held up. */
export function playToEnd(s: PlayCue): Promise<void> {
  return new Promise((done) => {
    if ('timeline' in s) {
      // Ends with its last sound, or at once when it cannot start (like a refused sound).
      const playing = playTimeline(s.timeline)
      for (const event of ['ended', 'error']) playing.addEventListener(event, () => done(), { once: true })
      return
    }
    // A refusal ends it (in `playSound`, after this handler is set), so the queue goes on.
    const audio = playSound(s.url, s.volume)
    audio.onended = audio.onerror = () => done()
  })
}
