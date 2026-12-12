<template>
  <!-- The prototype's banner: a tinted bar with an icon, the text and the buttons in one row (wrapping when narrow). -->
  <section v-if="available" class="update" aria-labelledby="update-heading">
    <i class="pi pi-download" aria-hidden="true"></i>
    <div class="text">
      <h2 id="update-heading" class="copyable">{{ t('update.available', { version: available }) }}</h2>
      <p class="copyable">{{ t('update.current', { version: current }) }}</p>
    </div>
    <div class="actions">
      <Button :label="t('update.download')" icon="pi pi-external-link" :disabled="busy" @click="download" />
      <Button :label="t('update.dismiss')" severity="secondary" :disabled="busy" @click="dismiss" />
    </div>
  </section>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { onBeforeUnmount, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, api, client } from '../../../src/admin/api'
import { errorToast } from '../../../src/admin/toasts'

// The Host checks GitHub (at start, then every 24 h); this only asks the Host what to show.
const POLL_MS = 60_000

const { t } = useI18n()
const toast = useToast()
// `read`: the first answer (or failure) is in, so home can draw the notice and its tiles together.
const emit = defineEmits<{ dismissed: []; read: [] }>()
const available = ref<string | null>(null)
const current = ref('')
const busy = ref(false)
let timer: number | undefined

// A failed read just keeps the notice as it is: no error for a notice.
async function load() {
  const state = await api(client.GET('/api/admin/update')).catch(() => undefined)
  if (!state) return
  available.value = state.available ?? null
  current.value = state.current
}

async function act(action: () => Promise<unknown>) {
  busy.value = true
  try {
    await action()
  } catch (e) {
    toast.add(errorToast(errorMessage(e instanceof ApiError ? e.code : String(e))))
  } finally {
    busy.value = false
  }
}

// The command opens a fixed releases page; it takes no URL.
const download = () => act(() => invoke('open_download_page'))
const dismiss = () =>
  act(async () => {
    await api(client.PUT('/api/admin/update/dismiss', { body: { version: available.value! } }))
    available.value = null
    // The notice, with the focused button, is gone: the page moves focus on.
    emit('dismissed')
  })

onMounted(() => {
  void load().then(() => emit('read'))
  timer = window.setInterval(() => void load(), POLL_MS)
})
onBeforeUnmount(() => window.clearInterval(timer))
</script>

<style scoped>
.update {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem 1rem;
  margin-bottom: 1rem;
  padding: 0.75rem 1rem;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-primary-400) 14%, var(--p-surface-900));
}

.update > .pi {
  color: var(--p-primary-color);
  font-size: 1.25rem;
}

.text {
  min-width: 0;
}

.text h2 {
  margin: 0;
  font-size: 1rem;
}

.text p {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin-left: auto;
}

/* A short window (1366×768, 1280×720 at 150%): one line, so the tiles start higher. */
@media (max-height: 800px) {
  .update {
    gap: 0.5rem 0.75rem;
    margin-bottom: 0.625rem;
    padding: 0.375rem 0.75rem;
  }

  .text {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 0.5rem;
  }

  .actions :deep(.p-button) {
    padding-block: 0.3125rem;
  }
}
</style>
