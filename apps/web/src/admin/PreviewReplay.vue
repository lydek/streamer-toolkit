<template>
  <!-- Sits at the top right of a preview frame; the frame's wrapper is positioned. -->
  <button type="button" class="preview-replay" :aria-label="t('preview.replay')" :title="t('preview.replay')">
    <i class="pi pi-replay" aria-hidden="true"></i>
  </button>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.preview-replay {
  position: absolute;
  top: 0.375rem;
  right: 0.375rem;
  z-index: 1;
  display: grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  border: 0;
  border-radius: 6px;
  background: rgb(0 0 0 / 63%);
  color: #fff;
  font-size: 0.8125rem;
  cursor: pointer;
}

.preview-replay:hover {
  background: rgb(0 0 0 / 82%);
}

.preview-replay:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}
</style>
