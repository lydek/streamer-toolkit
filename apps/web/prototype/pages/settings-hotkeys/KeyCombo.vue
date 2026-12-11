<template>
  <span class="combo">
    <template v-for="(key, i) in combo.split('+')" :key="i"><template v-if="i"> + </template><kbd>{{ key }}</kbd></template>
  </span>
</template>

<script setup lang="ts">
defineProps<{ combo: string }>()
</script>

<style scoped>
/* As in the single-file prototype, a long combo wraps rather than squeezing its row. */
.combo {
  white-space: normal;
}

kbd {
  display: inline-block;
  min-width: 1.5rem;
  padding: 0.0625rem 0.375rem;
  border: 1px solid var(--p-surface-600);
  border-bottom-width: 2px;
  border-radius: 4px;
  background: var(--p-surface-800);
  font: 0.8125rem Consolas, monospace;
  text-align: center;
}
</style>
