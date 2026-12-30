// Style packs: other ways to draw one part (a look) and more effects, imported for every template to pick from. The part
// stays the template's: its place, size, data and the moment a stamp lands. A look only draws what is inside it, in a
// shadow root, so its CSS reaches nothing else and the extra CSS does not reach into it.
// The packs here are the prototype's own, so `lookHtml` joins their CSS and markup into one text. A real import must not:
// CSS that closes the <style> and the <template> would get out (docs/design/overlay-templates.md, 樣式包).
import { reactive } from 'vue'
import type { Effect } from './effects'
import type { Val, Var } from './model'
import { SAMPLE_PACKS } from './samplePacks'

/** The parts a pack can draw. */
export type LookPart = 'avatar' | 'stamps'
/** What it draws of them: the avatar, a slot still empty, a slot with its stamp. `<slot>` is where the picture or the number goes. */
type Piece = 'avatar' | 'empty' | 'stamp'
export interface Look {
  id: string
  name: string
  for: LookPart
  vars: (Omit<Var, 'when'> & { def: Val })[]
  html: Partial<Record<Piece, string>>
  css: string
}
export interface Pack {
  id: string
  name: string
  looks: Look[]
  effects: Effect[]
}

/** The packs imported, by id, newest last. A template that uses one keeps its own copy in the app, so removing a pack
 *  takes it off the lists only: here `lookOfPack` and `packEffects` go on knowing every sample. */
export const imported = reactive<string[]>([])
export const packOf = (id: string) => SAMPLE_PACKS.find((p) => p.id === id)!

const named = (pack: Pack, name: string) => `${name}（${pack.name}）`
/** Ids are `<pack>:<id>` and settings `<pack>:<look>.<name>`, so two packs never share one. */
const LOOKS = SAMPLE_PACKS.flatMap((pack) =>
  pack.looks.map((look) => {
    const id = `${pack.id}:${look.id}`
    return { ...look, id, pack: pack.id, name: named(pack, look.name), vars: look.vars.map((v) => ({ ...v, css: `--v-${v.k}`, k: `${id}.${v.k}` })) }
  }),
)
export type PackLook = (typeof LOOKS)[number]
export const packEffects = SAMPLE_PACKS.flatMap((pack) => pack.effects.map((e) => ({ ...e, id: `${pack.id}:${e.id}`, pack: pack.id, name: named(pack, e.name) })))

export const lookOfPack = (id: unknown) => LOOKS.find((l) => l.id === id)
/** The looks to offer for a part: the imported ones, and the one in use even after its pack was removed. */
export const looksFor = (part: string, now: unknown) => LOOKS.filter((l) => l.for === part && (imported.includes(l.pack) || l.id === now))

const cssValue = (value: Val, unit = '') => (typeof value === 'boolean' ? String(Number(value)) : typeof value === 'number' ? `${value}${unit}` : value)
/** The look's settings as the custom properties its CSS reads. */
export const lookVars = (look: PackLook, vals: Record<string, Val>) => look.vars.map((v) => `${v.css}:${cssValue(vals[v.k] ?? v.def, v.unit)}`).join(';')

const BASE = `*,::before,::after{box-sizing:border-box}::slotted(*){position:absolute;inset:0;display:grid;place-items:center}@media (prefers-reduced-motion:reduce){*,::before,::after{animation:none!important}}`
/** One piece of a look; frame.js moves the <template> into the shadow root. `inner` goes where its `<slot>` is. */
export const lookHtml = (look: PackLook, piece: Piece, inner = '') => `<span class="lk"><template data-look><style>${BASE}${look.css}</style>${look.html[piece] ?? ''}</template>${inner}</span>`
