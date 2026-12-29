<template>
  <!-- What to do with the ticked rows of a table, there while any row is ticked. The actions take the rows on screen
       only: one the search hides or another page holds is counted, never touched. It floats at the foot of the window
       (`bulk-float`, style.css). -->
  <div ref="root" class="bulk-root" tabindex="-1">
    <div v-if="progress" class="bulk-float" role="group" :aria-label="label">
      <span role="status" data-bulk-progress>{{ t('bulkRows.progress', progress) }}</span>
      <Button ref="stopButton" :label="t('bulkRows.stop')" icon="pi pi-times" text size="small" data-bulk-stop :disabled="stopping" @click="stopping = true" />
    </div>
    <div v-else-if="picked.length || hidden" class="bulk-float" role="group" :aria-label="label">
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
  <BulkConfirm
    v-model:asking="asking"
    :title="t('bulkRows.deleteTitle', { n: picked.length })"
    :confirm-label="t('bulkRows.delete')"
    :cancel-label="t('features.cancel')"
    :disabled="!!progress"
    @confirm="confirmed"
  />
</template>

<script setup lang="ts" generic="T extends { id: string; enabled: boolean }">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import BulkConfirm from './BulkConfirm.vue'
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
  // The add button is the last one: help may stand before it.
  const target = card?.querySelector<HTMLElement>('input[type="search"]') ?? [...(card?.querySelectorAll<HTMLElement>('.shown-action button:not(:disabled)') ?? [])].at(-1)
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
  // The page can be turned meanwhile: the ticks there are another action's.
  const asked = picked.value.map((x) => x.id)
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
  // Ticked rows that needed no request are done too; ticks elsewhere, or that a cancelled run did not reach, stay.
  else if (!stopping.value) for (const id of asked) selected.value.delete(id)
  await moveFocus()
}

function ask() {
  asking.value = true
}

function confirmed() {
  const rows = [...picked.value]
  void run(rows, props.remove)
}
</script>

<style scoped>
.bulk-root:focus {
  outline: none;
}
</style>
