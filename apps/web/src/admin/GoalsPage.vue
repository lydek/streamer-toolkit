<template>
  <!-- 目標: Twitch goals or the streamer's own, on screen. Drawn ahead of its backend (dev mode only). -->
  <FullPage :intro="t('goals.summary')">
    <div class="tbl-wrap goals">
      <ul v-if="preview" class="list">
        <li v-for="g in preview.goals" :key="g.name">
          <span class="grow">
            <span class="goal-head"><b>{{ g.name }}</b><span>{{ g.shown }}</span></span>
            <ProgressBar :value="Math.round((g.now / g.target) * 100)" :show-value="false" :aria-label="t('goals.progress', { name: g.name, shown: g.shown })" />
            <span class="muted">{{ g.note }}</span>
          </span>
        </li>
      </ul>
      <div v-else class="empty"><i class="pi pi-flag" aria-hidden="true"></i><b>{{ t('goals.empty') }}</b></div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import ProgressBar from 'openvue/progressbar'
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

.list > li:first-child {
  border-top: 0;
}

.goal-head {
  display: flex;
  justify-content: space-between;
  gap: 1rem;
}

.goal-head :last-child {
  font-variant-numeric: tabular-nums;
}

.list :deep(.p-progressbar) {
  height: 0.5rem;
}
.goals {
  max-width: 72rem;
}
</style>
