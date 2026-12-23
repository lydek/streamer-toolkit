// YouTube tracks in the music library. No backend yet, so memory only: the fake library lists them with the
// imported files, and the rows read the video and whether YouTube refused to play it here.
import { reactive } from 'vue'

export type YoutubeTrack = { id: string; title: string; video: string; duration_ms: number | null; blocked: boolean }

const YOUTUBE_HOSTS = ['youtu.be', 'youtube.com', 'www.youtube.com', 'm.youtube.com', 'music.youtube.com']
/** `link` as a URL on YouTube; `undefined` for anything else. */
function youtubeUrl(link: string): URL | undefined {
  let url: URL
  try {
    // Pasted from the address bar it may have no `https://`; anything with a scheme of its own keeps it.
    const text = link.trim()
    url = new URL(/^[a-z][a-z0-9+-]*:/i.test(text) ? text : `https://${text}`)
  } catch {
    return undefined
  }
  return ['https:', 'http:'].includes(url.protocol) && YOUTUBE_HOSTS.includes(url.hostname) ? url : undefined
}

/** The 11-character video ID of a single video's link; `undefined` for anything else. */
export function videoOf(link: string): string | undefined {
  const url = youtubeUrl(link)
  if (!url) return undefined
  const id =
    url.hostname === 'youtu.be'
      ? url.pathname.replace(/^\/|\/$/g, '')
      : url.pathname === '/watch'
        ? url.searchParams.get('v')
        : /^\/(?:live|shorts|embed)\/([^/]+)\/?$/.exec(url.pathname)?.[1]
  // `/embed/videoseries` is a playlist's player, its name as long as a video ID.
  if (id === 'videoseries') return undefined
  return id && /^[\w-]{11}$/.test(id) ? id : undefined
}

/** A playlist's link with no video in it, which the library does not take yet. */
export const isPlaylistOnly = (link: string) => !!youtubeUrl(link)?.searchParams.get('list') && !videoOf(link)

export const youtube = reactive<YoutubeTrack[]>([
  { id: 'y1', title: 'Lofi Hip Hop Radio - beats to relax/study to', video: 'jfKfPfyJRdk', duration_ms: 214_000, blocked: false },
  { id: 'y2', title: '某歌手 - 官方 MV', video: 'Xq4aZ1mB2cD', duration_ms: null, blocked: true },
])

export const youtubeOf = (id: string) => youtube.find((t) => t.id === id)

let next = 0
/** Adds a video; the app takes the title from YouTube, the fake makes one up. */
export function addYoutube(video: string): YoutubeTrack {
  const track = { id: `y${100 + ++next}`, title: `YouTube 影片 ${video}`, video, duration_ms: null, blocked: false }
  youtube.push(track)
  return track
}

export function removeYoutube(id: string) {
  const at = youtube.findIndex((t) => t.id === id)
  if (at >= 0) youtube.splice(at, 1)
}
