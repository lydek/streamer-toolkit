<template>
  <!-- A block behind each variable of the input or textarea in the slot. The field keeps the text and draws it, so
       typing, input methods, undo, paste and the length limit stay the browser's own. -->
  <FullNote :value="value" :max="max">
    <div
      ref="root"
      class="var-blocks"
      @input="refresh"
      @keydown="onKeydown"
      @keyup="refresh"
      @focusin="refresh"
      @focusout="refresh"
      @selectionchange="refresh"
      @scroll.capture="paint"
      @mousedown="hold"
      @click="pick"
    >
      <div ref="layer" class="paint" aria-hidden="true">
        <!-- On one line: every space here would shift the text. -->
      <div class="clip"><div ref="words"><template v-for="(p, i) in pieces" :key="i"><mark v-if="p.ok !== undefined" :class="{ bad: !p.ok }">{{ p.text }}</mark><template v-else>{{ p.text }}</template></template></div></div>
      </div>
      <slot />
    </div>
  </FullNote>
</template>

<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
import FullNote from './FullNote.vue'
import { variables } from './varBlocks'

/** `value` is the field's model: it repaints when the page fills the field. `known` says which `{…}` are variables. */
const props = withDefaults(defineProps<{ value?: string; known: (inner: string) => boolean }>(), { value: '' })

const root = useTemplateRef<HTMLElement>('root')
const layer = useTemplateRef<HTMLElement>('layer')
const words = useTemplateRef<HTMLElement>('words')
const field = () => root.value?.querySelector<HTMLInputElement | HTMLTextAreaElement>('input, textarea')
/** The field's `maxlength`, when it has one. */
const max = ref(Infinity)

/** What the field shows, which while an input method composes is ahead of its model. */
const text = ref(props.value)
const pieces = computed(() => {
  const out: { text: string; ok?: boolean }[] = []
  let at = 0
  for (const v of variables(text.value, props.known)) {
    out.push({ text: text.value.slice(at, v.start) }, { text: text.value.slice(v.start, v.end), ok: v.ok })
    at = v.end
  }
  out.push({ text: text.value.slice(at) })
  return out
})

/** What decides where the field puts each letter. */
const COPIED = [
  'font', 'letterSpacing', 'wordSpacing', 'textTransform', 'textIndent', 'textAlign', 'lineHeight', 'tabSize',
  'whiteSpace', 'wordBreak', 'overflowWrap', 'direction', 'borderRadius',
  'paddingTop', 'paddingRight', 'paddingBottom', 'paddingLeft',
] as const

function paint() {
  const f = field()
  const l = layer.value
  const w = words.value
  if (!f || !l || !w) return
  text.value = f.value
  if (f.maxLength >= 0) max.value = f.maxLength
  const css = getComputedStyle(f)
  for (const name of COPIED) l.style[name] = css[name]
  const px = (v: string) => parseFloat(v) || 0
  const borders = px(css.borderLeftWidth) + px(css.borderRightWidth)
  // An input says `normal` for `white-space` and still keeps its text on one line, spaces and all. Its `client*` sizes
  // leave its padding out in Chrome, so its box is worked out from the borders alone.
  const line = f.tagName === 'INPUT'
  l.classList.toggle('line', line)
  if (line) l.style.whiteSpace = 'pre'
  const scrollbar = line ? 0 : Math.max(0, f.offsetWidth - f.clientWidth - Math.round(borders))
  l.style.left = `${f.offsetLeft + px(css.borderLeftWidth)}px`
  l.style.top = `${f.offsetTop + px(css.borderTopWidth)}px`
  // The computed width keeps the fraction that the `offset*` sizes round away, which would wrap a line elsewhere.
  l.style.width = `${px(css.width) - borders - scrollbar}px`
  l.style.height = line ? `${f.offsetHeight - px(css.borderTopWidth) - px(css.borderBottomWidth)}px` : `${f.clientHeight}px`
  w.style.transform = `translate(${-f.scrollLeft}px, ${-f.scrollTop}px)`
}

/** Now, and again once the field has scrolled to its caret. */
function refresh() {
  paint()
  requestAnimationFrame(paint)
}

const hit = (test: (v: { start: number; end: number }) => boolean) =>
  variables(field()!.value, props.known).find((v) => v.ok && test(v))

/** Backspace after a variable, or Delete before it, selects it; the browser's own delete then removes it, so undo
    brings it back. */
function onKeydown(e: KeyboardEvent) {
  refresh()
  if (e.key !== 'Backspace' && e.key !== 'Delete') return
  // 229: a key an input method is handling.
  if (e.isComposing || e.keyCode === 229 || e.ctrlKey || e.altKey || e.metaKey) return
  const f = field()!
  const at = f.selectionStart
  if (at === null || at !== f.selectionEnd) return
  const v = hit((v) => (e.key === 'Backspace' ? v.end : v.start) === at)
  if (v) f.setSelectionRange(v.start, v.end)
}

/** The selection before this press on the field, `[-1, -1]` when it did not have the focus. */
let held: [number, number] | null = null
function hold(e: MouseEvent) {
  const f = field()
  if (!f || e.target !== f) return
  held = document.activeElement === f ? [f.selectionStart!, f.selectionEnd!] : [-1, -1]
}

/** A click in a variable selects all of it. A second one leaves the caret inside, to change what follows the `:`. */
function pick(e: MouseEvent) {
  const was = held
  held = null
  const f = field()
  // No press: a click on the field's label.
  if (!f || !was || e.shiftKey) return
  const at = f.selectionStart
  if (at === null || at !== f.selectionEnd) return
  const v = hit((v) => v.start < at && at < v.end)
  if (v && !(was[0] === v.start && was[1] === v.end)) f.setSelectionRange(v.start, v.end)
}

watch(() => props.value, () => void nextTick(refresh))

// A dialog opening, a narrower window or larger text changes the field's size.
let observer: ResizeObserver | undefined
onMounted(() => {
  refresh()
  if (typeof ResizeObserver === 'undefined') return
  observer = new ResizeObserver(paint)
  observer.observe(field()!)
})
onBeforeUnmount(() => observer?.disconnect())
</script>

<style scoped>
.var-blocks {
  position: relative;
  display: grid;
  min-width: 0;
}

/* The block shows through the field, so the field's own background moves to the layer behind it. */
.var-blocks > :slotted(input),
.var-blocks > :slotted(textarea) {
  position: relative;
  width: 100%;
  background: transparent;
}

.paint {
  position: absolute;
  box-sizing: border-box;
  overflow: hidden;
  background: var(--p-inputtext-background);
  color: transparent;
  pointer-events: none;
  user-select: none;
}

/* An input centres its one line, and shows none of it in its padding. */
.paint.line {
  display: flex;
  align-items: center;
}

.line .clip {
  flex: 1;
  min-width: 0;
  clip-path: inset(-2px -1px);
}

mark {
  border-radius: 3px;
  background: color-mix(in srgb, var(--p-primary-color) 24%, transparent);
  box-shadow: 0 0 0 1px var(--p-primary-color);
  color: transparent;
  box-decoration-break: clone;
}

/* Not by colour alone. */
mark.bad {
  background: color-mix(in srgb, var(--p-red-400) 24%, transparent);
  box-shadow: 0 0 0 1px var(--p-red-400);
  text-decoration: underline wavy var(--p-red-400);
}

@media (forced-colors: active) {
  .paint {
    visibility: hidden;
  }
}
</style>
