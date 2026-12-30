<template>
  <!-- One audio input: fader and dB, mute, monitoring. The state shown is OBS's; a change shows once OBS has made it. -->
  <li class="mix-row" :class="{ muted: input.muted, 'mic-off': mic && input.muted }">
    <div class="mix-grid">
    <span class="mix-name">
      <b :title="input.name"><i :class="icon" :title="mic ? t('mixer.mic') : undefined" :aria-hidden="!mic"></i>{{ input.name }}</b>
      <small class="muted" :title="input.global ? undefined : input.scenes && formatList(input.scenes)">{{ where }}</small>
    </span>
    <span class="mix-fader">
    <!-- OBS's level, apart from the fader; empty while muted. -->
    <span class="mix-meter" aria-hidden="true"><i :style="{ transform: `scaleX(${1 - meterFill(level, input.muted) / 100})` }"></i></span>
    <!-- OBS's own fader: its curve, 0 dB at the top. More gain is only typed; the thumb then stays at the top. -->
    <input
      type="range"
      :min="FADER_BOTTOM"
      :max="FADER_TOP"
      step="1"
      :value="draft?.pos ?? dbToPos(db)"
      :aria-label="t('mixer.volume', { input: input.name })"
      :aria-valuetext="rounded <= DB_SILENT ? t('mixer.silent') : `${dbText} dB`"
      @input="drag"
      @change="draft && setVolume(draft)"
    />
    </span>
    <span class="mix-db">
      <InputText
        :model-value="typed ?? dbText"
        :class="{ boost }"
        inputmode="decimal"
        autocomplete="off"
        :aria-label="t('mixer.volumeDb', { input: input.name })"
        @update:model-value="(v) => (typed = v)"
        @keydown.enter="applyTyped"
        @blur="applyTyped"
      />
      <span aria-hidden="true">dB</span>
    </span>
    <Button
      :icon="input.muted ? 'pi pi-volume-off' : 'pi pi-volume-up'"
      :severity="input.muted ? 'danger' : 'secondary'"
      text
      rounded
      :aria-pressed="input.muted"
      :aria-label="t('mixer.mute', { input: input.name })"
      @click="change({ muted: !input.muted })"
    />
    <Select
      v-if="!compact"
      append-to="self"
      :model-value="monitors.of('monitor', input.monitor ?? 'off')"
      :options="MONITORS"
      :option-label="(m: Monitor) => t(`mixer.monitor.${m}`)"
      :aria-label="t('mixer.monitorOf', { input: input.name })"
      @update:model-value="(m: Monitor) => change({ monitor: m })"
    />
    </div>
  </li>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import { DB_SILENT, FADER_BOTTOM, FADER_TOP, dbToPos, meterFill, parseDb, posToDb } from './mixer'
import { kindIcon, kindKey } from './scenes'
import { errorToast, infoToast, warnToast } from './toasts'
import { useSwitchValues } from './switchValues'

type Monitor = Schemas['Monitor']
const MONITORS: Monitor[] = ['off', 'monitor_only', 'monitor_and_output']

const props = defineProps<{
  input: Schemas['Input']
  /** The drawer's row: no monitoring select. */
  compact?: boolean
  /** OBS's latest peak level (dB); absent while unknown. */
  level?: number
  /** The input chosen as the mic. */
  mic?: boolean
  /** The source's kind, when a scene names it. */
  kind?: string
  /** How many scenes OBS has, so an input in all of them says so. */
  sceneCount?: number
}>()

const { t } = useI18n()
const toast = useToast()
const monitors = useSwitchValues<Monitor>()
const icon = computed(() => {
  if (props.mic) return 'pi pi-microphone'
  return props.kind ? kindIcon(props.kind) : 'pi pi-volume-up'
})
// The level being set (dragged or typed); OBS's value again once the change is sent. The position is kept as
// dragged: working it out again from the rounded dB would move the thumb under the pointer.
const draft = shallowRef<{ db: number; pos: number }>()
// What is in the dB field until it is applied (OBS's updates and the meter must not overwrite it). A drawer setting:
// Enter and blur apply it, as does closing the drawer or leaving the page, which a failure holds open and explains.
const unapplied = computed<string | undefined>({
  get: () => undefined,
  // Applied: OBS's level shows again, unless more was typed meanwhile.
  set: (sent) => {
    if (typed.value === sent) typed.value = undefined
  },
})
const { value: typed, commit: applyTyped } = useDrawerSetting(unapplied, async (text) => {
  const next = parseDb(text!)
  // Anything but a number just goes back to OBS's level.
  if (next !== undefined) await setVolume({ db: next, pos: dbToPos(next) }, put)
})
const db = computed(() => draft.value?.db ?? props.input.volumeDb ?? 0)
const rounded = computed(() => Math.round(db.value * 10) / 10)
const dbText = computed(() => (rounded.value <= DB_SILENT ? '−∞' : rounded.value.toFixed(1)))
const boost = computed(() => rounded.value > 0)
// The kind, then where it is heard.
const where = computed(() => {
  const i = props.input
  const kind = props.kind && kindKey(props.kind) ? t(kindKey(props.kind)!) : props.kind
  const n = i.scenes?.length ?? 0
  const at = i.global ? t('mixer.global') : n && n === props.sceneCount ? t('mixer.everyScene') : n ? t('mixer.scenes', { n }) : t('mixer.noScene')
  return kind ? `${kind} · ${at}` : at
})

type Change = { volume_db?: number; muted?: boolean; monitor?: Monitor }
const put = (body: Change) => api(client.PUT('/api/admin/obs/input', { body: { input: props.input.name, ...body } }))

async function change(body: Change) {
  try {
    await put(body)
    // The mic is the one viewers miss at once.
    if (props.mic && body.muted !== undefined) toast.add(body.muted ? warnToast(t('mixer.micMutedToast')) : infoToast(t('mixer.micOpenToast')))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
    // The menu shows what OBS has again.
    if (body.monitor) await monitors.click('monitor', body.monitor, async () => {})
  }
}

// The level sent and not yet answered.
let pending: typeof draft.value

function drag(e: Event) {
  const pos = Number((e.target as HTMLInputElement).value)
  // Back where it started, the browser sends no change: keep nothing of this drag, or a level above 0 dB (thumb at
  // the top) would be left showing as 0.
  draft.value = pos === (pending?.pos ?? dbToPos(props.input.volumeDb ?? 0)) ? pending : { db: posToDb(pos), pos }
}

async function setVolume(next: NonNullable<typeof pending>, send: (body: Change) => Promise<unknown> = change) {
  draft.value = pending = next
  try {
    await send({ volume_db: next.db })
  } finally {
    if (pending === next) pending = undefined
    // A newer drag or typed level stays.
    if (draft.value === next) draft.value = undefined
  }
}
</script>

<style scoped>
/* Narrow (the drawer, a narrow page): name, dB and mute on top, then the fader across the row, then monitoring;
   wide enough: all on one line. */
.mix-row {
  container-type: inline-size;
  padding: 0.375rem 0.5rem;
}

/* The controls all look alike: a line between the rows, and the row in use tinted, lead the eye from the name across. */
.mix-row + .mix-row {
  border-top: 1px solid var(--p-content-border-color);
}

.mix-row:is(:hover, :focus-within) {
  background: var(--p-surface-800);
}

/* The chosen mic is muted: the whole row says so. */
.mix-row.mic-off {
  background: color-mix(in srgb, var(--p-red-400) 12%, transparent);
}

.mix-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  grid-template-areas:
    'name db mute'
    'fader fader fader'
    'monitor monitor monitor';
  align-items: center;
  gap: 0.25rem 0.5rem;
  padding: 0.25rem 0;
}

@container (min-width: 40rem) {
  .mix-grid {
    grid-template-columns: minmax(8rem, 1fr) minmax(8rem, 2fr) auto auto auto;
    grid-template-areas: 'name fader db mute monitor';
    gap: 0.25rem 0.75rem;
  }
}

.mix-name {
  grid-area: name;
}

.mix-fader {
  grid-area: fader;
}

.mix-db {
  grid-area: db;
  display: flex;
  align-items: center;
  gap: 0.25rem;
  font-size: 0.8125rem;
}

.mix-db .p-inputtext {
  width: 4.25rem;
  padding: 0.3125rem 0.5rem;
  font-size: inherit;
  font-variant-numeric: tabular-nums;
  text-align: end;
}

/* Gain past OBS's own fader: the number alone says it. */
.mix-db .p-inputtext.boost {
  color: var(--p-yellow-400);
}

.mix-grid > .p-button {
  grid-area: mute;
}

/* One width whatever is picked, so every row's fader, dB and mute line up; a long choice is cut with an ellipsis.
   Narrow, it has a line of its own and takes what it needs of it. */
.mix-grid > .p-select {
  grid-area: monitor;
  width: min(12rem, 100%);
}

/* On one line the column is as wide as its widest cell, and a percentage of that depends on the select's own text, so
   each row got another width; a fixed one lines the rows up. */
@container (min-width: 40rem) {
  .mix-grid > .p-select {
    width: 12rem;
  }
}

.mix-name {
  display: grid;
  min-width: 0;
}

.mix-name b {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
}

/* Too narrow for a name beside the dB box and the mute button (a phone, or large text): the name has its own line. */
@container (max-width: 22rem) {
  .mix-grid {
    grid-template-columns: minmax(0, 1fr) auto;
    grid-template-areas:
      'name name'
      'fader fader'
      'db mute'
      'monitor monitor';
  }
}

.mix-fader {
  display: grid;
  gap: 0.125rem;
}

/* The scale shows through where the level reaches; the cover hides the rest. It scales instead of resizing, so
   meter updates never trigger layout. */
.mix-meter {
  position: relative;
  height: 0.375rem;
  border-radius: 3px;
  background: linear-gradient(to right, var(--p-green-500) 0 70%, var(--p-yellow-500) 70% 90%, var(--p-red-500) 90%);
  overflow: hidden;
}

.mix-meter i {
  position: absolute;
  inset: 0;
  background: var(--p-surface-700);
  transform-origin: right;
}

.mix-name .pi {
  margin-right: 0.375rem;
  font-size: 0.875rem;
}

.mix-db {
  font-variant-numeric: tabular-nums;
  text-align: right;
}

.mix-row.muted .mix-name b {
  color: var(--p-text-muted-color);
}
</style>
