<template>
  <!-- 歌單: the songs viewers can request, their categories, and importing a spreadsheet (docs/modules/songs.md). -->
  <FullPage :status="status">
    <div class="song-list">
      <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />
      <!-- A list that could not be read is not an empty one: nothing of it is drawn. -->
      <template v-if="loaded || !loadFailed">

      <div class="list-head">
        <h2 id="list-head">{{ t('pages.songList.name') }}</h2>
        <Button :label="t('songList.manageCategories')" icon="pi pi-tags" severity="secondary" @click="manageCategories" />
        <Button :label="t('songList.import')" icon="pi pi-upload" severity="secondary" @click="fileInput?.click()" />
        <Button :label="t('songList.add')" icon="pi pi-plus" @click="edit()" />
      </div>
      <section class="tbl-wrap" aria-labelledby="list-head">
        <input ref="fileInput" type="file" accept=".xlsx,.csv" hidden data-import @change="pick" />
        <ListBar class="list-bar-head">
          <InputText ref="searchBox" v-model="query" class="list-search" type="search" :placeholder="t('songList.search')" :aria-label="t('songList.search')" />
          <TablePager v-if="songs.length" :page="current" :size="size" :total="sorted.length" :sort="sort" :columns="sortColumns" @page="page = $event" @size="resize" @sort="resort" />
        </ListBar>
        <ShownList v-if="categories.length" unpin whole :items="categories" head-class="chips-head" :label="t('songList.searchCategories')" :text="(c) => c.name">
          <template #head><span class="muted">{{ t('songList.openCategories') }}</span></template>
          <template #default="{ items: shownCategories }">
            <div class="chips" role="group" :aria-label="t('songList.openCategories')">
              <Button
                v-for="c in shownCategories"
                :key="c.id"
                :label="t('songList.chip', { name: c.name, n: c.songs })"
                :icon="c.requestable ? 'pi pi-check' : undefined"
                size="small"
                :severity="c.requestable ? undefined : 'secondary'"
                :outlined="!c.requestable"
                :aria-pressed="c.requestable"
                :data-category="c.id"
                @click="saveCategory(c, c.name, !c.requestable)"
              />
            </div>
          </template>
        </ShownList>
        <div v-if="loaded && !songs.length" class="empty"><i class="pi pi-book" aria-hidden="true"></i><b>{{ t('songList.empty') }}</b></div>
        <BulkBar :count="selection.picked.value.length" :ticks="selection.ticks.value" :away="selection.away.value" :all="selection.all.value" :progress="selection.progress.value" @all="selection.setAll(true)" @clear="clearPicks" @stop="selection.stop" @delete="deleteSelected" />
        <ShownList v-if="songs.length" :items="rows" whole skip no-search :label="t('songList.search')" :text="(s) => s.title">
        <template #default="{ items: shownSongs }">
        <table class="fixed-cols table">
          <thead>
            <tr>
              <th scope="col" class="pick">
                <Checkbox binary :model-value="selection.all.value" :indeterminate="!selection.all.value && selection.picked.value.length > 0" :aria-label="t('bulk.all')" data-select-all @update:model-value="selection.setAll" />
              </th>
              <SortTh column="title" :sort="sort" @sort="resort">{{ t('songList.title') }}</SortTh>
              <SortTh column="artist" :sort="sort" @sort="resort">{{ t('songList.artist') }}</SortTh>
              <SortTh column="category" :sort="sort" @sort="resort">{{ t('songList.category') }}</SortTh>
              <SortTh column="last_sung" first="desc" :sort="sort" @sort="resort">{{ t('songList.lastSung') }}</SortTh>
              <SortTh column="requested" first="desc" class="num" :sort="sort" @sort="resort">{{ t('songList.requested') }}</SortTh>
              <th scope="col"><span class="sr-only">{{ t('songList.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="s in shownSongs" :key="s.id" :data-song="s.id">
              <td class="pick">
                <Checkbox binary :model-value="selection.has(s.id)" :aria-label="t('bulk.row', { name: s.title })" @update:model-value="(on: boolean) => selection.toggle(s.id, on)" />
              </td>
              <th scope="row" :data-label="t('songList.title')">
                <!-- One box, or a narrow card gives the icon a line of its own. -->
                <span>
                  {{ s.title }}
                  <i v-if="s.youtube_url" class="pi pi-youtube muted" role="img" :aria-label="t('songList.youtube')" :title="s.youtube_url" />
                </span>
              </th>
              <td :data-label="t('songList.artist')">{{ s.artist || EMPTY }}</td>
              <td :data-label="t('songList.category')">{{ categoryName(s.category_id) }}</td>
              <td class="last-sung" :data-label="t('songList.lastSung')">
                {{ lastSungText(s.last_sung_at) }}
                <span v-if="s.cooling_down" class="tag">{{ t('songList.coolingDown') }}</span>
              </td>
              <td :data-label="t('songList.requested')" class="num">{{ s.request_count }}</td>
              <td class="num">
                <Button icon="pi pi-pencil" text :aria-label="t('songList.editLabel', { title: s.title })" @click="edit(s)" />
              </td>
            </tr>
          </tbody>
        </table>
        </template>
        </ShownList>
      </section>

      <!-- YouTube 連結: 練唱台 prepares accompaniments from them; it can also search YouTube for the songs without one. -->
      <section class="tbl-wrap" aria-labelledby="links-head" data-links>
        <div class="links-top">
          <span class="links-icon kind-icon" aria-hidden="true"><i class="pi pi-youtube"></i></span>
          <div class="links-title">
            <h3 id="links-head">{{ t('songList.youtube') }}</h3>
            <p class="note" role="status">{{ t('songList.links', { n: total, linked }) }}<template v-if="findNote"> · {{ findNote }}</template></p>
          </div>
          <Button
            :label="t('songList.findLinks')"
            icon="pi pi-search"
            :disabled="!boothConnected || !unlinked.length || finding"
            @click="findLinks"
          />
        </div>
        <ul v-if="unsure.length" class="unsure">
          <li v-for="u in unsure" :key="u.song.id" :data-unsure="u.song.id">
            <span class="t">
              <b>{{ u.song.title }}</b>
              <small class="muted">{{ u.video ? t('songList.foundOne', { title: u.video.title, channel: u.video.channel }) : t('songList.foundNone') }}</small>
            </span>
            <Button v-if="u.video" :label="t('songList.useThis')" text size="small" :disabled="busy" @click="useLink(u, u.video.url)" />
            <form class="paste" @submit.prevent="useLink(u, u.pasted)">
              <InputText v-model="u.pasted" v-filled size="small" :placeholder="t('songList.pasteLink')" :aria-label="t('songList.pasteLabel', { title: u.song.title })" />
              <Button :label="t('songList.saveLink')" type="submit" text size="small" :disabled="busy" />
            </form>
          </li>
        </ul>
      </section>
      </template>
    </div>

    <AppDialog ref="categoryDialog" class="sheet category-dialog" aria-labelledby="category-title" @close="categoriesOpen = false">
      <!-- Drawn only while open: every category is a text box. -->
      <template v-if="categoriesOpen">
      <h2 id="category-title">{{ t('songList.manageCategories') }}</h2>
      <form class="add-category" @submit.prevent="addCategory">
        <InputText v-model="newCategory" v-filled :maxlength="limits.songs.categoryMax" :placeholder="t('songList.newCategory')" :aria-label="t('songList.newCategory')" />
        <Button :label="t('songList.addCategory')" icon="pi pi-plus" type="submit" text />
      </form>
      <ShownList ref="categoryList" unpin :items="categories" :label="t('songList.searchCategories')" :text="(c) => c.name">
      <template #default="{ items: shownCategories }">
      <ul class="categories">
        <li v-for="c in shownCategories" :key="c.id" :data-category="c.id">
          <InputText
            :model-value="c.name"
            :maxlength="limits.songs.categoryMax"
            :aria-label="t('songList.categoryName', { name: c.name })"
            @change="renameCategory(c, $event.target as HTMLInputElement)"
          />
          <span class="muted">{{ t('songList.count', { n: c.songs }) }}</span>
          <Button icon="pi pi-trash" text data-delete-category :aria-label="t('songList.deleteCategory', { name: c.name })" @click="askDeleteCategory($event, c)" />
        </li>
      </ul>
      </template>
      </ShownList>
      <div class="buttons sheet-actions">
        <Button :label="t('songList.done')" @click="categoryDialog?.close()" />
      </div>
      </template>
    </AppDialog>

    <ConfirmDialog ref="danger" danger />

    <AppDialog ref="songDialog" class="sheet song-dialog" aria-labelledby="song-title">
      <h2 id="song-title">{{ t(editing ? 'songList.editTitle' : 'songList.addTitle') }}</h2>
      <form id="song-form" @submit.prevent="saveSong">
        <FormRow :label="t('songList.title')" input-id="song-name">
          <InputText id="song-name" class="wide" v-model="draft.title" v-filled :maxlength="limits.songs.titleMax" />
        </FormRow>
        <FormRow :label="t('songList.artist')" input-id="song-artist">
          <InputText id="song-artist" class="wide" v-model="draft.artist" :maxlength="limits.songs.artistMax" />
        </FormRow>
        <FormRow :label="t('songList.category')" input-id="song-category">
          <Select v-model="draft.category_id" class="wide" input-id="song-category" :aria-label="t('songList.category')" :options="categoryOptions" option-label="label" option-value="value" append-to="self" :filter="categoryOptions.length > 15" />
        </FormRow>
        <FormRow :label="t('songList.youtube')" input-id="song-link">
          <InputText id="song-link" class="wide" v-model="draft.youtube_url" />
        </FormRow>
      </form>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button v-if="editing" :label="t('songList.delete')" icon="pi pi-trash" severity="danger" text class="delete" :disabled="busy" @click="askDeleteSong" />
        <Button :label="t('features.cancel')" text @click="songDialog?.close()" />
        <Button :label="t('songList.save')" type="submit" form="song-form" :disabled="busy" />
      </div>
    </AppDialog>

    <AppDialog ref="importDialog" class="sheet import-dialog" aria-labelledby="import-title">
      <h2 id="import-title">{{ t('songList.importTitle', { file: picked?.name }) }}</h2>
      <template v-if="preview">
        <p role="status" data-preview>{{ t('songList.importSummary', { added: preview.added, updated: preview.updated, unchanged: preview.unchanged }) }}</p>
        <p v-if="preview.new_categories.length">{{ t('songList.importCategories', { names: formatList(preview.new_categories) }) }}</p>
        <ul v-if="preview.skipped.length" class="skipped">
          <li v-for="(s, i) in preview.skipped" :key="i">{{ skipText(s) }}</li>
        </ul>
      </template>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('features.cancel')" text @click="importDialog?.close()" />
        <Button :label="t('songList.importOk')" :disabled="busy || !preview || !(preview.added + preview.updated)" @click="applyImport" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, shallowRef, watch, nextTick, onBeforeUnmount, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import ListBar from '../../../src/admin/ListBar.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import ConfirmDialog from '../../../src/admin/ConfirmDialog.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { lastSungText } from '../../../src/admin/lastSung'
import { keepFocus, keepFocusWhile, nextRow } from '../../../src/admin/page'
import { revealFocus } from '../../../src/admin/revealFocus'
import { useSingingBooth } from '../../../src/admin/singingBooth'
import { errorToast, successToast } from '../../../src/admin/toasts'
import type { Library, Song } from '../songs/extra'
import BulkBar from '../../../src/admin/BulkBar.vue'
import { useRowSelection } from '../../../src/admin/rowSelection'
import ShownList from '../../../src/admin/ShownList.vue'
import SortTh from '../../../src/admin/SortTh.vue'
import { DEFAULT_PAGE_SIZE, type SortColumn } from '../../../src/admin/tableSort'
import TablePager from '../../../src/admin/TablePager.vue'
import { sortSongs, type SongSort } from '../../../src/admin/songSort'
import { vFilled } from '../../../src/admin/validity'
import { EMPTY } from '../../../src/admin/units'
import { formatList } from '../../../src/format'
import limits from '../../../src/api/limits.json'
import { latestOnly } from '../../../src/admin/latest'

type Category = Schemas['CategoryView']
type ImportResult = Schemas['ImportResult']
// Not '', which OpenVue's Select shows as nothing picked. Category IDs are UUIDs.
const UNCATEGORISED = 'none'

const { t } = useI18n()
const toast = useToast()
const songs = ref<Song[]>([])
const categories = ref<Category[]>([])
const loadFailed = ref('')
const loaded = ref(false)
const busy = ref(false)
keepFocusWhile(() => busy.value)
const failed = ref('')
const query = ref('')
const newCategory = ref('')
const songDialog = ref<InstanceType<typeof AppDialog>>()
const categoryDialog = ref<InstanceType<typeof AppDialog>>()
const categoriesOpen = ref(false)
const categoryList = ref<{ reveal: (match: (c: { id: string }) => boolean) => void }>()
async function manageCategories() {
  categoriesOpen.value = true
  // Drawn before it opens, so the dialog focuses its first box.
  await nextTick()
  categoryDialog.value?.open()
}
const importDialog = ref<InstanceType<typeof AppDialog>>()
const fileInput = ref<HTMLInputElement>()
const searchBox = ref<{ $el: HTMLElement }>()
const danger = ref<InstanceType<typeof ConfirmDialog>>()
const editing = ref<Song>()
const picked = ref<File>()
const preview = ref<ImportResult>()
const draft = reactive({ title: '', artist: '', category_id: UNCATEGORISED, youtube_url: '' })

const skipLimits = { titleMax: limits.songs.titleMax, artistMax: limits.songs.artistMax, categoryMax: limits.songs.categoryMax }
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
// The library is bigger than the rows listed: the totals come with it.
const totals = ref<{ total?: number; linked?: number }>({})
const more = ref<Song[]>([])
const total = computed(() => totals.value.total ?? songs.value.length)
const linked = computed(() => totals.value.linked ?? songs.value.filter((s) => s.youtube_url).length)
const unlinked = computed(() => songs.value.filter((s) => !s.youtube_url))

// 幫沒有的找: songs go to 練唱台 a few at a time; every find waits here for the streamer, a sure one marked so.
const FIND_BATCH = 5
type Video = Schemas['FoundVideo']
interface Unsure {
  song: Song
  video: Video | null
  pasted: string
}
const { on: boothOn, connected: boothConnected } = useSingingBooth()
const finding = ref(false)
const progress = reactive({ done: 0, total: 0, saved: 0, ran: false })
const unsure = ref<Unsure[]>([])
// Leaving the page stops the search, the request in flight included, and saves nothing more.
const stop = new AbortController()
onBeforeUnmount(() => stop.abort())
const findNote = computed(() => {
  if (finding.value) return t('songList.finding', { done: progress.done, total: progress.total })
  if (progress.ran) return t('songList.foundSaved', { n: progress.saved, unsure: unsure.value.length })
  if (!unlinked.value.length) return ''
  if (!boothOn.value) return t('songList.findNeedsBooth')
  return boothConnected.value ? t('songList.linksUse') : t('songList.findOffline')
})

/** Saves `url` as the song's link, on the song as last read (it may have changed while searching). */
async function saveLink(id: string, url: string) {
  const s = songs.value.find((x) => x.id === id)
  if (!s) return false
  try {
    const body = { title: s.title, artist: s.artist, category_id: s.category_id, youtube_url: url }
    await api(client.PUT('/api/admin/song-list/songs/{id}', { params: { path: { id } }, body }))
    return true
  } catch (e) {
    toast.add(errorToast(t('app.labelled', { label: s.title, value: message(e) })))
    return false
  }
}

async function findLinks() {
  const todo = unlinked.value
  finding.value = true
  Object.assign(progress, { done: 0, total: todo.length, saved: 0, ran: true })
  toast.add({ severity: 'info', summary: t('songList.findStarted', { n: total.value - linked.value }), life: 3000 })
  unsure.value = []
  try {
    for (let i = 0; i < todo.length && !stop.signal.aborted; i += FIND_BATCH) {
      const batch = todo.slice(i, i + FIND_BATCH)
      const { found } = await api(
        client.POST('/api/admin/singing-booth/find-links', {
          body: { songs: batch.map((s) => ({ id: s.id, title: s.title, artist: s.artist })) },
          signal: stop.signal,
        }),
      )
      await load()
      for (const f of found) {
        if (stop.signal.aborted) return
        const asked = batch.find((s) => s.id === f.id)!
        const now = songs.value.find((s) => s.id === f.id)
        // Changed while searching: a link added by hand stays, and a renamed song is not given the old one's video.
        if (!now || now.youtube_url) continue
        // A sure match is saved at once, the first video only; the rest wait for the streamer. A renamed song is not given the old one's video.
        const same = now.title === asked.title && now.artist === asked.artist
        if (same && f.sure && f.video && (await saveLink(now.id, f.video.url))) progress.saved++
        else unsure.value.push({ song: now, video: f.video ?? null, pasted: '' })
      }
      progress.done += batch.length
    }
  } catch (e) {
    if (!stop.signal.aborted) toast.add(errorToast(message(e)))
  } finally {
    finding.value = false
    if (!stop.signal.aborted) await load().catch(() => {})
  }
}

async function useLink(u: Unsure, url: string) {
  // Enter in an empty field still submits; an empty link would clear the song's link, not set one.
  const link = url.trim()
  if (busy.value || !link) return
  busy.value = true
  if (await saveLink(u.song.id, link)) {
    unsure.value = unsure.value.filter((x) => x !== u)
    await load().catch(() => {})
  }
  busy.value = false
}
const status = computed(() => (loaded.value ? t('songList.summary', { n: total.value }) : undefined))
const categoryName = (id: string | null) => categories.value.find((c) => c.id === id)?.name ?? t('songList.uncategorised')
const categoryOptions = computed(() => [
  { value: UNCATEGORISED, label: t('songList.uncategorised') },
  ...categories.value.map((c) => ({ value: c.id, label: c.name })),
])
const visible = computed(() => {
  const q = query.value.trim().toLowerCase()
  return q ? [...songs.value, ...more.value].filter((s) => `${s.title} ${s.artist} ${categoryName(s.category_id)}`.toLowerCase().includes(q)) : songs.value
})

// The Host gives the whole list, in its own order (by title): sorting and paging happen here.
const DEFAULT_SORT: SongSort = { by: 'title', order: 'asc' }
const sort = shallowRef(DEFAULT_SORT)
const page = ref(0)
const size = ref(DEFAULT_PAGE_SIZE)
const sortColumns = computed((): SortColumn<SongSort['by']>[] => [
  { value: 'title', label: t('songList.title'), first: 'asc' },
  { value: 'artist', label: t('songList.artist'), first: 'asc' },
  { value: 'category', label: t('songList.category'), first: 'asc' },
  { value: 'last_sung', label: t('songList.lastSung'), first: 'desc' },
  { value: 'requested', label: t('songList.requested'), first: 'desc' },
])
// Always with the one comparer: the Host's own order differs, so title ascending would not be title descending reversed.
const sorted = computed(() => sortSongs(visible.value, sort.value, categoryName))
// Deleting the last row of the last page leaves the page before it.
const current = computed(() => Math.min(page.value, Math.max(0, Math.ceil(sorted.value.length / size.value) - 1)))
// Songs that come later do not turn the page forward again.
watch(current, (n) => (page.value = n))
const rows = computed(() => sorted.value.slice(current.value * size.value, (current.value + 1) * size.value))
watch(query, () => (page.value = 0))
const selection = useRowSelection(() => rows.value, () => [...songs.value, ...more.value])
async function clearPicks() {
  selection.clear()
  // The bar is gone with the ticks: the focus goes back to the top of the list.
  await nextTick()
  if (document.activeElement === document.body) searchBox.value?.$el.focus()
}
async function deleteSelected() {
  await selection.removeEach(
    (id) => api(client.DELETE('/api/admin/song-list/songs/{id}', { params: { path: { id } } })),
    (n, e) => toast.add(errorToast(t('bulk.failed', { n, reason: message(e) }))),
  )
  await load().catch((e: unknown) => toast.add(errorToast(message(e))))
  // The pressed button is gone: the focus goes back to the top of the list.
  await nextTick()
  if (document.activeElement === document.body) searchBox.value?.$el.focus()
}
function resort(next: SongSort) {
  sort.value = next
  page.value = 0
}
function resize(n: number) {
  size.value = n
  page.value = 0
}

function skipText(s: Schemas['ImportSkipped']) {
  const where = s.sheet ? t('songList.skipWhereSheet', { sheet: s.sheet, row: s.row }) : t('songList.skipWhere', { row: s.row })
  return t('app.labelled', { label: where, value: t(`songList.skip.${s.reason}`, skipLimits) })
}

let read = false
const load = latestOnly(
  (): Promise<Library> => api(client.GET('/api/admin/song-list')),
  (library) => {
    // The finds already waiting, on the first read.
    if (!read) unsure.value = (library.found ?? []).filter((f) => !f.sure).flatMap((f) => library.songs.filter((s) => s.id === f.id).map((s) => ({ song: s, video: f.video ?? null, pasted: '' })))
    read = true
    more.value = library.more ?? []
    totals.value = { total: library.total, linked: library.linked }
    songs.value = library.songs
    categories.value = library.categories
    loaded.value = true
    loadFailed.value = ''
    // Songs to pick a link for follow the list: gone or linked since (in the song dialog) leave, renamed ones update.
    unsure.value = unsure.value.flatMap((u) => {
      const song = library.songs.find((s) => s.id === u.song.id)
      return song && !song.youtube_url ? [{ ...u, song }] : []
    })
  },
)

/** Also after a write: a list that cannot be read again says so itself, and never that the write failed. */
const retry = () => load().catch((e: unknown) => (loadFailed.value = message(e)))

async function run(action: () => Promise<unknown>) {
  try {
    await action()
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await retry()
}

const saveCategory = (c: Category, name: string, requestable: boolean) =>
  run(() => api(client.PUT('/api/admin/song-list/categories/{id}', { params: { path: { id: c.id } }, body: { name, requestable } })))
// A blank name is never saved: the box goes back to the name it had, as a name left empty in the other lists is refused.
function renameCategory(c: Category, input: HTMLInputElement) {
  if (!input.value.trim()) input.value = c.name
  else if (input.value !== c.name) return saveCategory(c, input.value, c.requestable)
}

function askDeleteCategory(e: Event, c: Category) {
  const at = [...document.querySelectorAll('[data-delete-category]')].indexOf(e.currentTarget as Element)
  danger.value?.ask({
    title: t('songList.deleteCategoryTitle', { name: c.name }),
    text: t('songList.deleteCategoryText', { n: c.songs }),
    ok: t('songList.delete'),
    then: async () => {
      await run(() => api(client.DELETE('/api/admin/song-list/categories/{id}', { params: { path: { id: c.id } } })))
      // The next row's trash button, else the last one, else the box for a new category.
      await keepFocus(() => {
        const left = document.querySelectorAll<HTMLElement>('[data-delete-category]')
        return left[Math.min(at, left.length - 1)] ?? document.querySelector<HTMLElement>('.add-category input')
      })
    },
  })
}
async function addCategory() {
  let id: string | undefined
  await run(async () => {
    id = (await api(client.POST('/api/admin/song-list/categories', { body: { name: newCategory.value.trim(), requestable: true } })))?.id
    newCategory.value = ''
  })
  if (id) categoryList.value?.reveal((c) => c.id === id)
  if (id) void revealFocus(() => [...document.querySelectorAll<HTMLElement>('.categories li')].find((li) => li.dataset.category === id)?.querySelector('input'))
}

function edit(s?: Song) {
  editing.value = s
  Object.assign(draft, {
    title: s?.title ?? '',
    artist: s?.artist ?? '',
    category_id: s?.category_id ?? UNCATEGORISED,
    youtube_url: s?.youtube_url ?? '',
  })
  failed.value = ''
  songDialog.value!.open()
}

async function saveSong() {
  busy.value = true
  failed.value = ''
  const body = { title: draft.title, artist: draft.artist, category_id: draft.category_id === UNCATEGORISED ? null : draft.category_id, youtube_url: draft.youtube_url }
  let added: string | undefined
  const same = songDialog.value!.session()
  try {
    const id = editing.value?.id
    if (id) await api(client.PUT('/api/admin/song-list/songs/{id}', { params: { path: { id } }, body }))
    else added = (await api(client.POST('/api/admin/song-list/songs', { body })))?.id
    if (same()) songDialog.value?.close()
    toast.add(successToast(t('songList.saved')))
    await retry()
    if (added) reveal(added)
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

/** Turns to the page a new song landed on. */
function reveal(id: string) {
  if (!visible.value.some((s) => s.id === id)) query.value = ''
  // After the query's watcher has gone back to the first page.
  void nextTick(() => {
    const at = sorted.value.findIndex((s) => s.id === id)
    if (at < 0) return
    page.value = Math.floor(at / size.value)
    void revealFocus(() => [...document.querySelectorAll<HTMLElement>('[data-song]')].find((r) => r.dataset.song === id))
  })
}

function askDeleteSong() {
  const { id, title } = editing.value!
  danger.value?.ask({
    title: t('songList.deleteTitle', { title }),
    text: t('songList.deleteText'),
    ok: t('songList.delete'),
    then: () => void deleteSong(id),
  })
}

async function deleteSong(id: string) {
  busy.value = true
  const same = songDialog.value!.session()
  const next = nextRow('[data-song]', document.querySelector(`[data-song="${id}"]`))
  try {
    await api(client.DELETE('/api/admin/song-list/songs/{id}', { params: { path: { id } } }))
    if (same()) songDialog.value?.close()
    toast.add({ severity: 'info', summary: t('songList.deleted'), life: 3000 })
    await retry()
    // The row the dialog was opened from is gone.
    await keepFocus(() => next()?.querySelector<HTMLElement>('td:last-child button') ?? searchBox.value?.$el)
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

/** Sends the picked file as itself (not JSON), for a preview or the import. */
function send(path: '/api/admin/song-list/import/preview' | '/api/admin/song-list/import', file: File) {
  const format = file.name.toLowerCase().endsWith('.xlsx') ? 'xlsx' : 'csv'
  return api(
    client.POST(path, {
      params: { query: { format } },
      body: file as unknown as number[],
      bodySerializer: (b: unknown) => b as BodyInit,
      headers: { 'Content-Type': 'application/octet-stream' },
    }),
  )
}

async function pick(e: Event) {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file) return
  picked.value = file
  preview.value = undefined
  failed.value = ''
  importDialog.value!.open()
  // The Host refuses a larger body before reading it, without an error code.
  if (file.size > limits.songs.importMaxBytes) return (failed.value = errorMessage('songs.unreadable_file'))
  // Another file can be picked before this one's preview comes.
  const same = importDialog.value!.session()
  try {
    const found = await send('/api/admin/song-list/import/preview', file)
    if (same()) preview.value = found
  } catch (err) {
    if (same()) failed.value = message(err)
  }
}

async function applyImport() {
  busy.value = true
  const same = importDialog.value!.session()
  try {
    const done = await send('/api/admin/song-list/import', picked.value!)
    if (same()) importDialog.value?.close()
    toast.add(successToast(t('songList.imported', { added: done.added, updated: done.updated })))
    await retry()
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

void retry()
</script>

<style scoped>
.last-sung {
  color: var(--p-text-muted-color);
}

.list-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.list-head h2 {
  margin: 0 auto 0 0;
  font-size: 1.125rem;
}

.list-search {
  width: 16rem;
  max-width: 100%;
}

.list-bar-head {
  align-items: center;
  padding: 0.5rem 1rem;
  border-bottom: 1px solid var(--p-content-border-color);
}

/* Pinned inside the card, so it takes the card's color, not the page's. */
.song-list .list-bar-head.pin {
  background: var(--p-surface-900);
}

.links-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  padding: 0.875rem 1rem;
}

.links-icon {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
}

.links-title {
  margin-right: auto;
}

.links-title h3,
.links-title p {
  margin: 0;
}

.tag {
  display: inline-block;
  width: fit-content;
  padding: 0 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.75rem;
  white-space: nowrap;
}

.tag.ok {
  background: color-mix(in srgb, var(--p-green-500) 18%, transparent);
  color: var(--p-green-400);
}

.song-list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  max-width: 72rem;
}

.song-list .tbl-wrap {
  margin-top: 0;
}

.categories {
  display: grid;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

/* Every chip, in a box of its own height: pages of chips wrap to a different height each. */
.chips {
  align-content: flex-start;
  max-height: 15rem;
  overflow-y: auto;
  padding: 0.5rem 1rem;
  border-bottom: 1px solid var(--p-content-border-color);
}

:deep(.chips-head) {
  padding: 0.5rem 1rem 0;
}

.categories li,
.add-category,
.chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
}

.add-category {
  padding-bottom: 0.75rem;
}

.unsure {
  margin: 0;
  padding: 0;
  list-style: none;
}

.unsure li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.5rem 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

.unsure .t {
  display: grid;
  flex: 1 1 14rem;
  min-width: 0;
}

/* The old prototype's narrow card: the title is the first labelled cell, beside the artist. */
@container view (max-width: 45rem) {
  th[data-label]::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }

  .song-list .table tbody tr > th[data-label] {
    grid-column: auto;
  }
}

.chips :deep(.p-button) {
  border-radius: 999px;
  padding-block: 0.25rem;
}

.paste {
  display: flex;
  flex-direction: row;
  gap: 0.25rem;
}

.muted,
.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.pick {
  width: 2.5rem;
}

.num {
  text-align: end;
}

.category-dialog,
.import-dialog {
  width: min(40rem, calc(100vw - 2rem));
}

/* As wide as its fields, which take the whole width: a long link fits, and 儲存 stays near what was typed. */
.song-dialog {
  width: min(28rem, calc(100vw - 2rem));
}

.song-dialog form {
  display: grid;
}

.skipped {
  max-height: 12rem;
  overflow: auto;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}

.fixed-cols thead th:nth-child(1) {
  width: 2.75rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 12rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 10rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 8rem;
}

.fixed-cols thead th:nth-child(6) {
  width: 6rem;
}

.fixed-cols thead th:nth-child(7) {
  width: 3.5rem;
}
</style>
