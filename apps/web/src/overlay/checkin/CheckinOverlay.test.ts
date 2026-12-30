// @vitest-environment jsdom
import { flushPromises, mount } from '@vue/test-utils'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { i18n } from '../../i18n'
import CheckinOverlay from './CheckinOverlay.vue'
import { twitchImage } from './checkin'

const played = vi.hoisted(() => [] as [string, number][])
const timelines = vi.hoisted(() => [] as unknown[][])
const silenced = vi.hoisted(() => vi.fn())
vi.mock('../sound', () => ({
  playSound: (url: string, volume: number) => played.push([url, volume]),
  playTimeline: (points: unknown[]) => timelines.push(points),
  stopSounds: silenced,
}))

const AVATAR = 'https://static-cdn.jtvnw.net/jtv_user_pictures/x-profile_image-300x300.png'

function stamped(seq: number, over: Record<string, unknown> = {}) {
  return {
    id: `e${seq}`,
    type: 'checkin.stamped' as const,
    version: 1,
    seq,
    occurredAt: '2026-11-16T10:00:00.000Z',
    source: 'twitch' as const,
    payload: {
      userName: 'Ann',
      avatarUrl: AVATAR,
      stamps: 3,
      slots: 10,
      total: 13,
      full: false,
      durationMs: 5000,
      sound: null,
      ...over,
    },
  }
}

beforeEach(() => {
  vi.useFakeTimers()
  vi.stubGlobal('WebSocket', class {
    close() {}
  })
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

describe('CheckinOverlay', () => {
  it('updates a preview’s card in place for the same message id, and plays it anew for a new one', async () => {
    history.replaceState(null, '', '?preview')
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    history.replaceState(null, '', location.pathname)
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive(stamped(1, { title: 'Before' }))
    await nextTick()
    const first = wrapper.get('[data-checkin-card]').element

    vm.receive({ ...stamped(2, { title: 'After' }), id: 'e1' })
    await nextTick()
    expect(wrapper.get('[data-checkin-card]').element).toBe(first)
    expect(wrapper.get('.name').text()).toBe('After')

    vm.receive(stamped(3, { title: 'After' }))
    await nextTick()
    expect(wrapper.get('[data-checkin-card]').element).not.toBe(first)
    wrapper.unmount()
  })

  it('shows a card as text for its duration, then hides it', async () => {
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive({ type: 'snapshot', version: 1, seq: 4, payload: {} })
    vm.receive(stamped(5, { userName: '<img src=x onerror=alert(1)>' }))
    await nextTick()
    const card = wrapper.get('[data-checkin-card]')
    expect(card.get('.name').text()).toBe('<img src=x onerror=alert(1)>')
    expect(card.findAll('img')).toHaveLength(1) // the avatar only
    expect(card.get('.avatar').attributes('src')).toBe(AVATAR)
    expect(card.findAll('.slots li.stamped')).toHaveLength(3)
    expect(card.findAll('.slots li')).toHaveLength(10)
    expect(card.classes()).not.toContain('full')

    vm.receive(stamped(5, { userName: 'Again' })) // an old seq is ignored
    await nextTick()
    expect(wrapper.get('.name').text()).toBe('<img src=x onerror=alert(1)>')

    vi.advanceTimersByTime(5000)
    await nextTick()
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(false)
  })

  it('shows the card style: texts as text, colors, row size, preset and only the Host’s own images', async () => {
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    vm.receive(
      stamped(2, {
        title: '<b>Ann</b> 打卡',
        description: '累計 13 次',
        style: {
          preset: 'journal',
          backgroundColor: '#fbf6ee',
          backgroundUrl: 'https://evil.example/x.png',
          stampColor: '#c0392b',
          stampUrl: '/checkin/0190a1b2-0000-7000-8000-000000000001.png',
          perRow: 5,
          animation: 'pop',
        },
      }),
    )
    await nextTick()
    const card = wrapper.get('[data-checkin-card]')
    expect(card.get('.name').text()).toBe('<b>Ann</b> 打卡')
    expect(card.find('.name b').exists()).toBe(false)
    expect(card.get('.total').text()).toBe('累計 13 次')
    expect(card.classes()).toEqual(expect.arrayContaining(['preset-journal', 'anim-pop']))
    const style = (card.element as HTMLElement).style
    expect(style.getPropertyValue('--per-row')).toBe('5')
    expect(style.getPropertyValue('--stamp')).toBe('#c0392b')
    expect(style.getPropertyValue('--card-image')).toBe('none')
    expect(style.getPropertyValue('--stamp-image')).toContain('/checkin/')
    // 手帳's paper is light, so its text is dark.
    expect(style.getPropertyValue('--card-fg')).toBe('#1f1a17')
  })

  // jsdom resolves no var() fallbacks: a card that sets its own colors is what keeps the theme's text color off it.
  it('takes its text colors from the card’s own background, readable whatever the theme', async () => {
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    const luminance = (hex: string) => {
      const full = hex.length === 4 ? hex.replace(/[0-9a-f]/gi, '$&$&') : hex
      const [r, g, b] = [1, 3, 5].map((i) => {
        const c = parseInt(full.slice(i, i + 2), 16) / 255
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
      })
      return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!
    }
    const contrast = (a: string, b: string) => {
      const [low, high] = [luminance(a), luminance(b)].sort((x, y) => x - y)
      return (high! + 0.05) / (low! + 0.05)
    }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: { 'screen.appearance': [{ payload: { theme: 'cream', textSize: 100 } }] } })
    const backgrounds = ['#000000', '#181624', '#6b6b6b', '#757575', '#767676', '#808080', '#a0a0a0', '#fbf6ee', '#ffffff']
    for (const [i, backgroundColor] of backgrounds.entries()) {
      const style = { preset: 'simple', backgroundColor, backgroundUrl: null, stampColor: '#d8b7ff', stampUrl: null, perRow: 10, animation: 'slide' }
      vm.receive(stamped(i + 2, { full: true, style }))
      await nextTick()
      const card = (wrapper.get('[data-checkin-card]').element as HTMLElement).style
      const text = card.getPropertyValue('--card-fg')
      // The banner is large bold text (3:1); without its own color it keeps the gold of the stylesheet.
      const banner = card.getPropertyValue('--card-banner') || '#ffd76a'
      expect(text, backgroundColor).not.toBe('')
      expect(contrast(text, backgroundColor), backgroundColor).toBeGreaterThanOrEqual(4.5)
      expect(contrast(banner, backgroundColor), backgroundColor).toBeGreaterThanOrEqual(3)
    }
    wrapper.unmount()
  })

  it('in preview, takes only messages from the parent on the same origin and keeps the card', async () => {
    const socket = vi.fn()
    vi.stubGlobal('WebSocket', socket)
    history.replaceState(null, '', '/overlay/checkin/?preview')
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    expect(socket).not.toHaveBeenCalled()
    const post = (data: unknown, init: MessageEventInit = {}) =>
      window.dispatchEvent(new MessageEvent('message', { data, source: window.parent, origin: location.origin, ...init }))
    post({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    post(stamped(2, { userName: 'Evil' }), { origin: 'https://evil.example' })
    post(stamped(3, { userName: 'Other' }), { source: null })
    await nextTick()
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(false)
    post(stamped(4, { title: '小魚' }))
    await nextTick()
    expect(wrapper.get('.name').text()).toBe('小魚')
    vi.advanceTimersByTime(60_000)
    await nextTick()
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(true)
    // The CSS leave animation waits for the duration too, so the card does not fade out either.
    expect(wrapper.get<HTMLElement>('[data-checkin-card]').element.style.getPropertyValue('--duration')).toBe('86400000ms')
    wrapper.unmount()
    history.replaceState(null, '', '/')
  })

  it('shows a pack’s card when the style names a pack, and the built-in card when the pack is gone', async () => {
    const PACK = '0190a1b2-0000-7000-8000-000000000001'
    const html =
      '<style>.pack-card { color: red }</style><div data-card-stage></div><template data-card><p class="pack-card" data-field="title"></p></template>'
    let gone = false
    vi.stubGlobal('fetch', vi.fn(async () => (gone ? new Response('', { status: 404 }) : new Response(html))))
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    const style = { preset: `pack:${PACK}`, backgroundColor: '#000000', backgroundUrl: null, stampColor: '#ffffff', stampUrl: null, perRow: 5, animation: 'none' }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    vm.receive(stamped(2, { title: 'Pack Ann', style }))
    await flushPromises()
    await flushPromises()
    await nextTick()
    expect(wrapper.find('.pack-card').text()).toBe('Pack Ann')
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(false)
    expect(vi.mocked(fetch).mock.calls[0][0].toString()).toContain(`/templates/checkin/${PACK}/index.html`)

    gone = true
    vm.receive(stamped(3, { title: 'Back to built-in', style }))
    await flushPromises()
    await flushPromises()
    await nextTick()
    expect(wrapper.find('.pack-card').exists()).toBe(false)
    expect(wrapper.get('[data-checkin-card] .name').text()).toBe('Back to built-in')
    expect(wrapper.get('[data-checkin-pack]').element.childElementCount, "the pack's styles are gone too").toBe(0)
  })

  it('shows an edited pack on the next card, and does not wait long for a stylesheet that never loads', async () => {
    const PACK = '0190a1b2-0000-7000-8000-000000000002'
    const pack = (cls: string) =>
      `<link rel="stylesheet" href="card.css"><div data-card-stage></div><template data-card><p class="${cls}" data-field="title"></p></template>`
    let html = pack('old-card')
    vi.stubGlobal('fetch', vi.fn(async () => new Response(html)))
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    const style = { preset: `pack:${PACK}`, backgroundColor: '#000000', backgroundUrl: null, stampColor: '#ffffff', stampUrl: null, perRow: 5, animation: 'none' }
    const settle = async () => {
      await flushPromises()
      await flushPromises()
      await nextTick()
    }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    vm.receive(stamped(2, { title: 'First', style }))
    await settle()
    // jsdom loads no stylesheets, so the card waits for the cap, then shows anyway.
    expect(wrapper.find('.old-card').exists()).toBe(false)
    vi.advanceTimersByTime(1000)
    await settle()
    expect(wrapper.get('.old-card').text()).toBe('First')

    html = pack('new-card')
    vm.receive(stamped(3, { title: 'Second', style }))
    await settle()
    expect(wrapper.find('.new-card').exists(), 'the edited pack waits for its stylesheets too').toBe(false)
    vi.advanceTimersByTime(1000)
    await settle()
    expect(wrapper.find('.old-card').exists()).toBe(false)
    expect(wrapper.get('.new-card').text()).toBe('Second')
    expect(wrapper.findAll('[data-checkin-pack] link'), 'only the new copy of the pack stays').toHaveLength(1)
    wrapper.unmount()
  })

  it('shows and plays nothing when unmounted while a pack is loading', async () => {
    played.length = 0
    const PACK = '0190a1b2-0000-7000-8000-000000000003'
    const html = '<div data-card-stage></div><template data-card><p class="pack-card" data-field="title"></p></template>'
    vi.stubGlobal('fetch', vi.fn(async () => new Response(html)))
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    const style = { preset: `pack:${PACK}`, backgroundColor: '#000000', backgroundUrl: null, stampColor: '#ffffff', stampUrl: null, perRow: 5, animation: 'none' }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    vm.receive(stamped(2, { style, sound: { url: '/sounds/s1', volume: 40 } }))
    wrapper.unmount()
    await flushPromises()
    await flushPromises()
    expect(played).toEqual([])
    expect(vi.getTimerCount(), 'no hide timer armed').toBe(0)
  })

  it('stops its sounds when unmounted', () => {
    silenced.mockClear()
    mount(CheckinOverlay, { global: { plugins: [i18n] } }).unmount()
    expect(silenced).toHaveBeenCalled()
  })

  it('takes the card away at once on 隱藏畫面卡片', async () => {
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive({ type: 'snapshot', version: 1, seq: 1, payload: {} })
    vm.receive(stamped(2))
    await nextTick()
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(true)
    vm.receive({ id: 'h', type: 'checkin.hidden', version: 1, seq: 3, occurredAt: '', source: 'system', payload: {} })
    await nextTick()
    expect(wrapper.find('[data-checkin-card]').exists()).toBe(false)
  })

  it('plays the card’s sound at its volume, and nothing without one', () => {
    played.length = 0
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive(stamped(1))
    vm.receive(stamped(2, { full: true, sound: { url: '/sounds/s1', volume: 40 } }))
    expect(played).toEqual([['/sounds/s1', 40]])
  })

  it('plays a combo on a full card as its whole timeline, with no single sound', () => {
    played.length = 0
    timelines.length = 0
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    const timeline = [
      { url: '/sounds/s1', atMs: 0, volume: 40 },
      { url: '/sounds/s2', atMs: 500, volume: 40 },
    ]
    vm.receive(stamped(1, { full: true, sound: { timeline, durationMs: 1500 } }))
    expect(timelines).toEqual([timeline])
    expect(played).toEqual([])
  })

  it('marks a full card and drops images from anywhere but Twitch', async () => {
    const wrapper = mount(CheckinOverlay, { global: { plugins: [i18n] } })
    const vm = wrapper.vm as unknown as { receive: (m: unknown) => void }
    vm.receive(stamped(1, { stamps: 10, full: true, avatarUrl: 'https://evil.example/x.png' }))
    await nextTick()
    const card = wrapper.get('[data-checkin-card]')
    expect(card.classes()).toContain('full')
    expect(card.text()).toContain(i18n.global.t('overlay.checkin.full'))
    expect(card.find('.avatar').exists()).toBe(false)
  })

  it('accepts only https images on static-cdn.jtvnw.net', () => {
    expect(twitchImage(AVATAR)).toBe(AVATAR)
    for (const bad of ['http://static-cdn.jtvnw.net/x', 'https://static-cdn.jtvnw.net.evil/x', 'javascript:alert(1)', 'nope']) {
      expect(twitchImage(bad), bad).toBeUndefined()
    }
  })
})
