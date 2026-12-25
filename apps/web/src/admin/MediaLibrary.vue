<template>
  <div ref="root" class="media-lib">
    <ul v-if="importErrors.length" role="alert" class="errors">
      <li v-for="e in importErrors" :key="e">{{ e }}</li>
    </ul>
    <LoadFailed v-if="failed" :message="failed" @retry="refresh" />
    <p v-else-if="!items">{{ t('app.loading') }}</p>

    <div v-else class="media-box">
    <ShownList ref="list" :items="items" :label="t('screenTools.media.search')" :text="(m) => m.title" :keep="(m) => m.id === confirming">
    <template #head>
      <span class="muted">{{ t('screenTools.media.fileHint', { mb: mb(limits.media.maxBytes) }) }}</span>
    </template>
    <template #action>
        <FilePick
          ref="pick"
          input-id="media-file"
          :label="t('screenTools.media.file')"
          icon="pi pi-upload"
          multiple
          :accept="MEDIA_ACCEPT"
          :disabled="busy"
          @pick="choose"
        />
    </template>
    <template #default="{ items: shownItems }">
    <div class="tbl-wrap media-wrap">
      <BulkBar :count="selection.picked.value.length" :ticks="selection.ticks.value" :away="selection.away.value" :all="selection.all.value" :progress="selection.progress.value" @all="selection.setAll(true)" @clear="clearPicks" @stop="selection.stop" @delete="removeSelected" />
      <table v-if="items.length" class="table">
        <thead>
          <tr>
            <th scope="col" class="pick">
              <Checkbox binary :model-value="selection.all.value" :indeterminate="!selection.all.value && selection.picked.value.length > 0" :aria-label="t('bulk.all')" data-select-all @update:model-value="selection.setAll" />
            </th>
            <th scope="col">{{ t('screenTools.media.title') }}</th>
            <th scope="col">{{ t('screenTools.media.length') }}</th>
            <th scope="col">{{ t('screenTools.media.usedIn') }}</th>
            <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in shownItems" :key="item.id" :data-media="item.id" tabindex="-1">
            <td class="pick">
              <Checkbox binary :model-value="selection.has(item.id)" :aria-label="t('bulk.row', { name: item.title })" @update:model-value="(on: boolean) => selection.toggle(item.id, on)" />
            </td>
            <th scope="row">
              <span class="file-cell">
                <span>{{ item.title }}</span>
                <Tag :value="item.format.toUpperCase()" severity="secondary" />
                <span v-if="item.missing" class="missing">{{ t('screenTools.media.missing') }}</span>
              </span>
            </th>
            <td :data-label="t('screenTools.media.length')">
              <span v-if="item.format === 'gif'" class="seconds">
                <NumberBox
                  :model-value="(item.duration_ms ?? limits.media.gifMs) / 1000"
                  :min="1"
                  :max="limits.media.durationMaxMs / 1000"
                  :max-fraction-digits="1"
                  :aria-label="t('screenTools.media.seconds', { title: item.title })"
                  :save="(v: number) => setSeconds(item, v)"
                />
                {{ t('screenTools.media.secondsUnit') }}
              </span>
              <span v-else class="len">{{ item.duration_ms == null ? t('screenTools.media.reading') : formatLength(item.duration_ms) }}</span>
            </td>
            <td :data-label="t('screenTools.media.usedIn')">
              <span v-if="usedBy?.get(item.id)?.length" class="chips">
                <Tag v-for="r in usedBy.get(item.id)" :key="r" :value="r" severity="secondary" />
              </span>
              <span v-else class="muted">{{ EMPTY }}</span>
            </td>
            <td class="end">
              <span v-if="confirming === item.id" role="group" :aria-label="t('screenTools.media.delete', { title: item.title })" @keydown.esc.prevent.stop="cancelDelete(item.id)">
                <!-- 取消 takes the place of the button just pressed. -->
                <Button :label="t('screenTools.media.confirmDelete')" icon="pi pi-trash" severity="danger" @click="secondPress($event) || remove(item)" />
                <Button :ref="cancelButtons.keep(item.id)" :label="t('screenTools.media.cancel')" icon="pi pi-times" text @click="cancelDelete(item.id)" />
              </span>
              <Button
                v-else
                :ref="deleteButtons.keep(item.id)"
                icon="pi pi-trash"
                text
                severity="danger"
                :aria-label="t('screenTools.media.delete', { title: item.title })"
                :disabled="deleting.has(item.id)"
                @click="askDelete(item.id)"
              />
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else class="empty"><i class="pi pi-images" aria-hidden="true"></i><b>{{ t('screenTools.media.empty') }}</b></div>
    </div>
    </template>
    </ShownList>
    </div>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import Tag from 'openvue/tag'
import { nextTick, reactive, ref, shallowRef } from 'vue'
import LoadFailed from './LoadFailed.vue'
import { useRowRefs } from './rowRefs'
import { useI18n } from 'vue-i18n'
import FilePick from './FilePick.vue'
import BulkBar from './BulkBar.vue'
import { useRowSelection } from './rowSelection'
import ShownList from './ShownList.vue'
import NumberBox from './NumberBox.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { MEDIA_ACCEPT, importMedia, measureUnmeasured, saveMedia } from './media'
import { formatLength } from '../clock'
import { revealFocus } from './revealFocus'
import { EMPTY } from './units'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'
import { latestOnly } from './latest'
import { keepFocus, nextRow, secondPress } from './page'

/** `usedBy`: the rewards each file is used by, by item ID. */
defineProps<{ usedBy?: Map<string, string[]> }>()
const emit = defineEmits<{ error: [unknown]; imported: [number]; loaded: [Schemas['MediaItem'][]] }>()
const { t } = useI18n()
const pick = ref<InstanceType<typeof FilePick>>()
const list = ref<{ reveal: (match: (item: { id: string }) => boolean) => void; shown: Schemas['MediaItem'][] }>()
const items = shallowRef<Schemas['MediaItem'][]>()
const failed = ref('')
const importErrors = ref<string[]>([])
const busy = ref(false)
// The item whose delete waits for a second press.
const confirming = ref<string>()
const cancelButtons = useRowRefs()
const deleteButtons = useRowRefs()
async function askDelete(id: string) {
  confirming.value = id
  await nextTick()
  cancelButtons.get(id)?.$el.focus()
}
async function cancelDelete(id: string) {
  confirming.value = undefined
  await nextTick()
  // After a page turn the row was there only for its question, and is gone with it.
  ;(deleteButtons.get(id)?.$el ?? root.value?.querySelector<HTMLElement>('.shown-search') ?? pick.value?.element())?.focus()
}

const root = ref<HTMLElement>()
const selection = useRowSelection(() => list.value?.shown ?? [], () => items.value ?? [])
async function clearPicks() {
  selection.clear()
  // The bar is gone with the ticks: the focus goes back to the search box, or to the add button of a list too short for one.
  await nextTick()
  if (document.activeElement === document.body) (root.value?.querySelector<HTMLElement>('.shown-search') ?? pick.value?.element())?.focus()
}
async function removeSelected() {
  confirming.value = undefined
  await selection.removeEach(
    (id) => api(client.DELETE('/api/admin/screen-tools/media/{id}', { params: { path: { id } } })),
    (n, e) => emit('error', new Error(t('bulk.failed', { n, reason: message(e) }))),
  )
  await load()
  // The pressed button is gone: the focus goes back to the search box, or to the add button of a list too short for one.
  await nextTick()
  if (document.activeElement === document.body) (root.value?.querySelector<HTMLElement>('.shown-search') ?? pick.value?.element())?.focus()
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

const load = latestOnly(
  () => api(client.GET('/api/admin/screen-tools/media')),
  (list) => {
    items.value = list
    failed.value = ''
    emit('loaded', list)
  },
  (e) => (failed.value = message(e)),
)

/** Loads the list, then reads the lengths still missing and shows them. */
async function refresh() {
  await load()
  if (items.value && (await measureUnmeasured(items.value))) await load()
}

async function choose(files: File[]) {
  busy.value = true
  importErrors.value = []
  let imported = 0
  let added: string | undefined
  for (const file of files) {
    try {
      added = (await importMedia(file))?.id
      imported++
    } catch (e) {
      importErrors.value.push(t('screenTools.media.importFailed', { file: file.name, reason: message(e) }))
    }
  }
  busy.value = false
  if (imported) emit('imported', imported)
  await refresh()
  if (added) list.value?.reveal((m) => m.id === added)
  if (added) void revealFocus(() => [...document.querySelectorAll<HTMLElement>('[data-media]')].find((r) => r.dataset.media === added))
}

async function setSeconds(item: Schemas['MediaItem'], seconds: number) {
  try {
    await saveMedia(item, { duration_ms: Math.round(seconds * 1000) })
    await load()
  } catch (e) {
    emit('error', e)
  }
}

// Asked again while it is on its way, it would fail as already gone.
const deleting = reactive(new Set<string>())
async function remove(item: Schemas['MediaItem']) {
  // The next row, not its button: the same key would delete that one too.
  const next = nextRow('[data-media]', cancelButtons.get(item.id)?.$el.closest('[data-media]') ?? null)
  confirming.value = undefined
  deleting.add(item.id)
  try {
    await api(client.DELETE('/api/admin/screen-tools/media/{id}', { params: { path: { id: item.id } } }))
    await load()
    await keepFocus(() => next() ?? pick.value?.element())
  } catch (e) {
    emit('error', e)
  } finally {
    deleting.delete(item.id)
  }
  // Refused, it is still there.
  await keepFocus(() => deleteButtons.get(item.id)?.$el)
}

void refresh()
</script>

<style scoped>
.media-lib {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.media-box {
  max-width: 56rem;
}

.pick {
  width: 2.5rem;
}

.media-wrap {
  margin-top: 0;
}

.file-cell {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.chips {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.len {
  font-variant-numeric: tabular-nums;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.missing {
  color: var(--p-red-400);
  font-size: 0.8125rem;
}

.seconds {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.seconds :deep(.p-inputnumber-input) {
  width: 5rem;
}

.end {
  text-align: right;
  white-space: nowrap;
}

.errors {
  margin: 0;
}
</style>
