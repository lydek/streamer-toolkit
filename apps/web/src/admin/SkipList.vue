<template>
  <!-- A link over a long list that moves keyboard focus past its rows; out of sight until it has the focus. -->
  <a v-if="long" class="skip-list" :href="`#${endId}`" @click.prevent="end?.focus()">{{ t('shownList.skip') }}</a>
  <slot />
  <span v-if="long" :id="endId" ref="end" class="sr-only" tabindex="-1">{{ t('shownList.end') }}</span>
</template>

<script lang="ts">
/** Rows past which a list gets the skip link, and the search box of ShownList. */
export const LONG_LIST = 15
</script>

<script setup lang="ts">
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'

/** How many rows the list draws; past LONG_LIST it gets the link. */
const props = defineProps<{ rows: number }>()
const long = computed(() => props.rows > LONG_LIST)
const { t } = useI18n()
const endId = useId()
const end = ref<HTMLElement>()
</script>

<style scoped>
.skip-list {
  display: table;
  margin: 0.5rem 0.75rem 0;
}

.skip-list:not(:focus) {
  position: absolute;
  width: 1px;
  height: 1px;
  margin: 0;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}
</style>
