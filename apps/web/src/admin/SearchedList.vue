<template>
  <!-- A list that is drawn whole (its table pins its column names) with a search box once it is long, in its heading
       row. `skip` adds a link over it that moves keyboard focus past the rows. ShownList is the one that also caps. -->
  <div v-if="$slots.head || $slots.action || searchable" class="searched-head" :class="headClass">
    <slot name="head" />
    <InputText
      v-if="searchable"
      v-model="query"
      class="searched-box"
      type="search"
      :placeholder="label"
      :aria-label="label"
      autocomplete="off"
    />
    <div v-if="$slots.action" class="searched-action"><slot name="action" /></div>
  </div>
  <a v-if="skippable" class="skip-list" :href="`#${endId}`" @click.prevent="end?.focus()">{{ t('shownList.skip') }}</a>
  <slot :items="shown" />
  <p v-if="needle && !shown.length" class="searched-none" role="status">{{ t('shownList.none') }}</p>
  <span v-if="skippable" :id="endId" ref="end" class="sr-only" tabindex="-1">{{ t('shownList.end') }}</span>
</template>

<script setup lang="ts" generic="T">
import InputText from 'openvue/inputtext'
import { computed, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'

const SEARCH_ABOVE = 15

const props = defineProps<{
  items: readonly T[]
  /** The search box's name and placeholder. */
  label: string
  /** What the search reads of an item. */
  text: (item: T) => string
  headClass?: string
  skip?: boolean
}>()
defineSlots<{ head?: () => unknown; action?: () => unknown; default: (props: { items: T[] }) => unknown }>()
const { t } = useI18n()

const query = ref('')
const end = ref<HTMLElement>()
const endId = useId()
const needle = computed(() => query.value.trim().toLowerCase())
// The box stays while it holds text, also when deletions take the list under the threshold.
const searchable = computed(() => props.items.length > SEARCH_ABOVE || !!query.value)
const shown = computed(() =>
  needle.value ? props.items.filter((i) => props.text(i).toLowerCase().includes(needle.value)) : [...props.items],
)
const skippable = computed(() => props.skip && shown.value.length > SEARCH_ABOVE)

defineExpose({
  /** Clears the search, so an item just added is drawn. */
  reveal() {
    query.value = ''
  },
})
</script>

<style scoped>
.searched-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
}

.searched-head:not(.tbl-top) {
  margin-bottom: 0.75rem;
}

.searched-box {
  width: 16rem;
  max-width: 100%;
  margin-left: auto;
}

.searched-action {
  margin-left: auto;
}

.searched-box + .searched-action {
  margin-left: 0;
}

.searched-none {
  margin: 0;
  padding: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  text-align: center;
}

/* Out of sight until it has the keyboard focus. */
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
