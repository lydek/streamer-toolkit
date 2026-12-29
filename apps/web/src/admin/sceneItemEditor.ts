import { useToast } from 'openvue/usetoast'
import { type ComputedRef, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from './api'
import { oneAtATime } from './latest'
import { successToast } from './toasts'
import { type Cross, type Side, alignedCorner, boxOf, pointOf } from './relativeAlign'
import { colorOf, hexOf } from './sourceColor'
import { type ItemRow, type SceneItem, type StreamingState, childId, updateItem } from './scenes'

/*
 * The scenes page's item editor (P2-12): which item's editor is open, its tabs, and what each tab reads and changes.
 * The page keeps it, so it outlives the editor row (rebuilt when a refused change resets the rows, gone when closed).
 */

export type EditorTab = 'layout' | 'transform' | 'source'
export type ItemChange = Parameters<typeof updateItem>[2]
export type Align = Schemas['Align']
export const ALIGNS: Align[] = ['top_left', 'top', 'top_right', 'left', 'center', 'right', 'bottom_left', 'bottom', 'bottom_right']
export type BoundsKind = Schemas['Bounds']
export const BOUNDS: BoundsKind[] = ['none', 'scale_inner', 'scale_outer', 'stretch', 'scale_to_width', 'scale_to_height', 'max_only']
export const RESET: Schemas['TransformChange'] = { rotation: 0, flip_h: false, flip_v: false, crop: { top: 0, right: 0, bottom: 0, left: 0 }, bounds: 'none' }
// Relative alignment (computed once): the reference, the side, along it, and an offset.
export const SIDES: Side[] = ['top', 'bottom', 'left', 'right', 'center']
export const CROSSES: Cross[] = ['start', 'middle', 'end']

export type ItemEditor = ReturnType<typeof useItemEditor>

export function useItemEditor(page: {
  state: ComputedRef<StreamingState | undefined>
  /** The scene the page edits. */
  target: ComputedRef<string | undefined>
  current: ComputedRef<{ items: SceneItem[] } | undefined>
  rows: ComputedRef<ItemRow[]>
  siblings: (item: ItemRow) => ItemRow[]
  /** Sends the change to OBS; false when refused (already reported). */
  change: (item: ItemRow, what: ItemChange) => Promise<boolean>
  report: (e: unknown) => void
}) {
  const { t } = useI18n()
  const toast = useToast()
  const { state, target, current, rows, siblings, change, report } = page

  // The item whose editor is open, and the tab shown (kept while another item opens, if that one has it too).
  const open = ref<number | null>(null)
  const editorTab = ref<EditorTab>('layout')
  // What each item can edit; later tabs join as they are built.
  // 變形 needs something to turn: not a group, and not an item with sound only.
  const tabsOf = (item: ItemRow): EditorTab[] => {
    if (item.kind === 'group') return ['layout']
    return placements.value.get(item.id)?.width ? ['layout', 'transform', 'source'] : ['layout', 'source']
  }
  const shownTab = (item: ItemRow) => (tabsOf(item).includes(editorTab.value) ? editorTab.value : 'layout')

  // 變形: read when its tab opens, changed part by part (the rest of OBS's transform stays).
  const transforms = ref(new Map<number, Schemas['ItemTransform']>())
  // Item IDs repeat across scenes: another scene starts empty, and only the latest read's answer is kept.
  let transformRead = 0
  watch(target, () => {
    transforms.value = new Map()
    transformRead++
  })
  // Also when the open row's shown tab turns into 變形 later (its size read in after a scene change).
  watch([open, editorTab, target, () => {
    const r = rows.value.find((o) => o.id === open.value)
    return r && shownTab(r)
  }], async ([id]) => {
    const item = rows.value.find((o) => o.id === id)
    if (!item || shownTab(item) !== 'transform' || !target.value) return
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
  const bump = (counts: Map<string, number>, source: string, by: number) => counts.set(source, (counts.get(source) ?? 0) + by)
  // `also`: fields that must change along with it (a capture resolution applies only in its custom mode).
  // `quiet`: one of many while a color is being picked; the last one says it was changed.
  async function setField(item: ItemRow, key: string, value: unknown, also: Record<string, unknown> = {}, quiet = false) {
    const now = sources.value.get(item.source)
    if (!now) return
    bump(edits, item.source, 1)
    bump(unanswered, item.source, 1)
    const before = now.fields[key]
    const show = (v: unknown) => {
      const latest = sources.value.get(item.source)
      if (latest) sources.value = new Map(sources.value).set(item.source, { ...latest, fields: { ...latest.fields, ...also, [key]: v } as never })
    }
    show(value)
    // `fields` is a free-form object in the API description; its keys are checked by the Host.
    const write = (writes.get(item.source) ?? Promise.resolve()).then(() =>
      api(client.PUT('/api/admin/obs/source', { body: { input: item.source, fields: { ...also, [key]: value } as never } })),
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
      try {
        const got = await api(client.GET('/api/admin/obs/source', { params: { query: { input: item.source } } }))
        sources.value = new Map(sources.value).set(item.source, got)
      } catch {
        if (sources.value.get(item.source)?.fields[key] === value) show(before)
      }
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
    const changed = edits.get(item.source)
    const writing = !!unanswered.get(item.source)
    try {
      const got = await api(client.GET('/api/admin/obs/source', { params: { query: { input: item.source } } }))
      // A change made or still on its way meanwhile is newer than this read: the form keeps it.
      if (writing || edits.get(item.source) !== changed) return
      sources.value = new Map(sources.value).set(item.source, got)
      // With the lists at hand the pickers can name what is set now.
      for (const key of listedFields(item)) void loadOptions(item, key)
    } catch (e) {
      report(e)
    }
  })

  /** True when OBS took the change. */
  async function transform(item: ItemRow, what: Schemas['TransformChange']) {
    const now = transforms.value.get(item.id)
    if (!now) return false
    // A read started meanwhile (another scene, maybe with the same item ID) has the newer values: keep those.
    const read = transformRead
    const ok = await change(item, { transform: what })
    if (!ok || read !== transformRead) return ok
    const next = { ...now, ...Object.fromEntries(Object.entries(what).filter(([, v]) => v !== undefined && v !== null)) }
    transforms.value = new Map(transforms.value).set(item.id, next as Schemas['ItemTransform'])
    // Crop and the bounding box change its size on the canvas, which OBS sends no event for.
    if (what.crop || what.bounds) geometry.value++
    return true
  }

  const rel = ref<{ ref: string; side: Side; cross: Cross; ox: number; oy: number }>({ ref: 'canvas', side: 'top', cross: 'middle', ox: 0, oy: 0 })
  // Another item, or the same ID in another scene: its reference starts again from the whole screen, and an Apply
  // still reading for the one before moves nothing and says nothing (counted, so switching away and back counts too;
  // a newer Apply counts as well, so only the latest one moves the item).
  let editorTurn = 0
  watch([open, target], () => {
    rel.value.ref = 'canvas'
    editorTurn++
  })
  const refOptions = (item: ItemRow) => [
    { value: 'canvas', label: t('scene.canvas') },
    ...siblings(item)
      .filter((o) => o.id !== item.id && placements.value.get(o.id)?.width)
      .map((o) => ({ value: String(o.id), label: o.source })),
  ]
  // The boxes are worked out unturned: an item or reference that is turned or flipped is refused, not misplaced.
  async function alignOnce(item: ItemRow) {
    if (!placements.value.get(item.id)?.width || !canvas.value) return
    // As chosen when Apply was pressed; the reads below take a while.
    const r = { ...rel.value }
    const turn = ++editorTurn
    const stale = () => editorTurn !== turn
    const missing = () =>
      r.ref !== 'canvas' && !refOptions(item).some((o) => o.value === r.ref)
    if (missing()) return report(t('scene.relativeMissing'))
    const refRow = r.ref === 'canvas' ? undefined : rows.value.find((o) => o.id === Number(r.ref))
    try {
      const turned = await Promise.all(
        [item, ...(refRow ? [refRow] : [])].map((o) =>
          api(client.GET('/api/admin/obs/transform', { params: { query: { scene: o.scene, item: o.obsId } } })),
        ),
      )
      if (stale()) return
      if (turned.some((tr) => tr.rotation % 360 !== 0 || tr.flip_h || tr.flip_v)) {
        report(t('scene.relativeTurned'))
        return
      }
    } catch (e) {
      if (!stale()) report(e)
      return
    }
    // A reference gone meanwhile is said so; the item's own box is read again, as it may have changed too.
    if (missing()) return report(t('scene.relativeMissing'))
    const own = placements.value.get(item.id)
    if (!own?.width || !canvas.value) return
    const other = r.ref === 'canvas' ? undefined : placements.value.get(Number(r.ref))
    const refBox = other ? boxOf(other, other) : { left: 0, top: 0, width: canvas.value.width, height: canvas.value.height }
    const corner = alignedCorner(own, refBox, r.side, r.cross, { x: r.ox ?? 0, y: r.oy ?? 0 }, !other)
    const to = pointOf(corner.left, corner.top, own.align, own)
    if (await place(item, to) && !stale()) toast.add(successToast(t('scene.aligned', { item: item.source, x: Math.round(to.x), y: Math.round(to.y) })))
  }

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
    if ((await change(item, { size })) && read === placementRead) placements.value = new Map(placements.value).set(item.id, { ...now, ...size })
    // A group scales what is in it.
    if (item.kind === 'group') geometry.value++
  }

  // The canvas and each item's position in the edited scene, read again as OBS's scenes and items change.
  const canvas = ref<Schemas['Canvas']>()
  const placements = ref(new Map<number, Schemas['Placement'] & Schemas['ItemSize']>())
  // Each read's number; only the latest one's answer shows, so an older scene's never replaces the edited one.
  let placementRead = 0
  // Read again after a change that moves or sizes items without an OBS event.
  const geometry = ref(0)
  watch(
    // Scenes and items only: a fader or mute moving in OBS changes the state too, but no position.
    [() => JSON.stringify(state.value?.scenes), target, geometry],
    async ([, scene]) => {
      if (!scene) return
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
    if (ok && read === placementRead) placements.value = new Map(placements.value).set(item.id, { ...now, ...next })
    // A group takes what is in it along.
    if (item.kind === 'group') geometry.value++
    return ok
  }

  return {
    open,
    editorTab,
    tabsOf,
    shownTab,
    placements,
    canvas,
    outside,
    place,
    resize,
    unlocked,
    toggleRatio,
    rel,
    refOptions,
    alignOnce,
    transforms,
    transform,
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
