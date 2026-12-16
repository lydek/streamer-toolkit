import { computed, shallowRef } from 'vue'
import { audioContext, playTimeline, type TimelinePoint } from '../overlay/sound'
import { routeToOutput, type Sink } from './outputDevice'

/** The one sound, track or combo being previewed in the admin window; starting another stops it. */
const current = shallowRef<{ url: string; stop: () => void }>()

/** The URL being previewed now (a combo's key, for a combo), if any. */
export const previewUrl = computed(() => current.value?.url)

/** Stops the preview of `url` (or whatever plays, without one). */
export function stopPreview(url?: string) {
  if (!current.value || (url && current.value.url !== url)) return
  current.value.stop()
  current.value = undefined
}

/** Starts previewing `url` at `volume` (0–100), stopping any other preview; a second press on it stops it. */
export function togglePreview(url: string, volume = 100) {
  if (current.value?.url === url) return stopPreview()
  stopPreview()
  const audio = new Audio(url)
  audio.volume = Math.min(Math.max(volume, 0), 100) / 100
  const done = () => stopPreview(url)
  audio.onended = audio.onerror = done
  const entry = { url, stop: () => audio.pause() }
  current.value = entry
  // On the chosen output device; stopped meanwhile, it never starts.
  void routeToOutput(audio).then(() => {
    if (current.value === entry) audio.play()?.catch(done)
  })
}

/**
 * Previews a combo's `timeline` under `key`, with the same scheduler the overlays use; a second press on it stops it,
 * and so does starting any other preview.
 */
export function toggleTimelinePreview(key: string, timeline: readonly TimelinePoint[]) {
  if (current.value?.url === key) return stopPreview()
  stopPreview()
  let playback: ReturnType<typeof playTimeline> | undefined
  const entry = { url: key, stop: () => playback?.stop() }
  current.value = entry
  void routeToOutput(audioContext() as Sink).then(() => {
    // Stopped while the device was being chosen: it never starts.
    if (current.value !== entry) return
    playback = playTimeline(timeline)
    const done = () => stopPreview(key)
    playback.addEventListener('ended', done)
    playback.addEventListener('error', done)
  })
}
