import type { components } from '../../api/schema'

export type ClipState = components['schemas']['ClipStatePayload']

/** Twitch's smallest embed; a smaller OBS source gets a notice instead of a cropped player. */
export const MIN_WIDTH = 400
export const MIN_HEIGHT = 300
/** The caption strip under the player, in CSS pixels (matches `.caption` in index.html). */
export const CAPTION_HEIGHT = 72

/**
 * What the page shows: the clip's video file (with the official embed to fall back to) or the official embed, and
 * its caption for one session; the too-small notice; or nothing.
 */
export type View =
  | { kind: 'video'; session: string; src: string; embed: string | null; channel: string; title: string }
  | { kind: 'embed'; session: string; src: string; channel: string; title: string }
  | { kind: 'small' }
  | { kind: 'none' }

/** The official clip embed. `parent` is the host name the page was loaded from (`127.0.0.1` or `localhost`). */
export function embedUrl(clipId: string, parent: string): string {
  const q = new URLSearchParams({ clip: clipId, parent, autoplay: 'true', muted: 'false' })
  return `https://clips.twitch.tv/embed?${q}`
}

export function view(state: ClipState | null, size: { width: number; height: number }, parent: string): View {
  const playing = state?.state === 'loading' || state?.state === 'estimated_playing'
  // While the Host looks the video file up, nothing shows yet, so the embed never starts only to be replaced.
  if (!playing || !state.clip || !state.sessionId || state.media === 'resolving') return { kind: 'none' }
  // The caption sits below the player, never on it, so the player gets what is left of the height.
  if (size.width < MIN_WIDTH || size.height - CAPTION_HEIGHT < MIN_HEIGHT) return { kind: 'small' }
  const shown = { session: state.sessionId, channel: state.clip.broadcasterName, title: state.clip.title }
  const embed = embedUrl(state.clip.id, parent)
  // A labelled clip that is skipped rather than shown through the embed gets no embed to fall back to.
  if (state.media === 'video' && state.videoUrl)
    return { kind: 'video', ...shown, src: state.videoUrl, embed: state.embedFallback ? embed : null }
  return { kind: 'embed', ...shown, src: embed }
}

function line(className: string, text: string) {
  const el = document.createElement('div')
  el.className = className
  el.textContent = text
  return el
}

function frame(session: string, src: string) {
  const frame = document.createElement('iframe')
  frame.dataset.session = session
  frame.src = src
  frame.allow = 'autoplay'
  frame.title = 'Twitch clip'
  return frame
}

/**
 * The video file; if it cannot load or the browser refuses to play it (autoplay blocked), the official embed takes
 * its place for the rest of the session, or, without one, the failed video stays and shows nothing. A player already
 * replaced by a new session never falls back.
 */
function video(session: string, src: string, embed: string | null) {
  const video = document.createElement('video')
  video.dataset.session = session
  video.autoplay = true
  video.setAttribute('playsinline', '')
  const fallBack = () => {
    if (embed && video.parentNode) video.replaceWith(frame(session, embed))
  }
  video.addEventListener('error', fallBack, { once: true })
  video.src = src
  return { video, fallBack }
}

/**
 * Puts `v` in `root`. The same session keeps its player (video or iframe), so a reconnect or repeated state never
 * restarts the clip, and a video that fell back stays on the embed. Nothing about playback goes back to the Host;
 * the iframe's `load` event says nothing about playback and is not listened to. Twitch text goes in as text only.
 */
export function render(root: HTMLElement, v: View, notice: string) {
  const current = root.firstElementChild as HTMLElement | null
  const player = current instanceof HTMLIFrameElement || current instanceof HTMLVideoElement
  if ((v.kind === 'embed' || v.kind === 'video') && player && current.dataset.session === v.session) {
    const caption = root.querySelector('.caption')
    caption?.replaceChildren(line('channel', v.channel), line('title', v.title))
    return
  }
  if (v.kind === 'small' && current?.dataset.notice !== undefined) return
  if (v.kind === 'none' && !current) return
  root.replaceChildren()
  if (v.kind === 'embed' || v.kind === 'video') {
    const caption = document.createElement('div')
    caption.className = 'caption'
    caption.append(line('channel', v.channel), line('title', v.title))
    if (v.kind === 'video') {
      const player = video(v.session, v.src, v.embed)
      root.append(player.video, caption)
      // Autoplay refused rejects play() without an `error` event.
      Promise.resolve(player.video.play()).catch(player.fallBack)
    } else root.append(frame(v.session, v.src), caption)
  } else if (v.kind === 'small') {
    const p = document.createElement('p')
    p.dataset.notice = ''
    p.textContent = notice
    root.append(p)
  }
}
