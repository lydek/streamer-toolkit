<template>
  <AppDrawer id="connections" :title="t('home.connections')">
    <template #now>
      <DrawerNotice />
      <h4>{{ t('twitch.heading') }}</h4>
      <TwitchSignIn :overview="overview" :busy="busy" :run="run" />

      <h4>OBS</h4>
      <p>
        {{ t(obsLight(live).key) }}{{ looking && address ? ` · ${address}` : '' }}
        <template v-if="live.obs?.reason">— {{ errorMessage(live.obs.reason) }}</template>
      </p>
      <RouterLink to="/settings/connections" class="p-button p-button-secondary edit">{{ t('home.editConnections') }}</RouterLink>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { type Schemas, api, client } from './api'
import AppDrawer from './AppDrawer.vue'
import { useDrawer } from './drawer'
import DrawerNotice from './DrawerNotice.vue'
import { type LiveState } from './liveState'
import { obsLight } from './status'
import { useHomeDrawer } from './homeDrawer'
import { latestOnly } from './latest'
import TwitchSignIn from './TwitchSignIn.vue'

const props = defineProps<{ overview?: Schemas['Overview']; live: LiveState }>()
const { t } = useI18n()
const { busy, run } = useHomeDrawer()
const drawer = useDrawer()
// Where the Host looks for OBS, shown only while it cannot connect there. Not read: the reason still shows.
const looking = computed(() => !!props.live.obs && props.live.obs.state !== 'connected' && props.live.obs.reason !== 'obs.unused')
const address = ref('')
const loadAddress = latestOnly(
  () => api(client.GET('/api/admin/obs')),
  ({ host, port }) => (address.value = `${host}:${port}`),
  () => (address.value = ''),
)
watch(() => drawer.current.value === 'connections' && looking.value, (show) => show && void loadAddress(), { immediate: true })
</script>

<style scoped>
h4 {
  margin: 0;
}

.edit {
  justify-self: start;
  align-self: start;
  text-decoration: none;
}
</style>
