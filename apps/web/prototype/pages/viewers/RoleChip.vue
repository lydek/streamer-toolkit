<template>
  <!-- A role beside a name (prototype .role). A picked colour only goes on the ring and the dot, so any colour keeps the text readable;
       a grey outer line keeps a colour close to the page's own visible. -->
  <span class="role" :class="kind" :style="color ? { '--rc': color, color: 'var(--p-text-color)' } : undefined"><span class="name" :title="name">{{ name }}</span><slot /></span>
</template>

<script setup lang="ts">
defineProps<{ name: string; kind?: 'broadcaster' | 'subscriber' | 'moderator' | 'vip' | 'test'; color?: string }>()
</script>

<style scoped>
.role {
  --rc: var(--p-text-muted-color);
  --edge: color-mix(in srgb, var(--p-text-color) 30%, transparent);
  display: inline-flex;
  align-items: center;
  justify-self: start;
  min-width: 0;
  max-width: 100%;
  gap: 0.25rem;
  padding: 0 0.5rem 0 0.375rem;
  border-radius: 999px;
  box-shadow:
    inset 0 0 0 2px var(--rc),
    0 0 0 1px var(--edge);
  color: color-mix(in srgb, var(--rc) 60%, var(--p-text-color));
  font-size: 0.75rem;
}

.name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.role::before {
  content: '';
  flex: none;
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--rc);
  box-shadow: 0 0 0 1px var(--edge);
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
