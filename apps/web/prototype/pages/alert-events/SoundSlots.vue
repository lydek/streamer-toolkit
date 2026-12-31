<template>
  <LoadFailed v-if="failed" :message="t('sound.loadFailed')" @retry="load" />
  <p v-else-if="!library">{{ t('app.loading') }}</p>
  <div v-else-if="layout === 'table'" class="slot-list" :class="{ volumes, extra: extraLabels }">
    <div v-if="volumes" class="slot-head" aria-hidden="true">
      <span>{{ t('sound.head.event') }}</span>
      <span>{{ t('sound.head.sound') }}</span>
      <span>{{ t('sound.volume') }}</span>
      <span v-for="label in extraLabels" :key="label">{{ label }}</span>
    </div>
    <div
      v-for="(s, i) in slots"
      :key="s.slot"
      class="slot-row"
      :class="{ current: current === s.slot }"
      :aria-current="current === s.slot || undefined"
      @click="emit('row', s.slot)"
      @focusin="emit('row', s.slot)"
    >
      <label :id="`sound-slot-${s.slot}`" class="slot-label">{{ s.label }}</label>
      <Select
        v-model="fields[i].value.value"
        :input-id="`sound-slot-${s.slot}-input`"
        :options="options"
        :filter="options.length > 15"
        reset-filter-on-hide
        option-label="label"
        option-value="value"
        :aria-labelledby="`sound-slot-${s.slot}`"
        @update:model-value="pickedSound(i)"
      />
      <div v-if="volumes" class="slot-volume">
        <Button
          :icon="previewUrl === previewOf(i) ? 'pi pi-stop' : 'pi pi-play'"
          rounded
          text
          :aria-label="t(previewUrl === previewOf(i) ? 'sound.stopPreviewOf' : 'sound.previewOf', { label: s.label })"
          :disabled="fields[i].value.value === 'silent'"
          @click="previewUrl === previewOf(i) ? stopPreview() : preview(i)"
        />
        <!-- Dragging changes only the number shown; letting go saves it. -->
        <input
          v-model.number="volumeOf(i).value.value"
          type="range"
          min="0"
          max="100"
          :aria-label="t('sound.volumeOf', { label: s.label })"
          :disabled="fields[i].value.value === 'silent' || (s.unbuilt && isFile(fields[i].value.value))"
          @change="volumeOf(i).commit()"
        />
        <output>{{ volumeOf(i).value.value }}%</output>
      </div>
      <!-- Two more settings of what uses the slot, under the `extraLabels` headings; `value` as saved, so a failed save changes nothing there. -->
      <slot name="extra" :slot-id="s.slot" :label="s.label" :value="fields[i].saved.value" />
      <div class="slot-actions">
        <Button
          v-if="playable"
          :label="t(testing === s.slot ? 'sound.stopInObs' : 'sound.playInObs')"
          :icon="testing === s.slot ? 'pi pi-stop' : 'pi pi-play'"
          severity="secondary"
          :aria-describedby="`sound-slot-${s.slot}`"
          :disabled="testing !== s.slot && !isFile(fields[i].value.value)"
          @click="testing === s.slot ? stop() : play(s.slot, fields[i].value.value)"
        />
        <slot name="actions" :slot-id="s.slot" :label="s.label" />
      </div>
    </div>
  </div>
  <template v-else-if="layout === 'rows'">
    <FormRow v-for="(s, i) in slots" :key="s.slot" :label="s.label" :label-id="`sound-slot-${s.slot}`">
      <div class="row">
        <Select
          v-model="fields[i].value.value"
          :input-id="`sound-slot-${s.slot}-input`"
          :options="options"
          :filter="options.length > 15"
          reset-filter-on-hide
          option-label="label"
          option-value="value"
          :aria-labelledby="`sound-slot-${s.slot}`"
          @update:model-value="fields[i].commit()"
        />
        <slot name="actions" :slot-id="s.slot" :label="s.label" />
      </div>
    </FormRow>
  </template>
  <div v-else class="stack">
    <template v-for="(s, i) in slots" :key="s.slot">
      <label :id="`sound-slot-${s.slot}`">{{ s.label }}</label>
      <div class="row">
        <Select
          v-model="fields[i].value.value"
          :input-id="`sound-slot-${s.slot}-input`"
          :options="options"
          :filter="options.length > 15"
          reset-filter-on-hide
          option-label="label"
          option-value="value"
          :aria-labelledby="`sound-slot-${s.slot}`"
          @update:model-value="fields[i].commit()"
        />
        <Button
          v-if="playable"
          :label="t(testing === s.slot ? 'sound.stopInObs' : 'sound.playInObs')"
          :icon="testing === s.slot ? 'pi pi-stop' : 'pi pi-play'"
          severity="secondary"
          :aria-describedby="`sound-slot-${s.slot}`"
          :disabled="testing !== s.slot && !isFile(fields[i].value.value)"
          @click="testing === s.slot ? stop() : play(s.slot, fields[i].value.value)"
        />
        <!-- More controls for this slot, e.g. a test of what uses the sound. -->
        <slot name="actions" :slot-id="s.slot" :label="s.label" />
      </div>
    </template>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { computed, effectScope, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import chimeUrl from '../../../src/overlay/alerts/chime.wav'
import { type Schemas, api, client } from '../../../src/admin/api'
import { settingQueue, useDrawerSetting } from '../../../src/admin/drawer'
import FormRow from '../../../src/admin/FormRow.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import { previewUrl, stopPreview, togglePreview, toggleTimelinePreview } from '../../../src/admin/preview'
import { isCombo, previewTimeline, soundLabel } from '../../../src/admin/combo'

// Each slot is applied at once. DEFAULT is its default (the built-in sound for alerts, silence otherwise); not '',
// which Select shows as nothing chosen.
const DEFAULT = 'default'
// `playable`: each slot gets a button that plays its sound on the sound overlay, to test it in OBS.
// `volumes` (table layout, with `builtIn`): each slot gets a preview and a volume slider — the slot's own volume for
// the built-in sound, the library sound's one (as on 音效) for a file.
// `unbuilt` on a slot: the Host does not have it yet (dev mode only), so what is picked for it stays in memory, and a
// file's volume, which is the library's, cannot be changed there.
const props = withDefaults(
  defineProps<{
    slots: { slot: string; label: string; unbuilt?: boolean }[]
    builtIn?: boolean
    playable?: boolean
    volumes?: boolean
    extraLabels?: [string, string]
    layout?: 'stack' | 'table' | 'rows'
    /** Table layout: the slot whose row is marked. */
    current?: string
  }>(),
  { layout: 'stack' },
)
const emit = defineEmits<{
  played: []
  error: [unknown]
  /** Table layout: a slot's row was clicked or got the focus. */
  row: [slot: string]
  /** With `volumes`: a slot's preview starts from the beginning; a silent one has no sound. */
  previewed: [slot: string]
}>()
const { t } = useI18n()
const library = shallowRef<Schemas['SoundLibrary']>()
const failed = ref(false)

const putSlot = (slot: string, v: string, built_in_volume?: number) =>
  api(
    client.PUT('/api/admin/sounds/slots/{slot}', {
      params: { path: { slot } },
      body: { sound: v === DEFAULT ? null : v, built_in_volume },
    }),
  )

const fields = props.slots.map(({ slot, unbuilt }) => {
  const put = unbuilt ? async () => {} : putSlot
  // The choice and the built-in volume go in the same PUT, so they save one at a time.
  const queue = settingQueue()
  const saved = ref(DEFAULT)
  const field = useDrawerSetting(saved, (v) => put(slot, v), queue)
  const savedVolume = ref(0)
  const builtInVolume = useDrawerSetting(savedVolume, (v) => put(slot, saved.value, v), queue)
  return Object.assign(field, { saved, builtInVolume, savedVolume })
})

// One setting per library sound, shared by every row that plays it. Made once the library is in, in a scope that
// ends with this component.
const scope = effectScope()
onBeforeUnmount(() => scope.stop())
function soundSetting({ id, label, volume }: Schemas['Sound']) {
  return useDrawerSetting(ref(volume), (v) =>
    api(client.PUT('/api/admin/sounds/{id}', { params: { path: { id } }, body: { label, volume: v } })),
  )
}
const soundVolumes = shallowRef(new Map<string, ReturnType<typeof soundSetting>>())

const volumeOf = (i: number) => soundVolumes.value.get(fields[i].value.value) ?? fields[i].builtInVolume

// The slot is in the URL's fragment, so rows playing the same sound each have their own preview button.
function previewOf(i: number) {
  const v = fields[i].value.value
  return `${soundVolumes.value.has(v) ? `/sounds/${v}` : chimeUrl}#${props.slots[i].slot}`
}

// From the beginning, also while it plays. A combo has no file: it plays its timeline, as on 音效; a file plays itself.
function preview(i: number) {
  stopPreview()
  emit('previewed', props.slots[i].slot)
  if (fields[i].value.value === 'silent') return
  const entry = library.value?.sounds.find((s) => s.id === fields[i].value.value)
  const volume = volumeOf(i).value.value
  if (entry && isCombo(entry)) toggleTimelinePreview(previewOf(i), previewTimeline(entry.steps, volume))
  else togglePreview(previewOf(i), volume)
}

const stopRowPreview = (slot: string) => {
  if (previewUrl.value?.endsWith(`#${slot}`)) stopPreview()
}
onBeforeUnmount(() => props.slots.forEach((s) => stopRowPreview(s.slot)))

function pickedSound(i: number) {
  void fields[i].commit()
  if (props.volumes) preview(i)
}

const options = computed(() => [
  ...(props.builtIn
    ? [
        { value: DEFAULT, label: t('sound.builtIn') },
        { value: 'silent', label: t('sound.silent') },
      ]
    : [{ value: DEFAULT, label: t('sound.silent') }]),
  // A combo is marked, as it is in the sound library.
  ...(library.value?.sounds ?? []).map((s) => ({ value: s.id, label: soundLabel(s, t) })),
])

const isFile = (v: string) => v !== DEFAULT && v !== 'silent'

// The slot whose sound was last sent to OBS: its button stops it until the sound's length has passed (or, not yet
// measured, until pressed).
const testing = ref<string>()
let ended: ReturnType<typeof setTimeout> | undefined
function testOver() {
  clearTimeout(ended)
  testing.value = undefined
}
onBeforeUnmount(() => clearTimeout(ended))

async function play(slot: string, id: string) {
  try {
    await api(client.POST('/api/admin/sounds/{id}/play', { params: { path: { id } } }))
    testOver()
    testing.value = slot
    const ms = library.value?.sounds.find((s) => s.id === id)?.duration_ms
    if (ms) ended = setTimeout(testOver, ms)
    emit('played')
  } catch (e) {
    emit('error', e)
  }
}

async function stop() {
  try {
    await api(client.POST('/api/admin/sounds/stop'))
    testOver()
  } catch (e) {
    emit('error', e)
  }
}

async function load() {
  try {
    library.value = await api(client.GET('/api/admin/sounds'))
    failed.value = false
  } catch {
    failed.value = true
    return
  }
  props.slots.forEach(({ slot, unbuilt }, i) => {
    // Alert and check-in slots hold one sound; a list (only reward slots take one) counts as its first.
    const value = library.value!.slots[slot]
    const chosen = (Array.isArray(value) ? value[0] : value) ?? DEFAULT
    // Without a built-in sound, "silent" is the default.
    fields[i].saved.value = !props.builtIn && chosen === 'silent' ? DEFAULT : chosen
    // The Host names no volume for an unbuilt slot: what it starts every built-in sound at.
    fields[i].savedVolume.value = library.value!.built_in_volumes?.[slot] ?? (unbuilt ? 60 : 0)
  })
  if (props.volumes && scope.active) {
    soundVolumes.value = scope.run(() => new Map(library.value!.sounds.map((s) => [s.id, soundSetting(s)])))!
  }
}
onMounted(load)

defineExpose({
  preview: (slot: string) => {
    const i = props.slots.findIndex((s) => s.slot === slot)
    if (i < 0) return
    if (library.value) preview(i)
    // No sound to play until the library is in: the picture alone.
    else emit('previewed', slot)
  },
})
</script>

<style scoped>
.slot-list {
  container-type: inline-size;
  max-width: 52rem;
  margin-top: 0.75rem;
  padding: 0 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.slot-row {
  display: grid;
  grid-template-columns: minmax(8rem, 14rem) minmax(0, 20rem) auto;
  gap: 0.5rem 1.25rem;
  align-items: center;
  padding: 0.625rem 0;
}

.slot-row + .slot-row {
  border-top: 1px solid var(--p-surface-800);
}

.slot-row.current {
  margin-inline: -1rem;
  padding-inline: 1rem;
  background: var(--p-surface-800);
}

.volumes {
  max-width: 58rem;
}

.volumes .slot-row,
.slot-head {
  /* Fixed widths, so the heading row's columns line up with the rows'. */
  grid-template-columns: 7rem minmax(0, 12rem) minmax(11rem, 1fr) 6rem;
  gap: 0.25rem 1rem;
}

.volumes.extra {
  max-width: 76rem;
}

.volumes.extra .slot-row,
.volumes.extra .slot-head {
  grid-template-columns: 6rem minmax(0, 12rem) minmax(11rem, 1fr) minmax(0, 12rem) 11.5rem 6rem;
}

.slot-head {
  display: grid;
  padding-top: 0.625rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 600;
}

.slot-volume {
  display: flex;
  align-items: center;
  gap: 0.375rem;
}

.slot-volume input {
  flex: 1;
  min-width: 0;
  accent-color: var(--p-primary-color);
}

.slot-volume output {
  min-width: 2.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.slot-row :deep(.p-select) {
  min-width: 0;
  max-width: 100%;
}

.slot-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}

/* No room for one line: the two extra settings go under the sound and its volume. */
@container (48rem < width <= 60rem) {
  .volumes.extra .slot-head {
    display: none;
  }

  .volumes.extra .slot-row {
    grid-template-columns: 6rem minmax(0, 1fr) minmax(0, 1fr) 6rem;
    row-gap: 0.5rem;
  }

  .volumes.extra .slot-label,
  .volumes.extra .slot-actions {
    grid-row: 1 / span 2;
  }

  .volumes.extra .slot-actions {
    grid-column: 4;
  }
}

@container (max-width: 34rem) {
  .slot-row {
    grid-template-columns: minmax(0, 1fr);
  }

  .slot-actions {
    justify-content: flex-start;
  }
}

@container (max-width: 48rem) {
  .volumes .slot-row,
  .volumes.extra .slot-row {
    grid-template-columns: minmax(0, 1fr);
  }

  .slot-head {
    display: none;
  }

  .volumes .slot-actions {
    justify-content: flex-start;
  }
}

.row {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.row :deep(.p-select) {
  min-width: 0;
  max-width: 100%;
}
</style>
