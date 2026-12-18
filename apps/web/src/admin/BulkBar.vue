<!-- Above a table while rows are ticked, on screen or not: how many, and deleting the ones on screen once a dialog
     confirms it. While that runs, how far it is and a way to stop it. -->
<template>
  <div v-if="count || away || progress" ref="root" class="bulk" role="group" :aria-label="summary">
    <template v-if="progress">
      <span role="status">{{ t('bulk.progress', progress) }}</span>
      <Button ref="stopButton" :label="t('bulk.cancel')" icon="pi pi-times" text size="small" data-bulk-stop @click="emit('stop')" />
    </template>
    <template v-else>
      <span role="status">{{ summary }}</span>
      <!-- A narrow page has no column headings, so no select-all there. -->
      <Button v-if="!all" :label="t('bulk.all')" text size="small" @click="selectAll" />
      <Button :label="t('bulk.clear')" text size="small" data-bulk-clear @click="emit('clear')" />
      <Button :label="t('bulk.delete')" icon="pi pi-trash" severity="danger" text size="small" :disabled="!count" data-bulk-delete @click="ask" />
    </template>
  </div>
  <BulkConfirm
    v-model:asking="asking"
    :title="t('bulk.confirm', { n: count })"
    :confirm-label="t('bulk.delete')"
    :cancel-label="t('bulk.cancel')"
    @confirm="emit('delete')"
  />
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import BulkConfirm from './BulkConfirm.vue'

/**
 * `count`: ticked rows on screen. `away`: ticked rows that are not. `ticks`: which rows are ticked, to tell another set of
 * the same size. `progress`: set while the delete runs.
 */
const props = defineProps<{ count: number; away: number; ticks: string; all: boolean; progress?: { done: number; total: number } }>()
const emit = defineEmits<{ all: []; clear: []; delete: []; stop: [] }>()
const { t } = useI18n()

const summary = computed(() =>
  props.away ? t('bulk.selectedAway', { n: props.count + props.away, m: props.away }) : t('bulk.selected', { n: props.count }),
)
const asking = ref(false)
const stopButton = ref<{ $el: HTMLElement }>()
const root = ref<HTMLElement>()
// Another set of rows is another question.
watch(() => [props.count, props.away, props.ticks], () => (asking.value = false))
// The pressed button is gone: the focus goes to the way out.
watch(
  () => !!props.progress,
  async (running) => {
    if (!running) return
    await nextTick()
    stopButton.value?.$el.focus()
  },
)

// The pressed button is gone once every row is ticked: the focus goes to the next one.
async function selectAll() {
  emit('all')
  await nextTick()
  root.value?.querySelector<HTMLElement>('[data-bulk-clear]')?.focus()
}
function ask() {
  asking.value = true
}
</script>

<style scoped>
.bulk {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.5rem 0.75rem;
  font-size: 0.875rem;
}

.bulk > span {
  margin-right: auto;
}
</style>
