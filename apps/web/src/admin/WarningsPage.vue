<template>
  <!-- 警語: the warnings overlay's checks and settings. -->
  <FullPage tile="screen-tools" overlay="warnings" :intro="t('screenTools.warnings.intro')" :status="warningsOn ? t('screenTools.warnings.status', { n: warningsOn }) : undefined">
    <WarningSettings :warnings="live.warnings" :inputs="live.obsState?.inputs ?? []" />
  </FullPage>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import WarningSettings from './WarningSettings.vue'

const { t } = useI18n()
const live = useLiveEvents()
// The header: how many of the three warnings are on.
const warningsOn = computed(() => {
  const w = live.value.warnings
  return w ? [w.chatOverlay, w.mic, w.twitch].filter(Boolean).length : 0
})
</script>
