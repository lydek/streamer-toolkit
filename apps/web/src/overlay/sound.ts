import type { components } from '../api/schema'

export type TimelinePoint = components['schemas']['TimelinePoint']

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

/** Sounds this page started as a timeline that have not ended yet, for the same emergency stop. */
const timelines = new Set<TimelinePlayback>()

/**
 * One AudioContext for the whole page, made when a timeline first plays: browsers cap how many may exist, so each
 * timeline takes its own nodes from this one and lets them go, never a context of its own.
 */
let shared: AudioContext | undefined
export const audioContext = () => (shared ??= new AudioContext())

/**
 * How long a timeline waits for the browser to let the page play audio. Before the page has had a click, a browser
 * leaves `resume()` pending for good, so without a bound the timeline (and whatever queues behind it) would hang.
 */
const RESUME_WAIT_MS = 2000

/** Scheduled this far ahead of `currentTime`, so the first sound is not already late when its node starts. */
const LEAD_S = 0.05

/** `promise` as it settles (a refusal counts as settled), or after `ms` if it has not. */
function settleWithin(promise: Promise<unknown>, ms: number): Promise<void> {
  return new Promise((done) => {
    const timer = setTimeout(done, ms)
    const finish = () => {
      clearTimeout(timer)
      done()
    }
    promise.then(finish, finish)
  })
}

/**
 * A combo's timeline while it plays: every sound is fetched and decoded once, then started at its own time on the
 * audio clock, so repeats overlap and keep their spacing exactly. It ends like an `<audio>` does: `ended` once, with
 * `ended` true when it ran out; it is stopped (an emergency stop, a fade, `stop()`) as if it had finished with
 * `ended` false; and `error` when it could not start at all (the browser refused to play, no sound could be loaded).
 */
export class TimelinePlayback extends EventTarget {
  ended = false
  private over = false
  private readonly loading = new AbortController()
  private readonly nodes = new Set<{ source: AudioBufferSourceNode; gain: GainNode }>()
  private fade?: GainNode
  private fading?: ReturnType<typeof setTimeout>

  constructor(points: readonly TimelinePoint[]) {
    super()
    timelines.add(this)
    void this.start(points)
  }

  private async start(points: readonly TimelinePoint[]) {
    try {
      const context = audioContext()
      // A browser that blocks audio leaves the context suspended, and then nothing would ever play. The sounds load
      // meanwhile; the wait for the browser is bounded.
      const resumed = settleWithin(context.resume(), RESUME_WAIT_MS)
      const buffers = await this.load(context, points)
      await resumed
      if (this.over) return
      if (context.state !== 'running') throw new Error('audio is not allowed to play')
      const begin = context.currentTime + LEAD_S
      const fade = (this.fade = context.createGain())
      fade.connect(context.destination)
      for (const p of points) {
        const buffer = buffers.get(p.url)
        // One sound that cannot be loaded leaves a gap; the rest play.
        if (!buffer) continue
        const source = context.createBufferSource()
        source.buffer = buffer
        const gain = context.createGain()
        gain.gain.value = Math.min(Math.max(p.volume, 0), 100) / 100
        source.connect(gain).connect(fade)
        const node = { source, gain }
        this.nodes.add(node)
        source.onended = () => this.release(node)
        source.start(begin + p.atMs / 1000)
      }
      if (!this.nodes.size) throw new Error('no sound could be loaded')
    } catch {
      this.settle('error')
    }
  }

  /** Each distinct file is fetched and decoded once, however often the timeline plays it. */
  private async load(context: AudioContext, points: readonly TimelinePoint[]) {
    const buffers = new Map<string, AudioBuffer | undefined>()
    await Promise.all(
      [...new Set(points.map((p) => p.url))].map(async (url) => {
        try {
          const res = await fetch(url, { signal: this.loading.signal })
          if (!res.ok) return
          buffers.set(url, await context.decodeAudioData(await res.arrayBuffer()))
        } catch {
          // Left out of the timeline.
        }
      }),
    )
    return buffers
  }

  /** A sound has played to its end: its nodes go, and the timeline ends with the last one. */
  private release(node: { source: AudioBufferSourceNode; gain: GainNode }) {
    node.source.disconnect()
    node.gain.disconnect()
    this.nodes.delete(node)
    if (!this.nodes.size) this.settle('ended')
  }

  private settle(how: 'ended' | 'stopped' | 'error') {
    if (this.over) return
    this.over = true
    clearTimeout(this.fading)
    // Stops what has started and cancels what is still scheduled, then lets go of every node and the loads.
    this.loading.abort()
    for (const { source, gain } of this.nodes) {
      source.onended = null
      try {
        source.stop()
      } catch {
        // Never started.
      }
      source.disconnect()
      gain.disconnect()
    }
    this.nodes.clear()
    this.fade?.disconnect()
    timelines.delete(this)
    this.ended = how === 'ended'
    this.dispatchEvent(new Event(how === 'error' ? 'error' : 'ended'))
  }

  /** Stops at once, as if it had finished. */
  stop() {
    this.settle('stopped')
  }

  /** Turns it down over `ms`, then stops it. Does nothing once it has ended. */
  fadeOut(ms = 300) {
    if (this.over) return
    const context = shared
    if (!this.fade || context?.state !== 'running') return this.stop()
    const now = context.currentTime
    this.fade.gain.cancelScheduledValues(now)
    this.fade.gain.setValueAtTime(this.fade.gain.value, now)
    this.fade.gain.linearRampToValueAtTime(0, now + ms / 1000)
    this.fading = setTimeout(() => this.stop(), ms)
  }
}

/** Plays a combo's timeline (`atMs` after now, each at its `volume` 0–100). */
export const playTimeline = (points: readonly TimelinePoint[]) => new TimelinePlayback(points)

/** Turns `audio` down over `ms`, then stops it as if it had finished. Does nothing once it has ended. */
export function fadeOut(audio: HTMLAudioElement | TimelinePlayback, ms = 300) {
  if (audio instanceof TimelinePlayback) return audio.fadeOut(ms)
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
  for (const timeline of [...timelines]) timeline.stop()
}
