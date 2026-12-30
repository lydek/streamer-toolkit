// @vitest-environment jsdom
import { afterEach, expect, it } from 'vitest'
import { effectOf, effectsFor, webFrames } from './effects'
import { imported, looksFor, packEffects } from './packs'
import { scene } from './render'
import { SAMPLE_PACKS } from './samplePacks'
import { cardContent, keysOf, lookOf } from './store'

afterEach(() => void imported.splice(0))

const draw = (key: string, vals: Record<string, string | number | boolean>) => {
  const look = lookOf(key)
  const box = document.createElement('div')
  box.innerHTML = scene({ ...look, sample: 'new', vals: { ...look.vals, avatarOn: true, ...vals } }).html
  return box
}

it('offers the looks and effects of imported packs only, and what is in use after its pack is gone', () => {
  expect(looksFor('avatar', '')).toEqual([])
  expect(effectsFor('enter').some((e) => e.id === 'cat:hop')).toBe(false)
  imported.push('cat')
  expect(looksFor('avatar', '').map((l) => l.id)).toEqual(['cat:ears'])
  expect(looksFor('stamps', '').map((l) => l.id)).toEqual(['cat:paws'])
  expect(effectsFor('enter').some((e) => e.id === 'cat:hop')).toBe(true)
  imported.splice(0)
  expect(looksFor('avatar', 'cat:ears').map((l) => l.id)).toEqual(['cat:ears'])
  expect(effectsFor('enter', 'cat:hop').some((e) => e.id === 'cat:hop')).toBe(true)
  expect(effectOf('cat:hop')).toBeDefined()
})

it.each([...keysOf('checkin'), 'chat:default'])('%s draws a look inside its own part, with its settings', (key) => {
  const box = draw(key, { avatarLook: 'cat:ears', 'cat:ears.ear': '#112233', stampsLook: 'space:crystal' })
  const avatar = box.querySelector<HTMLElement>('[data-part="avatar"]')!
  expect(avatar.style.getPropertyValue('--v-ear')).toBe('#112233')
  expect(avatar.style.getPropertyValue('--v-wiggle')).toBe('1')
  expect(avatar.querySelector<HTMLTemplateElement>('template[data-look]')!.content.querySelector('slot')).not.toBeNull()
  if (key === 'chat:default') return
  // One for each slot, and the slot the newest stamp is about to land on.
  const slots = box.querySelectorAll('[data-part="stamps"] template[data-look]')
  expect(slots).toHaveLength(key === 'checkin:bar' ? 0 : cardContent.slots + 1)
  // The moment the stamp lands stays the template's.
  expect(box.querySelectorAll('[data-part="stamps"] [data-latest]')).toHaveLength(1)
  expect(box.querySelectorAll('[data-part="stamps"] [data-empty]')).toHaveLength(1)
})

it('has sample packs in the form an import accepts: a place for the avatar, no scripts, effects that end at rest', () => {
  for (const look of SAMPLE_PACKS.flatMap((p) => p.looks)) {
    if (look.for === 'avatar') expect(look.html.avatar).toContain('<slot>')
    else expect(Object.keys(look.html).sort()).toEqual(['empty', 'stamp'])
    expect(Object.values(look.html).join('')).not.toMatch(/<script|\son\w+=/i)
  }
  for (const e of packEffects) expect(webFrames(e).at(-1)).toMatchObject({ offset: 1, transform: 'translate(0%, 0%) rotate(0deg) scale(1)' })
})
