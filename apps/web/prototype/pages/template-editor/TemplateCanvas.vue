<template>
  <!-- The template draws in a sandboxed frame with an opaque origin: nothing in it or in the extra CSS can reach the
       admin window. frame.js, the one script the CSP lets it run, draws what is posted to it and posts back geometry. -->
  <iframe ref="frameEl" class="template-canvas" sandbox="allow-scripts" tabindex="-1" :title="title" :srcdoc="srcdoc"></iframe>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'
import { CARD_CSS } from './cards'
import type { Play } from './effects'
import frameScript from './frame.js?raw'
import { iconRules } from './iconRules'
import { type Measured, scene } from './render'
import type { Draft } from './store'

const props = defineProps<{ state: Draft; title: string; selected?: string; handle?: boolean; replay?: number | Play }>()
const emit = defineEmits<{ painted: [Measured] }>()

const srcdoc = `<!doctype html><html><head><meta charset="utf-8"><style>
html,body{margin:0;height:100%;overflow:hidden;background:transparent}
body{color:#e2e8f0;font:400 1rem/1.5 system-ui,'Microsoft JhengHei',sans-serif}
#f{position:relative;width:100%;height:100%;container-type:inline-size;overflow:hidden;user-select:none}
.te-all{position:absolute;inset:0}
.te-fill{position:absolute;inset:0;box-sizing:border-box;overflow:hidden}
.lyr{position:absolute;box-sizing:border-box;overflow-wrap:anywhere}
.mv{position:absolute;box-sizing:border-box}
.nd{position:relative}
[data-part],[data-layer]{outline:1px dashed transparent;outline-offset:1px}
.hover{outline-color:#ffffff70}
.sel{outline:2px solid #d8b7ff}
.te-handle{position:absolute;right:0;bottom:0;z-index:1;width:.8rem;height:.8rem;border:2px solid #04060f;border-radius:2px;background:#d8b7ff}
@media (prefers-reduced-motion:reduce){#f *{animation:none!important}}
.te-msg{display:flex;align-items:flex-start;gap:1.5cqw;padding:1.5cqw 2.5cqw}
.te-av,.avatar{position:relative}
.lk{position:absolute;inset:0}
.av-frame{position:absolute;background:center/contain no-repeat;pointer-events:none}
.av-frame.ring{box-sizing:border-box;background-size:cover;background-origin:border-box;mask:linear-gradient(#000 0 0) content-box exclude,linear-gradient(#000 0 0)}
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
.te-who{display:grid;min-width:0;margin-right:auto;line-height:1.5}
.te-stamps{display:grid;justify-content:center}
.te-stamps i{position:relative;box-sizing:border-box;display:grid;place-items:center;aspect-ratio:1;font-style:normal;font-size:min(2.2cqw,calc(var(--size)*.4))}
.te-cell{position:absolute;inset:0;box-sizing:border-box;display:grid;place-items:center}
[data-empty],[data-before]{opacity:0}
.te-count{display:inline-grid;justify-items:end}
.te-count>span{grid-area:1/1}
.avatar{display:grid;place-items:center;border-radius:50%;flex:none;color:#fff}
${CARD_CSS}
${iconRules()}
</style></head><body><div id="f"></div><script>${frameScript}<\/script></body></html>`

const frameEl = ref<HTMLIFrameElement>()
const ready = ref(false)
const measured = shallowRef<Measured>()

// The frame's origin is opaque, so '*' is the only target there is; it gets the template's look and nothing else.
const post = (message: object) => frameEl.value?.contentWindow?.postMessage(message, '*')
const play = () => post({ type: 'te:replay', ...(typeof props.replay === 'object' && props.replay) })

function receive(e: MessageEvent) {
  if (!frameEl.value || e.source !== frameEl.value.contentWindow) return
  if (e.data?.type === 'te:ready') {
    // Again after the frame reloads (moved in the page).
    ready.value = true
    paint()
    if (props.replay !== undefined) play()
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
// Plays the effects again; a redraw shows the parts at rest.
watch(() => props.replay, play, { flush: 'post' })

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
