<template>
  <!-- 自訂身分組: the streamer's own viewer groups. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <div class="tbl-wrap roles">
      <table v-if="preview" class="table">
        <thead>
          <tr>
            <th scope="col">{{ t('viewers.groups.name') }}</th>
            <th scope="col">{{ t('viewers.groups.color') }}</th>
            <th scope="col" class="num">{{ t('viewers.groups.count') }}</th>
            <th scope="col">{{ t('viewers.groups.inChat') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="g in preview.groups" :key="g.name">
            <td :data-label="t('viewers.groups.name')"><b>{{ g.name }}</b></td>
            <td :data-label="t('viewers.groups.color')"><span class="swatch" :style="{ background: g.color }" aria-hidden="true"></span>{{ g.color }}</td>
            <td :data-label="t('viewers.groups.count')" class="num">{{ g.count }}</td>
            <td :data-label="t('viewers.groups.inChat')"><ToggleSwitch :model-value="g.inChat" disabled :aria-label="`${t('viewers.groups.inChat')}：${g.name}`" /></td>
          </tr>
        </tbody>
      </table>
      <div v-else class="empty"><i class="pi pi-tags" aria-hidden="true"></i><b>{{ t('viewers.groups.empty') }}</b></div>
      <div class="tbl-foot">
        <span class="note">{{ t('viewers.groups.note') }}</span>
        <Button :label="t('viewers.groups.add')" icon="pi pi-plus" text disabled />
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ToggleSwitch from 'openvue/toggleswitch'
import { shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'

const { t } = useI18n()
const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))
</script>

<style scoped>
.swatch {
  display: inline-block;
  width: 0.75rem;
  height: 0.75rem;
  margin-inline-end: 0.5rem;
  border-radius: 50%;
  vertical-align: -0.0625rem;
}

.roles {
  max-width: 52rem;
}
</style>
