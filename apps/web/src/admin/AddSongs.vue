<template>
  <!-- Picks songs of the library for one playlist: those not in it yet, several at a time, added in the order ticked. -->
  <AppDialog ref="dialog" class="sheet add-songs" :aria-labelledby="titleId" @close="opened = false">
    <!-- Drawn only while open: a line for every song in the library, again after every change of the playlist. -->
    <template v-if="opened">
    <h2 :id="titleId">{{ t('music.addSongsTo', { name: playlist.name }) }}</h2>
    <div v-if="options.length" ref="root" class="pick-box">
    <Listbox
      v-model="picked"
      :options="options"
      option-label="title"
      option-value="id"
      multiple
      checkmark
      filter
      :filter-placeholder="t('music.searchTracks')"
      :aria-labelledby="titleId"
      scroll-height="none"
      class="pick-list"
    >
      <template #option="{ option }: { option: Track }">
        <span class="name">{{ option.title }}</span>
        <span class="length">{{ option.duration_ms === null ? '' : formatLength(option.duration_ms ?? 0) }}</span>
      </template>
    </Listbox>
    </div>
    <p v-else>{{ t(tracks.length ? 'music.allSongsIn' : 'music.empty') }}</p>
    <div class="sheet-actions">
      <Button :label="t('music.cancel')" text @click="dialog?.close()" />
      <Button v-if="options.length" :label="t('music.addCount', { n: picked.length })" icon="pi pi-plus" :disabled="!picked.length" @click="add" />
      <Button v-else :label="t('music.toLibrary')" autofocus @click="router.push('/music-library')" />
    </div>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Listbox from 'openvue/listbox'
import { computed, nextTick, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import type { Schemas } from './api'
import AppDialog from './AppDialog.vue'
import { formatLength } from '../clock'

type Track = Schemas['Track']
const props = defineProps<{ playlist: Schemas['MusicPlaylist']; tracks: Track[] }>()
const emit = defineEmits<{ add: [string[]] }>()
const { t } = useI18n()
const router = useRouter()
const titleId = useId()
const root = ref<HTMLElement>()
const dialog = ref<InstanceType<typeof AppDialog>>()
const opened = ref(false)
const picked = ref<string[]>([])
const options = computed(() => {
  const has = new Set(props.playlist.tracks)
  return props.tracks.filter((track) => !has.has(track.id))
})

function add() {
  const ids = picked.value
  dialog.value?.close()
  emit('add', ids)
}

defineExpose({
  async open() {
    picked.value = []
    opened.value = true
    await nextTick()
    dialog.value?.open()
    // The list's own hidden helper is the dialog's first control; typing starts in the search box.
    root.value?.querySelector<HTMLElement>('input[type=text], input[role=searchbox]')?.focus()
  },
})
</script>

<style scoped>
/* The song list takes the height that is left and scrolls inside, so the search box and the buttons stay. */
.add-songs[open] {
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  width: min(34rem, calc(100vw - 2rem));
  max-height: min(44rem, 88dvh);
  padding: 1.25rem;
}

h2 {
  margin: 0 0 0.75rem;
  overflow-wrap: anywhere;
}

.pick-box,
.pick-list {
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.pick-list :deep(.p-listbox-list-container) {
  /* One height while the search narrows the list. */
  height: 26rem;
  overflow-y: auto;
}

.name {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.length {
  margin-inline-start: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}
</style>
