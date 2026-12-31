<template>
  <div ref="root" class="media-lib">
    <ul v-if="importErrors.length" role="alert" class="errors">
      <li v-for="e in importErrors" :key="e">{{ e }}</li>
    </ul>
    <LoadFailed v-if="failed" :message="failed" @retry="refresh" />
    <p v-else-if="!items">{{ t('app.loading') }}</p>

    <div v-else class="media-box">
    <ShownList ref="list" :items="listed" :label="t('screenTools.media.search')" :text="(m) => m.title" :keep="(m) => m.id === confirming">
    <template #head>
      <span class="muted">{{ t('screenTools.media.fileHint', { mb: mb(limits.media.maxBytes) }) }}</span>
    </template>
    <template #action>
        <!-- Only with more than one kind of file to tell apart. -->
        <Select
          v-if="formats.length > 1"
          v-model="format"
          class="format-pick"
          :options="[{ value: ALL, label: t('screenTools.media.allTypes') }, ...formats.map((f) => ({ value: f, label: f.toUpperCase() }))]"
          option-label="label"
          option-value="value"
          :aria-label="t('screenTools.media.type')"
        />
        <!-- A narrow page has no column headings to sort by. -->
        <TablePager class="media-sort" :page="0" :size="listed.length" :total="listed.length" :sizes="[listed.length]" :sort="sort" :columns="sortColumns" @sort="resort" />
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
      <table v-if="items.length" class="fixed-cols two-up table">
        <thead>
          <tr>
            <th scope="col" class="pick">
              <Checkbox binary :model-value="selection.all.value" :indeterminate="!selection.all.value && selection.picked.value.length > 0" :aria-label="t('bulk.all')" data-select-all @update:model-value="selection.setAll" />
            </th>
            <SortTh column="name" :sort="sort" @sort="resort">{{ t('screenTools.media.title') }}</SortTh>
            <SortTh column="type" :sort="sort" @sort="resort">{{ t('screenTools.media.type') }}</SortTh>
            <SortTh column="length" first="desc" :sort="sort" @sort="resort">{{ t('screenTools.media.length') }}</SortTh>
            <th scope="col">{{ t('screenTools.media.usedIn') }}</th>
            <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="item in shownItems" :key="item.id" :data-media="item.id" tabindex="-1">
            <td class="pick">
              <Checkbox binary :model-value="selection.has(item.id)" :aria-label="t('bulk.row', { name: item.title })" @update:model-value="(on: boolean) => selection.toggle(item.id, on)" />
            </td>
            <th scope="row" :data-label="t('screenTools.media.title')">
              <span class="file-cell">
                <MediaThumb :item="item" @play="player?.open(item)" />
                <span class="file-name">
                  {{ item.title }}
                  <span v-if="item.missing" class="missing">{{ t('screenTools.media.missing') }}</span>
                </span>
              </span>
            </th>
            <td :data-label="t('screenTools.media.type')"><span><Tag :value="item.format.toUpperCase()" severity="secondary" /></span></td>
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
                :label="t('screenTools.media.deleteShort')"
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
    <MediaPlayer ref="player" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import { computed, nextTick, reactive, ref, shallowRef, watch } from 'vue'
import SortTh from './SortTh.vue'
import TablePager from './TablePager.vue'
import type { SortColumn, TableSort } from './tableSort'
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
import { keepFocus, nextRow, secondPress } from './page'
import { revealFocus } from './revealFocus'
import { EMPTY } from './units'
import MediaPlayer from './MediaPlayer.vue'
import MediaThumb from './MediaThumb.vue'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'
import { currentLanguage } from './language'
import { latestOnly } from './latest'

/** `usedBy`: the rewards each file is used by, by item ID. */
defineProps<{ usedBy?: Map<string, string[]> }>()
const emit = defineEmits<{ error: [unknown]; imported: [number]; loaded: [Schemas['MediaItem'][]] }>()
const { t } = useI18n()
const player = ref<InstanceType<typeof MediaPlayer>>()
const pick = ref<InstanceType<typeof FilePick>>()
const list = ref<{ reveal: (match: (item: { id: string }) => boolean) => void; shown: Schemas['MediaItem'][] }>()
const items = shallowRef<Schemas['MediaItem'][]>()
// The kinds of file in the library, and the one the list is narrowed to. Not '' for all of them: the Select shows that as
// nothing picked.
const ALL = 'all'
const formats = computed(() => [...new Set((items.value ?? []).map((m) => m.format))].sort())
const format = ref(ALL)
// The last file of that kind is gone, and with one kind left the menu too: the list shows everything again.
watch(formats, (all) => {
  if (!all.includes(format.value)) format.value = ALL
})
const sort = ref<TableSort<'name' | 'type' | 'length'>>({ by: 'name', order: 'asc' })
const sortColumns = computed((): SortColumn<'name' | 'type' | 'length'>[] => [
  { value: 'name', label: t('screenTools.media.title'), first: 'asc' },
  { value: 'type', label: t('screenTools.media.type'), first: 'asc' },
  { value: 'length', label: t('screenTools.media.length'), first: 'desc' },
])
const collator = new Intl.Collator(currentLanguage(), { numeric: true })
// A GIF without a set length plays for the default one.
const ownLength = (m: Schemas['MediaItem']) => m.duration_ms ?? (m.format === 'gif' ? limits.media.gifMs : Infinity)
// A row whose seconds were changed keeps its place until an order is picked again: it must not leave from under the
// box being used.
const held = shallowRef(new Map<string, number>())
const lengthOf = (m: Schemas['MediaItem']) => held.value.get(m.id) ?? ownLength(m)
function resort(to: typeof sort.value) {
  held.value = new Map()
  sort.value = to
}
const listed = computed(() => {
  const way = sort.value.order === 'asc' ? 1 : -1
  const by = sort.value.by
  return (items.value ?? [])
    .filter((m) => format.value === ALL || m.format === format.value)
    .sort((a, b) => way * (by === 'length' ? lengthOf(a) - lengthOf(b) : by === 'type' ? collator.compare(a.format, b.format) || collator.compare(a.title, b.title) : collator.compare(a.title, b.title)))
})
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

/** Reads the lengths still missing, then shows them. */
async function fillLengths() {
  if (items.value && (await measureUnmeasured(items.value))) await load()
}

async function refresh() {
  await load()
  await fillLengths()
}

async function choose(files: File[]) {
  busy.value = true
  importErrors.value = []
  let imported = 0
  const added: string[] = []
  for (const file of files) {
    try {
      const id = (await importMedia(file))?.id
      if (id) added.push(id)
      imported++
    } catch (e) {
      importErrors.value.push(t('screenTools.media.importFailed', { file: file.name, reason: message(e) }))
    }
  }
  busy.value = false
  if (imported) emit('imported', imported)
  await load()
  // The new file shows at once; reading a video's length can take a while.
  void fillLengths()
  const last = added.at(-1)
  if (!last) return
  // A new file of another kind would stay out of a narrowed list, and the import would look failed.
  if (format.value !== ALL && items.value?.some((m) => added.includes(m.id) && m.format !== format.value)) {
    format.value = ALL
    await nextTick()
  }
  list.value?.reveal((m) => m.id === last)
  void revealFocus(() => [...document.querySelectorAll<HTMLElement>('[data-media]')].find((r) => r.dataset.media === last))
}

async function setSeconds(item: Schemas['MediaItem'], seconds: number) {
  held.value = new Map(held.value).set(item.id, lengthOf(item))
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
/* On a narrow page the sort shares its line with the type menu. */
.media-lib .media-sort.pager {
  width: auto;
}

.media-lib {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.pick {
  width: 2.5rem;
}

.media-wrap {
  margin-top: 0;
}

.file-cell {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.file-name {
  /* The other columns would squeeze it to a letter a line. */
  min-width: 8rem;
  overflow-wrap: anywhere;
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

/* A narrow page: labelled fields, the file name among them. */
@container view (max-width: 45rem) {
  /* With no room beside the still, the name goes under it. */
  .file-cell {
    flex-wrap: wrap;
  }

  .file-name {
    flex: 1 1 8rem;
    min-width: 0;
  }

  .table tbody tr {
    position: relative;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(7.5rem, 100%), 1fr));
    align-items: start;
    gap: 0.5rem 1rem;
  }

  /* Room on the left for the checkbox (outweighs the shared card padding). */
  .tbl-wrap .table.table tbody tr {
    padding-left: 2.75rem;
  }

  /* The checkbox sits in the card's margin beside the file name, not on a line of its own. */
  /* Named twice to outweigh the shared rule that spreads an unlabelled cell across the card (its grid area would
     then place it). */
  .table.table tbody tr > td.pick {
    grid-column: auto;
    position: absolute;
    top: 2.15rem;
    left: 0.75rem;
    width: auto;
    padding: 0;
  }

  .table tbody th::before {
    content: attr(data-label);
    display: block;
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }

  /* Asked, it stays where the button was, so 取消 is under the finger that pressed 刪除. */
  .table.table tbody tr > td.end {
    grid-column: -2 / -1;
    align-self: end;
  }

  .end > span {
    display: flex;
    justify-content: flex-end;
  }
}

.fixed-cols thead th:nth-child(1) {
  width: 2.75rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 6.5rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 8rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 11rem;
}

/* Room for 確定刪除 and 取消 side by side. */
.fixed-cols thead th:nth-child(6) {
  width: 14rem;
}

.format-pick {
  min-width: 8rem;
}
</style>
