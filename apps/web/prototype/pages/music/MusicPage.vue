<template>
  <!-- The background music pages, one part each: 播放 (player and scene rules), 音樂歌單, 音樂庫. -->
  <FullPage tile="bgm" :overlay="part === 'player' ? 'bgm' : undefined" :without-obs="part !== 'player'" :status="part === 'player' ? t('music.summary') : undefined">
    <!-- The scene on air, which the scene rules follow; OBS names are text only. -->
    <template v-if="part === 'player' && live.obsState?.scene" #actions>
      <span class="scene-pill"><span class="dot" aria-hidden="true"></span><span class="scene-name">{{ t('music.currentScene', { scene: live.obsState.scene }) }}</span></span>
    </template>
    <p v-if="part === 'player' && notInScene" role="alert" class="banner warn page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t('music.notInScene', { scene: obsSources?.live_scene }) }}</span>
      <Button
        :label="t('music.addTo', { scene: obsSources?.live_scene })"
        size="small"
        :disabled="!obsSources?.local || adding"
        :title="obsSources?.local ? undefined : t('obsSources.notLocal')"
        @click="addToScene"
      />
    </p>
    <!-- Every part reads the same list, so each says when it could not. -->
    <LoadFailed v-if="failed" :message="failed" @retry="refresh" />
    <section v-if="part === 'player'" class="section" aria-labelledby="music-player">
      <h2 id="music-player" class="sr-only">{{ t('music.player.heading') }}</h2>
      <MusicPlayer :event="live.bgm" :playlists="library?.playlists ?? []" @error="report" />
    </section>

    <section v-if="part === 'player'" class="section rules-section" aria-labelledby="music-rules">
      <h2 id="music-rules" class="sr-only">{{ t('music.rules.heading') }}</h2>
      <!-- Not editable while a switch is on its way, or before the new profile's rules are here. -->
      <SceneRules
        v-if="library"
        :inert="profiles.busy || readAt !== profiles.switches || undefined"
        :rules="library.scene_rules"
        :playlists="library.playlists"
        :obs-scenes="live.obsState?.scenes.map((s) => s.name) ?? []"
        :playing-rule="ruleHeard"
        @saved="load"
        @error="report"
      >
        <span class="muted">{{ t('music.rules.hint') }}</span>
      </SceneRules>
    </section>

    <section v-if="part === 'library'" class="section" aria-labelledby="music-library">
      <!-- One box, so the section's gap does not space the list's own heading row a second time. -->
      <div>
      <ShownList ref="trackList" head-class="lib-head" :items="library?.tracks ?? []" :label="t('music.searchTracks')" :text="(track) => track.title">
      <template #head>
        <h2 id="music-library" class="sr-only">{{ t('music.library') }}</h2>
        <span v-if="library" class="muted">{{ t('music.librarySummary', { n: library.tracks.length }) }}</span>
      </template>
      <template #action>
          <FilePick
            ref="pick"
            input-id="music-file"
            :label="t('music.file')"
            icon="pi pi-plus"
            multiple
            accept=".mp3,.wav,.ogg,audio/mpeg,audio/wav,audio/ogg"
            :disabled="busy"
            @pick="choose"
          />
          <Button
            ref="addYoutubeBtn"
            :label="t('music.youtube.add')"
            icon="pi pi-youtube"
            severity="secondary"
            :aria-expanded="addingYoutube"
            @click="toggleAddYoutube"
          />
      </template>
      <template #default="{ items }">
      <form v-show="addingYoutube" class="add-panel" novalidate @submit.prevent="addVideo">
        <div class="field link-field">
          <label for="youtube-link">{{ t('music.youtube.link') }}</label>
          <InputText
            id="youtube-link"
            ref="linkInput"
            v-model="link"
            type="url"
            autocomplete="off"
            :invalid="!!linkError"
            :aria-describedby="linkError ? 'youtube-link-error' : undefined"
            @input="linkError = ''"
          />
          <small v-if="linkError" id="youtube-link-error" class="field-error" role="alert">{{ linkError }}</small>
        </div>
        <div class="form-actions">
          <Button type="submit" :label="t('music.youtube.submit')" icon="pi pi-plus" />
          <Button :label="t('music.cancel')" text @click="closeAddYoutube" />
        </div>
      </form>
      <ul v-if="importErrors.length" role="alert" class="errors">
        <li v-for="e in importErrors" :key="e">{{ e }}</li>
      </ul>

      <p v-if="!library && !failed">{{ t('app.loading') }}</p>
      <div v-else-if="library?.tracks.length === 0" class="tbl-wrap">
        <div class="empty"><i class="pi pi-headphones" aria-hidden="true"></i><b>{{ t('music.empty') }}</b></div>
      </div>
      <ul v-else-if="library" class="sound-list">
        <MusicRow
          v-for="track in items"
          :data-track="track.id"
          :key="track.id"
          :track="track"
          :playlists="library.playlists"
          :save-playlists="(ids) => save.playlists(track.id, ids)"
          @changed="load"
          @deleted="deleted"
          @error="report"
        />
      </ul>
      </template>
      </ShownList>
      </div>
    </section>

    <section v-if="part === 'playlists'" class="section" aria-labelledby="music-playlists">
      <!-- One box, so the section's gap does not space the list's own heading row a second time. -->
      <div class="playlists-box">
      <ShownList ref="playlistList" :items="library?.playlists ?? []" :label="t('music.searchPlaylists')" :text="(p) => p.name">
      <template #head>
        <h2 id="music-playlists" class="sr-only">{{ t('music.playlists') }}</h2>
        <span class="muted">{{ t('music.playlistFootHint') }}</span>
      </template>
      <template #action>
        <Button
          ref="addPlaylistBtn"
          :label="t('music.addPlaylist')"
          icon="pi pi-plus"
          :aria-expanded="addingPlaylist"
          @click="toggleAddPlaylist"
        />
      </template>
      <template #default="{ items }">
      <form v-show="addingPlaylist" class="add-panel" @submit.prevent="create">
        <div class="field">
          <label for="new-playlist">{{ t('music.newPlaylist') }}</label>
          <InputText id="new-playlist" ref="nameInput" v-model="newName" v-filled autocomplete="off" :maxlength="limits.names.labelMax" />
        </div>
        <div class="form-actions">
          <Button type="submit" :label="t('music.addPlaylist')" icon="pi pi-plus" :disabled="creating" />
          <Button :label="t('music.cancel')" text @click="closeAddPlaylist" />
        </div>
      </form>
      <div v-if="library" class="tbl-wrap playlists-wrap">
        <table v-if="library?.playlists.length" class="table">
          <thead>
            <tr>
              <th scope="col">{{ t('music.playlists') }}</th>
              <th scope="col">{{ t('music.songsCol') }}</th>
              <th scope="col">{{ t('music.usedInCol') }}</th>
              <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
            </tr>
          </thead>
          <PlaylistRow
            v-for="p in items"
            :key="p.id"
            :playlist="p"
            :tracks="library.tracks"
            :fresh="p.id === fresh"
            :save-songs="(edit) => save.songs(p.id, edit)"
            @changed="load"
            @deleted="playlistDeleted"
            @error="report"
          />
        </table>
        <div v-else class="empty"><i class="pi pi-list" aria-hidden="true"></i><b>{{ t('music.noPlaylists') }}</b></div>
      </div>
      </template>
      </ShownList>
      </div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import FilePick from '../../../src/admin/FilePick.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import { importMusic, measureUnmeasured, playingRule } from '../../../src/admin/music'
import MusicPlayer from '../../../src/admin/MusicPlayer.vue'
import MusicRow from '../../../src/admin/MusicRow.vue'
import { addOverlay, obsProblems, overlayRows, useObsSources } from '../../../src/admin/obsSources'
import { keepFocus } from '../../../src/admin/page'
import PlaylistRow from '../../../src/admin/PlaylistRow.vue'
import { playlistSaver } from '../../../src/admin/playlistSongs'
import { useProfiles } from '../../../src/admin/profiles'
import { revealFocus } from '../../../src/admin/revealFocus'
import ShownList from '../../../src/admin/ShownList.vue'
import SceneRules from '../../../src/admin/SceneRules.vue'
import { addYoutube, isPlaylistOnly, videoOf, youtube, youtubeOf } from './youtube'
import { vFilled } from '../../../src/admin/validity'
import limits from '../../../src/api/limits.json'

withDefaults(defineProps<{ part?: 'player' | 'playlists' | 'library' }>(), { part: 'player' })
const { t } = useI18n()
const toast = useToast()
const pick = ref<InstanceType<typeof FilePick>>()
const trackList = ref<{ reveal: (match: (track: { id: string }) => boolean) => void }>()
const playlistList = ref<{ reveal: (match: (p: { id: string }) => boolean) => void }>()
const library = shallowRef<Schemas['MusicLibrary']>()
const failed = ref('')
const importErrors = ref<string[]>([])
const busy = ref(false)
const newName = ref('')
const creating = ref(false)
// The playlist just made: its row opens at once, and goes on to picking its songs.
const fresh = ref<string>()
const addingPlaylist = ref(false)
const addPlaylistBtn = ref<{ $el: HTMLElement }>()
const nameInput = useTemplateRef<{ $el: HTMLElement }>('nameInput')

// Adding a YouTube video: one link at a time; the app takes its title from YouTube.
const addingYoutube = ref(false)
const addYoutubeBtn = ref<{ $el: HTMLElement }>()
const linkInput = useTemplateRef<{ $el: HTMLElement }>('linkInput')
const link = ref('')
const linkError = ref('')

async function toggleAddYoutube() {
  // Closing drops what was typed and its error, as 取消 does.
  if (addingYoutube.value) return closeAddYoutube()
  addingYoutube.value = true
  await nextTick()
  linkInput.value?.$el.focus()
}

async function closeAddYoutube() {
  addingYoutube.value = false
  link.value = ''
  linkError.value = ''
  await nextTick()
  addYoutubeBtn.value?.$el.focus()
}

async function addVideo() {
  const video = videoOf(link.value)
  if (!video) {
    linkError.value = t(isPlaylistOnly(link.value) ? 'music.youtube.playlistLink' : 'music.youtube.notVideo')
    linkInput.value?.$el.focus()
    return
  }
  const had = youtube.find((y) => y.video === video)
  if (had) {
    linkError.value = t('music.youtube.already', { title: had.title })
    linkInput.value?.$el.focus()
    return
  }
  const added = addYoutube(video)
  toast.add(successToast(t('music.youtube.added', { title: added.title })))
  await closeAddYoutube()
  await load()
  trackList.value?.reveal((track) => track.id === added.id)
}

async function toggleAddPlaylist() {
  addingPlaylist.value = !addingPlaylist.value
  if (addingPlaylist.value) {
    await nextTick()
    nameInput.value?.$el.focus()
  }
}

async function closeAddPlaylist() {
  addingPlaylist.value = false
  await nextTick()
  addPlaylistBtn.value?.$el.focus()
}

const live = useLiveEvents()
const ruleHeard = computed(() => playingRule(live.value.bgm?.payload))

// The scene on air has a playlist but the music overlay is not in it: say so, and put it there. Read again as
// OBS's scenes and items change, so the warning follows the scene on air.
const obsSources = useObsSources()
watch(
  // Scenes, items and the scene on air: not a fader or mute moving.
  () => JSON.stringify([live.value.obsState?.scene, live.value.obsState?.scenes]),
  () => void useObsSources(true),
)
const notInScene = computed(() =>
  obsProblems(obsSources.value, library.value?.scene_rules ?? [], new Set(), t).some((p) => p.id === 'bgm:scene'),
)
const adding = ref(false)
async function addToScene() {
  const scene = obsSources.value?.live_scene
  const row = overlayRows(obsSources.value?.sources ?? []).find((r) => r.key === 'bgm')
  if (!scene || !row) return
  adding.value = true
  try {
    await addOverlay(scene, row, t)
    toast.add(successToast(t('music.addedTo', { scene })))
  } catch (e) {
    report(e)
  } finally {
    adding.value = false
    useObsSources(true)
  }
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))
const report = (e: unknown) => toast.add(errorToast(message(e)))

// The scene rules belong to the profile: a stale list must not be saved over the one just switched to.
const profiles = useProfiles()
/** The switch count the library on screen was read at. */
const readAt = ref(profiles.switches)
let reads = 0

async function load() {
  const mine = ++reads
  const at = profiles.switches
  try {
    const now = await api(client.GET('/api/admin/music'))
    if (mine !== reads) return
    library.value = now
    readAt.value = at
    failed.value = ''
  } catch (e) {
    if (mine === reads) failed.value = e instanceof ApiError ? errorMessage(e.code) : t('music.loadFailed')
  }
}
watch(() => profiles.switches, load)
const save = playlistSaver(library, load, report)

/** Loads the library, then measures the tracks without a length and shows them once saved. */
async function refresh() {
  await load()
  // A YouTube video has no file to measure; the overlay reports its length once it plays.
  if (library.value && (await measureUnmeasured(library.value.tracks.filter((track) => !youtubeOf(track.id))))) await load()
}

async function choose(files: File[]) {
  importErrors.value = []
  busy.value = true
  let imported = 0
  let added: string | undefined
  // One at a time: each file is up to 50 MB.
  for (const file of files) {
    try {
      added = (await importMusic(file))?.id
      imported++
    } catch (e) {
      importErrors.value.push(t('music.importFailed', { file: file.name, reason: message(e) }))
    }
  }
  busy.value = false
  if (imported) toast.add(successToast(t('music.imported', { n: imported })))
  await refresh()
  if (added) {
    trackList.value?.reveal((track) => track.id === added)
    void revealFocus(() => [...document.querySelectorAll<HTMLElement>('[data-track]')].find((r) => r.dataset.track === added))
  }
}

async function create() {
  creating.value = true
  try {
    const made = await api(client.POST('/api/admin/music/playlists', { body: { name: newName.value } }))
    newName.value = ''
    await closeAddPlaylist()
    fresh.value = made?.id
    await load()
    playlistList.value?.reveal((p) => p.id === made?.id)
    // Drawn by now; drawn again after a search or a page turn, it is a row like any other.
    await nextTick()
    await nextTick()
    fresh.value = undefined
  } catch (e) {
    report(e)
  } finally {
    creating.value = false
  }
}

async function deleted(track: Schemas['Track']) {
  toast.add(successToast(t('music.deleted', { title: track.title })))
  await load()
  // The deleted row took the focused button with it.
  await keepFocus(() => pick.value?.element())
}

async function playlistDeleted(p: Schemas['MusicPlaylist']) {
  toast.add(successToast(t('music.deleted', { title: p.name })))
  await load()
  await keepFocus(() => addPlaylistBtn.value?.$el)
}

void refresh()
</script>

<style scoped>
.errors {
  list-style: none;
  padding: 0;
  margin: 0;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
}

.section {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.rules-section {
  margin-top: 1.25rem;
}

.sec-head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.5rem 0.75rem;
}

.sec-head h2 {
  margin: 0;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

:deep(.lib-head) {
  align-items: center;
}

.playlists-box {
  max-width: 56rem;
}

.scene-pill {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  max-width: 20rem;
  padding: 0.25rem 0.75rem;
  border-radius: 999px;
  background: var(--p-surface-900);
  font-size: 0.875rem;
}

.scene-pill .dot {
  flex: none;
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-green-400);
}

.scene-name {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

/* One card around all the songs; the rows draw their own separators (MusicRow). */
.sound-list {
  list-style: none;
  padding: 0;
  margin: 0;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.playlists-wrap {
  margin-top: 0;
}

.add-panel {
  flex-direction: row;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.75rem 1rem;
  margin-bottom: 0.75rem;
  padding: 0.875rem 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.link-field {
  flex: 1 1 24rem;
  max-width: 36rem;
}

.field-error {
  color: var(--p-red-400);
}

.form-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}
</style>
