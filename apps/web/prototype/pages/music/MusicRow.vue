<template>
  <li class="track sound-card">
    <div class="sound-row">
      <!-- A YouTube video has no preview: the admin window frames no YouTube player and opens no outside link. -->
      <span v-if="yt" class="yt-mark" role="img" :aria-label="t('music.youtube.mark')"><i class="pi pi-youtube" aria-hidden="true"></i></span>
      <Button
        v-else
        :icon="playing ? 'pi pi-stop' : 'pi pi-play'"
        :aria-label="t(playing ? 'music.stop' : 'music.play', { title: title.value.value })"
        :aria-pressed="playing"
        :disabled="track.missing"
        severity="secondary"
        rounded
        @click="togglePreview(url)"
      />
      <InputText
        :id="`music-title-${track.id}`"
        v-model="title.value.value"
        class="title-input"
        autocomplete="off"
        :maxlength="limits.names.labelMax"
        :aria-label="t('music.title')"
        @keydown.enter="title.commit()"
        @blur="title.commit()"
      />
      <span class="length">
        <span v-if="track.missing" class="missing">{{ t('music.missing') }}</span>
        <span v-else-if="yt?.blocked" class="missing">{{ t('music.youtube.blocked') }}</span>
        <template v-else>{{ track.duration_ms === null ? '' : formatLength(track.duration_ms) }}</template>
      </span>
      <Button
        ref="deleteButton"
        :aria-label="t('music.deleteFor', { name: title.value.value })"
        icon="pi pi-trash"
        severity="secondary"
        text
        size="small"
        @click="ask"
      />
      <MultiSelect
        :model-value="inPlaylists"
        class="playlists"
        :options="playlists"
        option-label="name"
        option-value="id"
        display="chip"
        :max-selected-labels="3"
        :selected-items-label="t('music.playlistCount', { n: inPlaylists.length })"
        :filter="playlists.length > 15"
        :placeholder="t('music.noPlaylist')"
        :aria-label="t('music.playlists')"
        :disabled="playlists.length === 0"
        @update:model-value="choose"
      />
    </div>
    <div v-if="confirming" class="confirm" role="group" :aria-label="t('music.delete')" @keydown.esc.prevent.stop="cancel">
      <p>{{ t(yt ? 'music.youtube.deleteNote' : 'music.deleteNote') }}</p>
      <template v-if="track.used_by.length">
        <p>{{ t('music.trackUsedBy') }}</p>
        <ul>
          <li v-for="(u, i) in track.used_by" :key="i">{{ u }}</li>
        </ul>
      </template>
      <div class="buttons">
        <Button :label="t('music.confirmDelete')" severity="danger" :disabled="busy" @click="remove" />
        <Button ref="cancelButton" :label="t('music.cancel')" text @click="cancel" />
      </div>
    </div>
  </li>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import MultiSelect from 'openvue/multiselect'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import { previewUrl, stopPreview, togglePreview } from '../../../src/admin/preview'
import { formatLength } from '../../../src/clock'
import limits from '../../../src/api/limits.json'
import { youtubeOf } from './youtube'

// Callbacks as props, not emits: Vue drops an unmounted component's emits, and a search can take the row away
// while its save is on the way.
const props = defineProps<{
  track: Schemas['Track']
  playlists: Schemas['MusicPlaylist'][]
  onChanged: () => unknown
  onDeleted: (track: Schemas['Track']) => unknown
  onError: (e: unknown) => unknown
}>()
const { t } = useI18n()

const titleSaved = ref(props.track.title)
// A row drawn again before the reload after its save arrived.
watch(() => props.track.title, (v) => (titleSaved.value = v))
const title = useDrawerSetting(titleSaved, async (v) => {
  await api(client.PUT('/api/admin/music/{id}', { params: { path: { id: props.track.id } }, body: { title: v } }))
  // The page's list (and its search) holds the track's title.
  void props.onChanged()
})

const yt = computed(() => youtubeOf(props.track.id))

const inPlaylists = computed(() => props.playlists.filter((p) => p.tracks.includes(props.track.id)).map((p) => p.id))
async function choose(ids: string[]) {
  try {
    await api(client.PUT('/api/admin/music/{id}/playlists', { params: { path: { id: props.track.id } }, body: { playlists: ids } }))
  } catch (e) {
    props.onError(e)
  }
  // Either way the list shows what the Host has.
  void props.onChanged()
}

// The read-only music route; the admin window is on the Host's origin. One preview plays at a time.
const url = `/music/${props.track.id}`
const playing = computed(() => previewUrl.value === url)
onBeforeUnmount(() => stopPreview(url))

const confirming = ref(false)
const busy = ref(false)
const deleteButton = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()
async function ask() {
  confirming.value = true
  await nextTick()
  cancelButton.value?.$el.focus()
}
async function cancel() {
  confirming.value = false
  await nextTick()
  deleteButton.value?.$el.focus()
}
async function remove() {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/music/{id}', { params: { path: { id: props.track.id } } }))
    void props.onDeleted(props.track)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.sound-card {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.625rem 0.875rem;
}

.sound-card + .sound-card {
  border-top: 1px solid var(--p-surface-800);
}

/* Play, name, length, delete; the playlists on a second line under the name. */
.sound-row {
  display: grid;
  /* The length takes the slack, so play and name stay together and delete ends the row. */
  grid-template-columns: auto minmax(0, 20rem) minmax(3.5rem, 1fr) auto;
  align-items: center;
  gap: 0.25rem 0.875rem;
}

.title-input {
  min-width: 0;
  width: 100%;
}

.playlists {
  grid-column: 2 / -1;
  justify-self: start;
  max-width: 100%;
  min-width: 0;
}

.length {
  min-width: 3.5rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}

/* A small phone, or large text: the name has the first line to itself beside the play button, the length and delete the
   second, the playlists the third. */
@container view (max-width: 20rem) {
  .sound-row {
    grid-template-columns: auto minmax(0, 1fr) auto;
  }

  .title-input,
  .playlists {
    grid-column: 2 / -1;
  }

  .length {
    grid-column: 2;
  }
}

/* Where the play button is on an imported file's row, the same size. */
.yt-mark {
  display: inline-grid;
  place-items: center;
  width: 2.5rem;
  height: 2.5rem;
  color: var(--p-red-400);
  font-size: 1.125rem;
}

.missing {
  color: var(--p-red-400);
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.confirm {
  padding-top: 0.5rem;
  border-top: 1px solid var(--p-surface-800);
}

.confirm p,
.confirm ul {
  margin: 0 0 0.5rem;
}
</style>
