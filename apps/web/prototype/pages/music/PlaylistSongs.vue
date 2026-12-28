<template>
  <!-- An opened playlist's songs in play order: dragged, moved with the arrows or, in a long one, sent to a place by number. -->
  <div class="songs">
    <ShownList ref="list" whole unpin :items="songs" :label="t('music.searchTracks')" :text="(s) => s.title">
      <template #head>
        <Button ref="addButton" :label="t('music.addSongs')" icon="pi pi-plus" severity="secondary" size="small" @click="picker?.open()" />
      </template>
      <template #default="{ items }">
        <!-- Scrolls in itself, so the playlist's name, 加入歌曲 and the search stay in sight however long it is. -->
        <ol v-if="songs.length" @scroll.passive="onScroll" :aria-label="t('music.songsOf', { name: playlist.name })">
          <li
            v-for="{ s, i } in numbered(items.slice(0, limit))"
            :key="s.id"
            :data-song="s.id"
            :class="{ [`drop-${dropSide}`]: over === s.id }"
            tabindex="-1"
            draggable="true"
            @dragstart="onDragstart($event, s.id)"
            @dragover="onDragover($event, s.id)"
            @dragleave="dragLeft($event) && (over = undefined)"
            @drop="onDrop($event, s.id)"
            @dragend="dragged = over = undefined"
          >
            <i class="pi pi-bars grip" aria-hidden="true"></i>
            <span v-if="songs.length > 10" class="place" @focusin="($event.target as HTMLInputElement).select()">
              <NumberBox
                :model-value="i + 1"
                :min="1"
                :max="songs.length"
                :use-grouping="false"
                :aria-label="t('music.placeOf', { title: s.title })"
                :save="(n: number) => place(s.id, () => n - 1)"
              />
            </span>
            <span v-else class="n">{{ i + 1 }}</span>
            <span class="title">{{ s.title }}</span>
            <span v-if="s.missing || youtubeOf(s.id)?.blocked" class="missing">{{ t(s.missing ? 'music.missing' : 'music.youtube.blocked') }}</span>
            <span v-else class="length">{{ s.duration_ms === null ? '' : formatLength(s.duration_ms ?? 0) }}</span>
            <span class="acts">
              <Button icon="pi pi-arrow-up" text size="small" data-act="up" :disabled="i === 0" :aria-label="t('app.labelled', { label: t('arrange.earlier'), value: s.title })" @click="step(s.id, -1)" />
              <Button icon="pi pi-arrow-down" text size="small" data-act="down" :disabled="i === songs.length - 1" :aria-label="t('app.labelled', { label: t('arrange.later'), value: s.title })" @click="step(s.id, 1)" />
              <Button class="remove" icon="pi pi-times" text size="small" severity="secondary" :aria-label="t('music.removeSong', { title: s.title })" @click="secondPress($event) || remove($event, s.id)" />
            </span>
          </li>
        </ol>
      </template>
    </ShownList>
    <AddSongs ref="picker" :playlist="playlist" :tracks="tracks" @add="add" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from '../../../src/admin/api'
import NumberBox from '../../../src/admin/NumberBox.vue'
import { dragLeft, keepFocus, nextRow, secondPress } from '../../../src/admin/page'
import { revealFocus } from '../../../src/admin/revealFocus'
import ShownList from '../../../src/admin/ShownList.vue'
import { successToast } from '../../../src/admin/toasts'
import { formatLength } from '../../../src/clock'
import { youtubeOf } from './youtube'
import AddSongs from '../../../src/admin/AddSongs.vue'

type Track = Schemas['Track']
const props = defineProps<{
  playlist: Schemas['MusicPlaylist']
  /** The whole library. */
  tracks: Track[]
  /** Just made: goes straight on to picking its songs. */
  fresh?: boolean
  /** Saves what `edit` makes of the songs; false when it was refused. A prop, not an emit: Vue drops an unmounted component's emits. */
  save: (edit: (ids: string[]) => string[]) => Promise<boolean>
}>()
const { t } = useI18n()
const toast = useToast()
const list = ref<{ reveal: () => void }>()
const picker = ref<InstanceType<typeof AddSongs>>()
const addButton = ref<{ $el: HTMLElement }>()

const songs = computed(() => {
  const byId = new Map(props.tracks.map((track) => [track.id, track]))
  return props.playlist.tracks.flatMap((id) => byId.get(id) ?? [])
})
// The rows drawn may be a part of the playlist: numbers and arrows go by the place in all of it.
const numbered = (rows: Track[]) => {
  const at = new Map(songs.value.map((s, i) => [s.id, i]))
  return rows.map((s) => ({ s, i: at.get(s.id)! }))
}
const rowOf = (id: string) => addButton.value?.$el.closest('.songs')?.querySelector<HTMLElement>(`[data-song="${CSS.escape(id)}"]`)

// Rows drawn so far; scrolling near the end draws more.
// shortcut: all rows up to there stay drawn (a song sent to place 1340 takes about 6 s); draw a window of them if playlists get that long.
const STEP = 50
const limit = ref(STEP)
function onScroll(e: Event) {
  const box = e.currentTarget as HTMLElement
  if (box.scrollTop + box.clientHeight * 2 > box.scrollHeight && limit.value < songs.value.length) limit.value += STEP
}

async function add(ids: string[]) {
  if (!(await props.save((now) => [...now, ...ids]))) return
  toast.add(successToast(t('music.songsAdded', { n: ids.length })))
  // They go to the end, and a search would hide them.
  limit.value = songs.value.length
  list.value?.reveal()
  await nextTick()
  void revealFocus(() => rowOf(ids[0]!))
}

async function remove(e: MouseEvent, id: string) {
  // The next row, not its button: the same key would remove that one too.
  const next = nextRow('[data-song]', (e.currentTarget as HTMLElement).closest('[data-song]'), addButton.value?.$el.closest('.songs') ?? undefined)
  await props.save((now) => now.filter((s) => s !== id))
  await keepFocus(() => next() ?? addButton.value?.$el)
}

/** `to`: its place among the others, `from` being where it is now. `focus`: what of its row takes a focus lost on the way. */
async function place(id: string, to: (rest: string[], from: number) => number, focus = (row?: HTMLElement | null) => row?.querySelector<HTMLElement>('input')) {
  await props.save((now) => {
    const from = now.indexOf(id)
    // Removed meanwhile.
    if (from < 0) return now
    const ids = now.filter((s) => s !== id)
    const at = Math.max(0, Math.min(ids.length, to(ids, from)))
    ids.splice(at, 0, id)
    // Its new place may be past the rows drawn.
    limit.value = Math.max(limit.value, at + 1)
    return ids
  })
  await nextTick()
  rowOf(id)?.scrollIntoView?.({ block: 'nearest' })
  await keepFocus(() => focus(rowOf(id)))
}

async function step(id: string, by: number) {
  // The row moves, so the arrow pressed loses the focus (and is disabled at the top or bottom): the same arrow, else the other.
  const [same, other] = by < 0 ? ['up', 'down'] : ['down', 'up']
  const arrow = (row: HTMLElement | null | undefined, act: string) => row?.querySelector<HTMLElement>(`[data-act=${act}]:not(:disabled)`)
  await place(id, (_, from) => from + by, (row) => arrow(row, same!) ?? arrow(row, other!))
}

const dragged = ref<string>()
const over = ref<string>()
const dropSide = ref<'before' | 'after'>('before')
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
function onDrop(e: DragEvent, target: string) {
  const from = dragged.value
  dragged.value = over.value = undefined
  if (!from || from === target) return
  e.preventDefault()
  const after = dropSide.value === 'after' ? 1 : 0
  void place(from, (rest, was) => (rest.includes(target) ? rest.indexOf(target) + after : was))
}

onMounted(async () => {
  if (!props.fresh) return
  // Where the focus goes back to when the picker closes.
  await revealFocus(() => addButton.value?.$el)
  picker.value?.open()
})
</script>

<style scoped>
.songs {
  /* Under the playlist's name, past its arrow. */
  padding-inline-start: 1.5rem;
}

ol {
  margin: 0;
  padding: 0;
  list-style: none;
  /* Rows are cut at the edge, so it shows there are more. */
  max-height: min(27rem, 60dvh);
  overflow-y: auto;
  scrollbar-gutter: stable;
}

li {
  display: flex;
  align-items: center;
  gap: 0.25rem 0.75rem;
  padding: 0.25rem 0.5rem;
  border-top: 1px solid var(--p-surface-800);
}

li.drop-before {
  box-shadow: inset 0 2px 0 var(--p-primary-color);
}

li.drop-after {
  box-shadow: inset 0 -2px 0 var(--p-primary-color);
}

.grip {
  cursor: grab;
  color: var(--p-text-muted-color);
}

.n,
.length {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  font-variant-numeric: tabular-nums;
}

.n {
  min-width: 1.5rem;
  text-align: center;
}

.place :deep(input) {
  width: 3.5rem;
  padding: 0.25rem;
  text-align: center;
}

.title {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.missing {
  color: var(--p-red-400);
  font-size: 0.875rem;
}

.acts {
  display: flex;
}

/* Remove stays clear of the buttons used all the time. */
.remove {
  margin-inline-start: 0.5rem;
}

/* Narrow: the title has the first line to itself; the length and the buttons go under it. */
@container view (max-width: 37.5rem) {
  .songs {
    padding-inline-start: 0;
  }

  li {
    flex-wrap: wrap;
    padding-inline: 0;
  }

  .title {
    /* Grip and place take the rest of the line. */
    flex: 1 0 calc(100% - 7rem);
  }

  /* The shared rule leaves a table row's buttons only their icon; 加入歌曲 and the picker's buttons are not in the row. */
  .songs.songs :deep(.p-button:not(.p-button-icon-only) .p-button-label.p-button-label) {
    position: static;
    width: auto;
    height: auto;
    clip-path: none;
  }

  .length,
  .missing {
    margin-inline-start: 1.75rem;
  }

  .acts {
    margin-inline-start: auto;
  }
}
</style>
