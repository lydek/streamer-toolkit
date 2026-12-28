<template>
  <!-- The sign-in step of first-run setup: the permissions are ticked on the page itself instead of in a dialog; the
       code to enter and the signed-in account show as in the connections drawer. -->
  <div class="sign-in">
    <TwitchSignIn v-if="!overview || state === 'pending' || state === 'signed_in'" ref="account" :overview="overview" :busy="busy" :run="run" place="setup" />
    <template v-else>
      <p v-if="overview.status.state === 'failed'" role="alert">{{ errorMessage(overview.status.code) }}</p>
      <p>{{ t('setup.signIn.pick') }}</p>
      <ScopeChecks v-model="ticked" />
      <div><Button :label="t('setup.signIn.getCode')" icon="pi pi-sign-in" :disabled="busy" @click="getCode" /></div>
    </template>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import type { Schemas } from './api'
import { useModules } from './features'
import { keepFocus } from './page'
import ScopeChecks from './ScopeChecks.vue'
import { chosen, startSignIn, usualTicks } from './scopes'
import TwitchSignIn from './TwitchSignIn.vue'

// `run` is the page's action runner: it sets `busy`, refreshes `overview` afterwards and reports failures.
const props = defineProps<{ overview?: Schemas['Overview']; busy: boolean; run: (action: () => Promise<unknown>) => Promise<void> }>()
const { t } = useI18n()
const { modules } = useModules()
const account = ref<InstanceType<typeof TwitchSignIn>>()
const state = computed(() => props.overview?.status.state)

// The usual ticks until the streamer changes one: what is granted and on can still arrive while the list shows.
const picked = ref<string[]>()
const ticked = computed({ get: () => picked.value ?? usualTicks(modules.value ?? []), set: (ids) => (picked.value = ids) })

async function getCode() {
  await props.run(() => startSignIn(chosen(ticked.value, modules.value ?? [])))
  // The list gave way to the code: 開啟 Twitch 驗證頁 is next.
  await keepFocus(() => account.value?.main())
}
</script>

<style scoped>
.sign-in {
  display: grid;
  gap: 0.75rem;
}

p {
  margin: 0;
}
</style>
