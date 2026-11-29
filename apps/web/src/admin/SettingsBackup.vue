<template>
  <section v-show="shown" aria-labelledby="backup">
    <h2 id="backup" tabindex="-1">{{ t('settings.backup') }}</h2>
    <RecordRetention />
    <BackupRestore />
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import BackupRestore from './BackupRestore.vue'
import RecordRetention from './RecordRetention.vue'

defineProps<{ shown: boolean }>()
const { t } = useI18n()
</script>

<style scoped>
/* Panels of one section, one under another. */
.form-panel + .form-panel {
  margin-top: 1rem;
}
</style>
