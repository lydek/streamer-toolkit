<template>
  <label class="nth"><span>{{ t('templateEditor.stage.nth') }}</span><input class="p-inputtext" type="number" min="1" :max="cardContent.slots" :value="stamped" :aria-label="t('templateEditor.stage.stampAt')" @change="pick" /><span>{{ t('templateEditor.stage.stamp') }}</span></label>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { cardContent } from './store'

const props = defineProps<{ stamped: number }>()
/** The stamp a new check-in puts down in a preview. */
const emit = defineEmits<{ pick: [number] }>()
const { t } = useI18n()

function pick(e: Event) {
  const input = e.target as HTMLInputElement
  const value = Math.round(Number(input.value))
  const typed = input.value !== '' && Number.isFinite(value)
  const next = typed ? Math.min(cardContent.slots, Math.max(1, value)) : props.stamped
  if (typed) emit('pick', next)
  // Show the clamped value, also in the field just typed in.
  input.value = String(next)
}
</script>

<style scoped>
.nth {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  white-space: nowrap;
}

.nth input {
  width: 4.5rem;
}
</style>
