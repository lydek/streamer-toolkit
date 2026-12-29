<template>
  <section class="prev" :aria-label="t('templateEditor.stage.preview')">
    <div class="tools">
      <Select :model-value="state.sample" :options="options(k.samples)" option-label="label" option-value="value" :aria-label="t('templateEditor.stage.sample')" @update:model-value="pickSample" />
      <label v-if="state.kind === 'checkin' && state.sample === 'new'" class="nth"><span>{{ t('templateEditor.stage.nth') }}</span><input class="p-inputtext" type="number" min="1" :max="cardContent.slots" :value="cardNumbers(state).stamped" :aria-label="t('templateEditor.stage.stampAt')" @change="pickStamp" /><span>{{ t('templateEditor.stage.stamp') }}</span></label>
      <Button :label="t('templateEditor.stage.replay')" icon="pi pi-replay" severity="secondary" @click="replay = { all: true }" />
      <span class="tools-end">
        <Button icon="pi pi-undo" text severity="secondary" :aria-label="t('templateEditor.stage.undo')" :title="t('templateEditor.stage.undoKey')" :disabled="!state.undo.length && !state.pending" @click="step(state, -1)" />
        <Button icon="pi pi-undo flip" text severity="secondary" :aria-label="t('templateEditor.stage.redo')" :title="t('templateEditor.stage.redoKey')" :disabled="!state.redo.length" @click="step(state, 1)" />
        <span class="bgs" role="group" :aria-label="t('templateEditor.stage.backgrounds')">
          <Button icon="pi pi-moon" text severity="secondary" :aria-label="t('templateEditor.stage.dark')" :title="t('templateEditor.stage.dark')" :aria-pressed="bg === ''" @click="bg = ''" />
          <Button icon="pi pi-sun" text severity="secondary" :aria-label="t('templateEditor.stage.light')" :title="t('templateEditor.stage.light')" :aria-pressed="bg === 'light'" @click="bg = 'light'" />
          <Button icon="pi pi-image" text severity="secondary" :aria-label="t('templateEditor.stage.reference')" :title="t('templateEditor.stage.reference')" :aria-pressed="bg === 'ref'" @click="refImage ? (bg = 'ref') : file?.click()" />
          <Button v-if="bg === 'ref'" icon="pi pi-refresh" text severity="secondary" :aria-label="t('templateEditor.stage.changeReference')" :title="t('templateEditor.stage.changeReference')" @click="file?.click()" />
        </span>
        <input ref="file" type="file" accept="image/png,image/jpeg,image/gif,image/webp" hidden @change="pickRef" />
      </span>
    </div>
    <div class="stage" :class="state.kind">
      <div class="frame" :class="bg" :style="{ aspectRatio: k.ratio, backgroundImage: bg === 'ref' ? `url('${refImage}')` : undefined }">
        <TemplateCanvas ref="canvas" :state="state" :title="t('templateEditor.stage.canvas')" :selected="state.sel ? selQuery(state.sel) : undefined" :handle="resizable(state, state.sel)" :replay="replay" @painted="painted" />
        <!-- The frame takes no pointer: this layer does the pointing, dragging and arrow keys, on what the frame
             reported. -->
        <div ref="hit" class="hit" :style="{ cursor }" @pointerdown="down" @pointermove="hover" @pointerleave="mark(-1)" @dblclick="rename">
          <button
            v-for="b in movers"
            :key="b.key"
            type="button"
            class="mover"
            :style="b.style"
            :aria-label="t('templateEditor.stage.mover', { name: nameOf(state, b.sel) })"
            @keydown="arrow($event, b.sel)"
          ></button>
        </div>
      </div>
    </div>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { boxOf, movable, offOf, resizable, sameSel, select, setBox, setOff, setSize, step } from './editor'
import { cardNumbers } from './cards'
import type { Play } from './effects'
import { KINDS, type Opt, type WordKind } from './model'
import { type Measured, type Node, layerOf, nameOf, partOf, selQuery } from './render'
import { type Draft, type Sel, cardContent } from './store'
import TemplateCanvas from './TemplateCanvas.vue'

const props = defineProps<{ state: Draft }>()
const emit = defineEmits<{ words: [WordKind, string]; tall: [boolean] }>()
const toast = useToast()
const { t } = useI18n()
const MAX_REF_IMAGE_BYTES = 20 * 1024 * 1024
const k = computed(() => KINDS[props.state.kind])
const options = (list: Opt[]) => list.map(([value, label]) => ({ value, label }))
const replay = shallowRef<Play>({})
const canvas = useTemplateRef('canvas')
const hit = ref<HTMLElement>()
const frame = () => canvas.value?.measured
defineExpose({ frame, replay: (play: Play) => (replay.value = play) })
// The draft and not its key: the first edit of a built-in template gives it a new key.
watch(() => props.state, () => (replay.value = {}))

function pickSample(value: string) {
  const st = props.state
  st.sample = value
  replay.value = {}
}

/** The stamp the sample puts down, played at once. */
function pickStamp(e: Event) {
  const st = props.state
  const input = e.target as HTMLInputElement
  const value = Math.round(Number(input.value))
  if (input.value !== '' && Number.isFinite(value)) {
    st.stampAt = Math.min(cardContent.slots, Math.max(1, value))
    replay.value = { only: { key: 'p:stamps', moment: 'stamp' } }
  }
  // Show the clamped value, also in the field just typed in.
  input.value = String(cardNumbers(st).stamped)
}

const boxes = shallowRef<{ key: string; sel: Sel; style: Record<string, string> }[]>([])
// The boxes are measured after painting, so a layer just removed can still be listed for one render.
const movers = computed(() => boxes.value.filter((b) => b.sel.t === 'p' || !!layerOf(props.state, b.sel.id)))
/** After each redraw: flag a text taller than the canvas, place the key targets. */
function painted(m: Measured) {
  const st = props.state
  const text = new Set(st.layers.filter((l) => l.type === 'text' && l.visible).map((l) => l.id))
  emit('tall', m.nodes.some((n) => n.sel.t === 'l' && text.has(n.sel.id) && n.rect.h > m.height))
  const pc = (v: number, of: number) => `${(v / of) * 100}%`
  boxes.value = m.nodes
    .filter((n) => n.box)
    .map(({ sel, rect: r }) => ({ key: `${sel.t}:${sel.id}`, sel, style: { left: pc(r.x, m.width), top: pc(r.y, m.height), width: pc(r.w, m.width), height: pc(r.h, m.height) } }))
}

/** The topmost visible node under the pointer, and its place in the frame's list. */
function under(e: { clientX: number; clientY: number }): { node: Node; index: number } | undefined {
  const m = frame()
  const r = hit.value!.getBoundingClientRect()
  const x = e.clientX - r.left
  const y = e.clientY - r.top
  const at = (n: Node) => !n.hidden && n.hits.some((h) => x >= h.x && x < h.x + h.w && y >= h.y && y < h.y + h.h)
  for (let index = (m?.nodes.length ?? 0) - 1; index >= 0; index--) {
    const node = m!.nodes[index]!
    if (at(node)) return { node, index }
  }
}

const cursor = ref('default')
const mark = (index: number) => canvas.value?.hover(index)
function hover(e: PointerEvent) {
  const found = under(e)
  mark(found?.index ?? -1)
  cursor.value = found?.node.handle ? 'nwse-resize' : found ? (sameSel(found.node.sel, props.state.sel) && movable(props.state, props.state.sel) ? 'move' : 'pointer') : 'default'
}

let endDrag: (() => void) | undefined
onBeforeUnmount(() => endDrag?.())

/** Pressing selects what is under the pointer (empty canvas: the whole template); dragging moves that same thing. */
function down(e: PointerEvent) {
  const st = props.state
  if (e.button !== 0 || endDrag) return
  const found = under(e)?.node
  if (!found) {
    if (st.sel) select(st, null)
    return
  }
  const handle = found.handle
  const s = found.sel
  // The event clicked is the one whose wording the panel shows.
  const kind = st.kind === 'chat' ? found.kind : undefined
  if (kind) st.wordKind = kind
  if (!sameSel(s, st.sel)) select(st, s)
  if (!movable(st, s) && !handle) return
  e.preventDefault()
  const layer = hit.value!
  const pid = e.pointerId
  const sx = e.clientX
  const sy = e.clientY
  const m = frame()!
  const scale = k.value.w / m.width
  // The handle belongs to the selected element: its width is that element's.
  const width = m.nodes.find((n) => !n.handle && sameSel(n.sel, s))!.rect.w
  const part = s.t === 'p' ? partOf(st, s.id) : undefined
  const nudge = !!part?.nudge
  const sizeVar = nudge ? part!.size : undefined
  const from = sizeVar ? Number(st.vals[sizeVar]) : 0
  const off = nudge ? { ...offOf(st, s.id) } : undefined
  const box = nudge ? undefined : { ...boxOf(st, s) }
  let moved = false
  const move = (ev: PointerEvent) => {
    if (ev.pointerId !== pid) return
    const dx = (ev.clientX - sx) * scale
    const dy = (ev.clientY - sy) * scale
    if (!moved && Math.hypot(dx, dy) < 4 * scale) return
    moved = true
    if (nudge && handle && sizeVar) setSize(st, sizeVar, from * (1 + (ev.clientX - sx) / width))
    else if (off) setOff(st, frame()!, s.id, { x: off.x + dx, y: off.y + dy })
    else if (box) setBox(st, frame()!, s, handle ? { ...box, w: box.w + dx, h: (box.h ?? 0) + dy } : { ...box, x: box.x + dx, y: box.y + dy }, !!handle)
  }
  const events = ['pointerup', 'pointercancel', 'lostpointercapture'] as const
  const up = (ev: PointerEvent) => {
    if (ev.pointerId === pid) endDrag?.()
  }
  layer.addEventListener('pointermove', move)
  events.forEach((name) => layer.addEventListener(name, up))
  endDrag = () => {
    endDrag = undefined
    layer.removeEventListener('pointermove', move)
    events.forEach((name) => layer.removeEventListener(name, up))
    if (layer.hasPointerCapture(pid)) layer.releasePointerCapture(pid)
  }
  try {
    layer.setPointerCapture(pid)
  } catch {
    // Synthetic events have no active pointer.
  }
}

function arrow(e: KeyboardEvent, s: Sel) {
  const d = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key]
  const st = props.state
  const root = frame()
  if (!d || !root) return
  e.preventDefault()
  const by = Math.max(1, Math.round(k.value.w / 200)) * (e.shiftKey ? 10 : 1)
  if (!sameSel(s, st.sel)) select(st, s)
  if (s.t === 'p' && partOf(st, s.id).nudge) {
    const o = offOf(st, s.id)
    setOff(st, root, s.id, { x: o.x + d[0]! * by, y: o.y + d[1]! * by })
  } else {
    const b = s.t === 'l' ? layerOf(st, s.id) : boxOf(st, s)
    setBox(st, root, s, { ...b, x: b.x + d[0]! * by, y: b.y + d[1]! * by })
  }
}

/** Double-click a title to change its wording. */
function rename(e: MouseEvent) {
  const st = props.state
  const title = under(e)?.node
  if (title?.sel.t !== 'p' || !['title', 'event-title', 'title-name'].includes(title.sel.id) || st.kind === 'checkin') return
  const kind = st.kind === 'alerts' ? st.sample : title.kind
  if (!kind) return
  if (st.kind === 'chat') st.wordKind = kind
  emit('words', st.kind, kind)
}

// Canvas background: dark or light checks, or a reference image (preview only: never uploaded, saved, sent to OBS or
// backed up). A data: URL, since the admin CSP allows data: images and not blob:.
const bg = ref<'' | 'light' | 'ref'>('')
const refImage = ref('')
const file = ref<HTMLInputElement>()
let reader: FileReader | undefined
onBeforeUnmount(() => reader?.abort())
function pickRef(e: Event) {
  const input = e.target as HTMLInputElement
  const f = input.files?.[0]
  input.value = ''
  if (!f) return
  const warn = (summary: string) => toast.add({ severity: 'warn', summary, life: 4000 })
  if (!/^image\/(png|jpeg|gif|webp)$/.test(f.type)) return warn(t('templateEditor.stage.referenceType'))
  if (f.size > MAX_REF_IMAGE_BYTES) return warn(t('templateEditor.stage.referenceTooBig', { max: MAX_REF_IMAGE_BYTES / 1024 / 1024 }))
  reader?.abort()
  reader = new FileReader()
  reader.onload = () => {
    refImage.value = reader!.result as string
    bg.value = 'ref'
  }
  reader.readAsDataURL(f)
}
</script>

<style scoped>
.tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  margin-bottom: 0.75rem;
}

.nth {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  white-space: nowrap;
}

.nth input {
  width: 4.5rem;
}

.tools-end,
.bgs {
  display: flex;
  flex-wrap: wrap;
  gap: 2px;
}

.tools-end {
  margin-left: auto;
}

.bgs [aria-pressed='true'] {
  background: var(--p-surface-800);
}

.tools :deep(.flip) {
  transform: scaleX(-1);
}

.stage {
  margin-inline: auto;
}

.stage.chat {
  max-width: min(22rem, 46vh);
}

/* Phones: a smaller canvas, so the layer list under it is not pushed a whole screen down. */
@media (max-width: 600px) {
  .stage.chat {
    max-width: min(22rem, 34vh);
  }
}

.frame {
  position: relative;
  overflow: hidden;
  border-radius: 4px;
  background: repeating-conic-gradient(#1b1d2a 0 25%, #222433 0 50%) 0 0 / 24px 24px;
  box-shadow: 0 0 0 1px var(--p-surface-600);
}

.frame.light {
  background: repeating-conic-gradient(#e5e7eb 0 25%, #f8fafc 0 50%) 0 0 / 24px 24px;
}

.frame.ref {
  background-color: #000;
  background-position: center;
  background-repeat: no-repeat;
  background-size: cover;
}

.hit {
  position: absolute;
  inset: 0;
  touch-action: none;
  user-select: none;
}

.mover {
  position: absolute;
  padding: 0;
  border: 0;
  background: transparent;
  pointer-events: none;
}

.mover:focus-visible {
  outline: 2px solid var(--p-primary-color);
}
</style>
