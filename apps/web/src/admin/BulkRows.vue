<template>
  <!-- What to do with the ticked rows of a table: shown once a row on screen is ticked. A row the search hides is
       neither counted nor touched. -->
  <div ref="root" class="bulk-root" tabindex="-1">
    <div v-if="picked.length" class="bulk" role="group" :aria-label="t('bulkRows.picked', { n: picked.length })">
      <span role="status">{{ t('bulkRows.picked', { n: picked.length }) }}</span>
      <Button v-if="picked.length < items.length" :label="t('bulkRows.all')" text size="small" :disabled="running" @click="pickAll" />
      <Button
        :label="t('bulkRows.disable')"
        icon="pi pi-ban"
        text
        size="small"
        data-bulk-disable
        :disabled="running || !picked.some((x) => x.enabled)"
        @click="run(picked.filter((x) => x.enabled), disable)"
      />
      <Button :label="t('bulkRows.delete')" icon="pi pi-trash" severity="danger" text size="small" data-bulk-delete :disabled="running" @click="ask" />
      <Button :label="t('bulkRows.clear')" text size="small" :disabled="running" @click="selected.clear()" />
    </div>
  </div>
  <!-- Not drawn until asked for: its 刪除 would otherwise be on the page beside the row dialog's. -->
  <AppDialog v-if="asking" ref="dialog" class="sheet" :aria-labelledby="titleId" @close="asking = false">
    <h2 :id="titleId">{{ t('bulkRows.deleteTitle', { n: picked.length }) }}</h2>
    <div class="buttons sheet-actions">
      <Button :label="t('bulkRows.delete')" severity="danger" data-bulk-confirm :disabled="running" @click="confirmed" />
      <Button :label="t('features.cancel')" text autofocus @click="dialog?.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts" generic="T extends { id: string; enabled: boolean }">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError } from './api'
import { errorToast } from './toasts'

const props = defineProps<{
  /** The rows on screen. */
  items: readonly T[]
  disable: (item: T) => Promise<unknown>
  remove: (item: T) => Promise<unknown>
  reload: () => Promise<unknown>
}>()
const selected = defineModel<Set<string>>('selected', { required: true })

const { t } = useI18n()
const toast = useToast()
const root = ref<HTMLElement>()
const dialog = ref<InstanceType<typeof AppDialog>>()
const titleId = useId()
const running = ref(false)
const asking = ref(false)
const picked = computed(() => props.items.filter((x) => selected.value.has(x.id)))

function pickAll() {
  for (const x of props.items) selected.value.add(x.id)
}

/** One request per row. A row that fails stays ticked, and the rest still go. */
async function run(rows: T[], act: (item: T) => Promise<unknown>) {
  running.value = true
  let failures = 0
  let why = ''
  for (const row of rows) {
    try {
      await act(row)
      selected.value.delete(row.id)
    } catch (e) {
      failures++
      why ||= e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
    }
  }
  try {
    await props.reload()
  } catch (e) {
    why ||= e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  }
  running.value = false
  if (failures) toast.add(errorToast(t('bulkRows.failed', { n: failures, why })))
  else if (why) toast.add(errorToast(why))
  // The rows on screen are done; ticks on rows a search hides are not touched.
  else for (const x of props.items) selected.value.delete(x.id)
  // The button that was pressed goes away with the bar.
  await nextTick()
  if (!picked.value.length) root.value?.focus()
}

async function ask() {
  asking.value = true
  await nextTick()
  dialog.value?.open()
}

function confirmed() {
  const rows = [...picked.value]
  dialog.value?.close()
  void run(rows, props.remove)
}
</script>

<style scoped>
.bulk-root:focus {
  outline: none;
}

.bulk {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  padding: 0.375rem 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
  font-size: 0.875rem;
}
</style>
