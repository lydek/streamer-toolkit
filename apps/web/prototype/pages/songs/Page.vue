<template>
  <!-- 點歌: the song being sung, the queue and what was sung, plus requesting a song by hand (docs/modules/songs.md). -->
  <FullPage overlay="songs">
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />

    <!-- Song redemptions Twitch refused to refund or complete: only Twitch can settle them now. -->
    <div v-if="board.unsettled?.length" class="banner warn page unsettled" role="status" data-unsettled>
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <ul>
        <li v-for="u in board.unsettled" :key="u.id">
          {{ t(u.fulfil ? 'songs.notFulfilled' : 'songs.notRefunded', { what: [u.viewer && `@${u.viewer}`, u.asked].filter(Boolean).join(' · ') }) }}
        </li>
      </ul>
      <Button :label="t('songs.unsettledSeen')" size="small" severity="secondary" @click="dismissUnsettled" />
    </div>

    <!-- As the prototype's own layout: the stage, what comes next and what was sung on the left; adding a song and
         練唱台 on the right; one column in a narrow window. -->
    <div class="song-board">
      <div class="sb-main">
        <section class="stage" aria-labelledby="song-now">
          <p class="st-top">
            <span id="song-now" class="st-live"><span class="dot" aria-hidden="true"></span>{{ t('songs.now') }}</span>
            <span v-if="elapsed" class="muted">{{ t('songs.elapsed', { time: elapsed }) }}</span>
          </p>
          <div v-if="board.singing" class="st-song" data-singing>
            <div class="st-body">
              <p class="st-name">
                <b>{{ board.singing.title }}</b>
                <span v-if="board.singing.artist">{{ board.singing.artist }}</span>
              </p>
              <!-- Kept on the request even while 練唱台 is not connected; 練唱 opens it at this KEY. -->
              <div v-if="boothOn" class="key" role="group" :aria-label="t('songs.keyGroup')" data-key>
                <Button
                  ref="keyDown"
                  icon="pi pi-minus"
                  text
                  severity="secondary"
                  :aria-label="t('songs.keyDown')"
                  :disabled="savingKey === board.singing.id || board.singing.key_shift <= -limits.songs.keyShiftMax"
                  @click="setKey(board.singing, -1)"
                />
                <b aria-live="polite">{{ keyText(board.singing.key_shift) }}</b>
                <Button
                  ref="keyUp"
                  icon="pi pi-plus"
                  text
                  severity="secondary"
                  :aria-label="t('songs.keyUp')"
                  :disabled="savingKey === board.singing.id || board.singing.key_shift >= limits.songs.keyShiftMax"
                  @click="setKey(board.singing, 1)"
                />
              </div>
            </div>
            <p class="st-meta">
              <ViewerAvatar v-if="board.singing.viewer" class="st-avatar" :name="board.singing.viewer_initial ?? board.singing.viewer" :color="board.singing.viewer_color" />
              <span v-for="m in singingMeta" :key="m" class="meta">{{ m }}</span>
              <span v-if="states.get(board.singing.id) === 'ready'" class="ready note">{{ t('songs.boothReady') }}</span>
              <BoothChip
                v-else-if="states.get(board.singing.id)"
                :state="states.get(board.singing.id)!"
                :title="board.singing.title"
                :disabled="busy"
                @prepare="prepare([board.singing.id])"
              />
            </p>
          </div>
          <p v-else-if="boardLoaded" class="muted">{{ t('songs.nothingNow') }}</p>
          <div class="st-act">
            <Button
              class="st-done"
              :label="t('songs.finishNext')"
              icon="pi pi-check"
              :disabled="!board.singing || busy"
              @click="keepRow($event, '.st-done', finish)"
            />
            <template v-if="board.singing">
              <Button
                v-if="boothConnected"
                :label="t('singingBooth.practice')"
                icon="pi pi-microphone"
                severity="secondary"
                :disabled="states.get(board.singing.id) !== 'ready' || slowKey === board.singing.id"
                @click="practice(board.singing)"
              />
              <Button :label="t('songs.copy')" icon="pi pi-copy" text severity="secondary" @click="copyTitle(board.singing.title)" />
              <!-- Removes it, the way 移除 does in the queue (a channel point request is refunded). -->
              <Button
                class="st-skip"
                :label="t('songs.skipSong')"
                icon="pi pi-times"
                text
                severity="secondary"
                @click="keepRow($event, '.st-skip', () => removeRequest(board.singing!.id))"
              />
            </template>
          </div>
        </section>

        <section class="sb-queue" aria-labelledby="song-queue">
          <ShownList more
            :items="reviewsOnly ? [] : board.queued"
            :label="t('songs.searchQueue')"
            :text="requestText"
            :keep="(r) => !reviewsOnly && r.id === moved"
          >
          <template #head>
          <div class="sq-head">
            <h2 id="song-queue">{{ t('songs.upNext') }}</h2>
            <span class="muted">{{ total ? t('songs.countAbout', { n: board.queued.length, minutes: total }) : t('songs.count', { n: board.queued.length }) }}</span>
            <!-- Reviews come first; this shows only them while there are some. -->
            <div v-if="board.reviews.length" class="filters" role="group" :aria-label="t('songs.show')">
              <Button
                :label="t('songs.showAll')"
                size="small"
                :severity="reviewsOnly ? 'secondary' : undefined"
                :outlined="reviewsOnly"
                :aria-pressed="!reviewsOnly"
                @click="reviewsOnly = false"
              />
              <Button
                :label="t('songs.showReviews', { n: board.reviews.length })"
                size="small"
                :severity="reviewsOnly ? undefined : 'secondary'"
                :outlined="!reviewsOnly"
                :aria-pressed="reviewsOnly"
                @click="reviewsOnly = true"
              />
            </div>
          </div>
          </template>
          <template #default="{ items: queueRows }">
          <!-- One element around both, so going from a review down to the queue lets nothing in on the way. -->
          <div v-on="on">
          <!-- 待審核: requests from chat no song matched for sure. -->
          <ShownList v-slot="{ items: reviewRows }" :items="reviews" :label="t('songs.searchReviews')" :text="(r) => `${r.viewer ?? ''} ${r.words}`">
          <ul v-if="reviews.length" class="timeline reviews" :aria-label="t('songs.review')">
            <li v-for="r in reviewRows" :key="r.id" :data-review="r.id" data-fields>
              <i class="pi pi-inbox q-mark" aria-hidden="true"></i>
              <div class="q-rv">
                <p class="review-top">
                  <span class="muted">
                    {{ r.viewer ? t('songs.typed', { viewer: r.viewer, words: r.words }) : t('songs.typedNoViewer', { words: r.words }) }}
                    <template v-if="r.points"> · {{ t('songs.points') }}</template>
                  </span>
                  <span class="score" :class="{ unmatched: !r.song }">{{ r.song ? t('songs.score', { n: r.score }) : t('songs.noMatch') }}</span>
                </p>
                <div class="review-edit">
                  <InputText v-model="edit(r).title" v-filled :maxlength="limits.songs.titleMax" :placeholder="t('songList.title')" :aria-label="t('songList.title')" />
                  <InputText v-model="edit(r).artist" :maxlength="limits.songs.artistMax" :placeholder="t('songList.artist')" :aria-label="t('songList.artist')" />
                </div>
                <div class="review-acts">
                  <Button
                    :label="t('songs.accept')"
                    icon="pi pi-check"
                    data-act="accept"
                    :disabled="busy"
                    @click="filled($event) && keepRow($event, '[data-act=accept]', () => accept(r))"
                  />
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
                    @click="keepRow($event, '.reviews .skip', () => skip(r))"
                  />
                </div>
              </div>
            </li>
          </ul>
          </ShownList>

          <template v-if="!reviewsOnly">
            <p v-if="boardLoaded && !board.queued.length" class="none muted">{{ t('songs.emptyQueue') }}</p>
            <ol v-else-if="board.queued.length" class="timeline queue" :aria-label="t('songs.queue')">
              <li
                v-for="{ r, i } in numbered(queueRows)"
                :key="r.id"
                :data-request="r.id"
                :class="{ [`drop-${dropSide}`]: over === r.id, next: i === 0 }"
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
                  <Button icon="pi pi-arrow-up" text data-act="up" :disabled="i === 0" :aria-label="t('app.labelled', { label: t('arrange.earlier'), value: r.title })" @click="move(i, -1)" />
                  <Button
                    icon="pi pi-arrow-down"
                    text
                    data-act="down"
                    :disabled="i === board.queued.length - 1"
                    :aria-label="t('app.labelled', { label: t('arrange.later'), value: r.title })"
                    @click="move(i, 1)"
                  />
                  <Button
                    v-if="!board.singing"
                    icon="pi pi-play"
                    text
                    data-act="start"
                    :aria-label="t('songs.startLabel', { title: r.title })"
                    @click="keepRow($event, '[data-act=start]', () => run(() => api(client.POST('/api/admin/song-requests/{id}/start', { params: { path: { id: r.id } } }))))"
                  />
                  <Button
                    v-if="boothConnected && (!r.random || states.get(r.id) === 'ready')"
                    icon="pi pi-microphone"
                    text
                    :aria-label="t('songs.practiceLabel', { title: r.title })"
                    :disabled="states.get(r.id) !== 'ready'"
                    @click="practice(r)"
                  />
                  <Button v-if="r.random" icon="pi pi-sync" text :aria-label="t('songs.redrawLabel', { title: r.title })" @click="redraw(r.id)" />
                  <Button
                    class="remove"
                    icon="pi pi-times"
                    text
                    data-act="remove"
                    :aria-label="t('songs.removeLabel', { title: r.title })"
                    @click="keepRow($event, '[data-act=remove]', () => removeRequest(r.id))"
                  />
                </span>
              </li>
            </ol>
          </template>
          </div>
          </template>
          </ShownList>
        </section>

        <details class="sb-played" data-sung>
          <summary>
            <i class="pi pi-history" aria-hidden="true"></i>{{ t('songs.sungSummary', { n: board.sung.length }) }}
            <span v-if="board.sung.length" class="muted">{{ formatList(board.sung.slice(0, 3).map((r) => r.title)) }}</span>
          </summary>
          <p v-if="boardLoaded && !board.sung.length" class="none muted">{{ t('songs.nothingSung') }}</p>
          <ol v-else-if="board.sung.length" class="queue sung">
            <li v-for="r in board.sung" :key="r.id">
              <span class="n">{{ r.finished_at ? formatClock(r.finished_at) : '' }}</span>
              <span class="t">
                <b>{{ r.title }}</b>
                <small class="muted">{{ detail(r) }}</small>
              </span>
            </li>
          </ol>
        </details>
      </div>

      <aside class="sb-side">
        <!-- 加歌: the matches show as you type, each added with its own button. -->
        <section class="tbl-wrap add" aria-labelledby="song-add">
          <h2 id="song-add" class="tbl-head">{{ t('songs.add') }}</h2>
          <div class="add-body">
            <InputText ref="searchBox" v-model="query" type="search" :placeholder="t('songs.search')" :aria-label="t('songs.search')" autocomplete="off" />
            <ul v-if="query.trim()" class="results" :aria-label="t('songs.results')">
              <li v-for="s in matches" :key="s.id">
                <span class="t">
                  <b>{{ s.title }}</b>
                  <small class="muted">{{ [s.artist, sungText(s)].filter(Boolean).join(' · ') }}</small>
                </span>
                <span v-if="justSung(s)" class="tag">{{ t('songs.justSung') }}</span>
                <span v-else-if="s.booth" class="tag note" :class="{ ok: s.booth === 'ready' }">{{
                  s.booth === 'missing' ? t('songs.notPrepared') : t(`singingBooth.state.${s.booth}`)
                }}</span>
                <Button icon="pi pi-plus" text :aria-label="t('songs.addLabel', { title: s.title })" :disabled="busy || justSung(s)" @click="add(s)" />
              </li>
              <li v-if="!matches.length" class="muted">{{ t('songs.noResults') }}</li>
            </ul>
            <InputText v-model="viewer" :maxlength="limits.twitch.loginMax" :placeholder="t('songs.for')" :aria-label="t('songs.requester')" />
          </div>
        </section>
        <!-- 練唱台: whether it is connected and how the next songs' accompaniments stand, while it is on. -->
        <section v-if="boothOn" class="tbl-wrap" aria-labelledby="song-booth" data-booth-card>
          <div class="tbl-top">
            <h2 id="song-booth" class="tbl-head">{{ t('pages.singingBooth.name') }}</h2>
            <span class="muted booth-state"><span class="dot" :class="{ on: boothConnected }" aria-hidden="true"></span>{{ boothConnected ? t('songs.connected') : t('singingBooth.off') }}</span>
          </div>
          <div class="booth-body">
            <p class="muted">{{ boothConnected ? boothSummary : t('singingBooth.offBody') }}</p>
            <Button
              :label="t('singingBooth.prepareNext', { n: PREPARE_NEXT })"
              icon="pi pi-play"
              severity="secondary"
              :disabled="!boothConnected || !nextToPrepare.length || busy"
              @click="prepareNext"
            />
          </div>
        </section>
        <section class="tbl-wrap" :aria-label="t('songs.today')" data-today>
          <dl class="sb-today">
            <div>
              <dt>{{ t('songs.sungToday') }}</dt>
              <dd>{{ today.sung }}</dd>
            </div>
            <div>
              <dt>{{ t('songs.byViewers') }}</dt>
              <dd>{{ today.byViewers }}</dd>
            </div>
            <div>
              <dt>{{ t('songs.randomCooldown') }}</dt>
              <dd>{{ randomDays === undefined ? EMPTY : randomDays ? t('songs.days', { n: randomDays }) : t('songs.noCooldown') }}</dd>
            </div>
          </dl>
        </section>
      </aside>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, reactive, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import BoothChip from '../../../src/admin/BoothChip.vue'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import type { Board, Library, Request, Song } from './extra'
import FullPage from '../../../src/admin/FullPage.vue'
import { keepFocusWhile } from '../../../src/admin/page'
import ShownList from '../shell/ShownList.vue'
import { preparable, useSingingBooth } from '../../../src/admin/singingBooth'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { lastSungText } from '../../../src/admin/lastSung'
import { useLiveEvents } from '../../../src/admin/liveState'
import { useSteadyRows } from '../../../src/admin/steadyRows'
import { filled, vFilled } from '../../../src/admin/validity'
import { formatClock, formatList } from '../../../src/format'
import { EMPTY } from '../../../src/admin/units'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import limits from '../../../src/api/limits.json'

type Review = Schemas['ReviewView']
/** 「先準備接下來 3 首」: the queued requests it looks at, and how many the summary counts. */
const PREPARE_NEXT = 3
const SUMMARY_NEXT = 5
/** 加歌: how many matches show. */
const MATCHES_SHOWN = 5

const { t } = useI18n()
const toast = useToast()

async function copyTitle(title: string) {
  try {
    await navigator.clipboard.writeText(title)
    toast.add(successToast(t('songs.copiedTitle', { title })))
  } catch {
    toast.add(errorToast(t('songs.copyFailed')))
  }
}
const board = shallowRef<Board>({ singing: null, queued: [], sung: [], reviews: [], unsettled: [] })
const boardLoaded = ref(false)
// A new review pushes the queue under it down, so it waits while either is in use. With the
// reviews alone there is nothing under them.
const { rows: reviews, drop, on } = useSteadyRows(() => board.value.reviews, (r) => r.id, { more: () => reviewsOnly.value })
// What each review would queue: the suggested song until the streamer types or picks another.
const edits = reactive(new Map<string, { title: string; artist: string }>())
const songs = shallowRef<Song[]>([])
const loadFailed = ref('')
// The old prototype's page opens with a search typed.
// shortcut: demo text in the page, not fake data; when the page moves back to the app start with ref('').
const query = ref('晴')
const viewer = ref('')
const busy = ref(false)
keepFocusWhile(() => busy.value)
const dragged = ref<string | null>(null)
const over = ref<string | null>(null)
// Which side of that row the dragged one would go.
const dropSide = ref<'before' | 'after'>('before')
// 待審核 only; back to all once the last review is handled, so the list never looks empty for no reason.
const reviewsOnly = ref(false)
watch(
  () => board.value.reviews.length,
  (n) => {
    if (!n) reviewsOnly.value = false
  },
)
// 今天: songs finished on today's local date. shortcut: counted from the latest 50 sung only, shown with + when all
// 50 are from today; add a count to RequestBoard if a whole day's total is ever needed.
const now = ref(Date.now())
// Midnight starts a new day with no event to tell the page.
const minuteTimer = window.setInterval(() => (now.value = Date.now()), 60_000)
onBeforeUnmount(() => window.clearInterval(minuteTimer))
const today = computed(() => {
  if (board.value.today) return board.value.today
  const day = new Date(now.value).toDateString()
  const sung = board.value.sung.filter((r) => r.finished_at && new Date(r.finished_at).toDateString() === day)
  const more = board.value.sung.length >= limits.songs.sungShown && sung.length === board.value.sung.length ? '+' : ''
  return { sung: sung.length + more, byViewers: sung.filter((r) => !r.by_hand).length + more }
})
// 隨機冷卻 from the request rules; undefined while unread or when reading failed (the rest of the page goes on).
const randomDays = ref<number>()

// Who asked and how, each shown on its own: a channel point request can also be a random one.
const singingMeta = computed(() => {
  const r = board.value.singing
  if (!r) return []
  return [
    r.viewer && t('songs.by', { viewer: r.viewer }),
    r.points && (r.cost ? t('songs.pointsCost', { n: r.cost }) : t('songs.points')),
    r.random && t('songs.random'),
    r.last_sung_at && t('songs.lastWas', { when: lastSungText(r.last_sung_at) }),
  ].filter((m): m is string => !!m)
})
// 唱了 m:ss, ticking.
const second = ref(Date.now())
const secondTimer = window.setInterval(() => (second.value = Date.now()), 1000)
onBeforeUnmount(() => window.clearInterval(secondTimer))
const elapsed = computed(() => {
  const at = board.value.singing?.started_at
  if (!at) return ''
  const s = Math.max(0, Math.floor((second.value - Date.parse(at)) / 1000))
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`
})
const total = computed(() => board.value.queued.at(-1)?.eta_min ?? 0)

const justSung = (s: Song) => !!s.last_sung_at && Date.now() - Date.parse(s.last_sung_at) < 86_400_000
const sungText = (s: Song) => (justSung(s) ? t('songs.sungTodayText') : lastSungText(s.last_sung_at))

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

async function prepareNext() {
  toast.add(infoToast(t('songs.preparing', { n: PREPARE_NEXT })))
  await prepare(nextToPrepare.value)
}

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

// Sends the request and the song shown now: the Host refuses one that was sung, removed or drawn again meanwhile.
async function practice(r: Request) {
  // Not at the KEY being saved: the click waits for nothing and opens nothing.
  if (savingKey.value === r.id) return
  try {
    await api(client.POST('/api/admin/singing-booth/open', { body: { request_id: r.id, song_id: r.song_id } }))
    toast.add(infoToast(t('songs.opening', { title: r.title, key: keyText(r.key_shift) })))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

// The request whose KEY is being saved; its KEY buttons and 練唱 wait for the answer. The KEY shown is always the
// Host's, read again after a change, so an answer that comes after the next song started changes nothing on it.
const savingKey = ref<string | null>(null)
// 練唱 turns off only for a save that takes a while: off and on again for every quick one, it flickers (prototype).
const slowKey = ref<string | null>(null)
const keyButtons = { down: useTemplateRef<{ $el: HTMLButtonElement }>('keyDown'), up: useTemplateRef<{ $el: HTMLButtonElement }>('keyUp') }
const keyText = (n: number) => t('songs.key', { n: n > 0 ? `+${n}` : n < 0 ? `−${-n}` : '0' })
async function setKey(r: Request, step: number) {
  const id = r.id
  savingKey.value = id
  const slow = setTimeout(() => (slowKey.value = savingKey.value === id ? id : slowKey.value), 300)
  try {
    await api(client.PUT('/api/admin/song-requests/{id}/key', { params: { path: { id } }, body: { key_shift: r.key_shift + step } }))
    await load().catch(() => {})
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    // A save for the next song may have started meanwhile; it keeps its own.
    if (savingKey.value === id) savingKey.value = null
    clearTimeout(slow)
    if (slowKey.value === id) slowKey.value = null
  }
  // The button pressed was disabled while saving, which drops keyboard focus (to the page, or left on the disabled
  // button): back on it, or on the other one at a limit. Focus the user moved elsewhere stays there.
  await nextTick()
  const active = document.activeElement as HTMLButtonElement | null
  if (active && active !== document.body && !active.disabled) return
  const [same, other] = step > 0 ? [keyButtons.up, keyButtons.down] : [keyButtons.down, keyButtons.up]
  ;(same.value && !same.value.$el.disabled ? same.value.$el : other.value?.$el)?.focus()
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const songLabel = (s: { title: string; artist: string }) => (s.artist ? `${s.title} - ${s.artist}` : s.title)
const matches = computed(() => {
  const q = query.value.trim().toLowerCase()
  return q ? songs.value.filter((s) => `${s.title} ${s.artist}`.toLowerCase().includes(q)).slice(0, MATCHES_SHOWN) : []
})
const detail = (r: Request) =>
  [r.artist, r.viewer && `@${r.viewer}`, r.points && t('songs.points'), r.random && t('songs.random'), r.eta_min && t('songs.eta', { n: r.eta_min })]
    .filter(Boolean)
    .join(' · ')

// Only the latest read is shown (a change pushed over the socket and a button can read at the same time).
let reads = 0
async function load() {
  const read = ++reads
  const next: Board = await api(client.GET('/api/admin/song-requests'))
  if (read !== reads) return
  for (const id of edits.keys()) if (![...next.reviews, ...reviews.value].some((r) => r.id === id)) edits.delete(id)
  for (const r of next.reviews) if (!edits.has(r.id)) edits.set(r.id, { title: r.song?.title ?? '', artist: r.song?.artist ?? '' })
  board.value = next
  boardLoaded.value = true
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
  drop(r.id)
  // Still busy until the queue is read again, so the same review is not sent twice.
  await load().catch(() => {})
  busy.value = false
}

async function skip(r: Review) {
  busy.value = true
  drop(r.id)
  await run(() => api(client.DELETE('/api/admin/song-requests/reviews/{id}', { params: { path: { id: r.id } } })))
  busy.value = false
}

// Only the latest read is kept, as with the queue: an older slow reply must not bring back an old 上次唱.
let songReads = 0
async function loadSongs() {
  const read = ++songReads
  const library: Library = await api(client.GET('/api/admin/song-list'))
  const next = [...library.songs, ...(library.more ?? [])]
  if (read === songReads) songs.value = next
}

async function run(action: () => Promise<unknown>) {
  try {
    await action()
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await load().catch(() => {})
}

const removeRequest = (id: string) => run(() => api(client.DELETE('/api/admin/song-requests/{id}', { params: { path: { id } } })))

/** Moves focus to `target` when the control that had it is gone or disabled (a keyboard user would land on the page). */
async function refocus(target: () => HTMLElement | null | undefined) {
  await nextTick()
  const a = document.activeElement as HTMLButtonElement | null
  if (!a || a === document.body || a.disabled || !a.isConnected) target()?.focus()
}

/**
 * Runs `action` for the button pressed (`sel` matches that button in every row). Its row goes away with the answer: focus
 * moves to the same button of the row that took its place (the last one at the end of the list), else to the button
 * that goes on from here (唱完了 or 開始唱), else the search box.
 */
async function keepRow(e: Event, sel: string, action: () => Promise<unknown>) {
  const at = [...document.querySelectorAll<HTMLButtonElement>(sel)].filter((b) => !b.disabled).indexOf(e.currentTarget as HTMLButtonElement)
  await action()
  await refocus(() => {
    const left = [...document.querySelectorAll<HTMLButtonElement>(sel)].filter((b) => !b.disabled)
    return left[Math.min(at, left.length - 1)] ?? document.querySelector<HTMLElement>('.st-done:not(:disabled), [data-act=start]:not(:disabled)') ?? searchBox.value?.$el
  })
}

// Names the song on screen, so a second press or another window cannot finish the next one unsung.
async function finish() {
  const { id, title: done } = board.value.singing!
  const upNext = board.value.queued[0]?.title
  busy.value = true
  await run(async () => {
    await api(client.POST('/api/admin/song-requests/finish', { body: { id } }))
    toast.add(successToast(upNext ? t('songs.finishedNext', { title: done, next: upNext }) : t('songs.finished', { title: done })))
  })
  busy.value = false
  await loadSongs().catch(() => {})
}

// Only those on screen: one refused since has not been seen.
async function dismissUnsettled() {
  await run(() => api(client.POST('/api/admin/song-requests/unsettled/dismiss', { body: { ids: board.value.unsettled.map((u) => u.id) } })))
  // The notice goes with its button.
  await refocus(() => document.querySelector<HTMLElement>('.st-done:not(:disabled)') ?? searchBox.value?.$el)
}

async function redraw(id: string) {
  await run(() => api(client.POST('/api/admin/song-requests/{id}/redraw', { params: { path: { id } } })))
  await refreshBooth()
}

const searchBox = ref<{ $el: HTMLElement }>()

async function add(song: Song) {
  busy.value = true
  try {
    await api(client.POST('/api/admin/song-requests', { body: { song_id: song.id, viewer: viewer.value.trim() || null } }))
    toast.add(successToast(t('songs.added', { title: song.title, n: board.value.queued.length + 1 })))
    query.value = ''
    // The + button pressed goes with the results; keep focus in the search box.
    searchBox.value?.$el.focus()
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
  return run(() => api(client.PUT('/api/admin/song-requests/order', { body: { ids } })))
}

async function move(i: number, by: number) {
  const ids = board.value.queued.map((r) => r.id)
  const id = ids[i]
  moved.value = id
  ;[ids[i], ids[i + by]] = [ids[i + by], ids[i]]
  await reorder(ids)
  // The row moved, so the arrow pressed lost focus (and is disabled at the top or bottom): the same arrow, else the other.
  await refocus(() => {
    const row = document.querySelector(`[data-request="${id}"]`)
    const [same, other] = by < 0 ? ['up', 'down'] : ['down', 'up']
    return row?.querySelector<HTMLElement>(`[data-act=${same}]:not(:disabled)`) ?? row?.querySelector<HTMLElement>(`[data-act=${other}]:not(:disabled)`)
  })
}

function onDragstart(e: DragEvent, id: string) {
  dragged.value = id
  e.dataTransfer?.setData('text/plain', id)
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
}

function onDragover(e: DragEvent, id: string) {
  if (!dragged.value || dragged.value === id) return
  e.preventDefault()
  const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
  dropSide.value = e.clientY < box.top + box.height / 2 ? 'before' : 'after'
  over.value = id
}

// The rows drawn may be a part of the queue: its numbers and arrows go by the place in all of it.
const numbered = (rows: Schemas['RequestView'][]) => rows.map((r) => ({ r, i: board.value.queued.indexOf(r) }))
const requestText = (r: Schemas['RequestView']) => [r.title, r.artist, r.viewer].filter(Boolean).join(' ')
// Kept drawn after a move, which can take it past the first rows with the focus on its arrow.
const moved = ref<string>()
function onDrop(e: DragEvent, target: string) {
  const from = dragged.value
  dragged.value = over.value = null
  if (!from || from === target) return
  e.preventDefault()
  const queued = board.value.queued.map((r) => r.id)
  // Finished or removed from chat or another window while it was dragged.
  if (!queued.includes(from) || !queued.includes(target)) return
  const ids = queued.filter((id) => id !== from)
  ids.splice(ids.indexOf(target) + (dropSide.value === 'after' ? 1 : 0), 0, from)
  void reorder(ids)
}

// A request from chat or another window changes the queue; a reconnect may have missed some.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'songs.changed' || msg.type === 'snapshot') {
    void load().catch(() => {})
    // 上次唱 changes when a song is finished.
    void loadSongs().catch(() => {})
    void refreshBooth()
  }
})
function retry() {
  loadFailed.value = ''
  load().catch((e: unknown) => (loadFailed.value = message(e)))
  loadSongs().catch((e: unknown) => (loadFailed.value = message(e)))
}
retry()
api(client.GET('/api/admin/song-rules'))
  .then((r) => (randomDays.value = r.rules.random_days))
  .catch(() => {})
</script>

<style scoped>
.st-top {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.st-avatar {
  --avatar-size: 1.5rem;
}

.meta + .meta::before {
  content: '· ';
}

.ready,
.tag {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.75rem;
  white-space: nowrap;
}

/* Booth chips carry the note sign, as in BoothChip. */
.note::before {
  content: '\266B';
}

.ready,
.tag.ok {
  background: color-mix(in srgb, var(--p-green-500) 18%, transparent);
  color: var(--p-green-400);
}

.booth-state {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
}

.booth-state .dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-surface-500);
}

.booth-state .dot.on {
  background: var(--p-green-400);
}

.unsettled ul {
  flex: 1 1 14rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.song-board {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(18rem, 22rem);
  gap: 1.25rem;
  align-items: start;
}

@media (max-width: 1100px) {
  .song-board {
    grid-template-columns: minmax(0, 1fr);
  }
}

@container view (max-width: 56rem) {
  .song-board {
    grid-template-columns: minmax(0, 1fr);
  }
}

.sb-main,
.sb-side {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

.sb-main {
  gap: 1.25rem;
}

/* A grid item is as wide as its widest line unless told it may shrink. */
.sb-main > * {
  min-width: 0;
}

.sb-side .tbl-wrap {
  margin-top: 0;
}

p {
  margin: 0;
}

.muted {
  color: var(--p-text-muted-color);
}

/* 正在演唱: the prototype's stage, a card with a primary edge. */
.stage {
  display: grid;
  gap: 0.75rem;
  padding: 1.25rem 1.5rem;
  border-radius: 6px;
  background: var(--p-surface-900);
  box-shadow: inset 4px 0 0 var(--p-primary-color);
}

.st-top {
  font-size: 0.8125rem;
}

.st-live {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--p-red-400);
  font-weight: 700;
}

.st-live .dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: currentcolor;
}

.st-song {
  display: grid;
  gap: 0.5rem;
}

/* The title on the left, the KEY at its right; the KEY goes under a title too long to share the line. */
.st-body {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.5rem 1rem;
}

.st-name {
  display: grid;
  flex: 1 1 0;
  min-width: 3.5rem;
}

.key {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.25rem;
  border-radius: 999px;
  background: var(--p-surface-800);
}

/* As narrow as the old file's, so it still sits beside a short title at 320px. */
.key :deep(.p-button) {
  width: 2rem;
  height: 2rem;
  padding: 0;
}

.key b {
  min-width: 4.5rem;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.st-name b {
  font-size: 2.25rem;
  line-height: 1.15;
  overflow-wrap: anywhere;
}

.st-name span {
  color: var(--p-text-muted-color);
  font-size: 1.125rem;
}

.st-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.st-act {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.st-done {
  padding: 0.625rem 1.125rem;
  font-size: 1rem;
}

.st-skip {
  margin-inline-start: auto;
}

@container view (max-width: 37.5rem) {
  .st-name b {
    font-size: 1.75rem;
  }
}

/* 接下來 */
.sq-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.5rem 0.75rem;
  margin-bottom: 0.5rem;
}

.sq-head h2 {
  margin: 0;
  font-size: 1.125rem;
}

.filters {
  display: flex;
  gap: 0.375rem;
  margin-inline-start: auto;
}

.timeline {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.timeline li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.5rem 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.timeline li.next {
  box-shadow: inset 3px 0 0 var(--p-green-400);
}

.timeline li.drop-before {
  box-shadow: inset 0 2px 0 var(--p-primary-color);
}

.timeline li.drop-after {
  box-shadow: inset 0 -2px 0 var(--p-primary-color);
}

/* The old prototype's pills. */
.filters :deep(.p-button) {
  border-radius: 999px;
}

/* Set apart from the queue under it: the songs waiting for review are not in the queue yet. */
.reviews {
  margin-bottom: 1rem;
}

.reviews li {
  align-items: flex-start;
  padding-block: 0.75rem;
  background: color-mix(in srgb, var(--p-yellow-400) 14%, var(--p-surface-900));
}

.q-mark {
  margin-top: 0.125rem;
  color: var(--p-yellow-400);
}

.q-rv {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  flex: 1;
  gap: 0.5rem;
  min-width: 0;
}

.review-top {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 0.25rem 0.75rem;
}

.score {
  color: var(--p-green-400);
  font-variant-numeric: tabular-nums;
}

.score.unmatched {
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

.none {
  padding: 0.75rem 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.grip {
  cursor: grab;
  color: var(--p-text-muted-color);
}

.n {
  min-width: 1.5rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
  text-align: center;
}

.t {
  display: grid;
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.acts {
  display: flex;
}

/* Remove stays clear of the buttons used all the time. */
.acts .remove {
  margin-inline-start: 0.75rem;
}

/* Narrow: the title keeps a readable width; the state and buttons go to a second line. */
@container view (max-width: 37.5rem) {
  .queue li {
    flex-wrap: wrap;
  }

  /* The title keeps one line when it can, and the state chip drops below it instead (grip and number take 4.5rem). */
  .queue .t {
    flex: 1 0 auto;
    max-width: calc(100% - 4.5rem);
  }

  .queue .acts {
    margin-inline-start: auto;
  }
}

/* 已唱, folded. */
.sb-played {
  border-radius: 6px;
  background: var(--p-surface-900);
}

.sb-played > summary {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.75rem 1rem;
  cursor: pointer;
}

.sb-played > summary .muted {
  overflow: hidden;
  font-size: 0.8125rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sung {
  margin: 0;
  padding: 0 0 0.5rem;
  list-style: none;
}

.sung li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.375rem 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

.sung .n {
  min-width: 2.5rem;
  text-align: start;
}

/* Side column */
.add-body {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.5rem;
  padding: 0.75rem 1rem 1rem;
}

.results {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.125rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.results li {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 0.5rem;
  padding: 0.25rem 0.25rem 0.25rem 0.5rem;
  border-radius: 6px;
}

/* A long title wraps, and with no room left the add button goes under it; it stays inside the card. */
.results .t {
  flex: 1 1 6rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.results li:hover {
  background: var(--p-surface-800);
}

.results li.muted {
  padding-block: 0.5rem;
}

.sb-today {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  margin: 0;
  padding: 1rem;
  text-align: center;
}

.sb-today div {
  display: flex;
  flex-direction: column-reverse;
}

.sb-today dd {
  margin: 0;
  font-size: 1.375rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.sb-today dt {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.booth-body {
  display: grid;
  justify-items: start;
  gap: 0.5rem;
  padding: 0.75rem 1rem 1rem;
}
</style>
