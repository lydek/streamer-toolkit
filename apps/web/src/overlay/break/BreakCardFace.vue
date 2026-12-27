<template>
  <div class="face">
    <i class="moon" aria-hidden="true"></i>
    <b v-if="text">{{ text }}</b>
    <slot />
  </div>
</template>

<script setup lang="ts">
/*
 * The break card as OBS shows it, drawn by the overlay and by the settings page's preview, so the two cannot differ.
 * The slot is the countdown or the end text. Whoever draws it sets `--u`, one pixel of the 1920 px wide canvas, and
 * centers it; the theme's variables are in ../appearance.ts.
 */
defineProps<{ text: string }>()
</script>

<style scoped>
.face {
  display: grid;
  justify-items: center;
  gap: calc(var(--u) * 12);
  box-sizing: border-box;
  /* A long text wraps inside the picture. */
  max-width: 80%;
  padding: calc(var(--u) * 38) calc(var(--u) * 77);
  border-radius: calc(var(--u) * 29);
  background: var(--ov-bg, rgb(0 0 0 / 70%));
  color: var(--ov-fg, #fff);
  font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif;
  font-size: calc(var(--u) * 61 * var(--ov-scale, 1));
  line-height: 1.3;
  text-align: center;
  overflow-wrap: anywhere;
}

/* A crescent: overlays load no icon font. */
.moon {
  width: 1.1em;
  height: 1.1em;
  border-radius: 50%;
  box-shadow: inset 0.32em -0.14em 0 0 var(--ov-accent, #facc15);
}

.face > :slotted(*) {
  font-size: 1.875em;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
</style>
