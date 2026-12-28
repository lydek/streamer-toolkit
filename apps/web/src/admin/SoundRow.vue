<template>
  <li class="sound">
    <div class="line">
      <Button
        class="play"
        :icon="playing ? 'pi pi-stop' : 'pi pi-play'"
        rounded
        :aria-label="`${t(playing ? 'sound.stop' : 'sound.play')} ${sound.label}`"
        :aria-pressed="playing"
        @click="togglePreview(url, volume.value.value)"
      />
      <InputText
        v-model="label.value.value"
        class="name"
        :aria-label="t('sound.label')"
        autocomplete="off"
        :maxlength="limits.names.labelMax"
        @keydown.enter="label.commit()"
        @blur="label.commit()"
      />
      <!-- One not measured yet has no length: the page reads it when it opens. -->
      <span class="length">{{ sound.duration_ms == null ? '' : t('sound.seconds', { s: (sound.duration_ms / 1000).toFixed(1) }) }}</span>
      <!-- Dragging changes only the number shown; letting go saves it. -->
      <span class="volume">
        <input
          :id="`sound-volume-${sound.id}`"
          v-model.number="volume.value.value"
          type="range"
          min="0"
          max="100"
          :aria-label="t('sound.volume')"
          @change="volume.commit()"
        />
        <output :for="`sound-volume-${sound.id}`">{{ volume.value.value }}%</output>
      </span>
      <Button
        ref="deleteButton"
        class="delete"
        icon="pi pi-trash"
        severity="secondary"
        text
        rounded
        :aria-label="`${t('sound.delete')} ${sound.label}`"
        @click="ask"
      />
      <ul v-if="usedBy.length" class="used" :aria-label="t('sound.usedIn')">
        <li v-for="u in usedBy" :key="u">{{ u }}</li>
      </ul>
      <span v-else class="used unused">{{ t('sound.unused') }}</span>
    </div>
    <div v-if="confirming" class="confirm" role="group" :aria-label="t('sound.delete')" @keydown.esc.prevent.stop="cancel">
      <p v-if="combos.length">{{ t('sound.combo.inUse', { combos: formatList(combos.map((c) => c.label)) }) }}</p>
      <p v-else-if="usedBy.length">{{ t('sound.usedBy', { uses: formatList(usedBy) }) }}</p>
      <p v-else>{{ t('sound.notUsed') }}</p>
      <div class="buttons">
        <Button :label="t('sound.confirmDelete')" severity="danger" :disabled="busy || combos.length > 0" @click="remove" />
        <Button ref="cancelButton" :label="t('sound.cancel')" text @click="cancel" />
      </div>
    </div>
  </li>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import { previewUrl, stopPreview, togglePreview } from './preview'
import { formatList } from '../format'
import limits from '../api/limits.json'

// Callbacks as props, not emits: Vue drops an unmounted component's emits, and a search can take the row away
// while its save is on the way.
const props = defineProps<{
  sound: Schemas['Sound']
  usedBy: string[]
  onChanged: () => unknown
  onDeleted: (sound: Schemas['Sound']) => unknown
  onError: (e: unknown) => unknown
}>()
const { t } = useI18n()
// Combos that play this sound: deleting it waits until they are changed.
const combos = computed(() => props.sound.used_by_combos)

// PUT takes both values, so saves run one at a time from the last saved sound and never undo each other.
let saved = { label: props.sound.label, volume: props.sound.volume }
let queue: Promise<unknown> = Promise.resolve()
function put(patch: Partial<typeof saved>) {
  const run = queue.then(async () => {
    const s = await api(
      client.PUT('/api/admin/sounds/{id}', { params: { path: { id: props.sound.id } }, body: { ...saved, ...patch } }),
    )
    saved = { label: s.label, volume: s.volume }
    // The page's list (and its search) holds the sound, and a row drawn again starts from it.
    void props.onChanged()
  })
  queue = run.catch(() => {})
  return run
}
const labelSaved = ref(props.sound.label)
const label = useDrawerSetting(labelSaved, (v) => put({ label: v }))
const volumeSaved = ref(props.sound.volume)
const volume = useDrawerSetting(volumeSaved, (v) => put({ volume: v }))
// A row drawn again before the reload after its save arrived.
watch(
  () => props.sound.label,
  (v) => (labelSaved.value = saved.label = v),
)
watch(
  () => props.sound.volume,
  (v) => (volumeSaved.value = saved.volume = v),
)

// The read-only sound route; the admin window is on the Host's origin. One preview plays at a time.
const url = `/sounds/${props.sound.id}`
const playing = computed(() => previewUrl.value === url)
onBeforeUnmount(() => stopPreview(url))

const confirming = ref(false)
const busy = ref(false)
const deleteButton = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()
async function ask() {
  confirming.value = true
  await nextTick()
  cancelButton.value?.$el.focus()
}
async function cancel() {
  confirming.value = false
  await nextTick()
  deleteButton.value?.$el.focus()
}
async function remove() {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/sounds/{id}', { params: { path: { id: props.sound.id } } }))
    void props.onDeleted(props.sound)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.sound {
  padding: 0.75rem 1.25rem;
}

.sound + .sound {
  border-top: 1px solid var(--p-surface-800);
}

/* Play, name, length, volume, delete on one line; where it is used under the name. */
.line {
  display: grid;
  grid-template-columns: auto minmax(8rem, 1fr) 4rem minmax(10rem, 16rem) auto;
  align-items: center;
  gap: 0.375rem 1rem;
}

.name {
  min-width: 0;
  width: 100%;
}

.length {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
  text-align: end;
  white-space: nowrap;
}

.volume {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.volume input {
  flex: 1;
  min-width: 0;
  accent-color: var(--p-primary-color);
}

.volume output {
  width: 2.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.used {
  grid-column: 2 / -2;
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.unused {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.used li {
  padding: 0.125rem 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

/* Narrow page: the length and volume go under the name, the chips under those. */
@container view (max-width: 45rem) {
  .line {
    grid-template-columns: auto auto minmax(0, 1fr) auto;
  }

  .name {
    grid-column: 2 / 4;
  }

  .length {
    grid-column: 2;
    text-align: start;
  }

  .volume {
    grid-column: 3 / -1;
  }

  .used {
    grid-column: 2 / -1;
  }

  .delete {
    grid-column: 4;
    grid-row: 1;
  }
}

/* A small phone, or large text: the volume has a line to itself, or its slider would have no length left. */
@container view (max-width: 20rem) {
  .length,
  .volume {
    grid-column: 2 / -1;
  }
}

.confirm {
  margin-top: 0.75rem;
  overflow-wrap: anywhere;
}

.confirm p,
.confirm ul {
  margin: 0 0 0.5rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
</style>
