<template>
  <AppDrawer id="redemption" :title="title" full-page="/redemptions">
    <template #now>
      <LoadFailed v-if="recent.state === 'failed'" :message="t('redemption.loadFailed')" @retry="onRetry" />
      <p v-else-if="recent.state === 'loading'">{{ t('app.loading') }}</p>
      <RedemptionList v-else-if="recent.state === 'ready'" :records="recent.items" :empty="t('redemption.empty')" />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import AppDrawer from './AppDrawer.vue'
import LoadFailed from './LoadFailed.vue'
import RedemptionList from './RedemptionList.vue'
import type { RedemptionRecord } from './redemptions'

defineProps<{ title: string; recent: { state: 'loading' | 'failed' } | { state: 'ready'; items: RedemptionRecord[] }; onRetry: () => unknown }>()
const { t } = useI18n()
</script>
