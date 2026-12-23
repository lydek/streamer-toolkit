<template>
  <tbody class="playlist">
    <tr>
      <th scope="row" :data-label="t('music.playlists')">
        <b>{{ name.value.value }}</b>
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
            icon="pi pi-pencil"
            text
            size="small"
            :aria-label="t('music.rules.editFor', { name: name.value.value })"
            :aria-expanded="editing"
            :aria-controls="`playlist-detail-${playlist.id}`"
            @click="toggleEdit"
          />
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

    <tr v-show="editing || confirming" :id="`playlist-detail-${playlist.id}`" class="detail-row">
      <td colspan="4">
        <div class="detail">
          <div v-if="editing" class="field">
            <label :for="`playlist-name-${playlist.id}`">{{ t('music.playlistName') }}</label>
            <InputText
              :id="`playlist-name-${playlist.id}`"
              ref="nameInput"
              v-model="name.value.value"
              autocomplete="off"
              :maxlength="limits.names.labelMax"
              @keydown.enter="name.commit()"
              @blur="name.commit()"
            />
          </div>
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
        </div>
      </td>
    </tr>
  </tbody>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Tag from 'openvue/tag'
import { nextTick, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import limits from '../../../src/api/limits.json'

// Callbacks as props, not emits: Vue drops an unmounted component's emits, and a search can take the row away
// while its save is on the way.
const props = defineProps<{
  playlist: Schemas['MusicPlaylist']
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

const editing = ref(false)
const nameInput = useTemplateRef<{ $el: HTMLElement }>('nameInput')
async function toggleEdit() {
  editing.value = !editing.value
  if (editing.value) {
    await nextTick()
    nameInput.value?.$el.focus()
  }
}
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

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  max-width: 20rem;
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

/* Narrow: the name is a labelled cell beside the count, as the single-file prototype. */
@container view (max-width: 45rem) {
  .table.table.table tbody tr > th {
    grid-column: auto;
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
