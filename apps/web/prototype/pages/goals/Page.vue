<template>
  <!-- 目標: Twitch goals or the streamer's own, on screen. Drawn ahead of its backend (dev mode only). -->
  <FullPage :intro="t('goals.summary')" overlay="goals">
    <!-- Not built yet: greyed and unclickable. -->
    <template #actions>
      <Button :label="t('goals.add')" icon="pi pi-plus" disabled />
    </template>
    <div class="goals">
      <ShownList v-if="preview" v-slot="{ items }" more :items="preview.goals" :label="t('goals.search')" :text="(g) => g.name">
      <ul class="list">
        <li v-for="g in items" :key="g.name">
          <span class="grow">
            <b>{{ g.name }}</b>
            <span class="bar-line">
              <ProgressBar :value="Math.round((g.now / g.target) * 100)" :show-value="false" :aria-label="t('goals.progress', { name: g.name, shown: g.shown })" />
              <b class="shown">{{ g.shown }}</b>
            </span>
            <span class="muted">{{ g.note }}</span>
          </span>
        </li>
      </ul>
      </ShownList>
      <div v-else class="empty"><i class="pi pi-flag" aria-hidden="true"></i><b>{{ t('goals.empty') }}</b></div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ProgressBar from 'openvue/progressbar'
import { shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from '../../../src/admin/FullPage.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { grow, name } from '../../many'

const { t } = useI18n()
const preview = shallowRef<typeof import('../../../src/admin/preview/scene')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('../../../src/admin/preview/scene').then((m) => (preview.value = { ...m, goals: grow(m.goals, Infinity, (i) => ({ name: name(i), now: i, target: 40, shown: `${i} / 40`, note: '自己設定' })) }))
</script>

<style scoped>
.list {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(15rem, 100%), 1fr));
  gap: 1rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.list > li {
  display: flex;
  align-items: center;
  padding: 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.list .grow {
  display: grid;
  flex: 1 1 16rem;
  gap: 0.25rem;
  min-width: 0;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.list > li:nth-child(2) :deep(.p-progressbar-value) {
  background: var(--p-yellow-400);
}

.bar-line {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 0.625rem;
  font-size: 0.875rem;
}

.shown {
  min-width: 4rem;
  text-align: end;
  font-variant-numeric: tabular-nums;
}

.list :deep(.p-progressbar) {
  height: 0.5rem;
}
.goals {
  max-width: 72rem;
}

@media (max-width: 600px) {
  .list {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
