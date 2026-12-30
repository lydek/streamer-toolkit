// Editing one template's draft: change, undo, versions, and moving or resizing what is on the canvas.
import { type Box, FONT_POOL, KINDS, type Layer, POOL, type Point } from './model'
import { t } from './i18n'
import { type Measured, keyOf, layerOf, nodeOf, partOf } from './render'
import { type Draft, type Sel, type Snap, add, clone, copyOf, library, newKey, snap, today } from './store'

export const MAX_LAYERS = 20
/** Applied versions each template keeps. */
export const HISTORY_LIMIT = 10
const UNDO_LIMIT = 50
const same = (a: Snap, b: Snap) => JSON.stringify(a) === JSON.stringify(b)
export const sameSel = (a: Sel | null, b: Sel | null) => (!a && !b) || !!(a && b && a.t === b.t && a.id === b.id)

const ticks = new WeakMap<Draft, ReturnType<typeof setTimeout>>()

export function commit(st: Draft) {
  clearTimeout(ticks.get(st))
  st.pending = false
  const now = snap(st)
  if (same(now, st.cur)) return
  st.undo = [...st.undo, st.cur].slice(-UNDO_LIMIT)
  st.redo = []
  st.cur = now
}

/** Every edit comes through here. The first one to a built-in template copies it: the copy is what changes. */
export function change(st: Draft) {
  if (st.builtin) {
    const from = st.key
    const to = newKey(st.kind)
    st.builtin = false
    st.name = copyOf(st.kind, st.name)
    add(to, { name: st.name }, from)
    st.hist = [{ at: today(), snap: clone(st.origin) }]
    library.drafts[to] = st
    // The editor follows the draft the moment its key changes, so the copy must be in place before this.
    st.key = to
    delete library.drafts[from]
  }
  st.dirty = true
  // A pause of 400 ms closes one undo step, so a whole drag or a run of typing is undone at once.
  st.pending = true
  clearTimeout(ticks.get(st))
  ticks.set(st, setTimeout(() => commit(st), 400))
}

/** Puts a saved state into the draft: version restore, discard, undo and redo all go through here. */
function load(st: Draft, from: Snap) {
  Object.assign(st, clone(from))
  if (st.sel?.t === 'l' && !layerOf(st, st.sel.id)) st.sel = null
  st.dirty = !st.hist.length || !same(st.hist[st.hist.length - 1]!.snap, snap(st))
}

/** A big jump is one undo step. */
export function jump(st: Draft, to: Snap) {
  commit(st)
  st.undo = [...st.undo, st.cur].slice(-UNDO_LIMIT)
  st.redo = []
  load(st, to)
  st.cur = snap(st)
}

export function step(st: Draft, direction: -1 | 1) {
  commit(st)
  const from = direction < 0 ? st.undo : st.redo
  const to = from.pop()
  if (!to) return
  ;(direction < 0 ? st.redo : st.undo).push(st.cur)
  load(st, to)
  st.cur = snap(st)
}

/** Back at a version that was applied, so with its files as they were then. */
export function mend(st: Draft) {
  st.errors = false
  delete library.entries[st.key]?.errors
}

export function applied(st: Draft) {
  mend(st)
  st.hist = [...st.hist, { at: today(), snap: snap(st) }].slice(-HISTORY_LIMIT)
  st.dirty = false
  delete library.entries[st.key]?.fresh
}

export function select(st: Draft, s: Sel | null) {
  // A part only some samples show (an alert's message): switch to a sample that has it.
  const need = s?.t === 'p' ? partOf(st, s.id).sample : undefined
  if (need) st.sample = need
  st.sel = s
}

export const movable = (st: Draft, s: Sel | null) => !!s && (s.t === 'l' || !!(partOf(st, s.id).move || partOf(st, s.id).nudge))
export const resizable = (st: Draft, s: Sel | null) => !!s && (s.t === 'l' || !!(partOf(st, s.id).move || partOf(st, s.id).size))
export const offOf = (st: Draft, id: string): Point => st.off[id] ?? { x: 0, y: 0 }
const clamp = (v: number, [a, b]: [number, number]) => Math.max(a, Math.min(b, v))

// The box of the card or a layer; text layers have no height of their own, so the rendered height counts.
export const boxOf = (st: Draft, s: Sel): Box => (s.t === 'l' ? layerOf(st, s.id) : st.pos[s.id]!)
export function heightOf(st: Draft, frame: Measured, s: Sel) {
  const b = boxOf(st, s)
  if (b.h != null && !(s.t === 'l' && layerOf(st, s.id).type === 'text')) return b.h
  const node = nodeOf(frame, s)
  return node ? Math.round((node.rect.h * KINDS[st.kind].w) / frame.width) : 0
}

export function setBox(st: Draft, frame: Measured, s: Sel, to: Box, resize = false) {
  const k = KINDS[st.kind]
  const min = Math.round(k.w / 20)
  const b = boxOf(st, s)
  const text = s.t === 'l' && layerOf(st, s.id).type === 'text'
  const p = { ...to }
  if (resize) {
    p.w = Math.min(p.w, k.w - p.x)
    if (!text) p.h = Math.min(p.h!, k.h - p.y)
  }
  b.w = Math.round(Math.min(k.w, Math.max(min, p.w)))
  if (!text) b.h = Math.round(Math.min(k.h, Math.max(min, p.h!)))
  // shortcut: a text layer's height is the last drawn one, so a new width that re-wraps it clamps y one change late.
  const h = text ? heightOf(st, frame, s) : b.h!
  b.x = Math.round(Math.min(k.w - b.w, Math.max(0, p.x)))
  b.y = Math.round(Math.min(Math.max(0, k.h - h), Math.max(0, p.y)))
  change(st)
}

/** The offsets that keep the part's box inside the canvas, measured from where it sits without an offset. */
export function offRange(st: Draft, frame: Measured, id: string): { x: [number, number]; y: [number, number] } {
  const node = nodeOf(frame, { t: 'p', id })
  const k = KINDS[st.kind]
  if (!node || !frame.width) return { x: [-k.w, k.w], y: [-k.h, k.h] }
  const r = node.rect
  const scale = k.w / frame.width
  const o = node.off ?? offOf(st, id)
  const left = r.x * scale - o.x
  const top = r.y * scale - o.y
  return { x: [Math.round(-left), Math.round(k.w - left - r.w * scale)], y: [Math.round(-top), Math.round(k.h - top - r.h * scale)] }
}

export function setOff(st: Draft, frame: Measured, id: string, to: Point) {
  const range = offRange(st, frame, id)
  st.off[id] = { x: Math.round(clamp(to.x, range.x)), y: Math.round(clamp(to.y, range.y)) }
  change(st)
}

/** The size variable the corner handle changes. */
export function setSize(st: Draft, name: string, value: number) {
  // Dragged on a part drawn with no width, which gives nothing to measure by.
  if (!Number.isFinite(value)) return
  const d = KINDS[st.kind].parts.flatMap((p) => p.vars).find((v) => v.k === name)!
  st.vals[name] = Math.round(Math.min(d.max!, Math.max(d.min!, value)))
  change(st)
}

export function resetPlace(st: Draft, frame: Measured, s: Sel) {
  if (s.t === 'l') setBox(st, frame, s, { ...st.lbase[s.id]! })
  else if (partOf(st, s.id).nudge) setOff(st, frame, s.id, { x: 0, y: 0 })
  else setBox(st, frame, s, { ...st.base[s.id]! })
}

export function align(st: Draft, frame: Measured, s: Sel, where: string) {
  const k = KINDS[st.kind]
  const m = Math.max(0, st.margin || 0)
  const p = { ...boxOf(st, s) }
  const h = heightOf(st, frame, s)
  const [v, hz] = where
  p.x = hz === 'l' ? m : hz === 'r' ? k.w - p.w - m : (k.w - p.w) / 2
  p.y = v === 't' ? m : v === 'b' ? k.h - h - m : (k.h - h) / 2
  setBox(st, frame, s, p)
}

/** Uploading is faked: the next sample file joins the template's files. */
export function upload(st: Draft, type: 'image' | 'font') {
  const pool = type === 'font' ? FONT_POOL : POOL
  const list = type === 'font' ? st.fonts : st.files
  const file = pool.find((f) => !list.includes(f)) ?? pool[0]!
  if (!list.includes(file)) list.push(file)
  return file
}

export function addLayer(st: Draft, type: Layer['type']) {
  if (st.layers.length >= MAX_LAYERS) return
  const k = KINDS[st.kind]
  const n = st.layers.filter((l) => l.type === type).length + 1
  const l: Layer =
    type === 'image'
      ? { id: `img${n}`, type, file: st.files.find((f) => POOL.includes(f)) ?? upload(st, 'image'), x: Math.round(k.w * 0.4), y: Math.round(k.h * 0.35), w: Math.round(k.w * 0.2), h: Math.round(k.w * 0.2), opacity: 100, radius: 0, visible: true }
      : { id: `text${n}`, type, text: t('templateEditor.newText'), font: 'noto', size: Math.round(k.w / 16), color: '#ffffff', stroke: 'stroke', x: Math.round(k.w * 0.3), y: Math.round(k.h * 0.4), w: Math.round(k.w * 0.4), visible: true }
  while (st.layers.some((x) => x.id === l.id) || st.lbase[l.id]) l.id += 'b'
  st.lbase[l.id] = { x: l.x, y: l.y, w: l.w, h: l.h }
  st.layers.push(l)
  change(st)
  select(st, { t: 'l', id: l.id })
}

export function removeLayer(st: Draft, id: string) {
  st.layers = st.layers.filter((l) => l.id !== id)
  if (st.sel?.t === 'l' && st.sel.id === id) st.sel = null
  delete st.style[keyOf({ t: 'l', id })]
  delete st.effects[keyOf({ t: 'l', id })]
  change(st)
}

/** A file still used by a variable, a layer or a role cannot be deleted. */
export const inUse = (st: Draft, file: string) =>
  Object.values(st.vals).includes(file) || st.layers.some((l) => l.file === file || l.font === file) || Object.values(st.variants).some((v) => v.icon === file)
