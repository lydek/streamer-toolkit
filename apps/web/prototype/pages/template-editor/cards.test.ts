// @vitest-environment jsdom
import { afterEach, expect, it } from 'vitest'
import { DESIGNS, cardNumbers, frameHtml, inkOn, stampFit } from './cards'
import { KINDS } from './model'
import { scene } from './render'
import { cardContent, keysOf, library, lookOf } from './store'

const start = { ...cardContent }
afterEach(() => void Object.assign(cardContent, start))
const draw = (key: string, sample: string) => {
  const box = document.createElement('div')
  box.innerHTML = scene({ ...lookOf(key), sample }).html
  return box
}
const designed = keysOf('checkin').filter((key) => lookOf(key).vals.design)

it('draws a design for every built-in card', () => {
  const builtin = keysOf('checkin').filter((key) => library.entries[key]!.builtin)
  expect(designed).toEqual(builtin)
  for (const key of designed) expect(DESIGNS).toHaveProperty(String(lookOf(key).vals.design))
})

it.each(designed)('%s shows as many slots as the rules say, and only a new stamp moves', (key) => {
  cardContent.slots = 20
  expect(draw(key, 'new').querySelectorAll('.tc-slots > i')).toHaveLength(20)
  expect(draw(key, 'new').querySelectorAll('.tc-slots > .on')).toHaveLength(14)
  expect(draw(key, 'new').querySelectorAll('[data-latest]')).toHaveLength(1)
  // The slot under the new stamp keeps its number, to show until the stamp lands.
  expect(draw(key, 'new').querySelector('.on > [data-empty]')!.textContent).toBe(key === 'checkin:bar' ? '' : '14')
  expect(draw(key, 'rep').querySelectorAll('[data-latest], [data-empty]')).toHaveLength(0)
  expect(draw(key, 'full').querySelectorAll('.tc-slots > .on')).toHaveLength(20)
  // 集滿 comes down on its own, after the last stamp.
  expect(draw(key, 'full').querySelector('[data-full]')!.textContent).toBe('集滿！')
  expect(draw(key, 'new').querySelectorAll('[data-full], [data-full-edge]')).toHaveLength(0)
})

it('puts down the stamp picked in the preview, and the last one fills the card', () => {
  const st = { ...lookOf('checkin:cafe'), sample: 'new' }
  expect(cardNumbers({ ...st, stampAt: 3 })).toMatchObject({ stamped: 3, full: false })
  expect(cardNumbers({ ...st, stampAt: 10 })).toMatchObject({ stamped: 10, full: true })
  // Fewer slots since, and none picked.
  cardContent.slots = 5
  expect(cardNumbers({ ...st, stampAt: 10 }).stamped).toBe(5)
  expect(cardNumbers({ ...st, stampAt: undefined }).stamped).toBe(4)
})

it.each(keysOf('checkin'))('%s counts up only with a new stamp', (key) => {
  cardContent.sub = '<b>#章數# / #次數#'
  const look = lookOf(key)
  const card = (sample: string) => {
    const box = document.createElement('div')
    box.innerHTML = scene({ ...look, sample, vals: { ...look.vals, descOn: true } }).html
    return box
  }
  const count = (part: string, which: string) => [...card('new').querySelectorAll(`[data-part="${part}"] [data-${which}]`)].map((e) => e.textContent)
  expect(count('desc', 'before')).toEqual(['6', '46'])
  expect(count('desc', 'after')).toEqual(['7', '47'])
  expect(card('rep').querySelector('[data-part="desc"]')!.textContent).toBe('<b>7 / 47')
  expect(card('rep').querySelectorAll('[data-before], [data-after]')).toHaveLength(0)
  // The designed cards say how many stamps there are on their own too.
  if (look.vals.design) expect([count('plus', 'before'), count('plus', 'after')]).toEqual([['6'], ['7']])
})

it('fits the stamps in their room for every number of slots and per-row', () => {
  const rooms = Object.entries(DESIGNS).flatMap(([id, { room }]) => (id === 'bar' ? [] : [0, 24, 180, 200].flatMap((avatar) => [0, 62, 147].map((name) => room(avatar, name)))))
  for (const room of rooms) {
    for (let slots = 1; slots <= 100; slots++) {
      for (let cols = 1; cols <= Math.min(slots, 10); cols++) {
        const { size, gap } = stampFit(slots, cols, room)
        const rows = Math.ceil(slots / cols)
        expect(size).toBeGreaterThan(0)
        expect(rows * size + (rows - 1) * gap).toBeLessThanOrEqual(room.h + 0.001)
        expect(cols * size + (cols - 1) * gap).toBeLessThanOrEqual(room.w + 0.001)
      }
    }
  }
})

/** How wide and high the stamps of a drawn card are, in px of the 800 × 400 card. */
function stampsOf(key: string, vals: Record<string, number>, slots: number, cols: number) {
  Object.assign(cardContent, { slots, cols })
  const look = lookOf(key)
  const { html } = scene({ ...look, sample: 'rep', vals: { ...look.vals, descOn: true, ...vals } })
  const size = Number(/--size:([\d.]+)cqw/.exec(html)![1]) * 8
  const gap = Number(/(?:--|;)gap:([\d.]+)cqw[^>]*">(?=<i)/.exec(html)![1]) * 8
  const rows = Math.ceil(slots / cols)
  return { w: cols * size + (cols - 1) * gap, h: rows * size + (rows - 1) * gap }
}

it.each([
  ['checkin:night', 330 - 200],
  ['checkin:cafe', 314 - 200],
])('%s keeps the stamps under the largest avatar on the card', (key, room) => {
  expect(stampsOf(key, { avatarSize: 200 }, 50, 10).h).toBeLessThanOrEqual(room + 0.1)
})

it('keeps the stamps of the sticker card beside the largest avatar', () => {
  expect(stampsOf('checkin:sticker', { avatarSize: 200 }, 10, 10).w).toBeLessThanOrEqual(514 + 0.1)
})

// The room left under two lines of the largest title and the description.
it.each([
  ['checkin:night', 330 - 167],
  ['checkin:clean', 333 - 147],
  ['checkin:cafe', 321 - 147],
  ['checkin:sticker', 308 - 147],
])('%s keeps the stamps clear of the largest title', (key, room) => {
  expect(stampsOf(key, { titleSize: 48 }, 50, 10).h).toBeLessThanOrEqual(room + 0.1)
})

it.each(designed)('%s has each movable part once, also when full', (key) => {
  const ids = [...draw(key, 'full').querySelectorAll<HTMLElement>('[data-part]')].map((e) => e.dataset.part)
  expect(ids).toEqual([...new Set(ids)])
})

it('holds the +1 of a card without a count back until the stamp is down', () => {
  const plus = (sample: string) => draw('checkin:night', sample).querySelector('[data-part="plus"]')!
  expect(plus('new').matches('[data-after]')).toBe(true)
  expect(plus('full').matches('[data-full]:not([data-after])')).toBe(true)
  expect(plus('rep').matches('[data-after], [data-full]')).toBe(false)
})

it.each(designed)('%s keeps a typed title as text', (key) => {
  cardContent.title = '<img src=x onerror=alert(1)>'
  const card = draw(key, 'new')
  expect(card.querySelector('img')).toBeNull()
  expect(card.querySelector('[data-part="title"]')!.textContent).toBe(cardContent.title)
})

it.each(designed)('%s keeps the stamp color under a stamp image', (key) => {
  const look = lookOf(key)
  const { html } = scene({ ...look, sample: 'new', vals: { ...look.vals, stampImg: 'paw.png' } })
  // The shorthand would reset the color the design's own rule sets.
  expect(html).toMatch(/class="tc-stamp"[^>]* style="rotate:[^;]*;background-image:/)
})

it.each(['chat:bubble', 'checkin:night', ...designed])('%s draws the avatar in its shape, with a frame only once one is picked', (key) => {
  const look = lookOf(key)
  const avatar = (vals: Record<string, string | number>) => {
    const box = document.createElement('div')
    box.innerHTML = scene({ ...look, vals: { ...look.vals, avatarOn: true, ...vals } }).html
    return box.querySelector<HTMLElement>('[data-part="avatar"]')!
  }
  expect(avatar({}).style.borderRadius).toBe('50%')
  expect(avatar({}).querySelector('.av-frame')).toBeNull()
  const framed = avatar({ avatarShape: 'rounded', avatarFrame: 'cat-frame.png', avatarFrameSize: 150 })
  expect(framed.style.borderRadius).toBe('22%')
  expect(framed.classList).toContain('framed')
  expect(framed.querySelector<HTMLElement>('.av-frame')!.style.inset).toBe('-25%')
})

it.each(['checkin:night', ...designed])('%s frames every slot, empty or stamped, except the thin line of the bar', (key) => {
  const look = lookOf(key)
  const frames = (vals: Record<string, string | number>) => {
    const box = document.createElement('div')
    box.innerHTML = scene({ ...look, sample: 'new', vals: { ...look.vals, ...vals } }).html
    return box.querySelectorAll('[data-part="stamps"] > i > .av-frame').length
  }
  expect(frames({})).toBe(0)
  expect(frames({ stampFrame: 'cat-frame.png' })).toBe(key === 'checkin:bar' ? 0 : cardContent.slots)
})

it('lays a frame with a see-through middle over the whole, and draws any other as a ring in the same shape', () => {
  const span = (file: string, size: number, shape: string) => {
    const box = document.createElement('div')
    box.innerHTML = frameHtml(file, size, shape)
    return box.querySelector<HTMLElement>('.av-frame')
  }
  expect(span('', 115, 'circle')).toBeNull()
  expect(span('cat-frame.png', 150, 'square')!.className).toBe('av-frame')
  const ring = span('night.png', 120, 'rounded')!
  expect(ring.className).toBe('av-frame ring')
  // 10% out on each side and 3% in: what it frames stays in view.
  expect([ring.style.inset, ring.style.padding]).toEqual(['-10%', '13%'])
  // 22% of the slot and the 10% around it, on a ring 120% as wide.
  expect(ring.style.borderRadius).toBe('26.67%')
  expect(span('night.png', 120, 'circle')!.style.borderRadius).toBe('50%')
  expect(parseFloat(span('night.png', 100, 'square')!.style.padding)).toBeGreaterThan(0)
})

it('offers the frame of the stamps only where it shows, and its size once one is picked', () => {
  const offered = (vals: Record<string, string>) =>
    KINDS.checkin.parts.find((p) => p.id === 'stamps')!.vars.filter((d) => !d.when || d.when(vals)).map((d) => d.k)
  expect(offered({ design: 'cafe', stampFrame: '' })).toEqual(['stampColor', 'stampImg', 'stampShape', 'stampFrame'])
  expect(offered({ design: '', stampFrame: 'cat-frame.png' })).toContain('stampFrameSize')
  expect(offered({ design: 'bar', stampFrame: 'cat-frame.png' })).toEqual(['stampColor', 'stampImg', 'stampShape'])
})

it('picks the ink that reads on a stamp color', () => {
  expect(inkOn('#ffc94d')).toBe('#17202b')
  expect(inkOn('#4a1530')).toBe('#ffffff')
})
