// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { EFFECTS, MOMENTS, WHOLE, effectOf, effectsFor, momentsOf, webFrames } from './effects'
import { KINDS, TEMPLATES } from './model'
import { scene } from './render'
import { clone, kindOf, lookOf, words } from './store'

it.each(EFFECTS.map((e) => [e.name, e] as const))('%s ends where the part rests', (_, e) => {
  expect(e.frames[0]!.at).toBe(0)
  expect(e.frames.at(-1)).toEqual({ at: 100 })
  // A loop starts there too, or it would jump each time round.
  if (e.for.includes('loop')) expect(e.frames[0]).toEqual({ at: 0 })
  expect(webFrames(e).at(-1)).toMatchObject({ offset: 1, transform: 'translate(0%, 0%) rotate(0deg) scale(1)' })
  expect(webFrames(e).at(-1)).not.toHaveProperty('opacity')
})

it('has effects to pick for every moment', () => {
  for (const moment of MOMENTS) expect(effectsFor(moment).length).toBeGreaterThan(1)
})

it.each([...Object.entries(KINDS).map(([kind, k]) => [kind, kind, k.effects] as const), ...Object.entries(TEMPLATES).map(([key, e]) => [key, kindOf(key), e.effects] as const)])(
  '%s starts with effects its parts can have',
  (_, kind, effects = {}) => {
    for (const [key, moments] of Object.entries(effects)) {
      for (const [moment, fx] of Object.entries(moments)) {
        expect(momentsOf(kind as keyof typeof KINDS, key)).toContain(moment)
        expect(effectOf(fx.use)?.for).toContain(moment)
      }
    }
  },
)

it('plays the leave effect backwards and after everything else', () => {
  const draft = clone(lookOf('alerts:default'))
  draft.effects = { 'p:card': { leave: { use: 'slide', ms: 300, delay: 100 }, enter: { use: 'pop', ms: 500, delay: 0 } } }
  const { effects } = scene(draft)
  expect(effects.map((e) => [e.moment, e.timing.direction])).toEqual([['enter', 'normal'], ['leave', 'reverse']])
  expect(effects[1]).toMatchObject({ query: '[data-part="card"]', timing: { duration: 300, delay: 100 } })
})

it('moves the layers along with the whole template', () => {
  const { html, effects } = scene(clone(lookOf('checkin:sakura')))
  const box = document.createElement('div')
  box.innerHTML = html
  const whole = box.querySelector(effects.find((e) => e.key === WHOLE)!.query)!
  expect(whole.querySelector('.te-fill')).not.toBeNull()
  expect(whole.querySelector('[data-layer]')).not.toBeNull()
})

it('lets the slots come and go only with their card', () => {
  expect(momentsOf('checkin', 'p:stamps')).toEqual(['loop', 'stamp'])
  expect(momentsOf('checkin', WHOLE)).toEqual(['enter', 'loop', 'leave'])
})

it('lets only what is on no card leave by itself', () => {
  const leaves = (kind: 'checkin' | 'alerts') => [WHOLE, ...KINDS[kind].parts.map((p) => `p:${p.id}`), 'l:1'].filter((key) => momentsOf(kind, key).includes('leave'))
  expect(leaves('checkin')).toEqual([WHOLE])
  expect(leaves('alerts')).toEqual(['p:card', 'l:1'])
})

it('draws the name in an alert as a box an effect can move', () => {
  words.alerts.subscribe = '{user}'
  const box = document.createElement('div')
  box.innerHTML = scene({ ...lookOf('alerts:default'), sample: 'subscribe' }).html
  expect(box.querySelector<HTMLElement>('[data-part="title-name"]')!.style.display).toBe('inline-block')
})
