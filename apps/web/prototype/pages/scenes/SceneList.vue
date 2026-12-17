<template>
  <!-- OBS's scenes as buttons; the one picked is pressed: the one on air, or in studio mode the one in the preview.
       Shared by the scene page (`list`: one row per scene, as the prototype) and its drawer (a row of buttons). -->
  <!-- `more`: rows are hidden below its scroll box (the scene page caps its height), so the page fades the last one. -->
  <ul v-if="list" ref="listEl" class="scene-list" :class="{ more }" @scroll.passive="measure">
    <li v-for="s in state.scenes" :key="s.name">
      <button
        type="button"
        :class="{ live: s.name === state.scene, preview: state.studioMode && s.name === state.preview }"
        :title="s.name"
        :aria-pressed="s.name === picked"
        :disabled="busy || servicesDown.obs"
        @click="choose(s.name)"
      >
        <span class="thumb" aria-hidden="true"></span>
        <span class="name">{{ s.name }}</span>
        <span v-if="s.name === state.scene" class="stag live">{{ t('scene.onAir') }}</span>
        <span v-if="state.studioMode && s.name === state.preview" class="stag preview">{{ t('scene.preview') }}</span>
      </button>
    </li>
  </ul>
  <ul v-else class="scenes">
    <li v-for="s in limit ? firstKeeping(state.scenes, limit, (x) => x.name === picked) : state.scenes" :key="s.name">
      <Button
        :label="s.name"
        :severity="s.name !== picked ? 'secondary' : undefined"
        :aria-pressed="s.name === picked"
        :disabled="busy || servicesDown.obs"
        @click="choose(s.name)"
      />
      <span v-if="s.name === state.scene" class="tag">{{ t('scene.onAir') }}</span>
      <span v-if="state.studioMode && s.name === state.preview" class="tag preview">{{ t('scene.preview') }}</span>
    </li>
  </ul>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { successToast } from '../../../src/admin/toasts'
import { servicesDown } from '../../../src/admin/status'
import { firstKeeping } from '../../../src/admin/tabs'
import { type StreamingState, previewScene, switchScene } from '../../../src/admin/scenes'

const props = defineProps<{ state: StreamingState & { scene: string }; list?: boolean; limit?: number }>()
const emit = defineEmits<{ error: [e: unknown] }>()
const { t } = useI18n()
const toast = useToast()
const busy = ref(false)
const picked = computed(() => (props.state.studioMode ? props.state.preview : props.state.scene))

const listEl = ref<HTMLElement>()
const more = ref(false)
// 2px: rows land on sub-pixels at 125–150% scaling.
const measure = () => {
  const el = listEl.value
  more.value = !!el && el.scrollTop + el.clientHeight < el.scrollHeight - 2
}
// Its own size, the window's (widening back into the capped box may not resize the list) and the scenes it holds.
const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(measure)
onMounted(() => {
  if (listEl.value) observer?.observe(listEl.value)
  addEventListener('resize', measure)
  measure()
})
onBeforeUnmount(() => {
  observer?.disconnect()
  removeEventListener('resize', measure)
})
watch(
  () => props.state.scenes.length,
  () => void nextTick(measure),
)

async function choose(scene: string) {
  if (scene === picked.value) {
    if (!props.state.studioMode) toast.add(successToast(t('scene.switched', { scene })))
    return
  }
  busy.value = true
  try {
    await (props.state.studioMode ? previewScene(scene) : switchScene(scene))
    if (!props.state.studioMode) toast.add(successToast(t('scene.switched', { scene })))
  } catch (e) {
    emit('error', e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
/* Its own list reset: the parent's styles never reach a child's root (that left the scene page's list indented). */
.scenes,
.scene-list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.scenes {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

/* A row is the thumbnail, the padding and the 2px border: the scene page counts rows from these. */
.scene-list {
  --sc-gap: 0.375rem;
  --sc-pad: 0.375rem;
  --sc-thumb-h: 1.6875rem;
  --sc-row: calc(var(--sc-thumb-h) + 2 * var(--sc-pad) + 4px);

  display: grid;
  /* One column of the list's width: a long name ends in an ellipsis instead of widening it. */
  grid-template-columns: minmax(0, 1fr);
  gap: var(--sc-gap);
}

.scene-list button {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  width: 100%;
  padding: var(--sc-pad) 0.5rem;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
}

.scene-list button:hover:not(:disabled) {
  background: var(--p-surface-800);
}

.scene-list button.live {
  border-color: var(--p-red-400);
}

.scene-list button.preview {
  border-color: var(--p-green-400);
}

.scene-list button[aria-pressed='true'] {
  font-weight: 600;
}

.thumb {
  flex: none;
  width: 3rem;
  height: var(--sc-thumb-h);
  border-radius: 4px;
  background: var(--p-surface-700);
}

/* Stand-ins for the scene pictures, the single-file prototype's colours. */
.scene-list li:nth-child(1) .thumb {
  background: #3a2f5a;
}

.scene-list li:nth-child(2) .thumb {
  background: #1f4b5a;
}

.scene-list li:nth-child(3) .thumb {
  background: #1f3f5a;
}

.scene-list li:nth-child(4) .thumb {
  background: #4b3f2a;
}

.scene-list li:nth-child(5) .thumb {
  background: #5a2f45;
}

.scene-list li:nth-child(6) .thumb {
  background: #4a2f45;
}

.scene-list li:nth-child(7) .thumb {
  background: #2f5a4b;
}

.scene-list li:nth-child(8) .thumb {
  background: #3f3a5a;
}

.scene-list li:nth-child(9) .thumb {
  background: #5a4a2f;
}

.scene-list li:nth-child(10) .thumb {
  background: #2f4a3a;
}

.scene-list li:nth-child(11) .thumb {
  background: #5a2f2f;
}

.scene-list li:nth-child(12) .thumb {
  background: #3a3d52;
}

.scene-list li:nth-child(13) .thumb {
  background: #323a52;
}

.scene-list li:nth-child(14) .thumb {
  background: #3a3a3a;
}

.name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stag {
  flex: none;
  padding: 0 0.5rem;
  border-radius: 999px;
  font-size: 0.75rem;
}

.scene-list .stag:first-of-type {
  margin-left: auto;
}

/* The same pills as the item table's heading on the scene page. */
.stag.live {
  background: color-mix(in srgb, var(--p-red-400) 20%, transparent);
  color: var(--p-red-300);
}

.stag.preview {
  background: color-mix(in srgb, var(--p-green-400) 20%, transparent);
  color: var(--p-green-300);
}

.scenes li {
  display: flex;
  align-items: center;
  gap: 0.25rem;
}

.tag {
  font-size: 0.8125rem;
  color: var(--p-primary-color);
}

.tag.preview {
  color: var(--p-green-400);
}
</style>
