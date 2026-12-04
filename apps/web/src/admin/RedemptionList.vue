<template>
  <p v-if="!records.length">{{ empty }}</p>
  <!-- Viewer and Twitch text only ever goes in as text ({{ }}), never as markup. -->
  <!-- One line each with its buttons (home's 還沒處理的兌換). -->
  <ul v-else-if="layout === 'rows'" class="rows">
    <li v-for="r in records" :key="r.id" class="row">
      <span class="row-text">{{ t(r.user_input ? 'redemption.lineWithInput' : 'redemption.line', { name: r.user_name, reward: r.reward_title, input: r.user_input }) }}</span>
      <RedemptionActions :record="r" :own="own" :can-manage="canManage" :busy="busy === r.twitch_id" @fulfil="set(r, 'fulfilled')" @refund="askRefund(r)" @grant="grant" />
      <p v-if="r.settle_error" class="settle-error">
        <i class="pi pi-exclamation-triangle" aria-hidden="true" />{{ t('redemption.settleFailed', { reason: errorMessage(r.settle_error) }) }}
      </p>
    </li>
  </ul>
  <ul v-else class="records">
    <li v-for="r in records" :key="r.id" class="record">
      <div class="head">
        <span class="name">{{ r.user_name }}</span>
        <span>{{ r.reward_title }}</span>
        <span class="cost">{{ t('redemption.cost', { n: r.reward_cost }) }}</span>
        <!-- Icon and text, so the status never depends on color alone. -->
        <span class="status" :data-status="r.status">
          <i :class="ICONS[r.status]" aria-hidden="true" />{{ t(`redemption.status.${r.status}`) }}
        </span>
      </div>
      <p v-if="r.user_input" class="input">{{ r.user_input }}</p>
      <!-- What it played: — for nothing, 沒有紀錄 for a record from before this was kept. -->
      <p class="played">{{ t('redemption.played.label') }}{{ playedText(r) }}</p>
      <!-- Settling it by what it played failed for good; it can still be handled by hand below. -->
      <p v-if="r.settle_error && r.status === 'unfulfilled'" class="settle-error">
        <i class="pi pi-exclamation-triangle" aria-hidden="true" />{{ t('redemption.settleFailed', { reason: errorMessage(r.settle_error) }) }}
      </p>
      <div class="foot">
        <time :datetime="r.redeemed_at">{{ formatTime(r.redeemed_at) }}</time>
        <RedemptionActions :record="r" :own="own" :can-manage="canManage" :busy="busy === r.twitch_id" @fulfil="set(r, 'fulfilled')" @refund="askRefund(r)" @grant="grant" />
      </div>
    </li>
  </ul>
  <AppDialog v-if="records.length" ref="refundDialog" class="sheet" :aria-labelledby="refundTitle" @close="onRefundClose">
    <h2 :id="refundTitle">{{ t('redemption.refundTitle', { name: refunding?.user_name, reward: refunding?.reward_title }) }}</h2>
    <p>{{ t('redemption.refundText', { n: refunding?.reward_cost }) }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('redemption.refund')" severity="danger" @click="refundDialog?.close('ok')" />
      <Button :label="t('features.cancel')" text autofocus @click="refundDialog?.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import { useToast } from 'primevue/usetoast'
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, api, client } from './api'
import { errorToast, successToast } from './toasts'
import { twitchOverview } from './status'
import type { RedemptionRecord, RedemptionStatus } from './redemptions'
import { requestScopes } from './scopes'
import RedemptionActions from './RedemptionActions.vue'

const SCOPE = 'channel:manage:redemptions'

const props = defineProps<{ records: RedemptionRecord[]; empty: string; layout?: 'rows' }>()
const { t, locale } = useI18n()
const toast = useToast()
const router = useRouter()

// The toolkit's own rewards, read once a waiting redemption is shown while signed in; a failed read shows no
// buttons and is tried again at the next sign-in. Signing out forgets them, so another account's never show.
const own = ref<Set<string>>()
let reading = false
watch(
  [() => props.records.some((r) => r.status === 'unfulfilled'), () => twitchOverview.value?.status.state],
  ([waiting, state]) => {
    if (state !== 'signed_in') {
      own.value = undefined
      return
    }
    if (!waiting || own.value || reading) return
    reading = true
    api(client.GET('/api/admin/rewards'))
      .then((list) => (own.value = new Set(list.filter((r) => r.manageable).map((r) => r.id))))
      .catch(() => {})
      .finally(() => (reading = false))
  },
  { immediate: true },
)
const canManage = computed(() => !!twitchOverview.value?.scopes?.includes(SCOPE))
const busy = ref<string>()
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** The page and drawer reload on the `redemption.changed` that follows. */
async function set(r: RedemptionRecord, status: 'fulfilled' | 'canceled') {
  busy.value = r.twitch_id
  try {
    await api(
      client.PUT('/api/admin/redemptions/{twitch_id}/status', {
        params: { path: { twitch_id: r.twitch_id } },
        body: { reward_id: r.reward_id, status },
      }),
    )
    toast.add(successToast(t(status === 'fulfilled' ? 'redemption.fulfilled' : 'redemption.refunded', { name: r.user_name })))
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value = undefined
  }
}

// Refunding gives the viewer the points back, so it is confirmed first.
// Home and the drawer can each mount a list at once.
const refundTitle = useId()
const refundDialog = ref<InstanceType<typeof AppDialog>>()
const refunding = ref<RedemptionRecord>()
function askRefund(r: RedemptionRecord) {
  refunding.value = r
  refundDialog.value!.open()
}
function onRefundClose() {
  const r = refunding.value
  if (r && refundDialog.value?.returnValue === 'ok') void set(r, 'canceled')
  refunding.value = undefined
}

async function grant() {
  try {
    await requestScopes([SCOPE], router)
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

const ICONS: Record<RedemptionStatus, string> = {
  unfulfilled: 'pi pi-clock',
  fulfilled: 'pi pi-check',
  canceled: 'pi pi-replay',
  unknown: 'pi pi-question-circle',
}

function playedText(r: RedemptionRecord) {
  if (!r.played) return t('redemption.played.untracked')
  if (!r.played.length) return t('redemption.played.none')
  return r.played
    .map((p) => t('redemption.played.entry', { what: t(`redemption.played.what.${p.what}`), result: t(`redemption.played.result.${p.result}`) }))
    .join('、')
}

const formatTime = (iso: string) =>
  new Date(iso).toLocaleString(locale.value, { dateStyle: 'short', timeStyle: 'short' })
</script>

<style scoped>
.records {
  margin: 0;
  padding: 0;
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.record {
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.75rem;
}

.name {
  font-weight: 600;
}

.status {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  margin-inline-start: auto;
}

.input {
  margin: 0.25rem 0;
  overflow-wrap: anywhere;
}

.name,
.head span {
  overflow-wrap: anywhere;
}

time {
  font-size: 0.875rem;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.75rem;
}

.rows {
  margin: 0;
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  padding: 0.375rem 0;
}

.row + .row {
  border-top: 1px solid var(--p-surface-800);
}

.row-text {
  flex: 1 1 14rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.row .settle-error {
  flex-basis: 100%;
}

.played {
  margin: 0.25rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.settle-error {
  display: flex;
  gap: 0.375rem;
  align-items: baseline;
  margin: 0.25rem 0 0;
  font-size: 0.875rem;
}
</style>
