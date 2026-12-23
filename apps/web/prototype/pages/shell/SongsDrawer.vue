<template>
  <AppDrawer id="songs" :title="title" full-page="/songs">
    <template #actions>
      <ObsStatusLink overlay="/overlay/songs/" />
      <DrawerNotice />
    </template>
    <template #now>
      <!-- The song being sung with 唱完了, and the next three, as on the song request page. -->
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <p v-else-if="!board">{{ t('app.loading') }}</p>
      <template v-else>
        <div ref="stage" tabindex="-1" role="group" :aria-label="t('songs.now')">
          <div v-if="board.singing" class="now" data-singing>
            <p class="title">
              <b>{{ board.singing.title }}</b>
            </p>
            <p class="muted">{{ singingLine }}</p>
            <div class="acts">
              <Button :label="t('songs.finish')" icon="pi pi-check" :disabled="busy" @click="secondPress($event) || finish()" />
              <Button v-if="boothOn" :label="t('appBar.drawer.practice')" icon="pi pi-external-link" severity="secondary" :disabled="states.get(board.singing.id) !== 'ready'" @click="practice(board.singing)" />
            </div>
          </div>
          <p v-else class="muted">{{ t('songs.nothingNow') }}</p>
        </div>
        <h3>{{ t('songs.queue') }}</h3>
        <p v-if="!board.queued.length" class="muted">{{ t('songs.emptyQueue') }}</p>
        <ol v-else class="next">
          <li v-for="r in board.queued.slice(0, 3)" :key="r.id">
            <span class="song">{{ r.title }}</span>
            <span v-if="r.viewer" class="muted">@{{ r.viewer }}</span>
            <BoothChip v-if="states.get(r.id)" :state="states.get(r.id)!" :title="r.title" :disabled="busy" @prepare="prepare(r.id)" />
          </li>
        </ol>
        <RouterLink v-if="board.reviews.length" to="/songs" class="reviews">
          <i class="pi pi-inbox" aria-hidden="true"></i><span>{{ t('appBar.drawer.reviews', { n: board.reviews.length }) }}</span>
          <i class="pi pi-angle-right" aria-hidden="true"></i>
        </RouterLink>
      </template>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import { useDrawer } from '../../../src/admin/drawer'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import BoothChip from '../../../src/admin/BoothChip.vue'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { useSingingBooth } from '../../../src/admin/singingBooth'
import { latestOnly } from '../../../src/admin/latest'
import { secondPress } from '../../../src/admin/page'

/** `changed` goes up when the live socket says the requests changed (or reconnects). */
const props = defineProps<{ title: string; changed: number }>()
const { t } = useI18n()
const { failed, notify } = useHomeDrawer()
const drawer = useDrawer()
const board = shallowRef<Schemas['RequestBoard']>()
const loadFailed = ref('')
const busy = ref(false)
const stage = ref<HTMLElement>()
const { on: boothOn, states, refresh: refreshBooth } = useSingingBooth(() => drawer.current.value === 'songs')
const singingLine = computed(() => {
  const s = board.value?.singing
  if (!s) return ''
  const key = s.key_shift ? `KEY ${s.key_shift > 0 ? '+' : ''}${s.key_shift}` : ''
  return [s.artist, key, s.viewer && `@${s.viewer}`].filter(Boolean).join(' · ')
})
async function practice(r: Schemas['RequestBoard']['queued'][number]) {
  try {
    await api(client.POST('/api/admin/singing-booth/open', { body: { request_id: r.id, song_id: r.song_id } }))
    const key = r.key_shift ? `${r.key_shift > 0 ? '+' : ''}${r.key_shift}` : ''
    notify(t(key ? 'appBar.drawer.practicingKey' : 'appBar.drawer.practicing', { title: r.title, key }), false)
  } catch (e) {
    failed(e)
  }
}
async function prepare(id: string) {
  await api(client.POST('/api/admin/singing-booth/prepare', { body: { ids: [id] } })).catch(failed)
  await refreshBooth()
}

const load = latestOnly(
  () => api(client.GET('/api/admin/song-requests')),
  (now) => {
    board.value = now
    loadFailed.value = ''
  },
  (e) => (loadFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)),
)
// Read each time the drawer opens.
watch(drawer.current, (id) => id === 'songs' && void load(), { immediate: true })
// A request from chat or another window changes the list while the drawer is open.
watch(() => props.changed, () => drawer.current.value === 'songs' && void load())

async function finish() {
  const { id } = board.value!.singing!
  // Off its button, or the next Enter would finish the song that comes on.
  stage.value?.focus({ preventScroll: true })
  busy.value = true
  try {
    await api(client.POST('/api/admin/song-requests/finish', { body: { id } }))
    notify(t('appBar.drawer.songDone'), false)
  } catch (e) {
    failed(e)
  } finally {
    await load()
    busy.value = false
  }
}
</script>

<style scoped>
.now {
  display: grid;
  justify-items: start;
  gap: 0.25rem;
}

.now p {
  margin: 0;
}

.title b {
  font-size: 1.125rem;
}

.muted {
  color: var(--p-text-muted-color);
}

h3 {
  margin: 0.75rem 0 0.375rem;
  font-size: 0.9375rem;
}

.next {
  margin: 0;
  padding-inline-start: 1.25rem;
}

.next li {
  padding-block: 0.125rem;
}

.next li > * {
  margin-inline-end: 0.5rem;
}

.acts {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.reviews {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin-top: 0.75rem;
  padding: 0.625rem 0.75rem;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-yellow-400) 14%, var(--p-surface-900));
  color: inherit;
  text-decoration: none;
}

.reviews span {
  flex: 1;
}
</style>
