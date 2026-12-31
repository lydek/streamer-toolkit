<template>
  <!-- OBS's audio inputs of one scene (the live one by default): fader, mute and monitoring, applied to OBS at once. -->
  <FullPage tile="mixer" :status="t('mixer.summary')">
    <p v-if="live.status === 'loading'">{{ t('app.loading') }}</p>
    <!-- OBS down: the page's notice (FullPage) says so; nothing more here. -->
    <template v-else-if="!obsReady(state) && servicesDown.obs" />
    <p v-else-if="!obsReady(state)" role="status">
      {{ t('scene.notConnected') }}
      <RouterLink to="/settings/connections#obs">{{ t('scene.connect') }}</RouterLink>
    </p>
    <section v-else class="stack mix-page" :aria-label="t('mixer.inputs')">
      <div class="mix-head">
        <label for="mix-scene">{{ t('mixer.scene') }}</label>
        <Select :model-value="mixPick" input-id="mix-scene" :aria-label="t('mixer.scene')" :options="pickOptions" option-label="label" option-value="value" :filter="pickOptions.length > 15" reset-filter-on-hide @update:model-value="setMixPick" />
        <span v-if="scene === state.scene" class="tag">{{ t('scene.onAir') }}</span>
        <span v-else-if="state.studioMode && scene === state.preview" class="tag preview">{{ t('scene.preview') }}</span>
        <span class="muted shared">{{ t('mixer.shared') }}</span>
      </div>
      <div class="mix-head">
        <label for="mix-mic">{{ t('mixer.mic') }}</label>
        <Select
          :model-value="mic ?? null"
          input-id="mix-mic"
          :aria-label="t('mixer.mic')"
          :options="state.inputs.map((i) => i.name)"
          :placeholder="t('mixer.micNone')"
          :filter="state.inputs.length > 15"
          reset-filter-on-hide
          :loading="mic === undefined"
          show-clear
          @update:model-value="pickMic"
        />
        <span v-if="mic && !state.inputs.some((i) => i.name === mic)" class="muted">{{ t('mixer.micMissing', { input: mic }) }}</span>
      </div>
      <ShownList skip pin :items="sections.on" :beside="sections.off" :label="t('mixer.search')" :text="(i) => i.name">
        <template #head>
          <h2 :title="scene">{{ t('mixer.inScene', { scene }) }}</h2>
        </template>
        <template #default="{ items, matched, beside }">
          <p v-if="!sections.on.length" class="muted">{{ t('mixer.none') }}</p>
          <ul class="mix-list">
            <MixerRow v-for="i in items" :key="i.name" :input="i" :level="meters.get(i.name)" :mic="i.name === mic" :kind="kinds.get(i.name)" :scene-count="state.scenes.length" />
          </ul>
          <!-- All of them, whatever page the scene's are on. A search opens them, where its match may be, and so does a scene with none. -->
          <details v-if="beside.length" class="mix-off" :open="offForced(items.length, matched + beside.length) || offOpen || undefined" @toggle="toggleOff($event, !offForced(items.length, matched + beside.length))">
            <summary>{{ t('mixer.notInScene', { n: beside.length }) }}</summary>
            <ul class="mix-list">
              <MixerRow v-for="i in beside" :key="i.name" :input="i" :level="meters.get(i.name)" :mic="i.name === mic" :kind="kinds.get(i.name)" :scene-count="state.scenes.length" />
            </ul>
          </details>
        </template>
      </ShownList>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { ApiError } from './api'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'
import { servicesDown } from './status'
import { useLiveEvents } from './liveState'
import { FOLLOW_LIVE, FOLLOW_PREVIEW, mixPick, mixScene, mixSections, setMic, setMixPick, sourceKinds, useMeters, useMic } from './mixer'
import MixerRow from './MixerRow.vue'
import { obsReady } from './scenes'

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const state = computed(() => live.value.obsState)
const meters = useMeters(computed(() => obsReady(state.value)))
const mic = useMic()
async function pickMic(input: string | null) {
  try {
    await setMic(input)
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}
const scene = computed(() => (state.value ? mixScene(state.value, mixPick.value) : undefined))
const sections = computed(() => (state.value ? mixSections(state.value, scene.value) : { on: [], off: [] }))
const allCount = computed(() => sections.value.on.length + sections.value.off.length)
// Whether the user opened the sources outside the scene; a search or a scene without rows opens them without changing this.
const offOpen = ref(false)
function toggleOff(e: Event, chosen: boolean) {
  if (chosen) offOpen.value = (e.target as HTMLDetailsElement).open
}
const offForced = (inScene: number, matched: number) => matched < allCount.value || !inScene
const kinds = computed(() => (state.value ? sourceKinds(state.value) : new Map<string, string>()))
const pickOptions = computed(() => {
  const s = state.value
  if (!s) return []
  return [
    { value: FOLLOW_LIVE, label: t('mixer.followLive', { scene: s.scene ?? '' }) },
    ...(s.studioMode && s.preview ? [{ value: FOLLOW_PREVIEW, label: t('mixer.followPreview', { scene: s.preview }) }] : []),
    ...s.scenes.map((x) => ({ value: x.name, label: x.name })),
  ]
})
</script>

<style scoped>
/* As wide as the page's notices and tabs above it. */
.mix-page {
  padding: 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
  --page-bar-bg: var(--p-surface-900);
}

/* Pinned across the card, over its padding. */
.mix-page :deep(.bar-pin) {
  width: calc(100% + 2rem);
  max-width: none;
  margin-inline: -1rem;
  padding-inline: 1rem;
}

.mix-head {
  align-self: stretch;
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  max-width: 100%;
}

.mix-head > * {
  max-width: 100%;
}

/* Full width in the .stack column (it aligns to the start): the rows are size containers, which would shrink to nothing. */
.mix-list {
  align-self: stretch;
}

/* On its own line of the head row. */
.shared {
  flex-basis: 100%;
  font-size: 0.8125rem;
}

/* One width whatever is picked, so nothing beside it moves; a long scene or input name is cut short in its box. */
.mix-head :deep(.p-select) {
  width: min(16rem, 100%);
  min-width: 0;
}

.mix-page :deep(.shown-head) {
  align-self: stretch;
}

/* Its basis is not the scene's name: a longer one is cut short rather than push the search under it. */
.mix-page h2 {
  flex: 1 1 11rem;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Less than elsewhere: with the heading it then fits one line on every page wide enough to pin that line. */
.mix-page :deep(.shown-search) {
  flex-basis: 11rem;
}

.mix-off {
  align-self: stretch;
}

.mix-list {
  display: grid;
  margin: 0;
  padding: 0;
  list-style: none;
}

.mix-off summary {
  cursor: pointer;
  margin-bottom: 0.5rem;
}

.tag {
  font-size: 0.8125rem;
  color: var(--p-primary-color);
}

.tag.preview {
  color: var(--p-green-400);
}
</style>
