<template>
  <FullPage>
    <LoadFailed v-if="failed" :message="failed" @retry="load" />
    <p v-else-if="data && !data.connected && !servicesDown.obs">{{ t('obsSources.notConnected') }}</p>
    <p v-else-if="data && !data.local">{{ t('obsSources.notLocal') }}</p>
    <div class="bar">
      <div v-if="data?.connected && data.scenes.length" class="field">
        <label for="obs-scene">{{ t('obsSources.scene') }}</label>
        <Select v-model="scene" input-id="obs-scene" :aria-label="t('obsSources.scene')" :options="sceneOptions" option-label="label" option-value="value" :filter="sceneOptions.length > 15" />
      </div>
      <span v-if="scene && data?.local" class="muted hint">{{ t('obsSources.switchHint') }}</span>
    </div>
    <!-- The duplicate warnings have their own grid: beside the picker they wrapped to a different place each. -->
    <div v-if="duplicates.length" class="dups">
      <span
        v-for="d in duplicates"
        :key="d.key"
        role="alert"
        class="dup-tag"
        :title="t('obsSources.duplicateWhy')"
      >
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        {{ t('obsSources.duplicate', { name: rowName(d), n: d.sources.length, effect: t(`obsSources.twice.${d.entry.id}`) }) }}
        <Button
          v-if="data?.local"
          :label="t('obsSources.removeExtra')"
          :aria-label="t('obsSources.removeExtraFor', { name: rowName(d) })"
          text
          size="small"
          :disabled="!!saving"
          @click="askRemoveExtra(d)"
        />
      </span>
    </div>
    <ShownList whole skip no-search :items="shown" :label="t('obsSources.overlay')" :text="rowName">
    <div class="table-scroll tbl-wrap card">
    <table class="fixed-cols table source-list">
      <thead>
        <tr>
          <th scope="col" class="w-name">{{ t('obsSources.overlay') }}</th>
          <th scope="col">{{ t('obsSources.shows') }}</th>
          <th v-if="scene" scope="col" class="w-in">{{ t('obsSources.inScene', { scene }) }}</th>
          <th v-if="scene" scope="col" class="w-other">{{ t('obsSources.otherScenes') }}</th>
          <th scope="col" class="w-size">{{ t('obsSources.size') }}</th>
          <th scope="col" class="w-act"><span class="sr-only">{{ t('obsSources.actions') }}</span></th>
        </tr>
      </thead>
      <tbody v-for="g in groups" :key="g.id">
        <tr class="group">
          <th :colspan="scene ? 6 : 4" scope="colgroup">{{ t(`nav.groups.${g.id}`) }}</th>
        </tr>
        <tr
          v-for="r in g.rows"
          :id="r.key === 'leaderboard-other' ? r.key : undefined"
          :key="r.key"
          :class="{ off: !r.entry.path }"
          :tabindex="r.key === 'leaderboard-other' ? -1 : undefined"
        >
          <th scope="row">
            {{ rowName(r) }}
            <span v-if="r.sources.length > 1" class="chip">{{ t('obsSources.sources', { n: r.sources.length }) }}</span>
            <span v-if="!r.entry.path" class="sr-only">{{ t('home.unbuilt') }}</span>
          </th>
          <td v-if="r.key === 'leaderboard-other'" class="c-shows" :data-label="t('obsSources.shows')">
            <div class="pick">
              <Select
                v-model="pick.board"
                :options="BOARDS"
                :option-label="(b: string) => t(`overlay.leaderboard.${b}`)"
                :aria-label="t('obsSources.board')"
                :disabled="!!saving"
                size="small"
              />
              <Select
                v-model="pick.period"
                :options="PERIODS"
                :option-label="(p: string) => t(`leaderboard.periods.${p}`)"
                :aria-label="t('leaderboard.period')"
                :disabled="!!saving"
                size="small"
              />
            </div>
          </td>
          <td v-else :data-label="t('obsSources.shows')" class="c-shows muted">{{ shows(r) }}</td>
          <td class="c-in" :data-label="t('obsSources.inScene', { scene })" v-if="scene">
            <template v-if="r.url">
              <ToggleSwitch
                :model-value="saving?.key === r.key && saving.scene === scene ? saving.on : r.scenes.includes(scene)"
                :disabled="!data?.local || !!saving || asking || !!indirectIn(r, scene)"
                :aria-label="t('obsSources.inSceneFor', { name: rowName(r), scene })"
                @update:model-value="(on: boolean) => setInScene(r, on)"
              />
              <small v-if="indirectIn(r, scene)" class="muted via">{{ t(`obsSources.via.${indirectIn(r, scene)}`) }}</small>
            </template>
          </td>
          <td class="c-other" :data-label="t('obsSources.otherScenes')" v-if="scene">
            <!-- Keyed by the scene: a jump to another one leaves every list closed. -->
            <details v-if="others(r).length" :key="scene" class="others">
              <summary>{{ t('obsSources.moreScenes', { n: others(r).length }) }}</summary>
              <ul>
                <li v-for="s in others(r)" :key="s">
                  <Button text size="small" @click="showScene(s)">
                    {{ s === data?.live_scene ? t('obsSources.liveScene', { scene: s }) : s }}
                  </Button>
                </li>
              </ul>
            </details>
            <span v-else class="muted">{{ EMPTY }}</span>
          </td>
          <td class="c-size" :data-label="t('obsSources.size')">{{ sizeText(r.entry.size, t) }}</td>
          <td class="end">
            <Button
              v-if="r.url"
              :label="t('obsSources.copy')"
              icon="pi pi-copy"
              text
              :aria-label="t('obsSources.copyFor', { name: rowName(r) })"
              @click="copy(r.url)"
            />
          </td>
        </tr>
      </tbody>
    </table>
    </div>
    </ShownList>
    <ConfirmDialog ref="confirm" danger />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, reactive, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import ConfirmDialog from './ConfirmDialog.vue'
import LoadFailed from './LoadFailed.vue'
import { ApiError, type Schemas, api, client } from './api'
import { useModules } from './features'
import FullPage from './FullPage.vue'
import ShownList from './ShownList.vue'
import { errorToast, infoToast, successToast } from './toasts'
import { servicesDown } from './status'
import { useLiveEvents } from './liveState'
import { BOARDS, PERIODS, type OverlayRow, indirectIn, overlayName, overlayRows, pickedBoard, setOverlayInScene, sizeText } from './obsSources'
import { GROUPS } from './tabs'
import { EMPTY } from './units'
import { keepFocus, keepFocusWhile } from './page'
import { latestOnly } from './latest'

const { t } = useI18n()
const toast = useToast()
const { modules } = useModules()

const data = shallowRef<Schemas['ObsSources']>()
const failed = ref('')
// The scene the table looks at: the one on air until another is picked.
const scene = ref<string | null>(null)

const sceneOptions = computed(() =>
  (data.value?.scenes ?? []).map((value) => ({ value, label: value === data.value?.live_scene ? t('obsSources.liveScene', { scene: value }) : value })),
)

const load = latestOnly(
  () => api(client.GET('/api/admin/obs/sources')),
  (now) => {
    data.value = now
    failed.value = ''
    if (!scene.value || !now.scenes.includes(scene.value)) scene.value = now.live_scene ?? null
  },
  (e) => (failed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)),
)

const off = computed(() => new Set((modules.value ?? []).filter((m) => !m.enabled).map((m) => m.id)))
const rows = computed(() => overlayRows(data.value?.sources ?? [], off.value))
// 「排行榜：其他」 acts on the board and period picked in it.
const pick = reactive({ board: BOARDS[0], period: PERIODS[0] })
const shown = computed(() =>
  rows.value.map((r) => (r.key === 'leaderboard-other' ? pickedBoard(rows.value, pick.board, pick.period) : r)),
)
const groups = computed(() =>
  GROUPS.map((g) => ({ id: g.id, rows: shown.value.filter((r) => r.entry.group === g.id) })).filter((g) => g.rows.length),
)
const duplicates = computed(() => rows.value.filter((r) => r.sources.length > 1))
const others = (r: OverlayRow) => r.scenes.filter((s) => s !== scene.value)

const rowName = (r: OverlayRow) => (r.key === 'leaderboard-other' ? t('obsSources.names.leaderboardOther') : overlayName(r, t))

/** Looks at another scene on this page; OBS's live scene does not change. */
function showScene(name: string) {
  scene.value = name
  // The pressed button leaves with its list; the picker names the scene now shown.
  document.getElementById('obs-scene')?.focus()
}

// The switch being saved and what was asked of it; the others wait so two changes never cross. Binding the asked value
// lets the switch (which flips by itself) go back when OBS ends up unchanged.
const saving = ref<{ key: string; scene: string; on: boolean }>()
keepFocusWhile(() => saving.value)

/** Puts the overlay in the picked scene or takes it out; a failure leaves the switch as OBS has it. */
async function setInScene(r: OverlayRow, on: boolean) {
  if (!scene.value || !r.url) return
  saving.value = { key: r.key, scene: scene.value, on }
  try {
    await setOverlayInScene(scene.value, r, on, t)
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    await load()
    saving.value = undefined
  }
}

const confirm = ref<InstanceType<typeof ConfirmDialog>>()

// The switches wait for it too. Not `saving`: the button pressed, turned off, loses the focus, and a cancel would not
// find it again.
const asking = ref(false)

/** Asks before OBS deletes sources for good, naming them and the one that stays. */
async function askRemoveExtra(r: OverlayRow) {
  const overlay = r.url
  if (!overlay || asking.value) return
  asking.value = true
  try {
    const { kept, removed } = await api(client.GET('/api/admin/obs/sources/extra', { params: { query: { overlay } } }))
    const scenes = (name: string) => r.sources.find((s) => s.name === name)?.scenes.join(t('app.listSeparator')) || EMPTY
    if (removed.length)
      confirm.value?.ask({
        title: t('obsSources.removeExtraTitle', { name: rowName(r) }),
        text: t('obsSources.removeExtraText', { name: kept }),
        lines: removed.map((name) => t('obsSources.removeExtraLine', { name, scenes: scenes(name) })),
        ok: t('obsSources.removeExtra'),
        then: () => void removeExtra(r.key, overlay, kept, removed),
      })
    else {
      // Another window or OBS itself took them out meanwhile: the warning goes, and the button pressed with it.
      toast.add(infoToast(t('obsSources.noExtra', { name: rowName(r) })))
      await load()
      await keepFocus(() => document.getElementById('obs-scene'))
    }
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    asking.value = false
  }
}

/** Takes the sources `removed` out, as confirmed; the scenes that showed the overlay only through one get `kept`. */
async function removeExtra(key: string, overlay: string, kept: string, removed: string[]) {
  saving.value = { key, scene: '', on: false }
  let done = false
  try {
    await api(client.DELETE('/api/admin/obs/sources/extra', { body: { overlay, keep: kept, remove: removed } }))
    done = true
    toast.add(successToast(t('obsSources.removedExtra', { name: kept })))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    await load()
    saving.value = undefined
  }
  // The pressed button leaves with its warning.
  if (done) document.getElementById('obs-scene')?.focus()
}

// A leaderboard's own board and period say what it shows.
const shows = (r: OverlayRow) =>
  r.board
    ? t('obsSources.boardShows', { board: t(`overlay.leaderboard.${r.board.board}`), period: t(`leaderboard.periods.${r.board.period}`) })
    : t(`obsSources.desc.${r.entry.id}`)

async function copy(path: string) {
  try {
    // shortcut: under `tauri dev` this is the Vite URL, which works only while Vite runs.
    await navigator.clipboard.writeText(`${location.origin}${path}`)
    toast.add(successToast(t('chat.copied')))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}

void load()
// Scenes and items come and go with OBS; read the sources again when its state changes.
const live = useLiveEvents()
watch(
  // Scenes, items and the scene on air: not a fader or mute moving.
  () => JSON.stringify([live.value.obsState?.scene, live.value.obsState?.scenes]),
  () => void load(),
)
</script>

<style scoped>
.w-name {
  width: 12rem;
}

.w-in {
  width: 8rem;
}

.w-other,
.w-act {
  width: 9.5rem;
}

.w-size {
  width: 8rem;
}

.field {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.field > .p-select {
  min-width: 0;
  max-width: 100%;
}

.table {
  max-width: 72rem;
}

.pick {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.via {
  margin-left: 0.5rem;
  vertical-align: middle;
}

.group th {
  padding-top: 1rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 400;
}

tbody th[scope='row'] {
  font-weight: 600;
}

.off {
  color: var(--p-text-muted-color);
}

.off th[scope='row'] {
  font-weight: 400;
}

.muted {
  color: var(--p-text-muted-color);
}

.hint {
  font-size: 0.875rem;
}

.chip {
  margin-inline-start: 0.5rem;
  padding: 0 0.375rem;
  border: 1px solid var(--p-yellow-700);
  border-radius: 999px;
  color: var(--p-yellow-200);
  font-size: 0.75rem;
  font-weight: 400;
  white-space: nowrap;
}

.pi-check {
  margin-inline-end: 0.25rem;
  color: var(--p-green-400);
}

.others summary {
  cursor: pointer;
  color: var(--p-primary-color);
}

.others ul {
  margin: 0.25rem 0 0;
  padding: 0;
  list-style: none;
}

.others .muted {
  margin-inline-start: 0.5rem;
}

.end {
  text-align: end;
}

.bar > .field {
  min-width: 0;
  max-width: 100%;
}

.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin-bottom: 0.75rem;
}

.dups {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(26rem, 100%), 1fr));
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.dup-tag {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.25rem 0.625rem;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-yellow-400) 14%, transparent);
  color: var(--p-yellow-200);
  font-size: 0.8125rem;
}

/* The primary text colour falls under 4.5:1 on the yellow tint of a light theme; the tag's own colour reads. */
.dup-tag .p-button {
  flex: none;
  margin-left: auto;
  color: inherit;
  white-space: nowrap;
}

/* The table is a card, as the prototype; its heads and buttons keep to one line. */
.card {
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.table th[scope='col'],
.c-size,
.others summary,
.end :deep(.p-button) {
  white-space: nowrap;
}

/* Just above the width where rows become lines, the heads wrap before the card scrolls sideways. Narrower than a
   47rem view only: from there they fit on one line. */
@container view (45rem < width <= 47rem) {
  .table th[scope='col'] {
    white-space: normal;
  }
}

/* A narrow window: three lines a row, no column names. Name and switch; what it shows across the row; other scenes,
   size and copy. */
@container view (max-width: 45rem) {
  /* Named twice (.table.source-list) to win over the shared labelled-card table. */
  .table.source-list tbody tr:not(.group) {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .table.source-list tbody tr:not(.group) > td::before {
    content: none;
  }

  .table.source-list tbody tr:not(.group) > th {
    grid-area: 1 / 1;
  }

  .table.source-list tbody tr:not(.group) > .c-in {
    grid-area: 1 / 2 / 2 / 4;
    justify-self: end;
  }

  .table.source-list tbody tr:not(.group) > .c-shows {
    grid-area: 2 / 1 / 3 / 4;
  }

  .table.source-list tbody tr:not(.group) > .c-other {
    grid-area: 3 / 1;
  }

  .table.source-list tbody tr:not(.group) > .c-size {
    grid-area: 3 / 2;
  }

  .table.source-list tbody tr:not(.group) > .end {
    grid-area: 3 / 3;
    justify-self: end;
  }
}

/* Large text in a phone: the name takes its row, so it never shrinks to a sliver beside the switch. */
@container view (max-width: 20rem) {
  .table.source-list tbody tr:not(.group) > th {
    grid-area: 1 / 1 / 2 / 4;
  }

  .table.source-list tbody tr:not(.group) > .c-in {
    grid-area: 2 / 1 / 3 / 4;
    justify-self: start;
  }

  .table.source-list tbody tr:not(.group) > .c-shows {
    grid-area: 3 / 1 / 4 / 4;
  }

  .table.source-list tbody tr:not(.group) > .c-other {
    grid-area: 4 / 1;
  }

  .table.source-list tbody tr:not(.group) > .c-size {
    grid-area: 4 / 2;
  }

  .table.source-list tbody tr:not(.group) > .end {
    grid-area: 4 / 3;
  }
}

</style>
