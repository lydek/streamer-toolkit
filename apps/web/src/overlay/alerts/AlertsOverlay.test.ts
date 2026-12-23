// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { i18n } from '../../i18n'
import type { Incoming } from '../chat/chat'
import type { AlertEvent } from './alerts'
import AlertsOverlay from './AlertsOverlay.vue'
import chimeUrl from './chime.wav'

const t = i18n.global.t

const played = vi.hoisted(() => [] as ([string, number] & Partial<EventTarget>)[])
// What playSound hands back is the `played` entry, so a fade names the sound it ends.
const faded = vi.hoisted(() => [] as unknown[])
// The timelines of combos started, and the same kind of handle for each.
const timelines = vi.hoisted(() => [] as unknown[][])
vi.mock('../sound', () => ({
  playTimeline: (points: unknown[]) => {
    timelines.push(points)
    return Object.assign(new EventTarget(), { ended: false })
  },
  playSound: (url: string, volume: number) => {
    const entry: [string, number] = [url, volume]
    const events = new EventTarget()
    // Not enumerable, so `played` still compares as plain pairs.
    Object.defineProperties(entry, {
      addEventListener: { value: events.addEventListener.bind(events) },
      dispatchEvent: { value: events.dispatchEvent.bind(events) },
    })
    return played[played.push(entry) - 1]
  },
  fadeOut: (audio: unknown) => {
    faded.push(audio)
    // A timeline that has not started yet stops at once, as the real one does.
    if (timelines.length && audio instanceof EventTarget && 'ended' in audio) audio.dispatchEvent(new Event('ended'))
  },
  stopSounds: () => {},
}))

// Each load waits until the test releases it with the stage class it should get.
const loads = vi.hoisted(() => [] as { base: string; release: (stage: string) => void }[])

vi.mock('./template', async (original) => {
  const real = await original<typeof import('./template')>()
  return {
    ...real,
    loadAlertTemplate: (base: string, rev: string) =>
      new Promise((done) =>
        loads.push({
          base,
          release: (stage) =>
            done(
              real.parseAlertTemplate(
                `<div class="${stage}" data-alert-stage><template data-alert><p data-field="title"></p></template></div>`,
                base,
                rev,
              ),
            ),
        }),
      ),
  }
})

const alert = (seq: number, durationMs = 6000): AlertEvent => ({
  id: `a${seq}`,
  type: 'alert',
  version: 1,
  seq,
  occurredAt: '',
  source: 'simulation',
  payload: { kind: 'raid', userId: `${seq}`, userLogin: `r${seq}`, userName: `R${seq}`, viewers: seq, durationMs, sound: { kind: 'built_in', volume: 100 } },
})
const changed: Incoming = {
  type: 'template.changed',
  id: 't',
  version: 1,
  seq: 0,
  occurredAt: '',
  source: 'system',
  payload: { overlay: 'alerts' },
}
const post = (data: Incoming, init: MessageEventInit = {}) =>
  window.dispatchEvent(new MessageEvent('message', { data, source: window.parent, origin: location.origin, ...init }))
const titles = () => [...document.querySelectorAll('[data-alert-stage] [data-field="title"]')].map((t) => t.textContent)

function preview(query = '?preview') {
  vi.stubGlobal('WebSocket', vi.fn())
  history.replaceState(null, '', `/overlay/alerts/${query}`)
  loads.length = 0
  return mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
}

afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
  history.replaceState(null, '', '/')
})

describe('AlertsOverlay', () => {
  it('an emergency stop also drops an alert still waiting for its template', async () => {
    const wrapper = preview()
    post(alert(1))
    post({ type: 'presentation.stopped', id: 's', version: 1, seq: 2, occurredAt: '', source: 'system', payload: { stopped: true, cancelled: 0 } })
    for (const l of loads) l.release('a')
    await flushPromises()
    expect(titles()).toEqual([])
    wrapper.unmount()
  })

  it('previews the built-in template named in the URL, and only a well-formed name', async () => {
    for (const [query, base] of [
      ['?preview&template=banner', '/templates/built-in/alerts/banner/'],
      ['?preview&template=../x', '/templates/alerts/'],
    ]) {
      const wrapper = preview(query)
      expect(loads.map((l) => l.base)).toEqual([`${location.origin}${base}`])
      wrapper.unmount()
    }
  })

  it('plays each alert’s sound: the built-in one, a library sound at its volume, or none', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    loads.length = 0
    played.length = 0
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = (m: unknown) => sockets[0].onmessage!({ data: JSON.stringify(m) })
    send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    for (const l of loads) l.release('a')
    await vi.runAllTimersAsync()
    const sounds: AlertEvent['payload']['sound'][] = [
      { kind: 'built_in', volume: 70 },
      { kind: 'file', url: '/sounds/s1', volume: 40 },
      { kind: 'silent' },
    ]
    for (const [i, sound] of sounds.entries()) {
      send({ ...alert(i + 1, 10), payload: { ...alert(i + 1, 10).payload, sound } })
      await vi.runAllTimersAsync()
    }
    expect(played).toEqual([
      [chimeUrl, 70],
      ['/sounds/s1', 40],
    ])
    wrapper.unmount()
  })

  it('plays a combo as one sound for its whole timeline, and ends it with the alert', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    loads.length = 0
    played.length = 0
    timelines.length = 0
    faded.length = 0
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = (m: unknown) => sockets[0].onmessage!({ data: JSON.stringify(m) })
    send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    for (const l of loads) l.release('a')
    await vi.runAllTimersAsync()
    const timeline = [
      { url: '/sounds/s1', atMs: 0, volume: 40 },
      { url: '/sounds/s2', atMs: 75, volume: 40 },
    ]
    const sound: AlertEvent['payload']['sound'] = { kind: 'timeline', timeline, durationMs: 1075 }
    send({ ...alert(1, 1075), payload: { ...alert(1, 1075).payload, sound } })
    await vi.advanceTimersByTimeAsync(1000)
    expect(timelines).toEqual([timeline])
    expect(played).toEqual([])
    expect(faded).toEqual([])
    await vi.advanceTimersByTimeAsync(200)
    expect(faded).toHaveLength(1)
    wrapper.unmount()
  })

  it('does not draw an alert again when its combo is let go of before it started', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    loads.length = 0
    timelines.length = 0
    faded.length = 0
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = (m: unknown) => sockets[0].onmessage!({ data: JSON.stringify(m) })
    send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    for (const l of loads) l.release('a')
    await vi.advanceTimersByTimeAsync(0)
    const sound: AlertEvent['payload']['sound'] = { kind: 'timeline', timeline: [{ url: '/sounds/s1', atMs: 0, volume: 40 }], durationMs: 1075 }
    send({ ...alert(1, 1075), payload: { ...alert(1, 1075).payload, sound, fallbackDurationMs: 6000 } })
    const showing = () => document.querySelector('[data-alert-stage]')!.childElementCount
    await vi.advanceTimersByTimeAsync(1600)
    expect(faded).toHaveLength(1)
    expect(showing()).toBe(0)
    await vi.advanceTimersByTimeAsync(5000)
    expect(showing()).toBe(0)
    wrapper.unmount()
  })

  it('shows an alert as long as its sound, and for the fallback time when that cannot play', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    loads.length = 0
    played.length = 0
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = (m: unknown) => sockets[0].onmessage!({ data: JSON.stringify(m) })
    send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    for (const l of loads) l.release('a')
    await vi.advanceTimersByTimeAsync(0)
    const timed = (seq: number) => ({ ...alert(seq, 2000), payload: { ...alert(seq, 2000).payload, fallbackDurationMs: 6000 } })
    const showing = () => document.querySelector('[data-alert-stage]')!.childElementCount

    // It plays: the alert stays a moment past the sound's length, then goes.
    send(timed(1))
    await vi.advanceTimersByTimeAsync(2400)
    expect(showing()).toBe(1)
    await vi.advanceTimersByTimeAsync(200)
    expect(showing()).toBe(0)

    // It cannot play: the fallback time instead.
    send(timed(2))
    await vi.advanceTimersByTimeAsync(0)
    played.at(-1)!.dispatchEvent!(new Event('error'))
    await vi.advanceTimersByTimeAsync(5900)
    expect(showing()).toBe(1)
    await vi.advanceTimersByTimeAsync(200)
    expect(showing()).toBe(0)

    // It fails part way: the fallback time still counts from the start.
    send(timed(3))
    await vi.advanceTimersByTimeAsync(1500)
    played.at(-1)!.dispatchEvent!(new Event('error'))
    await vi.advanceTimersByTimeAsync(4400)
    expect(showing()).toBe(1)
    await vi.advanceTimersByTimeAsync(200)
    expect(showing()).toBe(0)

    // A sound longer than the fallback fails after that time: it goes at once, without being drawn again.
    send({ ...alert(4, 10000), payload: { ...alert(4, 10000).payload, fallbackDurationMs: 6000 } })
    await vi.advanceTimersByTimeAsync(0)
    const drawn = document.querySelector('[data-alert-stage]')!.firstElementChild
    await vi.advanceTimersByTimeAsync(6100)
    expect(document.querySelector('[data-alert-stage]')!.firstElementChild).toBe(drawn)
    played.at(-1)!.dispatchEvent!(new Event('error'))
    expect(showing()).toBe(0)

    // The browser refuses to play it: it ends without having ended, so the fallback time too.
    send(timed(5))
    await vi.advanceTimersByTimeAsync(0)
    played.at(-1)!.dispatchEvent!(new Event('ended'))
    await vi.advanceTimersByTimeAsync(5900)
    expect(showing()).toBe(1)
    await vi.advanceTimersByTimeAsync(200)
    expect(showing()).toBe(0)

    // It plays to its end: no fallback after it.
    send(timed(6))
    await vi.advanceTimersByTimeAsync(2000)
    Object.defineProperty(played.at(-1)!, 'ended', { value: true })
    played.at(-1)!.dispatchEvent!(new Event('ended'))
    await vi.advanceTimersByTimeAsync(600)
    expect(showing()).toBe(0)
    wrapper.unmount()
  })

  it('ends an alert’s sound when the alert ends, not before', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    loads.length = 0
    played.length = 0
    faded.length = 0
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = (m: unknown) => sockets[0].onmessage!({ data: JSON.stringify(m) })
    send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    for (const l of loads) l.release('a')
    await vi.runAllTimersAsync()
    send(alert(1, 6000))
    await vi.advanceTimersByTimeAsync(5900)
    expect(faded).toEqual([])
    // A template change part way keeps the same sound to end.
    send({ ...changed, seq: 2 })
    for (const l of loads.slice(1)) l.release('b')
    await vi.advanceTimersByTimeAsync(200)
    expect(titles()).toEqual([])
    expect(faded).toEqual([played[0]])
    wrapper.unmount()
  })

  it('shows a reward video at its place and volume for its time, and drops it on a skip', async () => {
    vi.useFakeTimers()
    const sockets: { onmessage?: (e: { data: string }) => void }[] = []
    vi.stubGlobal(
      'WebSocket',
      class {
        onmessage?: (e: { data: string }) => void
        constructor() {
          sockets.push(this)
        }
        close() {}
      },
    )
    history.replaceState(null, '', '/overlay/alerts/')
    const wrapper = mount(AlertsOverlay, { global: { plugins: [i18n] }, attachTo: document.body })
    const send = async (m: unknown) => {
      sockets[0].onmessage!({ data: JSON.stringify(m) })
      await flushPromises()
    }
    const media = (seq: number, format: string, durationMs: number) => ({
      id: `m${seq}`, type: 'screen.media', version: 1, seq, occurredAt: '', source: 'twitch',
      payload: { url: '/media/m1', format, position: 'bottom_right', volume: 40, durationMs },
    })
    await send({ type: 'snapshot', version: 1, seq: 0, payload: {} })
    await send(media(1, 'webm', 3000))
    const shown = wrapper.get('[data-media]')
    expect(shown.classes()).toContain('at-bottom_right')
    const video = shown.get('video').element as HTMLVideoElement
    expect(video.volume).toBeCloseTo(0.4)
    // jsdom has no media loading: only that the video lets go of its file is checked.
    const load = vi.spyOn(video, 'load').mockImplementation(() => {})
    await vi.advanceTimersByTimeAsync(3000)
    expect(wrapper.find('[data-media]').exists()).toBe(false)
    expect(video.hasAttribute('src')).toBe(false)
    expect(load).toHaveBeenCalled()

    // The same video again starts from the beginning, in a new element.
    await send(media(2, 'webm', 3000))
    const first = wrapper.get('[data-media] video').element as HTMLVideoElement
    vi.spyOn(first, 'load').mockImplementation(() => {})
    await send(media(3, 'webm', 3000))
    expect(wrapper.get('[data-media] video').element).not.toBe(first)
    await vi.advanceTimersByTimeAsync(3000)

    // A GIF in a video's place: the video lets go of its file too.
    await send(media(4, 'webm', 3000))
    const next = wrapper.get('[data-media] video').element as HTMLVideoElement
    const nextLoad = vi.spyOn(next, 'load').mockImplementation(() => {})
    await send(media(5, 'gif', 5000))
    expect(next.hasAttribute('src')).toBe(false)
    expect(nextLoad).toHaveBeenCalled()
    expect(wrapper.get('[data-media] img').attributes('src')).toBe('/media/m1')
    await send({ type: 'presentation.skipped', id: 'k', version: 1, seq: 6, occurredAt: '', source: 'system', payload: { stage: 'alerts' } })
    expect(wrapper.find('[data-media]').exists()).toBe(false)
    wrapper.unmount()
  })

  it('in preview, takes only messages from the parent on the same origin', async () => {
    const wrapper = preview()
    loads[0].release('a')
    post(alert(1), { origin: 'http://evil.example' })
    post(alert(2), { source: null })
    await flushPromises()
    expect(titles()).toEqual([])
    post(alert(3))
    await flushPromises()
    expect(titles()).toEqual([t('alerts.text.raid', { name: 'R3', viewers: 3 })])
    wrapper.unmount()
  })

  it('an alert arriving while a template change supersedes a load still plays, in the newest template', async () => {
    const wrapper = preview()
    post(changed) // the first load is superseded before it finishes
    post(alert(1))
    loads[0].release('old')
    await flushPromises()
    expect(titles()).toEqual([])
    loads[1].release('new')
    await flushPromises()
    expect(document.querySelectorAll('.new [data-field="title"]')).toHaveLength(1)
    expect(document.querySelector('.old')).toBeNull()
    wrapper.unmount()
  })

  it('under reduced motion a preview keeps the alert on screen instead of replaying it', async () => {
    vi.useFakeTimers()
    vi.stubGlobal('matchMedia', () => ({ matches: true }))
    const wrapper = preview()
    loads[0].release('old')
    post(alert(1, 6000))
    await flushPromises()
    vi.advanceTimersByTime(6100)
    expect(titles()).toHaveLength(1)
    post(changed)
    loads[1].release('new')
    await flushPromises()
    expect(document.querySelectorAll('.new [data-field="title"]')).toHaveLength(1)
    wrapper.unmount()
  })

  it('an alert on screen carries on in a new template for the rest of its time', async () => {
    vi.useFakeTimers()
    const wrapper = preview()
    loads[0].release('old')
    post(alert(1, 6000))
    await flushPromises()
    expect(titles()).toEqual([t('alerts.text.raid', { name: 'R1', viewers: 1 })])

    vi.advanceTimersByTime(2000)
    post(changed)
    loads[1].release('new')
    await flushPromises()
    const shown = document.querySelector<HTMLElement>('.new [data-kind]')!
    expect(shown.textContent).toBe(t('alerts.text.raid', { name: 'R1', viewers: 1 }))
    expect(shown.style.getPropertyValue('--duration')).toBe('4000ms')
    expect(document.querySelector('.old')).toBeNull()

    vi.advanceTimersByTime(4000)
    expect(titles()).toEqual([])
    wrapper.unmount()
  })
})
