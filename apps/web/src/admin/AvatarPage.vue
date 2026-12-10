<template>
  <!-- 虛擬形象 › 3D 形象: the VTuber Plus connection and its faces. Interactions and VSeeFace are not built yet (grey);
       the interaction examples show in dev mode only. -->
  <FullPage :status="status?.connected ? t('avatar.current', { face: t(`avatar.face.${status.expression}`) }) : undefined">
    <div class="avatar">
      <div class="apps">
        <section class="tbl-wrap" aria-labelledby="av-vtuberPlus">
          <div class="tbl-top">
            <h3 id="av-vtuberPlus" class="tbl-head">{{ t('avatar.apps.vtuberPlus') }}</h3>
            <RouterLink to="/settings/connections#vtuber-plus" class="p-button p-button-sm p-button-secondary">{{ t('avatar.setup') }}</RouterLink>
          </div>
          <p class="empty-cell">
            {{ status?.connected ? t('avatar.connected', { url: `ws://${status.address}/vtplus` }) : t('avatar.notConnected') }}
          </p>
        </section>
        <section class="tbl-wrap" aria-labelledby="av-vseeface">
          <div class="tbl-top">
            <h3 id="av-vseeface" class="tbl-head">{{ t('avatar.apps.vseeface') }}</h3>
            <Button :label="t('avatar.setup')" severity="secondary" size="small" disabled />
          </div>
        </section>
      </div>

      <section class="tbl-wrap" aria-labelledby="av-faces">
        <h3 id="av-faces" class="tbl-head">{{ t('avatar.faces') }}</h3>
        <div class="faces">
          <Button
            v-for="f in FACES"
            :key="f"
            :label="t(`avatar.face.${f}`)"
            :severity="status?.expression === f ? undefined : 'secondary'"
            :aria-pressed="status?.expression === f"
            :disabled="!status?.connected"
            @click="express(f)"
          />
        </div>
      </section>

      <section class="tbl-wrap" aria-labelledby="av-items">
        <h3 id="av-items" class="tbl-head">{{ t('avatar.items') }}</h3>
        <table v-if="preview" class="table">
          <thead>
            <tr>
              <th scope="col">{{ t('avatar.itemName') }}</th>
              <th scope="col">{{ t('avatar.itemAction') }}</th>
              <th scope="col">{{ t('avatar.itemObject') }}</th>
              <th scope="col" class="num">{{ t('avatar.itemCount') }}</th>
              <th scope="col"><span class="sr-only">{{ t('avatar.test') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="i in preview.avatarItems" :key="i.name">
              <td :data-label="t('avatar.itemName')">{{ i.name }}</td>
              <td :data-label="t('avatar.itemAction')"><code>{{ i.action }}</code></td>
              <td :data-label="t('avatar.itemObject')">{{ i.item }}</td>
              <td :data-label="t('avatar.itemCount')" class="num">{{ i.count }}</td>
              <td class="end"><Button :label="t('avatar.test')" text size="small" disabled /></td>
            </tr>
          </tbody>
        </table>
        <div v-else class="empty"><i class="pi pi-face-smile" aria-hidden="true"></i><b>{{ t('avatar.noItems') }}</b></div>
        <div class="tbl-foot">
          <span class="note">{{ t('avatar.itemsNote') }}</span>
          <Button :label="t('avatar.addItem')" icon="pi pi-plus" text disabled />
        </div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import { errorToast } from './toasts'

const FACES: Schemas['Expression'][] = ['joy', 'angry', 'sorrow', 'fun', 'surprised', 'neutral']

const { t } = useI18n()
const live = useLiveEvents()
const status = computed(() => live.value.avatar)
const toast = useToast()
// The page follows the face from `avatar.status`; a refusal (VTuber Plus just closed) shows as a toast.
async function express(expression: Schemas['Expression']) {
  try {
    await api(client.PUT('/api/admin/vtuber-plus/expression', { body: { expression } }))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}
const preview = shallowRef<typeof import('./preview/scene')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/scene').then((m) => (preview.value = m))
</script>

<style scoped>
.end {
  text-align: end;
}

.avatar {
  display: grid;
  gap: 1rem;
  max-width: 90rem;
}

.avatar .tbl-wrap {
  margin-top: 0;
}

.apps {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
}

.faces {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  padding: 0.75rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
