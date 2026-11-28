<template>
  <!-- 感謝名單: who to thank this stream, by kind. Drawn ahead of its backend (dev mode only). -->
  <FullPage :status="preview ? t('credits.total', { n: preview.creditsTotal }) : undefined">
    <template #actions>
      <Button :label="t('credits.playThanks')" icon="pi pi-play" severity="secondary" disabled />
      <Button :label="t('credits.playEnd')" icon="pi pi-play" disabled />
    </template>
    <div class="credits">
      <div class="kinds">
        <section v-for="k in KINDS" :key="k" class="tbl-wrap" :aria-labelledby="`credits-${k}`">
          <h3 :id="`credits-${k}`" class="tbl-head">
            {{ t(`credits.kinds.${k}`) }} <span v-if="preview" class="count">{{ preview.credits[k].count }}</span>
          </h3>
          <p v-if="preview" class="names">{{ preview.credits[k].names }}</p>
          <p v-else class="empty-cell">{{ t('credits.none') }}</p>
        </section>
      </div>
      <p class="note">
        {{ t('credits.backgrounds') }}
        <Button :label="t('credits.manageBackgrounds')" text size="small" disabled />
      </p>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import { shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'

const KINDS = ['raids', 'subs', 'bits', 'follows', 'redemptions', 'songs', 'chatters']

const { t } = useI18n()
const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))
</script>

<style scoped>
.count {
  margin-inline-start: 0.375rem;
  color: var(--p-text-muted-color);
  font-weight: normal;
}

.names {
  margin: 0;
  padding: 0.5rem 0.75rem 0.75rem;
}

.credits {
  max-width: 72rem;
}

.kinds {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(16rem, 100%), 1fr));
  gap: 1rem;
}

.kinds .tbl-wrap {
  margin-top: 0;
}

.note {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
