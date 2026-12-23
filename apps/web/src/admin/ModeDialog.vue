<template>
  <!-- 編輯／新增模式 and its delete confirmation. While OBS is not connected, the scene, sources and audio keep what
       was saved and cannot be changed. -->
  <AppDialog ref="dialog" class="sheet mode-dialog" aria-labelledby="mode-title">
    <template v-if="!deleting">
      <h2 id="mode-title">{{ t(editing ? 'modes.editTitle' : 'modes.add') }}</h2>
      <form id="mode-form" class="form-grid" @submit.prevent="save">
        <div class="field span2">
          <label for="mode-name">{{ t('modes.name') }}</label>
          <InputText id="mode-name" v-model="name" :maxlength="limits.modes.nameMax" required @input="nameInput()?.setCustomValidity('')" />
        </div>
        <div class="field">
          <label aria-hidden="true">{{ t('modes.icon') }}</label>
          <SelectButton v-model="icon" class="icon-pick" :options="ICONS" :allow-empty="false" :aria-label="t('modes.icon')">
            <template #option="{ option }">
              <i :class="`pi pi-${option}`" aria-hidden="true"></i><span class="sr-only">{{ t(`modes.icons.${option}`) }}</span>
            </template>
          </SelectButton>
        </div>
        <div class="field two">
          <label for="mode-scene">{{ t('mixer.scene') }}</label>
          <Select v-model="scene" input-id="mode-scene" :aria-label="t('mixer.scene')" :options="sceneOptions" :disabled="!connected" append-to="self" :filter="sceneOptions.length > 15" />
        </div>
        <div class="span2">
          <p class="section-label">{{ t('modes.sources') }}</p>
          <div class="tbl-wrap src">
            <table class="table source-list">
              <thead>
                <tr>
                  <th scope="col">{{ t('scene.item') }}</th>
                  <th scope="col">{{ t('scene.shown') }}</th>
                </tr>
              </thead>
              <!-- A body per item, so a group's row stays on top only while its own sources scroll by. -->
              <tbody v-for="block in blocks" :key="block[0]!.key">
                <tr v-for="r in block" :key="r.key" :class="{ child: r.child, group: r.count !== undefined }">
                  <th scope="row">
                    <Button
                      v-if="r.count !== undefined"
                      :icon="unfolded(r.name) ? 'pi pi-chevron-down' : 'pi pi-chevron-right'"
                      text
                      rounded
                      size="small"
                      :aria-expanded="unfolded(r.name)"
                      :aria-label="t('scene.foldGroup', { group: r.name })"
                      @click="open[r.name] = !unfolded(r.name)"
                    />
                    <i v-if="r.count !== undefined" class="pi pi-folder" aria-hidden="true"></i>
                    <span>{{ r.child ? r.name : rowName(r) }}</span>
                    <small v-if="r.count !== undefined" class="muted">{{ t('modes.count', { n: r.count }) }}</small>
                    <Tag v-if="r.gone" :value="t('modes.gone')" severity="warn" />
                  </th>
                  <td>
                    <SelectButton
                      :model-value="choiceOf(r.key)"
                      :options="SHOWN"
                      :option-label="(v: Choice) => t(`modes.shown.${v}`)"
                      :allow-empty="false"
                      :disabled="!connected"
                      :aria-label="r.gone ? t('modes.goneLabel', { name: rowName(r) }) : rowName(r)"
                      size="small"
                      @update:model-value="(v: Choice) => choose(r, v)"
                    />
                  </td>
                </tr>
              </tbody>
            </table>
          </div>
        </div>
        <div v-for="(a, i) in audioRows" :key="a.input" class="field">
          <label :for="`mode-audio-${i}`">
            {{ a.input }}
            <Tag v-if="a.gone" :value="t('modes.gone')" severity="warn" />
          </label>
          <Select
            :model-value="a.state"
            :input-id="`mode-audio-${i}`"
            :aria-label="a.gone ? t('modes.goneLabel', { name: a.input }) : a.input"
            :options="AUDIO"
            :option-label="(v: AudioState) => t(`modes.audioState.${v}`)"
            :disabled="!connected"
            append-to="self"
            @update:model-value="(v: AudioState) => (audio[a.input] = { state: v, db: a.db })"
          />
          <span v-if="a.state === 'on'" class="unit-row">
            <InputText
              :model-value="a.db"
              type="number"
              :min="limits.modes.volumeDbMin"
              :max="limits.modes.volumeDbMax"
              step="0.1"
              required
              :disabled="!connected"
              :aria-label="t('modes.volumeOf', { name: a.input })"
              @update:model-value="(v) => (audio[a.input] = { state: 'on', db: String(v ?? '') })"
            />
            <span>dB</span>
          </span>
        </div>
        <div class="field">
          <label for="mode-music">{{ t('modules.names.bgm') }}</label>
          <Select v-model="music" input-id="mode-music" :aria-label="t('modules.names.bgm')" :options="musicOptions" option-label="label" option-value="value" :disabled="off('bgm')" append-to="self" :filter="musicOptions.length > 15" />
        </div>
        <fieldset class="span2 acts">
          <legend class="section-label">{{ t('modes.actions') }}</legend>
          <div class="act">
            <label for="mode-card">{{ t('modes.rest') }}</label>
            <Select
              v-model="card"
              input-id="mode-card"
              :aria-label="t('modes.rest')"
              :options="SHOWN"
              :option-label="(v: Choice) => t(`modes.restState.${v}`)"
              :disabled="off('screen-tools')"
              append-to="self"
            />
            <span v-if="card === 'on'" class="unit-row">
              {{ t('modes.countdown') }}
              <InputText v-model="minutes" type="number" min="1" :max="limits.modes.minutesMax" step="1" required :disabled="off('screen-tools')" :aria-label="t('modes.minutesLabel')" />
              {{ t('modes.minutes') }}
            </span>
          </div>
          <div class="act">
            <span class="unit-row">
              <Checkbox v-model="sends" binary input-id="mode-chat" />
              <label for="mode-chat">{{ t('modes.chat') }}</label>
            </span>
            <InputText v-model="chat" class="text" :maxlength="limits.chat.messageMax" pattern=".*\S.*" :disabled="!sends" :required="sends" :aria-label="t('modes.chatText')" />
          </div>
          <div v-for="[key, module] in PAUSED" :key="key" class="act">
            <label :for="`mode-${key}`">{{ t(`modes.${key}`) }}</label>
            <Select
              v-model="pauses[key]"
              :input-id="`mode-${key}`"
              :aria-label="t(`modes.${key}`)"
              :options="PAUSE_CHOICES"
              :option-label="(v: Choice) => t(`modes.pause.${v}`)"
              :disabled="off(module)"
              append-to="self"
            />
          </div>
        </fieldset>
      </form>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button v-if="editing" :label="t('modes.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="deleting = true" />
        <Button :label="t('modes.save')" type="submit" form="mode-form" :disabled="busy" />
        <Button :label="t('features.cancel')" text @click="dialog?.close()" />
      </div>
    </template>
    <template v-else>
      <h2 id="mode-title">{{ t('modes.deleteTitle', { name: editing?.name }) }}</h2>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('modes.delete')" severity="danger" :disabled="busy" @click="remove" />
        <Button :label="t('features.cancel')" text autofocus @click="deleting = false" />
      </div>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import Tag from 'openvue/tag'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import limits from '../api/limits.json'
import { errorMessage } from '../i18n'
import { api, ApiError, client, type Schemas } from './api'
import AppDialog from './AppDialog.vue'
import { useModules } from './features'
import { capturedMode, modeDb, type Mode, type ModeSource, type Playlist, sceneSources, sourceKey } from './modes'
import { errorToast, successToast } from './toasts'

type Choice = 'keep' | 'on' | 'off'
type AudioState = 'keep' | 'mute' | 'on'
interface Row {
  key: string
  name: string
  group: string | null
  child?: boolean
  count?: number
  gone?: boolean
}

const SHOWN: Choice[] = ['keep', 'on', 'off']
const AUDIO: AudioState[] = ['keep', 'mute', 'on']
/** What a mode can pause, each with the feature it belongs to; `off` pauses, `on` resumes. */
const PAUSED = [
  ['clips', 'clips'],
  ['rewards', 'songs'],
] as const
const PAUSE_CHOICES: Choice[] = ['keep', 'off', 'on']
const choiceFrom = (pause?: Schemas['ModePause'] | null): Choice => (!pause ? 'keep' : pause === 'pause' ? 'off' : 'on')
const pauseFrom = (choice: Choice) => (choice === 'keep' ? null : choice === 'off' ? 'pause' : 'resume')
const ICONS: Schemas['ModeIcon'][] = ['microphone', 'comments', 'moon', 'desktop', 'star']

const props = defineProps<{ modes: Mode[]; obs?: Schemas['StreamingState']; playlists?: Playlist[] }>()
const emit = defineEmits<{ saved: [modes: Mode[]]; deleted: [modes: Mode[], index: number] }>()

const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const editing = ref<Mode>()
const deleting = ref(false)
const busy = ref(false)
const failed = ref('')

const name = ref('')
const icon = ref<Schemas['ModeIcon']>('microphone')
const scene = ref('')
/** `keep`, `stop` or a playlist's ID. */
const music = ref('keep')
/** 休息卡片: `on` shows it for `minutes`, `off` takes it down. */
const card = ref<Choice>('keep')
const minutes = ref('10')
const sends = ref(false)
const chat = ref('')
const pauses = ref<Record<(typeof PAUSED)[number][0], Choice>>({ clips: 'keep', rewards: 'keep' })
// Each scene's choices are kept while the dialog is open: looking at another scene and coming back loses nothing.
const chosen = ref<Record<string, Record<string, { source: ModeSource; choice: Choice }>>>({})
// The volume stays text, so an empty or out-of-range value is left for the browser to point at.
// No `db` until one is chosen or saved.
const audio = ref<Record<string, { state: AudioState; db?: string }>>({})
const open = ref<Record<string, boolean>>({})
const mic = ref<string | null>(null)

const connected = computed(() => props.obs?.scene != null)
const { modules } = useModules()
// Off, the saved choice stays as it is and applying skips it.
const off = (module: string) => !!modules.value?.some((m) => m.id === module && !m.enabled)
const sceneOptions = computed(() => {
  const names = props.obs?.scenes.map((s) => s.name) ?? []
  // A saved scene that is gone stays selected.
  return scene.value && !names.includes(scene.value) ? [scene.value, ...names] : names
})

const items = computed(() => props.obs?.scenes.find((s) => s.name === scene.value)?.items ?? [])
const choiceOf = (key: string): Choice => chosen.value[scene.value]?.[key]?.choice ?? 'keep'
function choose(row: Row, choice: Choice) {
  const source = { group: row.group, name: row.name, shown: choice === 'on' }
  chosen.value[scene.value] = { ...chosen.value[scene.value], [row.key]: { source, choice } }
}

// A folded group opens when something in it is set.
const unfolded = (group: string) =>
  open.value[group] ??
  !!items.value.find((i) => i.source === group)?.children?.some((c) => choiceOf(sourceKey(group, c.source)) !== 'keep')

// Two groups may each have a source of one name.
const rowName = (r: Row) => (r.group ? t('modes.groupedSource', { group: r.group, name: r.name }) : r.name)

/** One block of rows per item of the scene (a group with its sources), sources of the same name once. */
const blocks = computed<Row[][]>(() => {
  const there = sceneSources(items.value)
  const seen = new Set<string>()
  const row = (group: string | null, source: string, more: Partial<Row> = {}): Row[] => {
    const key = sourceKey(group, source)
    if (seen.has(key)) return []
    seen.add(key)
    return [{ key, name: source, group, ...more }]
  }
  // Saved sources the scene no longer has come first, so they are seen and can be set back to 不改. While OBS is not
  // connected the saved ones are all there is, and nothing is judged.
  const saved = Object.entries(chosen.value[scene.value] ?? {})
    .filter(([key]) => !there.has(key))
    .map(([, v]) => row(v.source.group ?? null, v.source.name, { gone: connected.value }))
  return [
    ...saved,
    ...items.value.map((i) =>
      i.kind === 'group'
        ? [
            ...row(null, i.source, { count: i.children?.length ?? 0 }),
            ...(unfolded(i.source) ? (i.children ?? []).flatMap((c) => row(i.source, c.source, { child: true })) : []),
          ]
        : row(null, i.source),
    ),
  ].filter((b) => b.length)
})

/** OBS's own audio devices, the mixer's mic, and every input the mode or the draft names (saving never drops one, also after OBS disconnects). */
const audioRows = computed(() => {
  const inputs = props.obs?.inputs ?? []
  const names = new Set([
    ...inputs.filter((i) => i.global).map((i) => i.name),
    ...(connected.value && mic.value ? [mic.value] : []),
    ...(editing.value?.audio.map((a) => a.input) ?? []),
    ...Object.keys(audio.value),
  ])
  return [...names].map((input) => {
    const found = inputs.find((i) => i.name === input)
    const set = audio.value[input]
    // Without a chosen volume: OBS's own now, so 開啟 never jumps to full. Empty (and required) when OBS has none.
    const now = found?.volumeDb === undefined ? '' : String(modeDb(found.volumeDb))
    return { input, gone: connected.value && !found, state: set?.state ?? ('keep' as AudioState), db: set?.db ?? now }
  })
})

const musicOptions = computed(() => {
  const saved = editing.value?.music
  const playlists = props.playlists ?? []
  return [
    { value: 'keep', label: t('modes.shown.keep') },
    { value: 'stop', label: t('modes.stop') },
    ...playlists.map((p) => ({ value: p.id, label: p.name })),
    // A saved playlist that is gone stays listed, so saving keeps it.
    ...(saved?.action === 'play' && !playlists.some((p) => p.id === saved.playlist)
      ? [{ value: saved.playlist, label: props.playlists ? t('modes.goneLabel', { name: saved.name }) : saved.name }]
      : []),
  ]
})

const nameInput = () => document.getElementById('mode-name') as HTMLInputElement | null

/** Opens on a saved mode, on what is on air now (`obs`), or on a new one (every choice 不改, that scene picked). */
async function start(from?: Mode | 'obs') {
  // As on air at the click: OBS may drop while the mic is read.
  const onAir = props.obs
  const gotMic = api(client.GET('/api/admin/mixer/mic'))
    .then((m) => (mic.value = m.input ?? null))
    .catch(() => {})
  // What is on air includes the mixer's mic, so it is read first.
  if (from === 'obs') await gotMic
  const filled = from === 'obs' ? capturedMode(onAir!, mic.value) : from
  editing.value = from === 'obs' ? undefined : from
  name.value = filled?.name ?? ''
  icon.value = filled?.icon ?? 'microphone'
  scene.value = filled?.scene ?? props.obs?.scene ?? ''
  music.value = filled?.music?.action === 'play' ? filled.music.playlist : (filled?.music?.action ?? 'keep')
  card.value = !filled?.break_card ? 'keep' : filled.break_card.action === 'show' ? 'on' : 'off'
  minutes.value = String(filled?.break_card?.action === 'show' ? filled.break_card.minutes : 10)
  sends.value = !!filled?.chat
  chat.value = filled?.chat ?? ''
  pauses.value = { clips: choiceFrom(filled?.clips), rewards: choiceFrom(filled?.rewards) }
  chosen.value = {
    [scene.value]: Object.fromEntries(
      (filled?.sources ?? []).map((s) => [sourceKey(s.group, s.name), { source: s, choice: s.shown ? 'on' : 'off' }]),
    ),
  }
  audio.value = Object.fromEntries(
    (filled?.audio ?? []).map((a) => [a.input, { state: a.volume_db === null ? 'mute' : 'on', db: a.volume_db === null ? undefined : String(a.volume_db) }]),
  )
  // Every group open when what is on air was read, to look it over.
  open.value = from === 'obs' ? Object.fromEntries(items.value.filter((i) => i.kind === 'group').map((i) => [i.source, true])) : {}
  deleting.value = false
  failed.value = ''
  // The name box outlives the dialog closing, and so would its last complaint.
  nameInput()?.setCustomValidity('')
  dialog.value?.open()
}
defineExpose({ open: start })

function built(): Mode {
  const playlist = props.playlists?.find((p) => p.id === music.value)
  const saved = editing.value?.music
  return {
    id: editing.value?.id ?? '',
    name: name.value.trim(),
    icon: icon.value,
    scene: scene.value,
    sources: Object.values(chosen.value[scene.value] ?? {})
      .filter((v) => v.choice !== 'keep')
      .map((v) => v.source),
    audio: audioRows.value
      .filter((a) => a.state !== 'keep')
      .map((a) => ({ input: a.input, volume_db: a.state === 'on' ? Number(a.db) : null })),
    music:
      music.value === 'keep'
        ? null
        : music.value === 'stop'
          ? { action: 'stop' }
          : { action: 'play', playlist: music.value, name: playlist?.name ?? (saved?.action === 'play' ? saved.name : '') },
    break_card: card.value === 'keep' ? null : card.value === 'off' ? { action: 'hide' } : { action: 'show', minutes: Number(minutes.value) },
    chat: sends.value ? chat.value.trim() : null,
    clips: pauseFrom(pauses.value.clips),
    rewards: pauseFrom(pauses.value.rewards),
  }
}

async function put(list: Mode[], same: () => boolean) {
  busy.value = true
  failed.value = ''
  try {
    return (await api(client.PUT('/api/admin/modes', { body: list }))).modes
  } catch (e) {
    const why = errorMessage(e instanceof ApiError ? e.code : 'unknown')
    if (same()) failed.value = why
    else toast.add(errorToast(why))
  } finally {
    busy.value = false
  }
}

async function save() {
  const mode = built()
  const taken = props.modes.some((m) => m.name === mode.name && m.id !== editing.value?.id)
  const problem = !mode.name ? t('modes.needName') : taken ? t('modes.sameName') : ''
  if (problem) {
    nameInput()?.setCustomValidity(problem)
    await nextTick()
    return nameInput()?.reportValidity()
  }
  if (!mode.scene) return (failed.value = errorMessage('modes.no_scene'))
  // A disabled box (OBS gone) skips the form's required check, and Number('') would save 0 dB.
  if (audioRows.value.some((a) => a.state === 'on' && a.db === '')) return (failed.value = errorMessage('modes.invalid_volume'))
  const id = editing.value?.id
  const list = id ? props.modes.map((m) => (m.id === id ? mode : m)) : [...props.modes, mode]
  // The dialog can be closed and opened on another mode meanwhile.
  const same = dialog.value!.session()
  const saved = await put(list, same)
  if (!saved) return
  emit('saved', saved)
  if (same()) dialog.value?.close()
  toast.add(successToast(t('modes.saved')))
}

async function remove() {
  const gone = editing.value!
  const index = props.modes.findIndex((m) => m.id === gone.id)
  const same = dialog.value!.session()
  const saved = await put(props.modes.filter((m) => m.id !== gone.id), same)
  if (!saved) return
  if (same()) dialog.value?.close()
  emit('deleted', saved, index)
  toast.add(successToast(t('modes.deleted', { name: gone.name })))
}
</script>

<style scoped>
.mode-dialog {
  width: min(40rem, calc(100vw - 2rem));
}

.two {
  grid-column: span 2;
}

/* The five icons share one third of the row: tighter buttons keep them on one line. */
.mode-dialog :deep(.icon-pick .p-togglebutton-content) {
  padding-inline: 0.5rem;
}

.section-label {
  margin: 0 0 0.25rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.src {
  max-height: 14rem;
  overflow: auto;
}

/* The header, and under it the group being scrolled through, stay on top. */
.src thead th {
  position: sticky;
  top: 0;
  z-index: 2;
  height: 2rem;
  box-sizing: border-box;
  background: var(--p-content-background);
}

.src tr.group > * {
  position: sticky;
  top: 2rem;
  z-index: 1;
  background: var(--p-content-background);
}

.src th[scope='row'] {
  font-weight: normal;
  text-align: start;
}

.src th[scope='row'] > * {
  margin-inline-end: 0.375rem;
}

.src .child th {
  padding-inline-start: 2.5rem;
}

.muted {
  color: var(--p-text-muted-color);
}

.acts {
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  border: 0;
}
.act {
  display: grid;
  grid-template-columns: 9rem minmax(0, 10rem) minmax(0, 1fr);
  align-items: center;
  gap: 0.5rem;
}
.act .text {
  grid-column: 2 / -1;
}
.unit-row {
  display: flex;
  align-items: center;
  gap: 0.375rem;
}

.unit-row .p-inputtext {
  width: 5.5rem;
}

@media (max-width: 600px) {
  .two {
    grid-column: auto;
  }
  .act {
    grid-template-columns: minmax(0, 1fr);
  }
  .act .text {
    grid-column: auto;
  }
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1rem;
}

.delete {
  margin-inline-end: auto;
}

/* Save stays in reach however long the form is, over the dialog's own bottom padding. A phone's sheet does this in style.css. */
@media (min-width: 600px) {
  .mode-dialog .buttons {
    position: sticky;
    bottom: -1rem;
    z-index: 3;
    margin-bottom: -1rem;
    padding: 0.75rem 0 1rem;
    background: var(--p-content-background);
  }
}

.failed {
  color: var(--p-red-400);
}
</style>
