<template>
  <tbody class="playlist">
    <tr>
      <th scope="row" :class="{ open }" :data-label="t('music.playlists')">
        <!-- Opened, the name turns into its box: the arrow stays the same button, so it keeps the focus. -->
        <span class="name-cell">
          <button type="button" class="opener" :aria-expanded="open" :aria-controls="`playlist-detail-${playlist.id}`" :aria-label="t('music.songsOf', { name: name.value.value })" @click="open = !open">
            <i class="pi" :class="open ? 'pi-chevron-down' : 'pi-chevron-right'" aria-hidden="true"></i>
            <b v-if="!open">{{ name.value.value }}</b>
          </button>
          <InputText
            v-if="open"
            v-model="name.value.value"
            class="name-input"
            autocomplete="off"
            :maxlength="limits.names.labelMax"
            :aria-label="t('music.playlistName')"
            @keydown.enter="name.commit()"
            @blur="name.commit()"
          />
        </span>
      </th>
      <td :data-label="t('music.songsCol')" class="count">{{ t('music.count', { n: playlist.tracks.length }) }}</td>
      <td :data-label="t('music.usedInCol')">
        <span v-if="playlist.used_by.length" class="chips">
          <Tag v-for="(u, i) in playlist.used_by" :key="i" :value="u" severity="secondary" />
        </span>
        <span v-else class="muted">{{ t('music.notUsed') }}</span>
      </td>
      <td class="end">
        <span class="row-actions">
          <Button
            ref="deleteButton"
            :aria-label="t('music.deleteFor', { name: name.value.value })"
            icon="pi pi-trash"
            severity="danger"
            text
            size="small"
            @click="ask"
          />
        </span>
      </td>
    </tr>

    <tr v-show="open || confirming" :id="`playlist-detail-${playlist.id}`" class="detail-row">
      <td colspan="4">
        <div class="detail">
          <div v-if="confirming" class="confirm" role="group" :aria-label="t('music.delete')" @keydown.esc.prevent.stop="cancel">
            <p>{{ t('music.deletePlaylistNote') }}</p>
            <template v-if="playlist.used_by.length">
              <p>{{ t('music.playlistUsedBy') }}</p>
              <ul>
                <li v-for="(u, i) in playlist.used_by" :key="i">{{ u }}</li>
              </ul>
            </template>
            <div class="buttons">
              <Button :label="t('music.confirmDelete')" severity="danger" :disabled="busy" @click="remove" />
              <Button ref="cancelButton" :label="t('music.cancel')" text @click="cancel" />
            </div>
          </div>
          <PlaylistSongs v-if="open" :playlist="playlist" :tracks="tracks" :fresh="fresh" :save="saveSongs" />
        </div>
      </td>
    </tr>
  </tbody>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Tag from 'openvue/tag'
import { nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import limits from '../api/limits.json'
import PlaylistSongs from './PlaylistSongs.vue'

// Callbacks as props, not emits: Vue drops an unmounted component's emits, and a search can take the row away
// while its save is on the way.
const props = defineProps<{
  playlist: Schemas['MusicPlaylist']
  /** The whole library, for the playlist's songs and those to add. */
  tracks: Schemas['Track'][]
  /** Just made: opens at once, ready for its first songs. */
  fresh?: boolean
  saveSongs: (edit: (ids: string[]) => string[]) => Promise<boolean>
  onChanged: () => unknown
  onDeleted: (playlist: Schemas['MusicPlaylist']) => unknown
  onError: (e: unknown) => unknown
}>()
const { t } = useI18n()

const nameSaved = ref(props.playlist.name)
// A row drawn again before the reload after its save arrived.
watch(() => props.playlist.name, (v) => (nameSaved.value = v))
const name = useDrawerSetting(nameSaved, async (v) => {
  await api(client.PUT('/api/admin/music/playlists/{id}', { params: { path: { id: props.playlist.id } }, body: { name: v } }))
  // The tracks' playlist choices show the new name.
  void props.onChanged()
})

const open = ref(props.fresh)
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
    await api(client.DELETE('/api/admin/music/playlists/{id}', { params: { path: { id: props.playlist.id } } }))
    void props.onDeleted(props.playlist)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
/* A set share, so the columns stay put while the name turns into its box. */
th {
  width: 50%;
}

.name-cell {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 0.25rem;
}

/* The arrow and the name are one button, its text where a plain name would be. */
.opener {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-width: 0;
  min-height: 2.25rem;
  padding: 0.25rem;
  border: 0;
  border-radius: 6px;
  background: none;
  color: inherit;
  font: inherit;
  text-align: start;
  overflow-wrap: anywhere;
  cursor: pointer;
}

.opener:hover b {
  text-decoration: underline;
}

.opener .pi {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.name-input {
  flex: 1;
  width: 100%;
  min-width: 0;
  max-width: 20rem;
}

.count {
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.chips {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.end {
  text-align: right;
  white-space: nowrap;
}

.row-actions {
  display: inline-flex;
  align-items: center;
  /* Delete stays clear of the button used all the time. */
  gap: 0.75rem;
}

.detail {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 0.5rem 0;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.confirm p,
.confirm ul {
  margin: 0 0 0.5rem;
}

/* Narrow: the name is a labelled cell beside the count; opened, its box takes the line. */
@container view (max-width: 45rem) {
  .table.table.table tbody tr > th:not(.open) {
    grid-column: auto;
  }

  th {
    width: auto;
  }

  th::before {
    content: attr(data-label);
    display: block;
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }
}
</style>
