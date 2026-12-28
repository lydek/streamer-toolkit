<template>
  <!-- 練唱台: the 雷虎練唱台 program's connection and the accompaniments of the songs to sing; its screen opens in its own
       window, never in here. -->
  <FullPage :status="connected ? t('singingBooth.connectedAt', { address: overview!.address }) : t('singingBooth.off')">
    <template #actions>
      <Button :label="t('singingBooth.openOwn')" icon="pi pi-external-link" severity="secondary" :disabled="!connected" @click="openWindow" />
    </template>
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="load" />
    <p v-if="!connected" class="banner warn" role="status">
      <i class="pi pi-info-circle" aria-hidden="true"></i>
      <span>{{ t('singingBooth.offBody') }}</span>
      <RouterLink :to="{ path: '/settings/connections', hash: '#singing-booth' }">{{ t('singingBooth.checkAddress') }}</RouterLink>
    </p>
    <section class="tbl-wrap" aria-labelledby="booth-queue">
      <ShownList more head-class="tbl-top" :items="upcoming" :label="t('singingBooth.search')" :text="(r) => `${r.title} ${r.artist ?? ''}`">
      <template #head>
        <h3 id="booth-queue" class="tbl-head">{{ t('singingBooth.queue') }} <span v-if="loaded" class="count">{{ upcoming.length }}</span></h3>
      </template>
      <template #default="{ items }">
      <div v-if="loaded && !upcoming.length" class="empty"><i class="pi pi-list" aria-hidden="true"></i><b>{{ t('songs.emptyQueue') }}</b></div>
      <ol v-else-if="upcoming.length" class="queue">
        <li v-for="{ r, i } in numbered(items)" :key="r.id" :data-request="r.id">
          <span class="n">
            <i v-if="i === 0 && board.singing" class="pi pi-microphone" role="img" :aria-label="t('songs.now')" :title="t('songs.now')"></i>
            <template v-else>{{ board.singing ? i : i + 1 }}</template>
          </span>
          <span class="t">
            <b>{{ r.title }}</b>
            <small class="muted">{{ r.artist }}</small>
          </span>
          <BoothChip v-if="states.get(r.id)" :state="states.get(r.id)!" :title="r.title" :disabled="busy" @prepare="prepare(r)" />
        </li>
      </ol>
      </template>
      </ShownList>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { WS_RETRY_MS } from '../overlay/socket'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import BoothChip from './BoothChip.vue'
import FullPage from './FullPage.vue'
import ShownList from './ShownList.vue'
import { latestOnly } from './latest'
import { useLiveEvents } from './liveState'
import { useSingingBooth } from './singingBooth'
import { errorToast, infoToast } from './toasts'
import LoadFailed from './LoadFailed.vue'

const { t } = useI18n()
const toast = useToast()
const { overview, connected, states, refresh } = useSingingBooth()
const board = shallowRef<Schemas['RequestBoard']>({ singing: null, queued: [], sung: [], reviews: [], unsettled: [] })
const upcoming = computed(() => [...(board.value.singing ? [board.value.singing] : []), ...board.value.queued])
// The rows drawn may be a part of the queue: each one is numbered by its place in all of it.
const numbered = (rows: Schemas['RequestView'][]) => rows.map((r) => ({ r, i: upcoming.value.indexOf(r) }))
const loadFailed = ref('')
/** Until the queue was read once, nothing says it is empty. */
const loaded = ref(false)
const busy = ref(false)
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

const load = latestOnly(
  () => api(client.GET('/api/admin/song-requests')),
  (next) => {
    board.value = next
    loaded.value = true
    loadFailed.value = ''
  },
  (e) => (loadFailed.value = message(e)),
)

async function prepare({ id, title }: Schemas['RequestView']) {
  toast.add(infoToast(t(states.value.get(id) === 'failed' ? 'singingBooth.preparingAgain' : 'singingBooth.preparingOne', { title })))
  busy.value = true
  try {
    const { refused } = await api(client.POST('/api/admin/singing-booth/prepare', { body: { ids: [id] } }))
    // The booth's own words, as text.
    for (const r of refused) toast.add(errorToast(r.reason))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await refresh()
  busy.value = false
}

async function openWindow() {
  try {
    await api(client.POST('/api/admin/singing-booth/window'))
    toast.add(infoToast(t('singingBooth.opened')))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'songs.changed' || msg.type === 'snapshot') {
    void load()
    void refresh()
  }
})
void load()
</script>

<style scoped>
.count {
  display: inline-block;
  min-width: 1.5rem;
  margin-inline-start: 0.375rem;
  padding: 0 0.4375rem;
  border-radius: 999px;
  background: var(--p-content-hover-background);
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: normal;
  text-align: center;
}

.queue {
  margin: 0;
  padding: 0;
  list-style: none;
}

.queue li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  padding: 0.5rem 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

.n {
  min-width: 2.5rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

/* Takes its own line under the number once the chip would leave it a few characters. */
.t {
  display: grid;
  flex: 1 1 8rem;
  min-width: 0;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
