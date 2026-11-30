// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { CAPTION_HEIGHT, type ClipState, type View, embedUrl, render, view } from './clip'

const ID = 'CrispyJollyGullHassaanChop-nPlLKGxGRcBj37e4'
const big = { width: 1280, height: 720 }
const VIDEO = 'https://d1ndex63qxojbr.cloudfront.net/nauth/a/index.mp4?sig=1&token=t'
const state = (s: ClipState['state'], sessionId = 'session-1', title = 'F1 2017 E3 Gameplay!'): ClipState => ({
  sessionId,
  state: s,
  clip: s === 'idle' ? null : { id: ID, title, broadcasterName: 'Twitch', durationMs: 30_000 },
  media: 'embed',
  videoUrl: null,
  embedFallback: true,
})
const withVideo = (s: ClipState['state']): ClipState => ({ ...state(s), media: 'video', videoUrl: VIDEO })

describe('embedUrl', () => {
  it('builds the official embed for the page host', () => {
    const url = new URL(embedUrl(ID, '127.0.0.1'))
    expect(url.origin + url.pathname).toBe('https://clips.twitch.tv/embed')
    expect(Object.fromEntries(url.searchParams)).toEqual({
      clip: ID,
      parent: '127.0.0.1',
      autoplay: 'true',
      muted: 'false',
    })
  })
})

describe('view', () => {
  it('shows the embed and its caption only while loading or estimated playing', () => {
    expect(view(state('loading'), big, 'localhost')).toEqual({
      kind: 'embed',
      session: 'session-1',
      src: embedUrl(ID, 'localhost'),
      channel: 'Twitch',
      title: 'F1 2017 E3 Gameplay!',
    })
    expect(view(state('estimated_playing'), big, 'localhost').kind).toBe('embed')
    for (const s of ['idle', 'transitioning', 'stopped', 'error'] as const) {
      expect(view(state(s), big, 'localhost'), s).toEqual({ kind: 'none' })
    }
    expect(view(null, big, 'localhost')).toEqual({ kind: 'none' })
  })

  it('plays the video file when the Host found one, with the embed to fall back to', () => {
    expect(view(withVideo('loading'), big, 'localhost')).toEqual({
      kind: 'video',
      session: 'session-1',
      src: VIDEO,
      embed: embedUrl(ID, 'localhost'),
      channel: 'Twitch',
      title: 'F1 2017 E3 Gameplay!',
    })
    expect(view(withVideo('estimated_playing'), big, 'localhost').kind).toBe('video')
    expect(view(withVideo('stopped'), big, 'localhost')).toEqual({ kind: 'none' })
    expect(view({ ...state('loading'), media: 'video' }, big, 'localhost').kind, 'no URL').toBe('embed')
    expect(view({ ...state('loading'), media: 'resolving' }, big, 'localhost'), 'waits for the lookup').toEqual({
      kind: 'none',
    })
    expect(view(withVideo('loading'), { width: 399, height: 720 }, 'localhost')).toEqual({ kind: 'small' })
  })

  it('keeps the player at least 400x300 after the caption takes its height', () => {
    const tall = 300 + CAPTION_HEIGHT
    expect(view(state('loading'), { width: 399, height: 720 }, 'localhost')).toEqual({ kind: 'small' })
    expect(view(state('loading'), { width: 1280, height: tall - 1 }, 'localhost')).toEqual({ kind: 'small' })
    expect(view(state('loading'), { width: 400, height: tall }, 'localhost').kind).toBe('embed')
    expect(view(state('stopped'), { width: 100, height: 100 }, 'localhost')).toEqual({ kind: 'none' })
  })
})

describe('render', () => {
  const embed = (session: string, title = 'Clip'): View => ({
    kind: 'embed',
    session,
    src: embedUrl(ID, 'localhost'),
    channel: 'Twitch',
    title,
  })

  it('keeps the iframe for the same session and replaces it for a new one', () => {
    const root = document.createElement('div')
    render(root, embed('a'), 'small')
    const first = root.firstElementChild as HTMLIFrameElement
    expect(first.tagName).toBe('IFRAME')
    expect(first.src).toBe(embedUrl(ID, 'localhost'))
    expect(first.allow).toBe('autoplay')

    render(root, embed('a', 'Renamed'), 'small')
    expect(root.firstElementChild).toBe(first)
    expect(root.querySelector('.title')?.textContent).toBe('Renamed')
    render(root, embed('b'), 'small')
    expect(root.firstElementChild).not.toBe(first)
    expect(root.children).toHaveLength(2)
  })

  const video = (session: string, title = 'Clip'): View => ({
    kind: 'video',
    session,
    src: VIDEO,
    embed: embedUrl(ID, 'localhost'),
    channel: 'Twitch',
    title,
  })

  it('plays the video file and keeps it for the same session', () => {
    const root = document.createElement('div')
    render(root, video('a'), 'small')
    const player = root.firstElementChild as HTMLVideoElement
    expect(player.tagName).toBe('VIDEO')
    expect(player.src).toBe(VIDEO)
    expect(player.autoplay).toBe(true)
    expect(player.hasAttribute('playsinline')).toBe(true)
    expect(root.querySelector('.caption .title')?.textContent).toBe('Clip')

    render(root, video('a', 'Renamed'), 'small')
    expect(root.firstElementChild).toBe(player)
    expect(root.querySelector('.title')?.textContent).toBe('Renamed')
    render(root, embed('b'), 'small')
    expect(root.firstElementChild?.tagName).toBe('IFRAME')
  })

  it('switches to the official embed by itself when the video cannot play', () => {
    const root = document.createElement('div')
    render(root, video('a'), 'small')
    root.firstElementChild!.dispatchEvent(new Event('error'))
    const fallback = root.firstElementChild as HTMLIFrameElement
    expect(fallback.tagName).toBe('IFRAME')
    expect(fallback.src).toBe(embedUrl(ID, 'localhost'))
    expect(fallback.allow).toBe('autoplay')
    expect(root.children[1].className).toBe('caption')
    expect(root.querySelector('video')).toBeNull()

    // Repeated states of the session keep the embed instead of trying the video again.
    render(root, video('a', 'Renamed'), 'small')
    expect(root.firstElementChild).toBe(fallback)
    expect(root.querySelector('.title')?.textContent).toBe('Renamed')
  })

  it('leaves a failed video blank instead of opening the embed for a labelled clip that is skipped', () => {
    const v = view({ ...withVideo('loading'), embedFallback: false }, { width: 1280, height: 720 }, 'localhost')
    expect(v).toMatchObject({ kind: 'video', embed: null })
    const root = document.createElement('div')
    render(root, v, 'small')
    const player = root.firstElementChild!
    player.dispatchEvent(new Event('error'))
    expect(root.firstElementChild, 'no warning page').toBe(player)
    expect(root.querySelector('iframe')).toBeNull()
  })

  describe('when the browser refuses to play the video', () => {
    afterEach(() => vi.restoreAllMocks())

    it('switches to the official embed', async () => {
      vi.spyOn(HTMLMediaElement.prototype, 'play').mockRejectedValue(new DOMException('blocked', 'NotAllowedError'))
      const root = document.createElement('div')
      render(root, video('a'), 'small')
      await vi.waitFor(() => expect(root.firstElementChild?.tagName).toBe('IFRAME'))
      expect((root.firstElementChild as HTMLIFrameElement).src).toBe(embedUrl(ID, 'localhost'))
    })

    it('leaves a newer session alone when an older play is refused late', async () => {
      let refuse!: (e: unknown) => void
      vi.spyOn(HTMLMediaElement.prototype, 'play').mockReturnValueOnce(new Promise((_, reject) => (refuse = reject)))
      const root = document.createElement('div')
      render(root, video('a'), 'small')
      render(root, embed('b'), 'small')
      const current = root.firstElementChild
      refuse(new DOMException('aborted', 'AbortError'))
      await Promise.resolve()
      await Promise.resolve()
      expect(root.firstElementChild).toBe(current)
      expect(root.querySelectorAll('iframe')).toHaveLength(1)
    })
  })

  it('puts the caption after the player, as text only', () => {
    const root = document.createElement('div')
    render(root, embed('a', '<img src=x onerror=alert(1)>'), 'small')
    const [frame, caption] = [...root.children]
    expect(frame.tagName).toBe('IFRAME')
    expect(caption.className).toBe('caption')
    expect(frame.contains(caption)).toBe(false)
    expect(caption.querySelector('.channel')?.textContent).toBe('Twitch')
    expect(caption.querySelector('.title')?.textContent).toBe('<img src=x onerror=alert(1)>')
    expect(caption.querySelector('img')).toBeNull()
  })

  it('shows the notice as text alone and removes everything for none', () => {
    const root = document.createElement('div')
    render(root, embed('a'), '<b>small</b>')
    render(root, { kind: 'small' }, '<b>small</b>')
    expect(root.children).toHaveLength(1)
    expect(root.querySelector('iframe, .caption')).toBeNull()
    expect(root.textContent).toBe('<b>small</b>')

    render(root, embed('a'), 'small')
    expect(root.querySelector('iframe')).not.toBeNull()
    render(root, { kind: 'none' }, 'small')
    expect(root.children).toHaveLength(0)
  })
})
