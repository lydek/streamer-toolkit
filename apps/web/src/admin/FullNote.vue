<template>
  <!-- Says when the field in the slot takes no more: the browser only swallows the keys, and an insert that does not
       fit does nothing. -->
  <div class="full-note" @field-full="refuse">
    <slot />
    <small class="full" role="status">{{ full ? t('varInput.full', { max }) : '' }}</small>
  </div>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'

/** `value`: the field's model. */
const props = defineProps<{ value: string; max: number }>()
const { t } = useI18n()
const refused = ref(false)
const full = computed(() => refused.value || props.value.length >= props.max)
watch(() => props.value, () => (refused.value = false))

/** `preventDefault` tells the sender that it has been said. */
function refuse(e: Event) {
  e.preventDefault()
  refused.value = true
}
</script>

<style scoped>
.full-note {
  display: grid;
  grid-template-rows: minmax(0, 1fr);
  min-width: 0;
}

.full {
  color: var(--p-text-muted-color);
}

.full:empty {
  display: none;
}
</style>
