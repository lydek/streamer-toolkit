<template>
  <!-- Twitch Client ID and sign-in, in the connections drawer and in Settings → Twitch. -->
  <p v-if="!overview">{{ t('app.loading') }}</p>

  <form v-else-if="!overview.client_id || editingClientId" @submit.prevent="saveClientId">
    <i18n-t keypath="twitch.guide" tag="p" scope="global">
      <template #url><code>http://localhost</code></template>
    </i18n-t>
    <label for="client-id">{{ t('twitch.clientId') }}</label>
    <InputText id="client-id" ref="primary" v-model="clientIdInput" autocomplete="off" required />
    <Button type="submit" :label="t('twitch.save')" :disabled="busy" />
    <Button v-if="overview.client_id" :label="t('twitch.cancel')" outlined @click="cancelEdit" />
  </form>

  <template v-else>
    <div v-if="overview.status.state === 'signed_in'" class="stack">
      <p>{{ t('twitch.signedIn') }}<strong>{{ overview.status.login }}</strong></p>
      <p class="muted">{{ t(overview.irc_connected ? 'twitch.firstChat.irc' : 'twitch.firstChat.fallback') }}</p>
      <Button ref="primary" :label="t('twitch.logout')" icon="pi pi-sign-out" outlined :disabled="busy" @click="logout" />
    </div>

    <div v-else-if="overview.status.state === 'pending'" class="stack">
      <p>{{ t('twitch.enterCode') }}</p>
      <p class="user-code" aria-live="polite">{{ overview.status.user_code }}</p>
      <p class="muted">{{ codeLeft(overview.status.expires_at_ms) }}</p>
      <Button ref="primary" :label="t('twitch.openActivate')" icon="pi pi-external-link" @click="openActivate" />
    </div>

    <div v-else class="stack">
      <p v-if="overview.status.state === 'failed'" role="alert">{{ errorMessage(overview.status.code) }}</p>
      <Button ref="primary" :label="t('twitch.login')" icon="pi pi-sign-in" :disabled="busy" @click="login" />
    </div>

    <Button :label="t('twitch.changeClientId')" text @click="startEditClientId" />
  </template>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'primevue/button'
import InputText from 'primevue/inputtext'
import { onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { keepFocus } from './page'
import { signIn } from './scopes'

// `run` is the parent's action runner: it sets `busy`, refreshes `overview` afterwards and reports failures.
const props = defineProps<{
  overview?: Schemas['Overview']
  busy: boolean
  run: (action: () => Promise<unknown>) => Promise<void>
}>()

const { t } = useI18n()
const clientIdInput = ref('')
const editingClientId = ref(false)
/** The main control of whichever state shows; it takes focus when the one used went away. */
const primary = ref<{ $el: HTMLElement }>()
const refocus = () => keepFocus(() => primary.value?.$el)

/** Each action replaces the control it was started from (the form, or sign in with sign out). */
const act = async (action: () => Promise<unknown>) => {
  await props.run(action)
  await refocus()
}
const saveClientId = () =>
  act(async () => {
    await api(client.PUT('/api/admin/twitch/client-id', { body: { client_id: clientIdInput.value } }))
    editingClientId.value = false
  })
// The permission list comes first; the sign-in grants what is ticked there.
const login = () => act(() => signIn())
const logout = () => act(() => api(client.POST('/api/admin/twitch/logout')))
function cancelEdit() {
  editingClientId.value = false
  void refocus()
}
// The code's countdown, read off a clock that ticks each second only while a code shows.
const now = ref(Date.now())
let clock = 0
watch(
  () => props.overview?.status.state === 'pending',
  (pending) => {
    window.clearInterval(clock)
    if (!pending) return
    now.value = Date.now()
    clock = window.setInterval(() => (now.value = Date.now()), 1000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(clock))
function codeLeft(expiresAt: number) {
  const s = Math.max(0, Math.ceil((expiresAt - now.value) / 1000))
  return s ? t('twitch.expiresIn', { time: `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }) : t('twitch.expired')
}

// Opens Twitch with this sign-in's code filled in; the command rejects with an error code, reported like an API error.
const openActivate = () =>
  props.run(() =>
    invoke('open_twitch_activate', { code: props.overview?.status.state === 'pending' ? props.overview.status.user_code : '' }).catch(
      (code) => {
        throw new ApiError(String(code))
      },
    ),
  )

function startEditClientId() {
  clientIdInput.value = props.overview?.client_id ?? ''
  editingClientId.value = true
  void refocus()
}
</script>

<style scoped>
.muted {
  color: var(--p-text-muted-color);
}

.user-code {
  font-size: 1.5rem;
  font-weight: 600;
  letter-spacing: 0.1em;
}
</style>
