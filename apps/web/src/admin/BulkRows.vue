<template>
  <!-- What to do with the ticked rows of a table, there while any row is ticked. The actions take the rows on screen
       only: one the search hides is counted, never touched. -->
  <div ref="root" class="bulk-root" tabindex="-1">
    <div v-if="progress" class="bulk" role="group" :aria-label="label">
      <span role="status" data-bulk-progress>{{ t('bulkRows.progress', progress) }}</span>
      <Button ref="stopButton" :label="t('bulkRows.stop')" icon="pi pi-times" text size="small" data-bulk-stop :disabled="stopping" @click="stopping = true" />
    </div>
    <div v-else-if="picked.length || hidden" class="bulk" role="group" :aria-label="label">
      <span role="status">{{ label }}</span>
      <Button v-if="picked.length < items.length" :label="t('bulkRows.all')" text size="small" @click="pickAll" />
      <Button
        :label="t('bulkRows.disable')"
        icon="pi pi-ban"
        text
        size="small"
        data-bulk-disable
        :disabled="!picked.some((x) => x.enabled)"
        @click="run(picked.filter((x) => x.enabled), disable)"
      />
      <Button :label="t('bulkRows.delete')" icon="pi pi-trash" severity="danger" text size="small" data-bulk-delete :disabled="!picked.length" @click="ask" />
      <Button :label="t('bulkRows.clear')" text size="small" data-bulk-clear @click="clear" />
    </div>
  </div>
  <!-- Not drawn until asked for: its 刪除 would otherwise be on the page beside the row dialog's. -->
  <AppDialog v-if="asking" ref="dialog" class="sheet" :aria-labelledby="titleId" @close="asking = false">
    <h2 :id="titleId">{{ t('bulkRows.deleteTitle', { n: picked.length }) }}</h2>
    <div class="buttons sheet-actions">
      <Button :label="t('bulkRows.delete')" severity="danger" data-bulk-confirm :disabled="!!progress" @click="confirmed" />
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
  /** Every row, those a search hides too, to count the ticked ones off screen. */
  all?: readonly T[]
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
const stopButton = ref<{ $el: HTMLElement }>()
// How far the requests under way have got.
const progress = ref<{ done: number; total: number }>()
const stopping = ref(false)
const asking = ref(false)
const picked = computed(() => props.items.filter((x) => selected.value.has(x.id)))
const hidden = computed(() => (props.all ?? props.items).filter((x) => selected.value.has(x.id)).length - picked.value.length)
const label = computed(() =>
  hidden.value ? t('bulkRows.pickedHidden', { n: picked.value.length + hidden.value, m: hidden.value }) : t('bulkRows.picked', { n: picked.value.length }),
)

/** The bar, or the button that was pressed in it, is gone: the focus goes to the list's search box, or its add button. */
async function moveFocus() {
  await nextTick()
  const at = document.activeElement
  // Not from somewhere the user went while the requests ran.
  if (at && at !== document.body && !root.value?.contains(at)) return
  const card = root.value?.closest('.tbl-wrap')
  const target = card?.querySelector<HTMLElement>('input[type="search"]') ?? card?.querySelector<HTMLElement>('.shown-action button:not(:disabled)')
  ;(target ?? root.value)?.focus()
}

function clear() {
  selected.value.clear()
  void moveFocus()
}

async function pickAll() {
  for (const x of props.items) selected.value.add(x.id)
  // The pressed button is gone once every row is ticked: the focus goes to the next one.
  await nextTick()
  if (document.activeElement === document.body) root.value?.querySelector<HTMLElement>('[data-bulk-clear]')?.focus()
}

/** One request per row. A row that fails stays ticked, and the rest still go. */
async function run(rows: T[], act: (item: T) => Promise<unknown>) {
  if (progress.value) return
  progress.value = { done: 0, total: rows.length }
  stopping.value = false
  // The button that was pressed goes away with the bar's buttons.
  void nextTick(() => stopButton.value?.$el.focus())
  let failures = 0
  let why = ''
  for (const row of rows) {
    if (stopping.value) break
    try {
      await act(row)
      selected.value.delete(row.id)
    } catch (e) {
      failures++
      why ||= e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
    }
    progress.value.done++
  }
  try {
    await props.reload()
  } catch (e) {
    why ||= e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  }
  progress.value = undefined
  if (failures) toast.add(errorToast(t('bulkRows.failed', { n: failures, why })))
  else if (why) toast.add(errorToast(why))
  // The rows on screen are done; ticks on rows a search hides, or a cancelled run did not reach, are not touched.
  else if (!stopping.value) for (const x of props.items) selected.value.delete(x.id)
  await moveFocus()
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
