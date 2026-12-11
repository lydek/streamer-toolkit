<template>
  <!-- How every built-in overlay looks (theme, text size), chosen apart from the admin UI's look. -->
  <FullPage :status="live.appearance ? t('screenTools.appearance.status', { theme: t(`screenTools.appearance.themes.${live.appearance.theme}`) }) : undefined">
    <section aria-labelledby="appearance-heading">
      <h2 id="appearance-heading" class="sr-only">{{ t('screenTools.appearance.heading') }}</h2>
      <AppearanceSettings :appearance="live.appearance" />
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import AppearanceSettings from '../../../src/admin/AppearanceSettings.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { useLiveEvents } from '../../../src/admin/liveState'

const { t } = useI18n()
const live = useLiveEvents()
</script>

<style scoped>
/* Wide enough for the three theme tiles side by side. */
:deep(.form-panel.fit) {
  max-width: 46rem;
}

/* As the single-file prototype, a narrow window puts each label over its field. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}
</style>
