<template>
  <!-- A role beside a name (prototype .role). A picked colour only goes on the border, so any colour stays readable. -->
  <span class="role" :class="kind" :style="color ? { '--rc': color, color: 'var(--p-text-color)' } : undefined">{{ name }}<slot /></span>
</template>

<script setup lang="ts">
defineProps<{ name: string; kind?: 'broadcaster' | 'subscriber' | 'moderator' | 'vip' | 'test'; color?: string }>()
</script>

<style scoped>
.role {
  --rc: var(--p-text-muted-color);
  display: inline-flex;
  align-items: center;
  justify-self: start;
  gap: 0.25rem;
  padding: 0 0.5rem;
  border-radius: 999px;
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--rc) 55%, transparent);
  color: color-mix(in srgb, var(--rc) 60%, var(--p-text-color));
  font-size: 0.75rem;
}

.broadcaster {
  --rc: var(--p-red-500);
}

.subscriber {
  --rc: var(--p-primary-color);
}

.moderator {
  --rc: var(--p-green-500);
}

.vip {
  --rc: var(--p-pink-500);
}
</style>
