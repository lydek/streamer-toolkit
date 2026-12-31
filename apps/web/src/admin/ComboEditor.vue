<template>
  <form class="editor" :aria-label="t('sound.combo.edit')" @submit.prevent="save">
    <div class="head">
      <InputText
        v-model="label"
        class="name"
        :aria-label="t('sound.label')"
        :placeholder="t('sound.label')"
        autocomplete="off"
        :maxlength="limits.names.labelMax"
        autofocus
      />
      <span class="volume">
        <label :for="`${uid}-volume`">{{ t('sound.volume') }}</label>
        <input :id="`${uid}-volume`" v-model.number="volume" type="range" min="0" max="100" />
        <output :for="`${uid}-volume`">{{ volume }}%</output>
      </span>
    </div>

    <ol ref="list" class="steps">
      <li v-for="(step, i) in steps" :key="step.key" class="step">
        <span class="no">{{ i + 1 }}</span>
        <template v-if="step.type === 'sound'">
          <Select
            v-model="step.sound_id"
            class="pick"
            :options="options"
            :filter="options.length > 15"
            reset-filter-on-hide
            option-label="label"
            option-value="value"
            :aria-label="t('sound.combo.pick', { n: i + 1 })"
            append-to="self"
          />
          <span class="volume">
            <input v-model.number="step.volume" type="range" min="0" max="100" :aria-label="t('sound.combo.stepVolume', { n: i + 1 })" />
            <output>{{ step.volume }}%</output>
          </span>
          <label class="num">
            <span>{{ t('sound.combo.repeat') }}</span>
            <InputNumber v-model="step.repeat" :min="1" :max="limits.sound.comboRepeatMax" :max-fraction-digits="0" :use-grouping="false" :suffix="` ${t('sound.combo.times')}`" />
          </label>
          <label class="num">
            <span>{{ t('sound.combo.gap') }}</span>
            <InputNumber v-model="step.gap_ms" :min="0" :max="limits.sound.comboGapMaxMs" :max-fraction-digits="0" :use-grouping="false" :suffix="` ${t('sound.combo.ms')}`" :disabled="step.repeat < 2" />
          </label>
        </template>
        <template v-else>
          <span class="kind"><i class="pi pi-clock" aria-hidden="true"></i>{{ t('sound.combo.wait') }}</span>
          <label class="num">
            <span class="sr-only">{{ t('sound.combo.wait') }} {{ i + 1 }}</span>
            <InputNumber v-model="step.ms" :min="0" :max="limits.sound.comboWaitMaxMs" :max-fraction-digits="0" :use-grouping="false" :suffix="` ${t('sound.combo.ms')}`" />
          </label>
        </template>
        <span class="move">
          <Button icon="pi pi-arrow-up" severity="secondary" text rounded :disabled="i === 0" :aria-label="t('sound.combo.up', { n: i + 1 })" @click="move(i, -1)" />
          <Button icon="pi pi-arrow-down" severity="secondary" text rounded :disabled="i === steps.length - 1" :aria-label="t('sound.combo.down', { n: i + 1 })" @click="move(i, 1)" />
          <Button icon="pi pi-trash" severity="secondary" text rounded :aria-label="t('sound.combo.remove', { n: i + 1 })" @click="secondPress($event) || removeStep(i)" />
        </span>
      </li>
    </ol>

    <div class="add">
      <Button :label="t('sound.combo.addSound')" icon="pi pi-plus" severity="secondary" :disabled="steps.length >= limits.sound.comboStepsMax" @click="addSound" />
      <Button :label="t('sound.combo.addWait')" icon="pi pi-clock" severity="secondary" :disabled="steps.length >= limits.sound.comboStepsMax" @click="addWait" />
    </div>

    <p v-if="shown" class="failed" role="alert">{{ shown }}</p>
    <div class="foot">
      <span class="total">{{ t('sound.combo.total', { s: (durationMs / 1000).toFixed(1), n: points }) }}</span>
      <Button
        :icon="previewing ? 'pi pi-stop' : 'pi pi-play'"
        :label="t(previewing ? 'sound.stop' : 'sound.play')"
        severity="secondary"
        :disabled="Boolean(problemKey)"
        @click="toggle"
      />
      <Button type="submit" :label="t('sound.combo.save')" :disabled="Boolean(problemKey) || !label.trim() || busy" />
      <Button :label="t('sound.cancel')" text @click="emit('cancel')" />
    </div>
  </form>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { computed, onBeforeUnmount, ref, useId, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, api, client } from './api'
import { type Combo, type Entry, type Step, expand, previewKey, previewTimeline, problem } from './combo'
import { keepFocus, secondPress } from './page'
import { previewUrl, stopPreview, toggleTimelinePreview } from './preview'
import limits from '../api/limits.json'

// A step with a key of its own, so moving one keeps its fields.
type Row = Step & { key: number }

const props = defineProps<{ files: Entry[]; combo?: Combo }>()
const emit = defineEmits<{ saved: [Combo]; cancel: [] }>()
const { t } = useI18n()
const uid = useId()

let keys = 0
const label = ref(props.combo?.label ?? '')
const volume = ref(props.combo?.volume ?? 100)
const steps = ref<Row[]>(
  props.combo?.steps.map((s) => ({ ...s, key: ++keys })) ?? [{ type: 'sound', sound_id: props.files[0]?.id ?? '', volume: 100, repeat: 1, gap_ms: 100, key: ++keys }],
)
const busy = ref(false)
const failure = ref('')

const options = computed(() => props.files.map((s) => ({ value: s.id, label: s.label })))
const lengthOf = (id: string) => props.files.find((s) => s.id === id)?.duration_ms
const timeline = computed(() => expand(steps.value, lengthOf))
const durationMs = computed(() => timeline.value.durationMs)
const points = computed(() => timeline.value.points.length)
// Each limit message names its own limit.
const PROBLEM_LIMITS: Record<string, Record<string, number>> = {
  tooManySteps: { max: limits.sound.comboStepsMax },
  tooManyPoints: { max: limits.sound.comboPointsMax },
  tooLong: { seconds: limits.sound.comboLengthMaxMs / 1000 },
}
const problemKey = computed(() => problem(steps.value, lengthOf))
// Shown as soon as it is true, under the steps, instead of a disabled button with no reason.
const shown = computed(() => (problemKey.value ? t(`sound.combo.error.${problemKey.value}`, PROBLEM_LIMITS[problemKey.value]) : failure.value))

const addSound = () => steps.value.push({ type: 'sound', sound_id: props.files[0]?.id ?? '', volume: 100, repeat: 1, gap_ms: 100, key: ++keys })
const addWait = () => steps.value.push({ type: 'wait', ms: 500, key: ++keys })
const list = useTemplateRef<HTMLElement>('list')
function removeStep(i: number) {
  steps.value.splice(i, 1)
  // The button went with its row: on to the first control of the row in its place.
  void keepFocus(() => list.value?.querySelectorAll('li')[Math.min(i, steps.value.length - 1)]?.querySelector<HTMLElement>('[role="combobox"], input'))
}
function move(i: number, by: -1 | 1) {
  const [step] = steps.value.splice(i, 1)
  steps.value.splice(i + by, 0, step)
}

// Plays the steps as they are now, saved or not.
const key = previewKey(props.combo?.id)
const previewing = computed(() => previewUrl.value === key)
const toggle = () => toggleTimelinePreview(key, previewTimeline(steps.value, volume.value))
onBeforeUnmount(() => stopPreview(key))

async function save() {
  busy.value = true
  failure.value = ''
  try {
    const body = { label: label.value, volume: volume.value, steps: steps.value.map((r) => Object.fromEntries(Object.entries(r).filter(([k]) => k !== 'key')) as Step) }
    const saved = props.combo
      ? await api(client.PUT('/api/admin/sounds/combos/{id}', { params: { path: { id: props.combo.id } }, body }))
      : await api(client.POST('/api/admin/sounds/combos', { body }))
    emit('saved', saved as Combo)
  } catch (e) {
    failure.value = e instanceof ApiError ? errorMessage(e.code) : String(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.editor {
  display: flex;
  flex-direction: column;
  align-items: stretch;
  gap: 0.75rem;
  padding: 1rem 1.25rem;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1.5rem;
}

.name {
  flex: 1 1 12rem;
  min-width: 0;
}

.volume {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  flex: 0 1 14rem;
  min-width: 0;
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

.steps {
  display: flex;
  flex-direction: column;
  margin: 0;
  padding: 0;
  list-style: none;
}

.step {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  padding: 0.625rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.no {
  width: 1.5rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

.pick {
  flex: 1 1 10rem;
  min-width: 0;
  max-width: 100%;
}

.kind {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 8rem;
}

.num {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.num :deep(.p-inputnumber) {
  width: 8rem;
  max-width: 100%;
}

.num :deep(input) {
  width: 100%;
  min-width: 0;
}

.move {
  display: inline-flex;
  margin-left: auto;
}

.add,
.foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.total {
  margin-right: auto;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

.failed {
  margin: 0;
}
</style>
