<template>
  <section v-show="shown" aria-labelledby="debug">
    <h2 id="debug" tabindex="-1">{{ t('settings.menu.debug') }}</h2>
    <TroubleshootPanel v-if="shown" />
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import TroubleshootPanel from './TroubleshootPanel.vue'

// Settings › debug: the panel mounts only while the section is open.
defineProps<{ shown: boolean }>()
const { t } = useI18n()
</script>
