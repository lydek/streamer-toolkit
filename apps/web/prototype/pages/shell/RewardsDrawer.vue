<template>
  <AppDrawer id="rewards" :title="title" full-page="/rewards">
    <template #actions>
      <DrawerNotice />
    </template>
    <template #now>
      <!-- On is open for redemption. Only the toolkit's own rewards can be paused; the Twitch dashboard's are read-only. -->
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <p v-else-if="!rewards">{{ t('app.loading') }}</p>
      <p v-else-if="!rewards.length">{{ t('rewards.empty') }}</p>
      <ul v-else :key="resets" class="rewards">
        <li v-for="r in rewards" :key="r.id" :data-reward="r.id">
          <span class="name">
            {{ r.title }} <span class="muted">{{ r.cost }}</span>
            <span v-if="r.is_enabled && r.is_paused" class="tag-pill">{{ t('rewards.pausedTag') }}</span>
          </span>
          <ToggleSwitch
            v-if="r.manageable"
            :model-value="r.is_enabled && !r.is_paused"
            :disabled="busy === r.id || !r.is_enabled"
            :aria-label="t('rewards.openLabel', { name: r.title })"
            @update:model-value="(open: boolean) => pause(r, !open)"
          />
          <span v-if="r.manageable && !r.is_enabled" class="muted">{{ t('rewards.off') }}</span>
          <span v-else-if="!r.manageable" class="muted">{{ t('rewards.dashboardOnly') }}</span>
        </li>
      </ul>
      <p v-if="rewards?.length" class="muted">{{ t('appBar.drawer.pauseHint') }}</p>
      <RouterLink :to="{ path: '/rewards', query: { new: '1' } }" class="add">
        <i class="pi pi-plus" aria-hidden="true"></i>{{ t('rewards.add') }}
      </RouterLink>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import ToggleSwitch from 'openvue/toggleswitch'
import { ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import { useDrawer } from '../../../src/admin/drawer'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import { keepFocusWhile } from '../../../src/admin/page'
import { latestOnly } from '../../../src/admin/latest'

defineProps<{ title: string }>()
/** A reward was paused or opened (or that was refused). */
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()
const { failed } = useHomeDrawer()
const drawer = useDrawer()
const rewards = shallowRef<Schemas['ChannelReward'][]>()
const loadFailed = ref('')
const busy = ref<string>()
keepFocusWhile(() => busy.value)
// A refused change redraws the switches from what Twitch saved.
const resets = ref(0)

const load = latestOnly(
  () => api(client.GET('/api/admin/rewards')),
  (list) => {
    rewards.value = list
    loadFailed.value = ''
  },
  // The same words as the full page (a missing Twitch permission included).
  (e) => (loadFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)),
)
// Read each time the drawer opens, so it matches Twitch.
watch(drawer.current, (id) => id === 'rewards' && void load(), { immediate: true })

async function pause(r: Schemas['ChannelReward'], is_paused: boolean) {
  busy.value = r.id
  try {
    await api(client.PATCH('/api/admin/rewards/{id}', { params: { path: { id: r.id } }, body: { is_paused } }))
  } catch (e) {
    resets.value++
    failed(e)
  } finally {
    await load()
    emit('changed')
    busy.value = undefined
  }
}
</script>

<style scoped>
.rewards {
  display: grid;
  gap: 0.375rem;
  margin: 0 0 0.75rem;
  padding: 0;
  list-style: none;
}

.rewards li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.name {
  min-width: 0;
  margin-right: auto;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.add {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--p-primary-color);
}
</style>
