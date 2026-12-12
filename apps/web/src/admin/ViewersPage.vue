<template>
  <!-- 觀眾清單: every viewer with their roles and totals. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <template #actions>
      <Button :label="t('viewers.history')" icon="pi pi-history" severity="secondary" disabled />
      <Button :label="t('viewers.sync')" icon="pi pi-refresh" disabled />
    </template>
    <form class="filters" :aria-label="t('viewers.search')" @submit.prevent>
      <div class="field grow">
        <label for="vw-name">{{ t('viewers.viewer') }}</label>
        <InputText id="vw-name" :placeholder="t('viewers.viewerHint')" autocomplete="off" />
      </div>
      <div class="field">
        <label for="vw-role">{{ t('viewers.role') }}</label>
        <Select v-model="role" input-id="vw-role" :aria-label="t('viewers.role')" :options="ROLES" :option-label="(r: string) => t(`viewers.roles.${r}`)" />
      </div>
      <div class="buttons">
        <Button type="submit" :label="t('viewers.searchButton')" icon="pi pi-search" disabled />
      </div>
    </form>
    <div class="tbl-wrap">
      <table v-if="preview" class="table">
        <thead>
          <tr>
            <th scope="col">{{ t('viewers.viewer') }}</th>
            <th scope="col">{{ t('viewers.role') }}</th>
            <th scope="col" class="num">{{ t('viewers.checkins') }}</th>
            <th scope="col" class="num">{{ t('viewers.guessed') }}</th>
            <th scope="col">{{ t('viewers.lastSeen') }}</th>
            <th scope="col"><span class="sr-only">{{ t('viewers.details') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="v in preview.viewers" :key="v.login">
            <td :data-label="t('viewers.viewer')">
              <b>{{ v.name }}</b> <span v-if="v.login !== v.name" class="muted">{{ v.login }}</span>
            </td>
            <td :data-label="t('viewers.role')"><Tag v-for="r in v.roles" :key="r" :value="r" severity="secondary" class="role" /></td>
            <td :data-label="t('viewers.checkins')" class="num">{{ v.checkins }}</td>
            <td :data-label="t('viewers.guessed')" class="num">{{ v.guessed }}</td>
            <td :data-label="t('viewers.lastSeen')" class="muted">{{ v.lastSeen }}</td>
            <td class="end"><Button :label="t('viewers.details')" text size="small" disabled /></td>
          </tr>
        </tbody>
      </table>
      <div v-else class="empty"><i class="pi pi-users" aria-hidden="true"></i><b>{{ t('viewers.empty') }}</b></div>
      <div v-if="preview" class="tbl-foot">
        <span class="note">{{ t('viewers.page', { n: preview.viewerPages }) }}</span>
        <span>
          <Button :label="t('viewers.previous')" text size="small" disabled />
          <Button :label="t('viewers.next')" text size="small" disabled />
        </span>
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'

const ROLES = ['all', 'subscriber', 'moderator', 'vip']

const { t } = useI18n()
const role = ref('all')
const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))
</script>

<style scoped>
.end {
  text-align: end;
}

.muted {
  color: var(--p-text-muted-color);
}

.role + .role {
  margin-inline-start: 0.25rem;
}
</style>
