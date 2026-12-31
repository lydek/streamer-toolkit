<template>
  <!-- The four boards side by side (one column when narrow), each saying which of its periods are in OBS. -->
  <FullPage>
    <div class="period-bar">
      <span id="lb-period" class="sr-only">{{ t('leaderboard.period') }}</span>
      <SelectButton
        v-model="period"
        :options="PERIODS"
        :option-label="(p: Period) => t(`leaderboard.periods.${p}`)"
        :allow-empty="false"
        aria-labelledby="lb-period"
      />
    </div>
    <p v-if="period === 'all'" class="note">{{ t('leaderboard.allKept') }}</p>

    <LoadFailed v-if="failed" :message="failed" @retry="load" />
    <p v-else-if="!boards">{{ t('app.loading') }}</p>
    <div v-else class="boards">
      <section v-for="k in KINDS" :key="k" class="board" :aria-labelledby="`lb-${k}`">
        <div class="board-head">
          <h2 :id="`lb-${k}`">{{ t(`overlay.leaderboard.${k}`) }}</h2>
          <RouterLink to="/obs-sources#leaderboard-other" class="in-obs" :class="{ yes: inObs(k).length }">
            {{ inObs(k).length ? t('leaderboard.inObs', { periods: formatList(inObs(k)) }) : t('obsStatus.missing') }}
          </RouterLink>
        </div>
        <p v-if="!entries(k).length" class="note">{{ t('leaderboard.empty') }}</p>
        <ol v-else class="entries">
          <li v-for="(e, i) in entries(k)" :key="i">
            <div class="entry-row">
              <span class="who">{{ e.name }}</span>
              <output>{{ valueText(k, e.value) }}</output>
            </div>
          </li>
        </ol>
      </section>
    </div>
    <!-- As the Host counts them (crates/host/src/leaderboard.rs). -->
    <p v-if="boards" class="note">{{ t('leaderboard.excluded') }}</p>
  </FullPage>
</template>

<script setup lang="ts">
import SelectButton from 'openvue/selectbutton'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import { BOARDS as KINDS, PERIODS, leaderboardUrl, obsPresence, useObsSources } from './obsSources'
import { formatNumber, formatList } from '../format'
import { WS_RETRY_MS } from '../overlay/socket'
import { latestOnly } from './latest'
import LoadFailed from './LoadFailed.vue'

type Period = Schemas['Period']
type Kind = Schemas['BoardKind']

const { t } = useI18n()
const period = ref<Period>('stream')
const boards = shallowRef<Schemas['LeaderboardPayload']>()
const failed = ref('')
const entries = (k: Kind) => boards.value?.boards.find((b) => b.board === k && b.period === period.value)?.entries ?? []
// Chat and check-in counts carry their unit; bits and gifted subs are plain numbers.
const valueText = (k: Kind, value: number) => {
  const n = formatNumber(value)
  return k === 'chat' || k === 'checkins' ? t(`leaderboard.values.${k}`, { n }, value) : n
}
// Which periods of a board OBS shows (from the OBS sources, read when the page opens).
const obsSources = useObsSources(true)
const inObs = (k: Kind) =>
  PERIODS.filter((p) => {
    const presence = obsPresence(leaderboardUrl(k, p), obsSources.value)
    return presence.kind === 'in' || presence.kind === 'duplicate'
  }).map((p) => t(`leaderboard.periods.${p}`))

let pushes = 0
/** Boards the Host has just worked out: newer than any read under way, and there after a failed one. */
function pushed(now: Schemas['LeaderboardPayload']) {
  pushes++
  boards.value = now
  failed.value = ''
}
const load = latestOnly(
  async () => {
    const at = pushes
    try {
      const now = await api(client.GET('/api/admin/leaderboard'))
      return at === pushes ? now : boards.value!
    } catch (e) {
      if (at === pushes) throw e
      return boards.value!
    }
  },
  (now) => {
    boards.value = now
    failed.value = ''
  },
  (e) => (failed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)),
)

void load()
// The Host works the boards out again only while something shows them: this page says so on a socket of its own,
// on every reconnect too, and follows the updates.
useLiveEvents(
  WS_RETRY_MS,
  (msg) => {
    if (msg.type === 'leaderboard.update') pushed(msg.payload)
    // A snapshot's boards may be old (nothing works them out while no page shows them): shown until a read or an update
    // comes, and never instead of one. After a failed read, a reconnect reads them again.
    if (msg.type === 'snapshot') {
      const latest = msg.payload['leaderboard.update']?.at(-1)
      if (latest) boards.value = latest.payload
      if (failed.value) void load()
    }
  },
  (send) => send(JSON.stringify({ action: 'subscribe', topic: 'leaderboard' })),
)
</script>

<style scoped>
.period-bar {
  display: flex;
  align-items: center;
}

.boards {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(15rem, 100%), 1fr));
  gap: 1rem;
  margin-top: 1rem;
}

.board {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  padding: 1rem 1.125rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.board-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.board-head h2 {
  margin: 0;
  font-size: 1rem;
}

.in-obs {
  display: inline-flex;
  align-items: center;
  padding: 0.1875rem 0.625rem;
  border-radius: 999px;
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
  font-weight: 500;
  text-decoration: none;
  white-space: nowrap;
}

.in-obs.yes {
  color: var(--p-green-400);
}

.in-obs:hover {
  filter: brightness(1.1);
}

.note {
  margin: 0.5rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.entries {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  padding-inline-start: 1.25rem;
}


@container view (max-width: 37.5rem) {
  .boards {
    grid-template-columns: minmax(0, 1fr);
  }
}

.entry-row {
  display: flex;
  justify-content: space-between;
  gap: 1rem;
}

.who {
  font-weight: 600;
}

.entries output {
  font-variant-numeric: tabular-nums;
}
</style>
