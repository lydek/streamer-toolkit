import { useToast } from 'openvue/usetoast'
import { type ComputedRef, nextTick, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { keepFocusWhile } from './page'
import { type Schemas, api, client } from './api'
import { oneAtATime } from './latest'
import { successToast } from './toasts'
import { type Box, type Cross, type Side, alignedCorner, boxOf } from './relativeAlign'
import { colorOf, hexOf } from './sourceColor'
import { type ItemRow, type SceneItem, type StreamingState, childId, updateItem } from './scenes'

/*
 * The scenes page's item editor (P2-12): which item's editor is open, its tabs, and what each tab reads and changes.
 * The page keeps it, so it outlives the editor row (rebuilt when a refused change resets the rows, gone when closed).
 */

export type EditorTab = 'layout' | 'source'
/** 排列 in parts, for a window too small to show them all under the map. */
export type EditorPart = 'align' | 'place' | 'turn' | 'order'
export type ItemChange = Parameters<typeof updateItem>[2]
export type Align = Schemas['Align']
export const ALIGNS: Align[] = ['top_left', 'top', 'top_right', 'left', 'center', 'right', 'bottom_left', 'bottom', 'bottom_right']
export type BoundsKind = Schemas['Bounds']
export const BOUNDS: BoundsKind[] = ['none', 'scale_inner', 'scale_outer', 'stretch', 'scale_to_width', 'scale_to_height', 'max_only']
export const RESET: Schemas['ItemTransform'] = { rotation: 0, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
const SIDES: Side[] = ['top', 'bottom', 'left', 'right', 'center']
/** Where an item can go around another one: its row and column in a 5 by 5 grid, the other item over the middle nine. */
export const AROUND: { side: Side; cross: Cross; row: number; col: number }[] = [
  { side: 'top', cross: 'start', row: 1, col: 2 },
  { side: 'top', cross: 'middle', row: 1, col: 3 },
  { side: 'top', cross: 'end', row: 1, col: 4 },
  { side: 'left', cross: 'start', row: 2, col: 1 },
  { side: 'right', cross: 'start', row: 2, col: 5 },
  { side: 'left', cross: 'middle', row: 3, col: 1 },
  { side: 'center', cross: 'middle', row: 3, col: 3 },
  { side: 'right', cross: 'middle', row: 3, col: 5 },
  { side: 'left', cross: 'end', row: 4, col: 1 },
  { side: 'right', cross: 'end', row: 4, col: 5 },
  { side: 'bottom', cross: 'start', row: 5, col: 2 },
  { side: 'bottom', cross: 'middle', row: 5, col: 3 },
  { side: 'bottom', cross: 'end', row: 5, col: 4 },
]
/** Where to put an item, computed once: against the canvas or another item (`ref`: its ID), the side, along it, and an offset. */
export interface Goal {
  ref: string
  side: Side
  cross: Cross
  ox: number
  oy: number
}
/** The canvas's own corner, edge or middle. */
export const onCanvas = (at: Align): Goal => ({
  ref: 'canvas',
  side: SIDES.find((s) => at.startsWith(s))!,
  cross: at.endsWith('_left') ? 'start' : at.endsWith('_right') ? 'end' : 'middle',
  ox: 0,
  oy: 0,
})
/** A flip turns an item over its anchor point (-1), unless a bounding box holds it. */
export const flips = (tr: Schemas['ItemTransform']): [number, number] =>
  tr.bounds === 'none' ? [tr.flip_h ? -1 : 1, tr.flip_v ? -1 : 1] : [1, 1]
/** The item's placement measured from another of its points, for the item to stay where it is as it is turned. */
export function anchoredAt(align: Align, now: Schemas['Placement'] & Schemas['ItemSize'], tr: Schemas['ItemTransform']): Schemas['Placement'] {
  const from = boxOf({ x: 0, y: 0, align: now.align }, now)
  const to = boxOf({ x: 0, y: 0, align }, now)
  const [fx, fy] = flips(tr)
  const dx = (from.left - to.left) * fx
  const dy = (from.top - to.top) * fy
  const turn = (tr.rotation * Math.PI) / 180
  return { x: now.x + dx * Math.cos(turn) - dy * Math.sin(turn), y: now.y + dx * Math.sin(turn) + dy * Math.cos(turn), align }
}
/** The box an item takes up on the canvas, turned as it is. */
export function extentOf(now: Schemas['Placement'] & Schemas['ItemSize'], tr: Schemas['ItemTransform']): Box {
  const corners = (['top_left', 'top_right', 'bottom_left', 'bottom_right'] as const).map((a) => anchoredAt(a, now, tr))
  const left = Math.min(...corners.map((c) => c.x))
  const top = Math.min(...corners.map((c) => c.y))
  return { left, top, width: Math.max(...corners.map((c) => c.x)) - left, height: Math.max(...corners.map((c) => c.y)) - top }
}
/** The item's placement for its middle to stay where it is when its turn or flip changes. */
export const turnedInPlace = (now: Schemas['Placement'] & Schemas['ItemSize'], before: Schemas['ItemTransform'], after: Schemas['ItemTransform']) =>
  anchoredAt(now.align, { ...now, ...anchoredAt('center', now, before) }, after)
/** Where a dragged box lands along one axis: its start, end or middle on the nearest line within `near`, else as dragged. */
export function snapped(start: number, length: number, edges: number[], middle: number, near: number) {
  const moves = [...edges.flatMap((e) => [e - start, e - start - length]), middle - start - length / 2]
  const least = moves.reduce((a, b) => (Math.abs(b) < Math.abs(a) ? b : a))
  return Math.abs(least) <= near ? start + least : start
}

export type ItemEditor = ReturnType<typeof useItemEditor>

export function useItemEditor(page: {
  state: ComputedRef<StreamingState | undefined>
  /** The scene the page edits. */
  target: ComputedRef<string | undefined>
  current: ComputedRef<{ items: SceneItem[] } | undefined>
  rows: ComputedRef<ItemRow[]>
  siblings: (item: ItemRow) => ItemRow[]
  report: (e: unknown) => void
}) {
  const { t } = useI18n()
  const toast = useToast()
  const { state, target, current, rows, siblings, report } = page

  // Where an item sits, its size and its turn change under the hand, one command after another. They skip the page's own
  // change(), which greys every control of the item until OBS answers: the whole form would blink at each press.
  const sending = ref(0)
  /** Changes OBS refused; the form is built again from what OBS has. */
  const refused = ref(0)
  keepFocusWhile(() => sending.value)
  async function change(item: ItemRow, what: ItemChange) {
    sending.value++
    try {
      await updateItem(item.scene, item.obsId, what)
      return true
    } catch (e) {
      refused.value++
      // Read again: what is shown goes back to what OBS has.
      geometry.value++
      report(e)
      return false
    } finally {
      sending.value--
    }
  }
  // Each starts from what the one before left. In another scene the same item ID means another item: dropped, also when
  // the scene is back meanwhile, as its places were read anew.
  let visit = 0
  watch(target, () => visit++, { flush: 'sync' })
  let last: Promise<unknown> = Promise.resolve()
  const inTurn =
    <A extends unknown[]>(command: (...args: A) => Promise<unknown>) =>
    (...args: A) => {
      const mine = visit
      const done = last.then(async () => {
        // The change before may have left another size (a crop), which is read again: this one is worked out from it.
        await nextTick()
        await reading
        return mine === visit ? command(...args) : false
      })
      last = done.catch(() => {})
      return done
    }

  // The item whose editor is open, and the tab shown (kept while another item opens, if that one has it too).
  const open = ref<number | null>(null)
  const editorTab = ref<EditorTab>('layout')
  const editorPart = ref<EditorPart>('align')
  // A group has no source of its own to set.
  const tabsOf = (item: ItemRow): EditorTab[] => (item.kind === 'group' ? ['layout'] : ['layout', 'source'])
  const shownTab = (item: ItemRow) => (tabsOf(item).includes(editorTab.value) ? editorTab.value : 'layout')

  // Turn, flip, crop and fit: read when 排列 opens, changed part by part (the rest of OBS's transform stays).
  const transforms = ref(new Map<number, Schemas['ItemTransform']>())
  // Item IDs repeat across scenes: another scene starts empty, and only the latest read's answer is kept.
  let transformRead = 0
  watch(target, () => {
    transforms.value = new Map()
    transformRead++
    placements.value = new Map()
    canvas.value = undefined
    unlocked.value = new Set()
    placementRead++
  })
  watch([open, editorTab, target, () => {
    const r = rows.value.find((o) => o.id === open.value)
    return r && shownTab(r)
  }], async ([id]) => {
    const item = rows.value.find((o) => o.id === id)
    if (!item || shownTab(item) === 'source' || !target.value) return
    const mine = ++transformRead
    try {
      const got = await api(client.GET('/api/admin/obs/transform', { params: { query: { scene: item.scene, item: item.obsId } } }))
      if (mine === transformRead) transforms.value = new Map(transforms.value).set(item.id, got)
    } catch (e) {
      if (mine === transformRead) report(e)
    }
  })
  // The source's form: a field changed is sent alone (the Host merges it) and kept here once OBS has it.
  const field = (item: ItemRow, key: string) => sources.value.get(item.source)?.fields[key] as unknown
  const fontOf = (item: ItemRow) => (field(item, 'font') ?? {}) as { face?: string; size?: number }
  // Shown at once, so the next change (the font size after its face) starts from it; a source's writes go one after
  // another, so OBS ends with the last; after a refused one the source is read again.
  const writes = new Map<string, Promise<unknown>>()
  // Changes made to each source, and those not yet answered: a read that overlaps one would show older fields.
  const edits = new Map<string, number>()
  const unanswered = new Map<string, number>()
  // The change each field was last set by, by source and field.
  const setBy = new Map<string, number>()
  const bump = (counts: Map<string, number>, source: string, by: number) => counts.set(source, (counts.get(source) ?? 0) + by)
  // `also`: fields that must change along with it (a capture resolution applies only in its custom mode).
  // `quiet`: one of many while a color is being picked; the last one says it was changed.
  async function setField(item: ItemRow, key: string, value: unknown, also: Record<string, unknown> = {}, quiet = false) {
    const now = sources.value.get(item.source)
    if (!now) return
    bump(edits, item.source, 1)
    const mine = edits.get(item.source)!
    bump(unanswered, item.source, 1)
    const fields: Record<string, unknown> = { ...also, [key]: value }
    const before = now.fields as Record<string, unknown>
    const show = (some: Record<string, unknown>) => {
      const latest = sources.value.get(item.source)
      if (latest) sources.value = new Map(sources.value).set(item.source, { ...latest, fields: { ...latest.fields, ...some } as never })
    }
    for (const k in fields) setBy.set(`${item.source}/${k}`, mine)
    show(fields)
    // `fields` is a free-form object in the API description; its keys are checked by the Host.
    const write = (writes.get(item.source) ?? Promise.resolve()).then(() =>
      api(client.PUT('/api/admin/obs/source', { body: { input: item.source, fields: fields as never } })),
    )
    writes.set(item.source, write.catch(() => {}))
    try {
      await write
      if (quiet) return
      // A page size, file, font or text may change the source's size on the canvas, which OBS sends no event for.
      geometry.value++
      toast.add(successToast(t('scene.src.changed', { source: item.source })))
    } catch (e) {
      report(e)
      // What OBS has now, rather than a guess (another change may have failed too).
      const got = await api(client.GET('/api/admin/obs/source', { params: { query: { input: item.source } } })).catch(() => undefined)
      // Older than a change made since, which the form keeps: only the fields not set again since go back.
      const were = (got?.fields ?? before) as Record<string, unknown>
      if (got && edits.get(item.source) === mine) sources.value = new Map(sources.value).set(item.source, got)
      else show(Object.fromEntries(Object.keys(fields).flatMap((k) => (setBy.get(`${item.source}/${k}`) === mine ? [[k, were[k]]] : []))))
    } finally {
      bump(unanswered, item.source, -1)
    }
  }
  // The Windows text source keeps `color`, the FreeType one `color1`.
  const colorKey = (item: ItemRow) => (field(item, 'color1') !== undefined && field(item, 'color') === undefined ? 'color1' : 'color')
  const writeColor = (item: ItemRow, hex: string, quiet = false) =>
    setField(item, colorKey(item), colorOf(hex, colorKey(item) === 'color1'), {}, quiet)
  // While the picker is open each move shows in OBS, one write at a time. The box keeps the color picked last: an earlier
  // one written back into it would move the open picker.
  const picking = shallowRef<{ item: ItemRow; hex: string }>()
  const writePicked = oneAtATime(async () => {
    const now = picking.value
    if (!now) return
    await writeColor(now.item, now.hex, true)
    if (picking.value === now) picking.value = undefined
  })
  function pickTextColor(item: ItemRow, hex: string) {
    picking.value = { item, hex }
    void writePicked()
  }
  const textColor = (item: ItemRow) =>
    picking.value?.item.source === item.source ? picking.value.hex : hexOf(Number(field(item, colorKey(item)) ?? 0xffffff))
  const setTextColor = (item: ItemRow, hex: string) => {
    picking.value = undefined
    return writeColor(item, hex)
  }
  // Capture and audio choices, asked when a list opens (devices and windows change while OBS runs).
  const LISTED: Record<string, string[]> = {
    video_capture: ['video_device_id', 'resolution'],
    app_audio: ['window'],
    game: ['capture_mode', 'window'],
  }
  const options = ref(new Map<string, Schemas['SourceOption'][]>())
  const listedFields = (item: ItemRow) => {
    const s = sources.value.get(item.source)
    const keys = LISTED[s?.family ?? ''] ?? []
    // Game capture's window applies only to capturing a specific window.
    return s?.family === 'game' && field(item, 'capture_mode') !== 'window' ? keys.filter((k) => k !== 'window') : keys
  }
  async function loadOptions(item: ItemRow, key: string) {
    try {
      const got = await api(client.GET('/api/admin/obs/source/options', { params: { query: { input: item.source, property: key } } }))
      options.value = new Map(options.value).set(`${item.source}/${key}`, got)
    } catch (e) {
      report(e)
    }
  }

  async function refreshSource(item: ItemRow) {
    try {
      await api(client.POST('/api/admin/obs/source/refresh', { body: { input: item.source } }))
      toast.add(successToast(t('scene.src.refreshed', { source: item.source })))
    } catch (e) {
      report(e)
    }
  }

  // 來源設定: read when its tab opens, and again when the open row shows another source (another scene was picked
  // whose item has the same ID); only the fields of the source's form come back, kept per source.
  const sources = ref(new Map<string, Schemas['SourceSettings']>())
  watch([open, editorTab, () => rows.value.find((o) => o.id === open.value)?.source], async ([id]) => {
    const item = rows.value.find((o) => o.id === id)
    if (!item || shownTab(item) !== 'source') return
    // A change still on its way is newer than what this read would bring: the form keeps it.
    if (unanswered.get(item.source)) return
    const changed = edits.get(item.source)
    try {
      const got = await api(client.GET('/api/admin/obs/source', { params: { query: { input: item.source } } }))
      // So is one made meanwhile.
      if (edits.get(item.source) !== changed) return
      sources.value = new Map(sources.value).set(item.source, got)
      // With the lists at hand the pickers can name what is set now.
      for (const key of listedFields(item)) void loadOptions(item, key)
    } catch (e) {
      report(e)
    }
  })

  /** True when OBS took the change. */
  async function transform(item: ItemRow, by: Schemas['TransformChange'] | ((now: Schemas['ItemTransform']) => Schemas['TransformChange'])) {
    const now = transforms.value.get(item.id)
    if (!now) return false
    // Worked out in its turn: a crop holds all four sides, and the change before may have set another one.
    const what = typeof by === 'function' ? by(now) : by
    // A read started meanwhile (another scene, maybe with the same item ID) has the newer values: keep those.
    const read = transformRead
    const next = { ...now, ...Object.fromEntries(Object.entries(what).filter(([, v]) => v !== undefined && v !== null)) } as Schemas['ItemTransform']
    // OBS turns and flips an item over its anchor point, which moves it away: it is put back in the same command.
    const own = placements.value.get(item.id)
    const to = own?.width ? turnedInPlace(own, now, next) : undefined
    const moves = !!own && !!to && (Math.abs(to.x - own.x) > 0.01 || Math.abs(to.y - own.y) > 0.01)
    const placed = placementRead
    const ok = await change(item, { transform: what, ...(moves ? { placement: to } : {}) })
    if (ok && moves) keep(item, placed, { ...own, ...to })
    if (!ok || read !== transformRead) return ok
    transforms.value = new Map(transforms.value).set(item.id, next)
    // Crop and the bounding box change its size on the canvas, which OBS sends no event for.
    if (what.crop || what.bounds) geometry.value++
    return true
  }

  // Aligning to another item; nothing to align to until one is picked.
  const rel = ref<Omit<Goal, 'ref'> & { ref: string | null }>({ ref: null, side: 'top', cross: 'middle', ox: 0, oy: 0 })
  // Another item, or the same ID in another scene: its reference has to be picked again, and an Apply
  // still reading for the one before moves nothing and says nothing (counted, so switching away and back counts too;
  // a newer Apply counts as well, so only the latest one moves the item).
  let editorTurn = 0
  watch([open, target], () => {
    rel.value.ref = null
    editorTurn++
  })
  const refOptions = (item: ItemRow) =>
    siblings(item)
      .filter((o) => o.id !== item.id && placements.value.get(o.id)?.width)
      .map((o) => ({ value: String(o.id), label: o.source }))
  /** Where the item's own anchor point goes for this goal; nothing when it or the reference has no box. */
  function pointFor(item: ItemRow, goal: Goal) {
    const own = placements.value.get(item.id)
    const other = goal.ref === 'canvas' ? undefined : placements.value.get(Number(goal.ref))
    if (!own?.width || !canvas.value || (goal.ref !== 'canvas' && !other)) return
    const box = extentOf(own, transforms.value.get(item.id) ?? RESET)
    const refBox = other ? extentOf(other, transforms.value.get(Number(goal.ref)) ?? RESET) : { left: 0, top: 0, ...canvas.value }
    const corner = alignedCorner(box, refBox, goal.side, goal.cross, { x: goal.ox ?? 0, y: goal.oy ?? 0 }, !other)
    return { x: Math.round(own.x + corner.left - box.left), y: Math.round(own.y + corner.top - box.top) }
  }
  /** Reads how these items are turned, for those not read yet. */
  async function readTurns(items: ItemRow[]) {
    const scene = target.value
    await Promise.all(
      items
        .filter((o) => !transforms.value.has(o.id))
        .map(async (o) => {
          const got = await api(client.GET('/api/admin/obs/transform', { params: { query: { scene: o.scene, item: o.obsId } } })).catch(() => undefined)
          if (got && scene === target.value && !transforms.value.has(o.id)) transforms.value = new Map(transforms.value).set(o.id, got)
        }),
    )
  }
  // The item picked to align to is shown turned as it is; when that cannot be read, aligning reads it again and says so.
  watch(() => rel.value.ref, async (ref) => {
    const row = rows.value.find((o) => String(o.id) === ref)
    const scene = target.value
    if (!row) return
    const got = await api(client.GET('/api/admin/obs/transform', { params: { query: { scene: row.scene, item: row.obsId } } })).catch(() => undefined)
    if (got && scene === target.value) transforms.value = new Map(transforms.value).set(row.id, got)
  })
  async function align(item: ItemRow, r: Goal, turn: number) {
    if (!placements.value.get(item.id)?.width || !canvas.value) return
    const stale = () => editorTurn !== turn
    const missing = () =>
      r.ref !== 'canvas' && !refOptions(item).some((o) => o.value === r.ref)
    if (missing()) return report(t('scene.relativeMissing'))
    const refRow = r.ref === 'canvas' ? undefined : rows.value.find((o) => o.id === Number(r.ref))
    try {
      // How both are turned now decides the room they take.
      const turned = await Promise.all(
        [item, ...(refRow ? [refRow] : [])].map(
          async (o) =>
            [o.id, await api(client.GET('/api/admin/obs/transform', { params: { query: { scene: o.scene, item: o.obsId } } }))] as const,
        ),
      )
      if (stale()) return
      transforms.value = new Map([...transforms.value, ...turned])
    } catch (e) {
      if (!stale()) report(e)
      return
    }
    // A reference gone meanwhile is said so; the item's own box is read again, as it may have changed too.
    if (missing()) return report(t('scene.relativeMissing'))
    const to = pointFor(item, r)
    if (!to) return
    await place(item, to)
  }

  // 定位點: only where X and Y are measured from changes. How the item is turned is read now, as it counts.
  async function measureFrom(item: ItemRow, align: Align, turn: number) {
    try {
      const tr = await api(client.GET('/api/admin/obs/transform', { params: { query: { scene: item.scene, item: item.obsId } } }))
      const now = placements.value.get(item.id)
      if (editorTurn === turn && now) await place(item, anchoredAt(align, now, tr))
    } catch (e) {
      if (editorTurn === turn) report(e)
    }
  }

  // Both wait behind the changes before them; the turn and the choice are taken as pressed, so a newer press or another
  // item opened meanwhile drops an older one.
  const queuedAlign = inTurn(align)
  const queuedAnchor = inTurn(measureFrom)
  const alignOnce = (item: ItemRow, goal: Goal) => queuedAlign(item, { ...goal }, ++editorTurn)
  const anchor = (item: ItemRow, at: Align) => queuedAnchor(item, at, ++editorTurn)

  // Size: with 等比例 (the default) the other side follows, at least 1; OBS gets the new scale.
  const unlocked = ref(new Set<number>())
  function toggleRatio(item: ItemRow) {
    const next = new Set(unlocked.value)
    if (!next.delete(item.id)) next.add(item.id)
    unlocked.value = next
  }
  async function resize(item: ItemRow, side: 'width' | 'height', value: number) {
    const now = placements.value.get(item.id)
    if (!now?.width || !now.height) return
    const v = Math.max(1, value)
    const ratio = now.width / now.height
    const size = unlocked.value.has(item.id)
      ? { width: side === 'width' ? v : now.width, height: side === 'height' ? v : now.height }
      : side === 'width'
        ? { width: v, height: Math.max(1, Math.round(v / ratio)) }
        : { width: Math.max(1, Math.round(v * ratio)), height: v }
    const read = placementRead
    if (await change(item, { size })) keep(item, read, { ...now, ...size })
    // A group scales what is in it.
    if (item.kind === 'group') geometry.value++
  }

  // The canvas and each item's position in the edited scene, read again as OBS's scenes and items change.
  const canvas = ref<Schemas['Canvas']>()
  const placements = ref(new Map<number, Schemas['Placement'] & Schemas['ItemSize']>())
  // Each read's number; only the latest one's answer shows, so an older scene's never replaces the edited one.
  let placementRead = 0
  let reading: Promise<unknown> = Promise.resolve()
  // Read again after a change that moves or sizes items without an OBS event.
  const geometry = ref(0)
  /** What OBS took is kept, unless a read started meanwhile: it may be from before the change, so one more is due. */
  function keep(item: ItemRow, read: number, to: Schemas['Placement'] & Schemas['ItemSize']) {
    if (read === placementRead) placements.value = new Map(placements.value).set(item.id, to)
    else geometry.value++
  }
  async function readPlacements(scene: string) {
    const mine = ++placementRead
    try {
      // Each group's items too, in the group's own coordinates (as OBS shows them); a failed group shows none.
      const groups = (current.value?.items ?? []).filter((o) => o.kind === 'group')
      const read = (s: string) => api(client.GET('/api/admin/obs/placements', { params: { query: { scene: s } } }))
      const [got, ...inGroups] = await Promise.all([
        read(scene),
        ...groups.map((g) => read(g.source).catch(() => ({ items: [] as Schemas['ItemPlacement'][] }))),
      ])
      if (mine !== placementRead) return
      canvas.value = got.canvas
      const next = new Map<number, Schemas['Placement'] & Schemas['ItemSize']>(got.items.map(({ item, ...p }) => [item, p]))
      inGroups.forEach((g, k) => g.items.forEach(({ item, ...p }) => next.set(childId(groups[k].id, item), p)))
      placements.value = next
    } catch {
      if (mine === placementRead) placements.value = new Map()
    }
  }
  watch(
    // Scenes and items only: a fader or mute moving in OBS changes the state too, but no position.
    [() => JSON.stringify(state.value?.scenes), target, geometry],
    ([, scene]) => {
      if (scene) reading = readPlacements(scene)
    },
    { immediate: true },
  )
  const outside = (p: Schemas['Placement']) =>
    !!canvas.value && (p.x < 0 || p.y < 0 || p.x > canvas.value.width || p.y > canvas.value.height)

  /** True when OBS took the change. */
  async function place(item: ItemRow, what: Partial<Schemas['Placement']>) {
    const now = placements.value.get(item.id)
    if (!now) return false
    const next = { x: now.x, y: now.y, align: now.align, ...what }
    // OBS sends no event when an item moves, so the next change starts from this one, not the last read; unless a
    // read started meanwhile (another scene, maybe with the same item ID), whose values are newer.
    const read = placementRead
    const ok = await change(item, { placement: next })
    if (ok) keep(item, read, { ...now, ...next })
    // A group takes what is in it along.
    if (item.kind === 'group') geometry.value++
    return ok
  }

  return {
    open,
    editorTab,
    editorPart,
    refused,
    tabsOf,
    shownTab,
    placements,
    canvas,
    outside,
    place: inTurn(place),
    resize: inTurn(resize),
    unlocked,
    toggleRatio,
    rel,
    refOptions,
    pointFor,
    alignOnce,
    anchor,
    transforms,
    readTurns,
    transform: inTurn(transform),
    sources,
    field,
    fontOf,
    setField,
    textColor,
    pickTextColor,
    setTextColor,
    options,
    listedFields,
    loadOptions,
    refreshSource,
  }
}
