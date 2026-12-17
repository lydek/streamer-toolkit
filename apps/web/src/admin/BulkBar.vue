<!-- Above a table while rows are ticked: how many, and deleting them all after a second press. -->
<template>
  <div v-if="count" ref="root" class="bulk" role="group" :aria-label="t('bulk.selected', { n: count })">
    <span role="status">{{ t('bulk.selected', { n: count }) }}</span>
    <template v-if="asking">
      <Button :label="t('bulk.cancel')" icon="pi pi-times" text size="small" :disabled="busy" @click="cancel" />
      <Button ref="confirmButton" :label="t('bulk.confirm', { n: count })" icon="pi pi-trash" severity="danger" size="small" :disabled="busy" data-bulk-confirm @click="confirm" />
    </template>
    <template v-else>
      <!-- A narrow page has no column headings, so no select-all there. -->
      <Button v-if="!all" :label="t('bulk.all')" text size="small" @click="emit('all')" />
      <Button :label="t('bulk.clear')" text size="small" @click="emit('clear')" />
      <Button :label="t('bulk.delete')" icon="pi pi-trash" severity="danger" text size="small" data-bulk-delete @click="ask" />
    </template>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

const props = defineProps<{ count: number; all: boolean; busy: boolean }>()
const emit = defineEmits<{ all: []; clear: []; delete: [] }>()
const { t } = useI18n()

const asking = ref(false)
const confirmButton = ref<{ $el: HTMLElement }>()
const root = ref<HTMLElement>()
// Another set of rows is another question.
watch(() => props.count, () => (asking.value = false))

async function cancel() {
  asking.value = false
  await nextTick()
  root.value?.querySelector<HTMLElement>('[data-bulk-delete]')?.focus()
}
async function ask() {
  asking.value = true
  await nextTick()
  confirmButton.value?.$el.focus()
}
function confirm() {
  asking.value = false
  emit('delete')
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
