<template>
  <figure class="map">
    <svg ref="svg" :viewBox="`${view.left} ${view.top} ${view.width} ${view.height}`" preserveAspectRatio="xMinYMin" role="img" :aria-label="label">
      <rect v-bind="rect(frame)" class="frame" />
      <rect v-for="o in others" :key="o.id" v-bind="rect(o.box)" :transform="o.turn" class="other" />
      <rect v-if="reference" v-bind="rect(reference.box)" :transform="reference.turn" class="reference" />
      <rect v-bind="rect(current.box)" :transform="current.turn" class="current" />
      <rect v-if="target" v-bind="rect(target.box)" :transform="target.turn" class="target" />
      <!-- A line without length: its round end stays the same size on screen at any scale. -->
      <path :d="`M${point.x} ${point.y}h0`" class="point" />
      <!-- What is held to move the item: its box and a little around it, for a small one. A finger on it must not
           scroll the page; `touch-action` does nothing on a shape inside an SVG. -->
      <rect
        v-if="movable || held"
        v-bind="rect(current.box)"
        :transform="current.turn"
        class="grab"
        @touchstart.prevent
        @pointerdown="grab"
        @pointermove="move"
        @pointerup="$event.pointerId === from?.id && end('drop')"
        @pointercancel="$event.pointerId === from?.id && end('cancel')"
      />
    </svg>
    <figcaption v-if="$slots.default"><slot></slot></figcaption>
  </figure>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, ref, useTemplateRef } from 'vue'
import type { Box } from './relativeAlign'

// Where the item being edited sits, to scale: the canvas (or its group), the other items' boxes, the item, and a dashed
// outline where a choice would put it.
interface Shape {
  box: Box
  /** Its turn and flip, as an SVG transform. */
  turn?: string
  /** What it covers, turned. */
  extent: Box
}
const { frame, current, target } = defineProps<{
  label: string
  frame: Box
  others: (Shape & { id: number })[]
  current: Shape
  /** The item's anchor point. */
  point: { x: number; y: number }
  /** The item it is aligned to. */
  reference?: Shape
  target?: Shape
  /** The item can be dragged. */
  movable?: boolean
}>()
const emit = defineEmits<{
  grab: []
  /** How far it was dragged and how near counts as touching, in canvas pixels. */
  move: [by: { x: number; y: number }, near: number]
  drop: []
  cancel: []
}>()

const rect = (b: Box) => ({ x: b.left, y: b.top, width: b.width, height: b.height })
// The frame, and what reaches out of it by up to its own size; farther out, the frame would shrink to a dot.
const fitted = computed(() => {
  const boxes = [frame, current.extent, ...(target ? [target.extent] : [])]
  const span = (start: 'left' | 'top', size: 'width' | 'height') => {
    const from = Math.max(frame[start] - frame[size], Math.min(...boxes.map((b) => b[start])))
    const to = Math.min(frame[start] + 2 * frame[size], Math.max(...boxes.map((b) => b[start] + b[size])))
    return [from, to - from]
  }
  const [left, width] = span('left', 'width')
  const [top, height] = span('top', 'height')
  const edge = Math.max(width, height) * 0.015
  return { left: left - edge, top: top - edge, width: width + 2 * edge, height: height + 2 * edge }
})

// Dragging: the map keeps its scale until the item is let go.
const svg = useTemplateRef('svg')
const held = ref<typeof fitted.value>()
const view = computed(() => held.value ?? fitted.value)
// `id`: the finger or mouse that took hold; another one on the item changes nothing.
let from: { id: number; x: number; y: number; scale: number } | undefined
function grab(e: PointerEvent) {
  const scale = svg.value?.getScreenCTM()?.a
  // A mouse, a finger and a pen may each be the primary one of their kind.
  if (e.button !== 0 || !e.isPrimary || !scale || (from && from.id !== e.pointerId)) return
  ;(e.currentTarget as Element).setPointerCapture(e.pointerId)
  from = { id: e.pointerId, x: e.clientX, y: e.clientY, scale }
  held.value = fitted.value
  window.addEventListener('keydown', escape, true)
  emit('grab')
}
function move(e: PointerEvent) {
  if (from?.id === e.pointerId) emit('move', { x: (e.clientX - from.x) / from.scale, y: (e.clientY - from.y) / from.scale }, 6 / from.scale)
}
function end(how: 'drop' | 'cancel') {
  if (!from) return
  from = held.value = undefined
  window.removeEventListener('keydown', escape, true)
  if (how === 'drop') emit('drop')
  else emit('cancel')
}
function escape(e: KeyboardEvent) {
  if (e.key !== 'Escape') return
  e.stopPropagation()
  end('cancel')
}
onBeforeUnmount(() => end('cancel'))
</script>

<style scoped>
.map {
  display: grid;
  gap: 0.25rem;
  margin: 0;
}

svg {
  display: block;
  width: 100%;
  max-height: 16rem;
  user-select: none;
}

rect,
path {
  fill: none;
  pointer-events: none;
  vector-effect: non-scaling-stroke;
}

.grab {
  stroke: transparent;
  stroke-width: 16px;
  pointer-events: all;
  cursor: grab;
}

.grab:active {
  cursor: grabbing;
}

.frame,
.other {
  stroke: var(--p-surface-500);
}

.frame {
  fill: var(--p-surface-950);
}

.reference {
  fill: color-mix(in srgb, var(--p-text-color) 12%, transparent);
  stroke: var(--p-text-color);
  stroke-width: 1.5px;
}

.current {
  fill: color-mix(in srgb, var(--p-primary-color) 30%, transparent);
  stroke: var(--p-primary-color);
  stroke-width: 2px;
}

.target {
  stroke: var(--p-primary-color);
  stroke-width: 2px;
  stroke-dasharray: 6 4;
}

.point {
  stroke: var(--p-primary-color);
  stroke-width: 9px;
  stroke-linecap: round;
}

figcaption {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}
</style>
