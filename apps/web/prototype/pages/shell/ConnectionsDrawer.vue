<template>
  <AppDrawer id="connections" :title="t('home.connections')">
    <template #now>
      <DrawerNotice />
      <h4>{{ t('twitch.heading') }}</h4>
      <TwitchSignIn :overview="overview" :busy="busy" :run="run" />

      <h4>OBS</h4>
      <p>
        {{ t(obsLight(live).key) }}
        <template v-if="live.obs?.reason">— {{ errorMessage(live.obs.reason) }}</template>
        <template v-else-if="live.obs && live.obs.state !== 'connected'">· {{ t('appBar.drawer.unreachable') }}</template>
      </p>
      <RouterLink to="/settings/connections" class="p-button p-button-secondary edit">{{ t('appBar.drawer.editConnections') }}</RouterLink>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import type { Schemas } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { type LiveState } from '../../../src/admin/liveState'
import { obsLight } from '../../../src/admin/status'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import TwitchSignIn from '../../../src/admin/TwitchSignIn.vue'

defineProps<{ overview?: Schemas['Overview']; live: LiveState }>()
const { t } = useI18n()
const { busy, run } = useHomeDrawer()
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
