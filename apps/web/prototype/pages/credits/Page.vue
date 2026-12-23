<template>
  <!-- 感謝名單: who to thank for this stream (or the last one), by kind. -->
  <FullPage overlay="credits" :status="status">
    <template #actions>
      <Button :label="t('credits.playThanks')" severity="secondary" :disabled="!credits" @click="play('rolling')" />
      <Button :label="t('credits.playEnd')" icon="pi pi-play" :disabled="!credits" @click="play('end')" />
    </template>
    <p v-if="failed" role="alert">{{ failed }}</p>
    <p v-else-if="credits === undefined">{{ t('app.loading') }}</p>
    <div v-else class="credits">
      <div class="kinds">
        <section v-for="k in KINDS" :key="k" class="tbl-wrap" :aria-labelledby="`credits-${k}`">
          <h3 :id="`credits-${k}`" class="tbl-head">
            {{ t(`credits.kinds.${k}`) }} <span v-if="credits?.[k].length" class="count">{{ credits[k].length }}</span>
          </h3>
          <p v-if="credits?.[k].length" class="names">{{ names(k) }}</p>
          <div v-else class="empty"><i class="pi pi-list" aria-hidden="true"></i><b>{{ t('credits.none') }}</b></div>
        </section>
      </div>
      <p class="note">
        {{ t('credits.backgrounds') }}
        <Button
          :label="t('credits.manageBackgrounds')"
          text
          size="small"
          :aria-expanded="managing"
          aria-controls="credits-backgrounds"
          @click="managing = !managing"
        />
      </p>
      <CreditsBackgrounds v-if="managing" id="credits-backgrounds" />
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast, infoToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import CreditsBackgrounds from '../../../src/admin/CreditsBackgrounds.vue'
import { formatList, formatNumber } from '../../../src/format'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import { latestOnly } from '../../../src/admin/latest'

const KINDS = ['raids', 'subs', 'bits', 'follows', 'redemptions', 'songs', 'chatters'] as const
type Kind = (typeof KINDS)[number]

const { t } = useI18n()
const toast = useToast()
/** `null` before the first stream. */
const credits = shallowRef<Schemas['Credits'] | null>()
const failed = ref('')
const managing = ref(false)

const status = computed(() => {
  const c = credits.value
  if (c === undefined) return undefined
  if (c === null) return t('credits.noStream')
  return t(c.endedAt ? 'credits.totalLast' : 'credits.total', { n: c.total })
})

// Viewer names are plain text; the template's interpolation escapes them.
// The old file cuts its two long lists short.
const SHOWN: Partial<Record<Kind, number>> = { redemptions: 3, songs: 4 }
const names = (k: Kind) =>
  formatList(
    credits.value![k]
      .slice(0, SHOWN[k])
      .map(({ name, value }) => (value == null ? name : t(`credits.values.${k}`, { name, n: formatNumber(value) }))),
  ) + (credits.value![k].length > (SHOWN[k] ?? Infinity) ? '⋯' : '')

const load = latestOnly(
  () => api(client.GET('/api/admin/credits')),
  (now) => {
    credits.value = now
    failed.value = ''
  },
  (e) => (failed.value = e instanceof ApiError ? errorMessage(e.code) : String(e)),
)

/** Plays the list once on the credits overlay. */
async function play(mode: Schemas['CreditsMode']) {
  try {
    await api(client.POST('/api/admin/credits/play', { body: { mode } }))
    toast.add(infoToast(t(mode === 'end' ? 'credits.playingEnd' : 'credits.playingThanks')))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

void load()
// A stream starting or ending changes which one this is; a reconnect may have missed that.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'stream.status' || msg.type === 'snapshot') void load()
})
</script>

<style scoped>
.kinds .tbl-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

.count {
  padding: 0 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: normal;
  font-variant-numeric: tabular-nums;
}

.names {
  margin: 0;
  padding: 0.5rem 0.75rem 0.75rem;
}

.kinds {
  display: grid;
  /* A kind with many names does not stretch the cards beside it. */
  align-items: start;
  grid-template-columns: repeat(auto-fill, minmax(min(15rem, 100%), 1fr));
  gap: 1rem;
}

@media (max-width: 600px) {
  .kinds {
    grid-template-columns: minmax(0, 1fr);
  }
}

.kinds .tbl-wrap {
  margin-top: 0;
}

.note {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
