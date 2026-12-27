<template>
  <!-- The song categories as switches: checked ones are open to requests. -->
  <div class="chips" role="group">
    <Button
      v-for="c in shown"
      :key="c.id"
      class="chip toggle"
      :label="counts ? t('songList.chip', { name: c.name, n: c.songs }) : c.name"
      :icon="c.requestable ? 'pi pi-check' : undefined"
      size="small"
      :severity="c.requestable ? undefined : 'secondary'"
      :outlined="!c.requestable"
      :aria-pressed="c.requestable"
      :data-category="c.id"
      @click="emit('toggle', c)"
    />
    <Button
      v-if="many"
      class="chip"
      :label="open ? t('songList.fewerCategories') : t('songList.moreCategories', { n: categories.length - FOLDED })"
      :icon="open ? 'pi pi-chevron-up' : 'pi pi-chevron-down'"
      size="small"
      severity="secondary"
      :aria-expanded="open"
      data-more-categories
      @click="open = !open"
    />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'

type Category = Schemas['CategoryView']
const props = defineProps<{
  categories: readonly Category[]
  /** With the number of songs in each. */
  counts?: boolean
}>()
const emit = defineEmits<{ toggle: [category: Category] }>()
const { t } = useI18n()

// Dozens of categories would push the rest of the page away: the first ones show, the others behind a button. A few
// more than that show at once, so the button never stands for only one or two.
const FOLDED = 10
const FOLD_OVER = 12
const open = ref(false)
const many = computed(() => props.categories.length > FOLD_OVER)
const shown = computed(() => (many.value && !open.value ? props.categories.slice(0, FOLDED) : props.categories))
</script>

<style scoped>
.chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

.chip {
  border-radius: 999px;
  padding-block: 0.25rem;
}

/* The same width lit or not, or the rows move at each press: both states keep the check's room, on both sides so the
   name stays where it is. */
.toggle {
  position: relative;
  padding-inline: 1.5rem;
}

.toggle :deep(.p-button-icon) {
  position: absolute;
  left: 0.375rem;
}
</style>
