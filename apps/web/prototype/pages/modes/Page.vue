<template>
  <!-- 模式: one switch for the scene, sound, rewards and chat of a part of the stream. -->
  <!-- Its own notice: only applying waits for OBS. -->
  <FullPage without-obs :status="t('modes.summary')">
    <section class="modes" aria-labelledby="modes-heading">
      <p v-if="down" class="banner error page" role="status">
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('modes.obsDown') }}</span>
        <RouterLink to="/settings/connections#obs" class="p-button p-button-sm p-button-secondary">{{ t('modes.connect') }}</RouterLink>
      </p>
      <div class="head">
        <h3 id="modes-heading" class="sr-only">{{ t('pages.modes.name') }}</h3>
        <Button :label="t('modes.fromObs')" icon="pi pi-camera" severity="secondary" :disabled="down" @click="dialog?.open('obs')" />
        <Button :label="t('modes.add')" icon="pi pi-plus" :disabled="down" @click="dialog?.open()" />
      </div>
      <ul v-if="modes.list.length" class="grid">
        <li v-for="m in modes.list" :key="m.name" :class="{ on: m.name === modes.active }">
          <div class="top">
            <i :class="m.icon" aria-hidden="true"></i><b>{{ m.name }}</b>
            <Tag v-if="m.name === modes.active" :value="t('modes.inUse')" severity="success" />
          </div>
          <ul>
            <li v-for="l in m.lines" :key="l">{{ l }}</li>
            <li v-if="m.missing">{{ t('modes.missingSource', { name: m.missing }) }} <Tag :value="t('modes.gone')" severity="warn" /></li>
          </ul>
          <div class="act">
            <Button :label="t('modes.apply')" size="small" :disabled="down" @click="apply(m)" />
            <Button :label="t('modes.edit')" text size="small" :aria-label="t('modes.editOf', { name: m.name })" @click="dialog?.open(m)" />
          </div>
        </li>
      </ul>
      <div v-else class="empty"><i class="pi pi-sliders-v" aria-hidden="true"></i><b>{{ t('modes.empty') }}</b></div>
    </section>
    <ModeDialog ref="dialog" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Tag from 'openvue/tag'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from '../../../src/admin/FullPage.vue'
import { obsConnected } from '../../../src/admin/status'
import { successToast, warnToast } from '../../../src/admin/toasts'
import ModeDialog from './ModeDialog.vue'
import { type Mode, modes } from './modes'

const { t } = useI18n()
const toast = useToast()
const down = computed(() => obsConnected.value === false)
const dialog = ref<InstanceType<typeof ModeDialog>>()
function apply(m: Mode) {
  modes.active = m.name
  toast.add(m.missing ? warnToast(t('modes.appliedMissing', { name: m.name, source: m.missing })) : successToast(t('modes.applied', { name: m.name })))
}
</script>

<style scoped>
.modes {
  max-width: 72rem;
}

.head {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(17rem, 100%), 1fr));
  gap: 0.75rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (max-width: 600px) {
  .head {
    justify-content: flex-start;
  }

  .grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

.grid > li {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.875rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-content-background);
}

.grid > li.on {
  border-color: var(--p-green-400);
}

.top,
.act {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.grid ul {
  flex: 1;
  margin: 0;
  padding-inline-start: 1.1rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
