<template>
  <!-- 模式: one switch for the scene, sound, rewards and chat of a part of the stream. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <section class="tbl-wrap modes" aria-labelledby="modes-heading">
      <div class="tbl-top">
        <h3 id="modes-heading" class="tbl-head">{{ t('pages.modes.name') }}</h3>
        <Button :label="t('modes.fromObs')" icon="pi pi-plus" severity="secondary" disabled />
      </div>
      <ul v-if="preview" class="list">
        <li v-for="m in preview.modes" :key="m.name">
          <span class="grow">
            <span><b>{{ m.name }}</b> <Tag v-if="m.active" :value="t('modes.inUse')" severity="success" /></span>
            <span v-for="l in m.lines" :key="l" class="muted">{{ l }}</span>
          </span>
          <Button v-if="!m.active" :label="t('modes.apply')" size="small" disabled />
          <Button :label="t('modes.edit')" text size="small" disabled />
        </li>
      </ul>
      <div v-else class="empty"><i class="pi pi-sliders-v" aria-hidden="true"></i><b>{{ t('modes.empty') }}</b></div>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Tag from 'openvue/tag'
import { shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'

const { t } = useI18n()
const preview = shallowRef<typeof import('./preview/scene')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/scene').then((m) => (preview.value = m))
</script>

<style scoped>
.list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.list > li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  padding: 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.list .grow {
  display: grid;
  flex: 1 1 16rem;
  gap: 0.25rem;
  min-width: 0;
}

.muted {
  color: var(--p-text-muted-color);
}

.modes {
  max-width: 72rem;
}
</style>
