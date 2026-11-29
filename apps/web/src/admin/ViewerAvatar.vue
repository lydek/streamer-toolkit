<template>
  <!-- A viewer's avatar: their Twitch image, else (none, or it fails to load) a circle with the first character of
       their name. Decorative: the name always shows beside it. Size it with --avatar-size. -->
  <img v-if="url && !failed" class="viewer-avatar" :src="url" alt="" @error="failed = true" />
  <span v-else class="viewer-avatar initial" :style="tint ? { background: tint } : undefined" aria-hidden="true"
    ><span class="letter">{{ initial }}</span></span
  >
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { avatarTint, firstChar } from './viewerAvatar'

const props = defineProps<{ name: string; url?: string; color?: string }>()

const failed = ref(false)
watch(
  () => props.url,
  () => (failed.value = false),
)
const initial = computed(() => firstChar(props.name))
const tint = computed(() => avatarTint(props.color))
</script>

<style scoped>
.viewer-avatar {
  flex: none;
  width: var(--avatar-size, 2rem);
  height: var(--avatar-size, 2rem);
  border-radius: 50%;
  object-fit: cover;
}

.initial {
  display: inline-grid;
  place-items: center;
  background: var(--p-surface-700);
  color: var(--p-surface-0);
  line-height: 1;
}

/* The letter is half the circle. Set here, not on the circle: an em size on the circle would then count from the
   smaller letter size and shrink the circle too. */
.letter {
  font-size: calc(var(--avatar-size, 2rem) * 0.5);
}
</style>
