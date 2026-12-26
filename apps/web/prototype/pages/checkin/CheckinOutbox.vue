<template>
  <div class="stack">
    <template v-if="state && !state.enabled">
      <p v-if="state.closed">{{ t('checkin.outbox.closed') }}</p>
      <template v-else>
        <p>
          {{ t('checkin.outbox.paused', { n: outbox?.pending ?? 0 }) }}
          <template v-if="outbox?.oldest_pending_at">
            {{ t('checkin.outbox.oldest') }}<time :datetime="outbox.oldest_pending_at">{{ formatTime(outbox.oldest_pending_at) }}</time>
          </template>
        </p>
        <Button :label="t('checkin.outbox.switchToClose')" severity="secondary" :disabled="busy" @click="emit('close', outbox?.pending ?? 0)" />
      </template>
    </template>
    <ShownList
      v-if="outbox?.dead_letters.length"
      :items="outbox.dead_letters"
      :label="t('checkin.outbox.search')"
      :text="(d) => `${d.user_name ?? ''} ${d.reward_title ?? ''} ${d.error}`"
    >
      <template #head>
        <h3 id="checkin-dead-letters">{{ t('checkin.outbox.deadLetters') }}</h3>
      </template>
      <template #default="{ items }">
      <ul class="plain" aria-labelledby="checkin-dead-letters">
        <li v-for="d in items" :key="d.event_id" class="dead" :data-dead="d.event_id" tabindex="-1">
          <span>
            <time :datetime="d.occurred_at">{{ formatTime(d.occurred_at) }}</time>
            {{ d.user_name ?? '' }} {{ d.reward_title ? t('app.quoted', { text: d.reward_title }) : '' }}
          </span>
          <span class="error">{{ d.error }}</span>
          <span class="buttons">
            <Button :label="t('checkin.outbox.retry')" size="small" :disabled="busy" @click="secondPress($event) || act(d.event_id, 'retry')" />
            <Button :label="t('checkin.outbox.skip')" size="small" severity="secondary" :disabled="busy" @click="askSkip(d.event_id)" />
          </span>
        </li>
      </ul>
      </template>
    </ShownList>
    <!-- 略過 cannot be undone, so it asks first; Esc or 取消 sends nothing. Only here with something to skip: the
         features page hides the row of a check-in that holds nothing (an empty root). -->
    <AppDialog v-if="outbox?.dead_letters.length" ref="skipEl" class="sheet" aria-labelledby="skip-title" aria-describedby="skip-body">
      <div class="stack">
        <h2 id="skip-title">{{ t('checkin.outbox.skipTitle') }}</h2>
        <p id="skip-body">{{ t('checkin.outbox.skipBody') }}</p>
        <div class="buttons sheet-actions">
          <Button :label="t('checkin.deduct.cancel')" text autofocus @click="skipEl?.close()" />
          <Button :label="t('checkin.outbox.skip')" severity="danger" outlined @click="skip" />
        </div>
      </div>
    </AppDialog>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../../../src/admin/ShownList.vue'
import { type Schemas, api, client } from '../../../src/admin/api'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { loadOutbox, useCheckinOutbox } from '../../../src/admin/checkinOutbox'
import { keepFocus, nextRow, secondPress } from '../../../src/admin/page'

// Backlog while paused and redemptions that kept failing; viewer and reward text is shown as text only.
defineProps<{ state: Schemas['ModuleState'] | undefined }>()
const emit = defineEmits<{ close: [pending: number]; error: [unknown] }>()
const { t, locale } = useI18n()
// Redemptions keep arriving while paused, and retried events settle in the background: the shared poll follows them.
const { outbox } = useCheckinOutbox()
const busy = ref(false)

const formatTime = (iso: string) =>
  new Date(iso).toLocaleString(locale.value, { dateStyle: 'short', timeStyle: 'short' })

// A fresh read: one already in flight may predate the change just made.
const load = () => loadOutbox(true)

async function act(eventId: string, action: 'retry' | 'skip') {
  const next = nextRow('[data-dead]', document.querySelector(`[data-dead="${CSS.escape(eventId)}"]`))
  busy.value = true
  try {
    const params = { params: { path: { event_id: eventId } } }
    await api(
      action === 'retry'
        ? client.POST('/api/admin/checkin/outbox/{event_id}/retry', params)
        : client.POST('/api/admin/checkin/outbox/{event_id}/skip', params),
    )
    await load()
    return true
  } catch (e) {
    emit('error', e)
    return false
  } finally {
    busy.value = false
    void keepFocus(next)
  }
}

const toast = useToast()
const skipEl = ref<InstanceType<typeof AppDialog>>()
let skipping = ''
function askSkip(eventId: string) {
  skipping = eventId
  skipEl.value?.open()
}
async function skip() {
  skipEl.value?.close()
  if (await act(skipping, 'skip')) toast.add({ severity: 'info', summary: t('checkin.outbox.skipped'), life: 4000 })
}

onMounted(() => load().catch((e) => emit('error', e)))

defineExpose({ load })
</script>

<style scoped>
.plain {
  list-style: none;
  padding: 0;
  margin: 0;
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

/* Each stuck redemption as its own box, under a heading no bigger than the row it sits in. */
h3 {
  font-size: 0.9375rem;
}

.dead {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
}

.error {
  overflow-wrap: anywhere;
  color: var(--p-red-400);
  font-size: 0.8125rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

h3,
p {
  margin: 0;
}
</style>
