<template>
  <!-- 點歌: the song being sung, the queue and what was sung, plus requesting a song by hand (docs/modules/songs.md). -->
  <FullPage
    :status="
      board.reviews.length
        ? t('songs.summaryReview', { n: board.queued.length, review: board.reviews.length })
        : t('songs.summary', { n: board.queued.length })
    "
    overlay="songs"
  >
    <template v-if="boothOn" #actions>
      <BoothStatus :connected="boothConnected" />
    </template>
    <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>

    <!-- Two columns as the prototype: singing and the queue on the left, adding a song and what was sung on the
         right; one column in a narrow window. -->
    <div class="song-board">
      <div class="col">
        <section class="tbl-wrap now" aria-labelledby="song-now">
          <h3 id="song-now" class="tbl-head">{{ t('songs.now') }}</h3>
          <div v-if="board.singing" class="now-body" data-singing>
            <p class="now-title">
              <b>{{ board.singing.title }}</b> <span class="muted">{{ board.singing.artist }}</span>
            </p>
            <p v-if="board.singing.viewer || states.get(board.singing.id)" class="now-meta muted">
              <span v-if="board.singing.viewer">{{ t('songs.by', { viewer: board.singing.viewer }) }}</span>
              <BoothChip
                v-if="states.get(board.singing.id)"
                :state="states.get(board.singing.id)!"
                :title="board.singing.title"
                :disabled="busy"
                @prepare="prepare([board.singing.id])"
              />
            </p>
          </div>
          <p v-else class="empty-cell">{{ t('songs.nothingNow') }}</p>
          <div class="tbl-foot">
            <Button
              v-if="board.singing"
              :label="t('songs.remove')"
              icon="pi pi-times"
              text
              severity="secondary"
              @click="run(() => api(client.DELETE('/api/admin/song-requests/{id}', { params: { path: { id: board.singing!.id } } })))"
            />
            <span v-else></span>
            <Button v-if="board.singing" :label="t('songs.copy')" icon="pi pi-copy" text severity="secondary" @click="copyTitle(board.singing.title)" />
            <Button
              v-if="board.singing && boothConnected"
              :label="t('singingBooth.practice')"
              icon="pi pi-microphone"
              severity="secondary"
              :disabled="states.get(board.singing.id) !== 'ready'"
              @click="practice"
            />
            <Button :label="t('songs.finish')" icon="pi pi-check" :disabled="!board.singing" @click="run(() => api(client.POST('/api/admin/song-requests/finish')))" />
          </div>
        </section>

        <!-- 待審核: requests from chat no song matched for sure; shown only while there are some. -->
        <section v-if="board.reviews.length" class="tbl-wrap" aria-labelledby="song-review">
          <h3 id="song-review" class="tbl-head">{{ t('songs.review') }} <span class="count">{{ board.reviews.length }}</span></h3>
          <ul class="reviews">
            <li v-for="r in board.reviews" :key="r.id" :data-review="r.id">
              <p class="review-top">
                <span class="muted">
                  {{ r.viewer ? t('songs.typed', { viewer: r.viewer, words: r.words }) : t('songs.typedNoViewer', { words: r.words }) }}
                  <template v-if="r.points"> · {{ t('songs.points') }}</template>
                </span>
                <span class="score" :class="{ none: !r.song }">{{ r.song ? t('songs.score', { n: r.score }) : t('songs.noMatch') }}</span>
              </p>
              <div class="review-edit">
                <InputText v-model="edit(r).title" :maxlength="TITLE_MAX" :placeholder="t('songList.title')" :aria-label="t('songList.title')" />
                <InputText v-model="edit(r).artist" :maxlength="TITLE_MAX" :placeholder="t('songList.artist')" :aria-label="t('songList.artist')" />
              </div>
              <div class="review-acts">
                <Button :label="t('songs.accept')" icon="pi pi-check" :disabled="!edit(r).title.trim() || busy" @click="accept(r)" />
                <Select
                  :model-value="null"
                  :options="songs"
                  :option-label="songLabel"
                  option-value="id"
                  filter
                  :filter-placeholder="t('songs.search')"
                  :placeholder="t('songs.pickOther')"
                  :aria-label="t('songs.pickOther')"
                  class="other"
                  @update:model-value="(id: string) => choose(r, id)"
                />
                <Button
                  :label="t('songs.skip')"
                  :aria-label="t('songs.skipLabel', { words: r.words })"
                  icon="pi pi-times"
                  text
                  severity="secondary"
                  class="skip"
                  :disabled="busy"
                  @click="skip(r)"
                />
              </div>
            </li>
          </ul>
        </section>

        <section class="tbl-wrap" aria-labelledby="song-queue">
          <div class="tbl-top">
            <h3 id="song-queue" class="tbl-head">{{ t('songs.queue') }} <span class="count">{{ board.queued.length }}</span></h3>
          </div>
          <p v-if="!board.queued.length" class="empty-cell">{{ t('songs.emptyQueue') }}</p>
          <ol v-else class="queue">
            <li
              v-for="(r, i) in board.queued"
              :key="r.id"
              :data-request="r.id"
              :class="{ over: over === r.id }"
              draggable="true"
              @dragstart="onDragstart($event, r.id)"
              @dragover="onDragover($event, r.id)"
              @dragleave="over = null"
              @drop="onDrop($event, r.id)"
              @dragend="dragged = over = null"
            >
              <i class="pi pi-bars grip" aria-hidden="true" />
              <span class="n">{{ i + 1 }}</span>
              <span class="t">
                <b>{{ r.title }}</b>
                <small class="muted">{{ detail(r) }}</small>
              </span>
              <BoothChip v-if="states.get(r.id)" :state="states.get(r.id)!" :title="r.title" :disabled="busy" @prepare="prepare([r.id])" />
              <span class="acts">
                <Button icon="pi pi-arrow-up" text :disabled="i === 0" :aria-label="`${t('arrange.earlier')}：${r.title}`" @click="move(i, -1)" />
                <Button
                  icon="pi pi-arrow-down"
                  text
                  :disabled="i === board.queued.length - 1"
                  :aria-label="`${t('arrange.later')}：${r.title}`"
                  @click="move(i, 1)"
                />
                <Button
                  v-if="!board.singing"
                  icon="pi pi-play"
                  text
                  :aria-label="t('songs.startLabel', { title: r.title })"
                  @click="run(() => api(client.POST('/api/admin/song-requests/{id}/start', { params: { path: { id: r.id } } })))"
                />
                <Button v-if="r.random" icon="pi pi-sync" text :aria-label="t('songs.redrawLabel', { title: r.title })" @click="redraw(r.id)" />
                <Button
                  icon="pi pi-times"
                  text
                  :aria-label="t('songs.removeLabel', { title: r.title })"
                  @click="run(() => api(client.DELETE('/api/admin/song-requests/{id}', { params: { path: { id: r.id } } })))"
                />
              </span>
            </li>
          </ol>
        </section>

      </div>
      <div class="col">
      <form class="add" :aria-label="t('songs.add')" @submit.prevent="add">
        <Select
          v-model="pick"
          :options="songs"
          :option-label="songLabel"
          option-value="id"
          filter
          :filter-placeholder="t('songs.search')"
          :placeholder="t('songs.search')"
          :aria-label="t('songs.song')"
          class="pick"
        />
        <InputText v-model="viewer" :maxlength="VIEWER_MAX" :placeholder="t('songs.for')" :aria-label="t('songs.for')" />
        <Button :label="t('songs.addButton')" icon="pi pi-plus" type="submit" :disabled="!pick || busy" />
      </form>
        <!-- 練唱台: how the next songs' accompaniments stand, while it is on. -->
        <section v-if="boothOn" class="tbl-wrap" aria-labelledby="song-booth" data-booth-card>
          <h3 id="song-booth" class="tbl-head">{{ t('pages.singingBooth.name') }}</h3>
          <p class="booth-body muted">{{ boothConnected ? boothSummary : t('singingBooth.offBody') }}</p>
          <div class="tbl-foot">
            <span></span>
            <Button
              :label="t('singingBooth.prepareNext', { n: PREPARE_NEXT })"
              icon="pi pi-play"
              severity="secondary"
              :disabled="!boothConnected || !nextToPrepare.length || busy"
              @click="prepare(nextToPrepare)"
            />
          </div>
        </section>
        <section class="tbl-wrap" aria-labelledby="song-sung">
          <h3 id="song-sung" class="tbl-head">{{ t('songs.sung') }} <span class="count">{{ board.sung.length }}</span></h3>
          <p v-if="!board.sung.length" class="empty-cell">{{ t('songs.nothingSung') }}</p>
          <ol v-else class="queue sung">
            <li v-for="r in board.sung" :key="r.id">
              <span class="n">{{ r.finished_at ? clock(r.finished_at) : '' }}</span>
              <span class="t">
                <b>{{ r.title }}</b>
                <small class="muted">{{ detail(r) }}</small>
              </span>
            </li>
          </ol>
        </section>
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import InputText from 'primevue/inputtext'
import Select from 'primevue/select'
import { useToast } from 'primevue/usetoast'
import { computed, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import BoothChip from './BoothChip.vue'
import BoothStatus from './BoothStatus.vue'
import FullPage from './FullPage.vue'
import { preparable, useSingingBooth } from './singingBooth'
import { errorToast, successToast } from './toasts'
import { useLiveEvents } from './liveState'

type Request = Schemas['RequestView']
type Review = Schemas['ReviewView']
type Song = Schemas['SongView']
// The Host's limits, checked again there.
const VIEWER_MAX = 25
const TITLE_MAX = 100
/** 「先準備接下來 3 首」: the queued requests it looks at, and how many the summary counts. */
const PREPARE_NEXT = 3
const SUMMARY_NEXT = 5

const { t } = useI18n()
const toast = useToast()

async function copyTitle(title: string) {
  try {
    await navigator.clipboard.writeText(title)
    toast.add(successToast(t('songs.copied', { title })))
  } catch {
    toast.add(errorToast(t('songs.copyFailed')))
  }
}
const board = shallowRef<Schemas['RequestBoard']>({ singing: null, queued: [], sung: [], reviews: [] })
// What each review would queue: the suggested song until the streamer types or picks another.
const edits = reactive(new Map<string, { title: string; artist: string }>())
const songs = shallowRef<Song[]>([])
const loadFailed = ref('')
const pick = ref<string>()
const viewer = ref('')
const busy = ref(false)
const dragged = ref<string | null>(null)
const over = ref<string | null>(null)

const { on: boothOn, connected: boothConnected, states, refresh: refreshBooth } = useSingingBooth()
const nextToPrepare = computed(() =>
  board.value.queued
    .slice(0, PREPARE_NEXT)
    .map((r) => r.id)
    .filter((id) => preparable(states.value.get(id))),
)
const boothSummary = computed(() => {
  const next = board.value.queued.slice(0, SUMMARY_NEXT).map((r) => states.value.get(r.id))
  const count = (...s: (string | undefined)[]) => next.filter((x) => s.includes(x)).length
  return t('singingBooth.summary', {
    n: next.length,
    ready: count('ready'),
    preparing: count('preparing'),
    waiting: count('missing', 'failed', 'no_link'),
  })
})

async function prepare(ids: string[]) {
  busy.value = true
  try {
    const { refused } = await api(client.POST('/api/admin/singing-booth/prepare', { body: { ids } }))
    // The booth's own words, as text.
    for (const r of refused) toast.add(errorToast(r.reason))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await refreshBooth()
  busy.value = false
}

async function practice() {
  try {
    await api(client.POST('/api/admin/singing-booth/open'))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const songLabel = (s: Song) => (s.artist ? `${s.title} - ${s.artist}` : s.title)
const detail = (r: Request) =>
  [r.artist, r.viewer && `@${r.viewer}`, r.points && t('songs.points'), r.random && t('songs.random')].filter(Boolean).join(' · ')
const clock = (at: string) => new Date(at).toLocaleTimeString('zh-TW', { hour: '2-digit', minute: '2-digit', hour12: false })

// Only the latest read is shown (a change pushed over the socket and a button can read at the same time).
let reads = 0
async function load() {
  const read = ++reads
  const next = await api(client.GET('/api/admin/song-requests'))
  if (read !== reads) return
  for (const id of edits.keys()) if (!next.reviews.some((r) => r.id === id)) edits.delete(id)
  for (const r of next.reviews) if (!edits.has(r.id)) edits.set(r.id, { title: r.song?.title ?? '', artist: r.song?.artist ?? '' })
  board.value = next
}

// Filled in by load() before a review shows.
const edit = (r: Review) => edits.get(r.id)!

function choose(r: Review, id: string) {
  const song = songs.value.find((s) => s.id === id)
  if (song) Object.assign(edit(r), { title: song.title, artist: song.artist })
}

async function accept(r: Review) {
  const { title, artist } = edit(r)
  busy.value = true
  try {
    await api(client.POST('/api/admin/song-requests/reviews/{id}/accept', { params: { path: { id: r.id } }, body: { title: title.trim(), artist: artist.trim() } }))
    toast.add(successToast(t('songs.accepted', { title: title.trim() })))
    // A song new to the list joined it.
    void loadSongs().catch(() => {})
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  // Still busy until the queue is read again, so the same review is not sent twice.
  await load().catch(() => {})
  busy.value = false
}

async function skip(r: Review) {
  busy.value = true
  await run(() => api(client.DELETE('/api/admin/song-requests/reviews/{id}', { params: { path: { id: r.id } } })))
  busy.value = false
}

async function loadSongs() {
  songs.value = (await api(client.GET('/api/admin/song-list'))).songs
}

async function run(action: () => Promise<unknown>) {
  try {
    await action()
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await load().catch(() => {})
}

async function redraw(id: string) {
  await run(() => api(client.POST('/api/admin/song-requests/{id}/redraw', { params: { path: { id } } })))
  await refreshBooth()
}

async function add() {
  const song = songs.value.find((s) => s.id === pick.value)
  if (!song) return
  busy.value = true
  try {
    await api(client.POST('/api/admin/song-requests', { body: { song_id: song.id, viewer: viewer.value.trim() || null } }))
    toast.add(successToast(t('songs.added', { title: song.title })))
    pick.value = undefined
    viewer.value = ''
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
  await load().catch(() => {})
}

/** Saves the queue in this order. */
function reorder(ids: string[]) {
  const byId = new Map(board.value.queued.map((r) => [r.id, r]))
  board.value = { ...board.value, queued: ids.map((id) => byId.get(id)!) }
  void run(() => api(client.PUT('/api/admin/song-requests/order', { body: { ids } })))
}

function move(i: number, by: number) {
  const ids = board.value.queued.map((r) => r.id)
  ;[ids[i], ids[i + by]] = [ids[i + by], ids[i]]
  reorder(ids)
}

function onDragstart(e: DragEvent, id: string) {
  dragged.value = id
  e.dataTransfer?.setData('text/plain', id)
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
}

function onDragover(e: DragEvent, id: string) {
  if (!dragged.value || dragged.value === id) return
  e.preventDefault()
  over.value = id
}

function onDrop(e: DragEvent, target: string) {
  const from = dragged.value
  dragged.value = over.value = null
  if (!from || from === target) return
  e.preventDefault()
  const ids = board.value.queued.map((r) => r.id).filter((id) => id !== from)
  ids.splice(ids.indexOf(target), 0, from)
  reorder(ids)
}

// A request from chat or another window changes the queue; a reconnect may have missed some.
useLiveEvents(2000, (msg) => {
  if (msg.type === 'songs.changed' || msg.type === 'snapshot') {
    void load().catch(() => {})
    void refreshBooth()
  }
})
load().catch((e: unknown) => (loadFailed.value = message(e)))
loadSongs().catch((e: unknown) => (loadFailed.value = message(e)))
</script>

<style scoped>
.add {
  display: flex;
  /* A row, not the global form column: in a column `.pick`'s 18rem basis became its height. */
  flex-direction: row;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  max-width: 90rem;
  margin-bottom: 1rem;
}

.pick {
  flex: 1 1 18rem;
  min-width: 0;
}

.song-board {
  display: grid;
  grid-template-columns: minmax(0, 3fr) minmax(0, 2fr);
  gap: 1rem;
  align-items: start;
  max-width: 90rem;
}

.col {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

/* In the narrower right column the form is a card of two rows: the song picker, then the viewer and 加入. */
.col .add {
  margin-bottom: 0;
  padding: 0.75rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.col .add .pick {
  flex-basis: 100%;
}

.col .add > .p-inputtext {
  flex: 1 1 8rem;
  min-width: 0;
}

@container view (max-width: 56rem) {
  .song-board {
    grid-template-columns: minmax(0, 1fr);
  }
}

.song-board .tbl-wrap {
  margin-top: 0;
}

.now-body {
  padding: 0.75rem 1rem;
}

.now-body p {
  margin: 0 0 0.25rem;
}

.now-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
}

.booth-body {
  margin: 0;
  padding: 0.75rem 1rem 0;
}

.now-title b {
  font-size: 1.25rem;
}

.count {
  margin-inline-start: 0.375rem;
  color: var(--p-text-muted-color);
  font-weight: normal;
}

.reviews {
  margin: 0;
  padding: 0;
  list-style: none;
}

.reviews li {
  display: grid;
  gap: 0.5rem;
  padding: 0.75rem 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

.review-top {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 0.25rem 0.75rem;
  margin: 0;
}

.score {
  color: var(--p-green-400);
  font-variant-numeric: tabular-nums;
}

.score.none {
  color: var(--p-text-muted-color);
}

.review-edit,
.review-acts {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.review-edit > .p-inputtext {
  flex: 1 1 10rem;
  min-width: 0;
}

.review-acts .other {
  flex: 0 1 12rem;
  min-width: 0;
}

.review-acts .skip {
  margin-inline-start: auto;
}

.queue {
  margin: 0;
  padding: 0;
  list-style: none;
}

.queue li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.375rem 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

.queue li.over {
  outline: 2px dashed var(--p-primary-color);
  outline-offset: -2px;
}

.grip {
  cursor: grab;
  color: var(--p-text-muted-color);
}

.n {
  min-width: 2.5rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

.t {
  display: grid;
  flex: 1;
  min-width: 0;
}

.acts {
  display: flex;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
