<template>
  <div class="rules-root">
    <!-- One box, so the root's gap does not space the list's own heading row a second time. -->
    <div>
    <ShownList :items="draft" :label="t('music.searchRules')" :text="ruleText" :keep="(r) => r === draft[editing ?? -1]">
    <template #head>
      <slot />
    </template>
    <template #action>
      <Button :label="t('music.rules.add')" icon="pi pi-plus" :disabled="busy" @click="add" />
    </template>
    <template #default="{ items }">
    <p v-if="!obsScenes.length" class="muted notice">{{ t('scene.notConnected') }}</p>

    <div v-if="draft.length" class="tbl-wrap">
      <table class="act-beside table">
        <thead>
          <tr>
            <th scope="col">{{ t('music.rules.name') }}</th>
            <th scope="col">{{ t('music.rules.scenes') }}</th>
            <th scope="col">{{ t('music.rules.playlist') }}</th>
            <th scope="col">{{ t('music.rules.order') }}</th>
            <th scope="col" class="num">{{ t('music.rules.volume') }}</th>
            <th scope="col">{{ t('music.rules.autoplay') }}</th>
            <th scope="col">{{ t('music.rules.stopOnLeave') }}</th>
            <th scope="col" class="num">{{ t('music.rules.enabled') }}</th>
            <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
          </tr>
        </thead>
        <tbody v-for="{ rule, i } in indexed(items)" :key="rule.id || i" class="rule-group">
          <tr>
            <th scope="row" :data-label="t('music.rules.name')">
              <!-- One box, so the narrow layout does not stretch the tag across the card. -->
              <span>
                <b>{{ rule.name }}</b>
                <Tag v-if="rule.id === playingRule" class="playing" :value="t('music.rules.playing')" severity="success" />
              </span>
            </th>
            <td :data-label="t('music.rules.scenes')" class="to-end">
              <span v-if="rule.scenes.length" class="chips">
                <Tag v-for="s in rule.scenes" :key="s" :value="s" severity="secondary" />
              </span>
              <span v-else class="muted">{{ t('music.rules.noScenes') }}</span>
            </td>
            <td :data-label="t('music.rules.playlist')">
              <span v-if="!rule.playlist" class="gone">{{ t('music.rules.playlistGone') }}</span>
              <span v-else>{{ playlistLabel(rule.playlist) }}</span>
            </td>
            <td :data-label="t('music.rules.order')" class="to-end">{{ t(rule.shuffle ? 'music.rules.shuffle' : 'music.rules.inOrder') }}</td>
            <td :data-label="t('music.rules.volume')" class="num">{{ rule.volume }}%</td>
            <td :data-label="t('music.rules.autoplay')" class="to-end">
              <ToggleSwitch
                v-model="rule.autoplay"
                :input-id="`rule-autoplay-${i}`"
                :aria-label="t('app.labelled', { label: t('music.rules.autoplay'), value: rule.name })"
                @update:model-value="save"
              />
            </td>
            <td :data-label="t('music.rules.stopOnLeave')">
              <ToggleSwitch
                v-model="rule.stop_on_leave"
                :input-id="`rule-leave-${i}`"
                :aria-label="t('app.labelled', { label: t('music.rules.stopOnLeave'), value: rule.name })"
                @update:model-value="save"
              />
            </td>
            <td :data-label="t('music.rules.enabled')" class="num">
              <ToggleSwitch
                v-model="rule.enabled"
                :input-id="`rule-enabled-${i}`"
                :disabled="!rule.playlist"
                :aria-label="t('app.labelled', { label: t('music.rules.enabled'), value: rule.name })"
                @update:model-value="save"
              />
            </td>
            <td class="end">
              <Button
                icon="pi pi-pencil"
                text
                size="small"
                :aria-label="t('music.rules.editFor', { name: rule.name })"
                :aria-expanded="editing === i"
                :aria-controls="editing === i ? `rule-edit-${i}` : undefined"
                @click="toggleEdit(i)"
              />
            </td>
          </tr>
          <tr v-if="editing === i" :id="`rule-edit-${i}`" class="edit-row">
            <td colspan="9">
              <div class="edit-grid">
                <div class="field">
                  <label :for="`rule-name-${i}`">{{ t('music.rules.name') }}</label>
                  <InputText :id="`rule-name-${i}`" :ref="nameInputs.keep(i)" v-model="rule.name" autocomplete="off" :maxlength="limits.names.labelMax" @change="save" />
                </div>
                <div class="field wide">
                  <label :for="`rule-scenes-${i}`">{{ t('music.rules.scenes') }}</label>
                  <MultiSelect
                    v-model="rule.scenes"
                    :input-id="`rule-scenes-${i}`"
                    :aria-label="t('music.rules.scenes')"
                    :options="sceneOptions"
                    :filter="sceneOptions.length > 15"
                    reset-filter-on-hide
                    display="chip"
                    @update:model-value="save"
                  />
                </div>
                <div class="field">
                  <label :for="`rule-playlist-${i}`">{{ t('music.rules.playlist') }}</label>
                  <Select
                    v-model="rule.playlist"
                    :input-id="`rule-playlist-${i}`"
                    :aria-label="t('music.rules.playlist')"
                    :options="playlists"
                    :filter="playlists.length > 15"
                    reset-filter-on-hide
                    option-label="name"
                    option-value="id"
                    :placeholder="t('music.player.choosePlaylist')"
                    @update:model-value="save"
                  />
                </div>
                <div class="field">
                  <span :id="`rule-order-${i}`">{{ t('music.rules.order') }}</span>
                  <SelectButton
                    v-model="rule.shuffle"
                    :options="orders"
                    option-label="label"
                    option-value="value"
                    :allow-empty="false"
                    :aria-labelledby="`rule-order-${i}`"
                    @update:model-value="save"
                  />
                </div>
                <div class="field">
                  <label :for="`rule-volume-${i}`">{{ t('music.rules.volume') }}</label>
                  <span class="slider">
                    <input :id="`rule-volume-${i}`" v-model.number="rule.volume" type="range" min="0" max="100" @change="save" />
                    <output :for="`rule-volume-${i}`">{{ rule.volume }}%</output>
                  </span>
                </div>
                <DeleteButton :label="t('app.labelled', { label: t('music.rules.delete'), value: rule.name })" @delete="remove(i)" />
              </div>
            </td>
          </tr>
        </tbody>
      </table>

      <div v-if="draft.length && unmapped.length" class="tbl-foot">
        <span class="muted">{{ t('music.rules.unmappedList', { scenes: unmappedText }) }}</span>
      </div>
    </div>
    </template>
    </ShownList>
    </div>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import MultiSelect from 'openvue/multiselect'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import Tag from 'openvue/tag'
import ToggleSwitch from 'openvue/toggleswitch'
import { computed, nextTick, ref, watch } from 'vue'
import DeleteButton from './DeleteButton.vue'
import ShownList from './ShownList.vue'
import { keepFocus, nextRow } from './page'
import { beforeSwitch } from './profiles'
import { revealFocus } from './revealFocus'
import { useRowRefs } from './rowRefs'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import { type Schemas, api, client } from './api'
import limits from '../api/limits.json'

type Rule = Schemas['SceneRuleBody']
const props = defineProps<{
  rules: Rule[]
  playlists: Schemas['MusicPlaylist'][]
  /** The scenes OBS has now; empty while it is not connected. */
  obsScenes: string[]
  /** ID of the rule whose music is playing, as the player reports it. */
  playingRule?: string
}>()
const emit = defineEmits<{ saved: []; error: [unknown] }>()
const { t } = useI18n()

const draft = ref<Rule[]>([])
const editing = ref<number | null>(null)
const nameInputs = useRowRefs()
let pendingSaves = 0
/** The last list the Host took that the page has not read again yet. */
let taken: Rule[] | null = null
watch(
  () => props.rules,
  (rules) => {
    // Read before the changes still being saved: showing it would drop them. The page reads again after the last one.
    if (pendingSaves) return
    taken = null
    draft.value = structuredClone(rules)
  },
  { immediate: true },
)
const busy = ref(false)
// The saved rule comes back with its ID, which re-keys its row: the name box is focused again then.
let focusNew = false
watch(() => props.rules, () => {
  if (!focusNew || editing.value === null || !draft.value[editing.value]?.id) return
  focusNew = false
  void nextTick(() => {
    // Not when the focus has moved on to another control meanwhile.
    if (document.activeElement && document.activeElement !== document.body) return
    void revealFocus(() => editing.value === null ? null : nameInputs.get(editing.value)?.$el)
  })
})
let saveQueue: Promise<unknown> = Promise.resolve()

async function toggleEdit(i: number) {
  editing.value = editing.value === i ? null : i
  if (editing.value === i) {
    await nextTick()
    nameInputs.get(i)?.$el.focus()
  }
}
const orders = computed(() => [
  { label: t('music.rules.inOrder'), value: false },
  { label: t('music.rules.shuffle'), value: true },
])

function playlistLabel(id: string | null) {
  const p = props.playlists.find((x) => x.id === id)
  return p ? t('app.parenthesized', { name: p.name, note: t('music.count', { n: p.tracks.length }) }) : t('music.rules.playlistGone')
}

const lower = (s: string) => s.toLowerCase()
// The list draws a part of the rules; the row's controls work by its place in the whole list.
const indexed = (rules: Rule[]) => rules.map((rule) => ({ rule, i: draft.value.indexOf(rule) }))
const ruleText = (r: Rule) => [r.name, ...r.scenes, props.playlists.find((p) => p.id === r.playlist)?.name ?? ''].join(' ')
// OBS's scenes, and those rules name that OBS does not list now (it is not connected, or one was renamed).
const sceneOptions = computed(() => {
  const all = [...props.obsScenes]
  for (const s of props.rules.flatMap((r) => r.scenes)) if (!all.some((a) => lower(a) === lower(s))) all.push(s)
  return all
})
// The scenes no enabled rule plays on: switching to them stops the music.
const unmapped = computed(() => {
  const mapped = new Set(props.rules.filter((r) => r.enabled && r.playlist).flatMap((r) => r.scenes.map(lower)))
  return props.obsScenes.filter((s) => !mapped.has(lower(s)))
})
// The first few by name, the rest as a count, so a long scene list stays one short note.
const UNMAPPED_SHOWN = 3
const unmappedText = computed(() => {
  const names = formatList(unmapped.value.slice(0, UNMAPPED_SHOWN))
  return unmapped.value.length > UNMAPPED_SHOWN ? t('music.rules.unmappedMore', { scenes: names, n: unmapped.value.length }) : names
})

/** Saves every rule one at a time so rapid switches never overwrite newer changes. */
function save() {
  const snapshot = draft.value.map((r) => ({ ...r, scenes: [...r.scenes] }))
  pendingSaves++
  busy.value = true
  saveQueue = saveQueue.then(async () => {
    try {
      await api(client.PUT('/api/admin/music/scene-rules', { body: snapshot }))
      taken = snapshot
    } catch (e) {
      // Back to what is saved, which may be an earlier change of this same queue.
      if (pendingSaves === 1) draft.value = structuredClone(taken ?? props.rules)
      emit('error', e)
    } finally {
      pendingSaves--
      if (pendingSaves === 0) {
        busy.value = false
        if (taken) emit('saved')
      }
    }
  })
  beforeSwitch(saveQueue)
  return saveQueue
}

function add() {
  const playlist = props.playlists[0]?.id ?? null
  draft.value.push({
    id: '',
    name: t('music.rules.newName', { n: draft.value.length + 1 }),
    scenes: [],
    playlist,
    shuffle: false,
    volume: 50,
    autoplay: true,
    stop_on_leave: true,
    enabled: playlist !== null,
  })
  editing.value = draft.value.length - 1
  focusNew = true
  void revealFocus(() => nameInputs.get(draft.value.length - 1)?.$el)
  void save()
}

function remove(i: number) {
  const row = nextRow('.rule-group', document.getElementById(`rule-edit-${i}`)?.parentElement ?? null)
  draft.value.splice(i, 1)
  if (editing.value === i) editing.value = null
  void keepFocus(() => row()?.querySelector<HTMLElement>('[aria-expanded]'))
  void save()
}
</script>

<style scoped>
.playing {
  margin-left: 0.5rem;
}

.rules-root {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

:slotted(h2) {
  margin: 0;
}

.notice {
  margin: 0 0 0.5rem;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.chips {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}

.end {
  text-align: right;
  white-space: nowrap;
}

.gone {
  color: var(--p-red-400);
}

.edit-grid {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.75rem 1rem;
  padding: 0.5rem 0;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 0;
}

.wide {
  flex: 1 1 14rem;
}

.slider {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.slider input {
  accent-color: var(--p-primary-color);
}

/* A narrow page: each rule is a card of labelled fields, the name among them. */
@container view (max-width: 45rem) {
  .table tbody tr:not(.edit-row) {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(8.5rem, 100%), 1fr));
    align-items: start;
    gap: 0.5rem 1rem;
  }

  /* The first cell takes one column like the others (outweighs the shared labelled-card rule). */
  .table.table.table tbody tr > th {
    grid-column: auto;
  }

  .table tbody th::before {
    content: attr(data-label);
    display: block;
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }

  .num {
    text-align: start;
  }

  .end {
    grid-column: 1 / -1;
  }
}

/* A wide table never gets wider than its card, so the column names stay pinned: long names wrap. */
@container view (min-width: 45.0625rem) {
  .table thead th,
  .table tbody tr:not(.edit-row) > * {
    padding-inline: 0.375rem;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  .chips,
  .chips :deep(.p-tag),
  .chips :deep(.p-tag-label) {
    min-width: 0;
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }
}
</style>
