<template>
  <ol>
    <li v-for="(a, i) in entries" :key="i">
      <time>{{ a.time }}</time>
      <span><b v-if="named">{{ a.who }}</b> {{ a.text }}</span>
      <span v-if="a.note" class="note">{{ a.note }}</span>
    </li>
  </ol>
</template>

<script setup lang="ts">
defineProps<{ entries: { time: string; who: string; text: string; note: string }[]; named?: boolean }>()
</script>

<style scoped>
ol {
  display: grid;
  gap: 0.375rem;
  margin: 0.375rem 0 0;
  padding: 0;
  font-size: 0.875rem;
  list-style: none;
  user-select: text;
}

li {
  display: grid;
  grid-template-columns: 6.5rem 1fr;
  gap: 0 0.75rem;
}

.note {
  grid-column: 2;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}
</style>
