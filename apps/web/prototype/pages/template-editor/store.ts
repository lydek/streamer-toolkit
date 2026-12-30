// The streamer's template library and each template's draft, shared by the cards on the settings pages and the editor.
// Memory only, like the rest of the prototype: a reload starts over.
import { reactive } from 'vue'
import type { Effects } from './effects'
import { t } from './i18n'
import { type Adv, BLANK, type Box, type Entry, KINDS, type Kind, type Layer, type Point, TEMPLATES, type Val, type Variant, type WordKind, whyNot } from './model'

export const clone = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T

/** What a version, undo and redo keep. */
export interface Snap {
  vals: Record<string, Val>
  pos: Record<string, Box>
  off: Record<string, Point>
  hide: Record<string, boolean>
  layers: Layer[]
  lbase: Record<string, Box>
  files: string[]
  fonts: string[]
  style: Record<string, Adv>
  variants: Record<string, Variant>
  effects: Effects
  css: string
}
export interface Sel {
  t: 'p' | 'l'
  id: string
}
export interface Draft extends Snap {
  key: string
  kind: Kind
  name: string
  builtin: boolean
  errors: boolean
  tall: boolean
  dirty: boolean
  /** Where 「重設位置」 goes back to. */
  base: Record<string, Box>
  sel: Sel | null
  undo: Snap[]
  redo: Snap[]
  cur: Snap
  origin: Snap
  hist: { at: string; snap: Snap }[]
  pending: boolean
  sample: string
  /** Which stamp a new check-in puts down in the preview. */
  stampAt?: number
  margin: number
  role: string
  roleOpen: boolean
  advOpen: boolean
  assetOpen: boolean
  wordKind: string
}

export const library = reactive({
  entries: clone(TEMPLATES),
  order: Object.keys(TEMPLATES),
  drafts: {} as Record<string, Draft>,
  /** The default template of each overlay; scenes may name another with `?template=<id>`. */
  defaults: { chat: 'chat:default', alerts: 'alerts:default', checkin: 'checkin:clean' } as Record<Kind, string>,
  /** The template of an alert kind that does not use the default; a scene's `?template=<id>` wins over it. */
  alertKinds: {} as Record<string, string>,
})

/** The wording the streamer typed; a kind left out uses the built-in text. */
export const words = reactive<Record<WordKind, Record<string, string>>>({ alerts: {}, chat: {} })
/** Which events the OBS chat shows (the chat settings decide). */
export const chatEvents = reactive<Record<string, boolean>>({ follow: false, sub: false, raid: false, redeem: false })
/** What the check-in card says and its stamps per row, set in the editor and shared by every card template; `repeat` is set on 卡片樣式; `slots` is a check-in rule (打卡規則). */
export const cardContent = reactive({ title: t('templateEditor.card.title'), sub: t('templateEditor.card.sub'), cols: 5, slots: 10, repeat: 'show' })
/** The variables its two texts take, and which text each part of the card shows. */
export const CARD_FIELDS = ['觀眾', '章數', '次數', '格數']
export const cardText = (part: string) => (part === 'title' ? 'title' : 'sub')

export const kindOf = (key: string) => key.slice(0, key.indexOf(':')) as Kind
/** The template the editor's address (`?t=`) names; one that is gone (a copy, after a reload) opens the default of its kind. */
export function wantedKey(t: unknown) {
  if (typeof t !== 'string') return library.defaults.chat
  if (Object.hasOwn(library.entries, t)) return t
  const kind = kindOf(t)
  return Object.hasOwn(library.defaults, kind) ? library.defaults[kind] : library.defaults.chat
}
/** The page an address counts as in the navigation: the editor belongs to the page its template is picked on. */
export const navPath = (route: { path: string; query: Record<string, unknown> }) => (route.path === '/template-editor' ? KINDS[kindOf(wantedKey(route.query.t))].from : route.path)
export const keysOf = (kind: Kind) => library.order.filter((key) => kindOf(key) === kind)
export const nameOfTemplate = (key: string) => library.drafts[key]?.name ?? library.entries[key]?.name ?? ''
/** 「X的副本」, then 「X的副本 2」, 「X的副本 3」: a copy of a copy counts on from the same X. */
export function copyName(name: string, taken: string[]) {
  const suffix = t('templateEditor.copy.suffix')
  const from = name.replace(new RegExp(`(?: ?${suffix}(?: \\d+)?)+$`), '') || name
  const first = `${from}${/[A-Za-z0-9]$/.test(from) ? ' ' : ''}${suffix}`
  let out = first
  for (let n = 2; taken.includes(out); n++) out = `${first} ${n}`
  return out
}
export const copyOf = (kind: Kind, name: string) => copyName(name, keysOf(kind).map(nameOfTemplate))
export const urlToast = (name: string, fresh: boolean) =>
  fresh
    ? { severity: 'info', summary: t('templateEditor.toast.urlFresh', { name }), life: 5000 }
    : { severity: 'success', summary: t('templateEditor.toast.urlCopied', { name }), life: 5000 }

export function newKey(kind: Kind) {
  let n = 1
  while (library.entries[`${kind}:copy${n}`]) n++
  return `${kind}:copy${n}`
}

export const today = () => t('templateEditor.today', { time: new Date().toTimeString().slice(0, 5) })

/** Adds a template to the library, next to the one it was made from. What it starts as is its first version, which
 *  nothing in OBS uses yet, unless it could not be applied. */
export function add(key: string, entry: Entry, after: string) {
  library.entries[key] = { ...entry, at: today(), fresh: !!whyNot(entry) }
  const at = library.order.indexOf(after)
  library.order.splice(at < 0 ? library.order.length : at + 1, 0, key)
}

export const snap = (s: Snap): Snap =>
  clone({ vals: s.vals, pos: s.pos, off: s.off, hide: s.hide, layers: s.layers, lbase: s.lbase, files: s.files, fonts: s.fonts, style: s.style, variants: s.variants, effects: s.effects, css: s.css })

function build(key: string): Draft {
  const entry = library.entries[key]!
  const k = KINDS[kindOf(key)]
  const layers = clone(entry.layers ?? [])
  const state: Snap = clone({
    vals: { ...k.defaults, ...entry.v },
    pos: { ...k.pos, ...entry.pos },
    off: entry.off ?? {},
    hide: entry.hide ?? {},
    layers,
    lbase: { ...Object.fromEntries(layers.map((l) => [l.id, { x: l.x, y: l.y, w: l.w, h: l.h }])), ...entry.lbase },
    files: [...new Set([...k.files, ...(entry.files ?? [])])],
    fonts: entry.fonts ?? [],
    style: entry.style ?? {},
    variants: entry.variants ?? {},
    effects: entry.effects ?? k.effects ?? {},
    css: entry.css ?? '',
  })
  return {
    ...clone(state),
    key,
    kind: kindOf(key),
    name: entry.name,
    builtin: !!entry.builtin,
    errors: !!entry.errors,
    tall: !!entry.tall,
    dirty: !!(entry.errors || entry.fresh),
    base: clone(state.pos),
    sel: null,
    undo: [],
    redo: [],
    cur: state,
    origin: state,
    // A file broken later leaves what OBS shows as it was.
    hist: entry.builtin || entry.fresh ? [] : [{ at: entry.at ?? '12/05 22:03', snap: clone(state) }],
    pending: false,
    sample: k.samples[0]![0],
    margin: Math.round(k.w / 40),
    role: 'moderator',
    roleOpen: false,
    advOpen: false,
    assetOpen: false,
    wordKind: 'follow',
  }
}

/** The template's draft; each keeps its own while the app is open. */
export function draftOf(key: string): Draft {
  library.drafts[key] ??= build(key)
  return library.drafts[key]!
}

/** A draft to look at only (a card's thumbnail): never stored, so drawing a card changes nothing. */
export const lookOf = (key: string): Draft => library.drafts[key] ?? build(key)

/** What OBS shows of a template: the version applied last. None while it could not be applied from the start. */
export function shownOf(key: string): Draft | undefined {
  const st = lookOf(key)
  const last = st.hist[st.hist.length - 1]
  return last ? { ...st, ...last.snap } : st.builtin ? st : undefined
}

/** Copies what the source has now, its draft included. */
export function duplicate(from: string, name: string) {
  const key = newKey(kindOf(from))
  const s = library.drafts[from]
  const entry: Entry = s
    ? { name, errors: s.errors, tall: s.tall, v: clone(s.vals), pos: clone(s.pos), off: clone(s.off), hide: clone(s.hide), layers: clone(s.layers), files: [...s.files], fonts: [...s.fonts], lbase: clone(s.lbase), style: clone(s.style), variants: clone(s.variants), effects: clone(s.effects), css: s.css }
    : { ...clone(library.entries[from]!), name, builtin: false }
  add(key, entry, from)
  return key
}

export function blank(kind: Kind, name: string) {
  const key = newKey(kind)
  add(key, { name, v: { ...BLANK[kind] } }, keysOf(kind)[0]!)
  return key
}

export function setAlertTemplate(kind: string, key?: string) {
  if (key) library.alertKinds[kind] = key
  else delete library.alertKinds[kind]
}
export const alertKindsOf = (key: string) => Object.keys(library.alertKinds).filter((kind) => library.alertKinds[kind] === key)

/** The alert kinds that used it go back to the default. */
export function remove(key: string) {
  for (const kind of alertKindsOf(key)) setAlertTemplate(kind)
  delete library.entries[key]
  delete library.drafts[key]
  library.order.splice(library.order.indexOf(key), 1)
}
