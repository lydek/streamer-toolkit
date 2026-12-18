<template>
  <AppDrawer id="counter" :title="title" full-page="/counters">
    <template #actions>
      <ObsStatusLink overlay="/overlay/counter/" />
      <DrawerNotice />
    </template>
    <template #now>
      <p v-if="!counters">{{ t('app.loading') }}</p>
      <p v-else-if="!counters.length">{{ t('counter.empty') }}</p>
      <ul v-else class="counter-list">
        <li v-for="c in counters.slice(0, DRAWER_ROWS)" :key="c.id">
          <span>{{ c.name }}</span>
          <output class="counter-value">{{ c.value }}</output>
          <Button icon="pi pi-minus" :aria-label="t('counter.minusOneFor', { name: c.name })" severity="secondary" @click="stepCounter(c.id, -1).catch(failed)" />
          <Button icon="pi pi-plus" :aria-label="t('app.labelled', { label: t('counter.plusOne'), value: c.name })" severity="secondary" @click="stepCounter(c.id, 1).catch(failed)" />
        </li>
      </ul>
      <DrawerMore v-if="counters" :total="counters.length" to="/counters" />
      <p v-if="command" class="hint">{{ t('appBar.drawer.counterHint', { command }) }}</p>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import DrawerMore from '../../../src/admin/DrawerMore.vue'
import { api, client } from '../../../src/admin/api'
import { DRAWER_ROWS, useDrawer } from '../../../src/admin/drawer'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import { stepCounter } from '../../../src/admin/counters'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import type { LiveState } from '../../../src/admin/liveState'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'

defineProps<{ title: string; counters?: LiveState['counters'] }>()
const { t } = useI18n()
const { failed } = useHomeDrawer()
const drawer = useDrawer()
// The first counter's chat command, for the example line.
const command = ref('')
watch(drawer.current, async (id) => {
  if (id === 'counter') command.value = await api(client.GET('/api/admin/counters')).then((list) => list.find((c) => c.command)?.command ?? '', () => '')
}, { immediate: true })
</script>

<style scoped>
.hint {
  color: var(--p-text-muted-color);
}

.counter-list {
  padding: 0;
  list-style: none;
}

.counter-list li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

/* A long name wraps; the step buttons keep their size (a touch target is at least 24px). */
.counter-list li > span {
  min-width: 0;
  overflow-wrap: anywhere;
}

.counter-list li :deep(.p-button) {
  flex-shrink: 0;
}

.counter-value {
  margin-inline-start: auto;
  font-size: 1.25rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
</style>
