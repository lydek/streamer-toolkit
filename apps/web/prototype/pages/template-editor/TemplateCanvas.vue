<template>
  <!-- The template draws in a sandboxed frame with an opaque origin: nothing in it or in the extra CSS can reach the
       admin window. frame.js, the one script the CSP lets it run, draws what is posted to it and posts back geometry. -->
  <iframe ref="frameEl" class="template-canvas" sandbox="allow-scripts" tabindex="-1" :title="title" :srcdoc="srcdoc"></iframe>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import frameUrl from './frame.js?url&no-inline'
import { type Measured, scene } from './render'
import type { Draft } from './store'

const props = defineProps<{ state: Draft; title: string; selected?: string; handle?: boolean; replay?: number }>()
const emit = defineEmits<{ painted: [Measured] }>()

/** The icon font, which the frame's own document does not have: only those rules, with their URLs made absolute. */
function iconRules() {
  let css = ''
  for (const sheet of document.styleSheets) {
    for (const rule of sheet.cssRules) {
      if (!/^(@font-face[^}]*openicons|\.pi\b)/i.test(rule.cssText)) continue
      css += rule.cssText.replace(/url\("([^"]+)"\)/g, (_, url: string) => `url("${new URL(url, sheet.href ?? document.baseURI).href}")`)
    }
  }
  return css
}

const srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;height:100%;overflow:hidden;background:transparent}
body{color:#e2e8f0;font:400 1rem/1.5 system-ui,'Microsoft JhengHei',sans-serif}
#f{position:relative;width:100%;height:100%;container-type:inline-size;overflow:hidden;user-select:none}
.te-fill{position:absolute;inset:0;box-sizing:border-box;overflow:hidden}
.lyr{position:absolute;box-sizing:border-box;overflow-wrap:anywhere}
.mv{position:absolute;box-sizing:border-box}
.nd{position:relative}
[data-part],[data-layer]{outline:1px dashed transparent;outline-offset:1px}
.hover{outline-color:#ffffff70}
.sel{outline:2px solid #d8b7ff}
.te-handle{position:absolute;right:0;bottom:0;z-index:1;width:.8rem;height:.8rem;border:2px solid #04060f;border-radius:2px;background:#d8b7ff}
@keyframes pv-slide{from{transform:translateX(-1.5rem);opacity:0}}
@keyframes pv-fade{from{opacity:0}}
@keyframes pv-pop{from{transform:scale(.8);opacity:0}}
#f.pv-on [data-anim="slide"]{animation:pv-slide .6s ease-out both}
#f.pv-on [data-anim="fade"]{animation:pv-fade .8s ease-out both}
#f.pv-on [data-anim="pop"]{animation:pv-pop .5s ease-out both}
@media (prefers-reduced-motion:reduce){#f *{animation:none!important}}
.te-msg{display:flex;align-items:flex-start;gap:1.5cqw;padding:1.5cqw 2.5cqw}
.te-av{flex:none;display:grid;place-items:center;width:2em;height:2em;border-radius:50%;font-size:.8em;color:#fff}
.te-bdg{display:inline-grid;place-items:center;min-width:1.6em;height:1.6em;margin-right:.4em;padding-inline:.3em;border-radius:.35em;background:#4ade80;color:#052e16;font-size:.65em;font-weight:700;vertical-align:.15em;text-shadow:none}
.te-msg b{margin-right:1.5cqw}
.te-emote{display:inline-block;width:1.2em;height:1.2em;border-radius:.25em;background:#fbbf24;vertical-align:-.2em}
.te-ev{display:flex;align-items:center;gap:1.5cqw;padding:1.2cqw 2.5cqw}
.te-ev.te-off{opacity:.35}
.te-rtag{display:inline-block;margin:0 .4em 0 .3em;padding:0 .35em;border-radius:.3em;background:color-mix(in srgb,var(--rc) 22%,transparent);color:var(--rc);font-size:.7em;font-weight:700;vertical-align:.1em;text-shadow:none}
.te-ricon{display:inline-block;width:1em;height:1em;margin-right:.3em;border-radius:.2em;vertical-align:-.12em}
.te-fill.role-focus>:not(.hit){opacity:.3}
.te-alert{display:flex;flex-direction:column;align-items:center;justify-content:center;gap:.6cqw;text-align:center}
.te-alert.horiz{flex-direction:row;gap:1.5cqw}
.te-stamps{display:grid;justify-content:center}
.te-stamps i{box-sizing:border-box;display:grid;place-items:center;aspect-ratio:1;font-style:normal;font-size:2.2cqw}
.avatar{display:grid;place-items:center;border-radius:50%;flex:none;color:#fff}
${iconRules()}
</style></head><body><div id="f"></div><script src="${new URL(frameUrl, document.baseURI).href}"><\/script></body></html>`

const frameEl = ref<HTMLIFrameElement>()
const ready = ref(false)
const measured = shallowRef<Measured>()

// The frame's origin is opaque, so '*' is the only target there is; it gets the template's look and nothing else.
const post = (message: object) => frameEl.value?.contentWindow?.postMessage(message, '*')

function receive(e: MessageEvent) {
  if (!frameEl.value || e.source !== frameEl.value.contentWindow) return
  if (e.data?.type === 'te:ready') {
    // Again after the frame reloads (moved in the page).
    ready.value = true
    paint()
    if (props.replay !== undefined) post({ type: 'te:replay' })
  } else if (e.data?.type === 'te:painted') {
    measured.value = { width: e.data.width, height: e.data.height, nodes: e.data.nodes }
    emit('painted', measured.value)
  }
}
onMounted(() => window.addEventListener('message', receive))
onBeforeUnmount(() => window.removeEventListener('message', receive))

const drawing = computed(() => ({ ...scene(props.state), selected: props.selected, handle: props.handle }))
function paint() {
  if (ready.value) post({ type: 'te:paint', scene: drawing.value })
}
watch(drawing, paint, { flush: 'post' })
// Restarts the entrance animation; a redraw shows the end state.
watch(
  () => props.replay,
  () => post({ type: 'te:replay' }),
  { flush: 'post' },
)

defineExpose({ measured, hover: (index: number) => post({ type: 'te:hover', index }) })
</script>

<style scoped>
.template-canvas {
  display: block;
  width: 100%;
  height: 100%;
  border: 0;
  background: transparent;
  /* Light, as the framed page has no color-scheme of its own: a scheme that differs from the page's makes the
     browser paint the frame opaque white, and `normal` here takes the admin's dark one from its meta tag. */
  color-scheme: light;
  pointer-events: none;
}
</style>
