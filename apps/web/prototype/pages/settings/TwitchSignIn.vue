<template>
  <!-- Twitch Client ID and sign-in, in the connections drawer, in Settings → Twitch and in first-run setup (`place`). -->
  <p v-if="!overview">{{ t('app.loading') }}</p>

  <!-- Settings keeps 登入 Twitch in view and the Client ID in its fold below, open while there is none. -->
  <form v-else-if="(!overview.client_id && place !== 'settings') || editingClientId" @submit.prevent="saveClientId">
    <i18n-t keypath="twitch.guide" tag="p" scope="global">
      <template #url><code>{{ TWITCH_REDIRECT_URL }}</code></template>
    </i18n-t>
    <label for="client-id">{{ t('twitch.clientId') }}</label>
    <InputText id="client-id" ref="primary" v-model="clientIdInput" autocomplete="off" required />
    <Button type="submit" :label="t('twitch.save')" :disabled="busy" />
    <Button v-if="overview.client_id" :label="t('twitch.cancel')" severity="secondary" @click="cancelEdit" />
  </form>

  <template v-else>
    <!-- Settings shows the account and 登出 in its card head. -->
    <div v-if="overview.status.state === 'signed_in' && place !== 'settings'" class="stack">
      <p>{{ t('twitch.signedIn') }}<strong>{{ overview.status.login }}</strong></p>
      <p class="muted">{{ t(overview.irc_connected ? 'twitch.firstChat.irc' : 'twitch.firstChat.fallback') }}</p>
      <Button ref="primary" :label="t('twitch.logout')" icon="pi pi-sign-out" severity="secondary" :disabled="busy" @click="askLogout" />
    </div>

    <div v-else-if="overview.status.state === 'pending'" class="stack">
      <p>{{ t(place === 'settings' ? 'settings.twitch.enterCode' : 'twitch.enterCode') }}</p>
      <p class="user-code" aria-live="polite">{{ overview.status.user_code }}</p>
      <p class="muted">{{ codeLeft(overview.status.expires_at_ms) }}</p>
      <div class="row">
        <Button ref="primary" :label="t('twitch.openActivate')" icon="pi pi-external-link" @click="openActivate" />
        <!-- The default browser may not be the one signed in to the stream's account: the code can be pasted there. -->
        <Button :label="t('twitch.copyCode')" icon="pi pi-copy" severity="secondary" @click="copyCode(overview.status.user_code)" />
        <Button v-if="place === 'settings'" :label="t('twitch.cancel')" text :disabled="busy" @click="logout" />
      </div>
    </div>

    <!-- Settings has 登入 Twitch in its card head. -->
    <div v-else-if="overview.status.state !== 'signed_in'" class="stack">
      <p v-if="overview.status.state === 'failed'" role="alert">{{ errorMessage(overview.status.code) }}</p>
      <Button v-if="place !== 'settings'" ref="primary" :label="t('twitch.login')" icon="pi pi-sign-in" :disabled="busy" @click="overview.client_id ? login() : toClientId()" />
    </div>

    <!-- Settings folds the Client ID away; setup changes it on its own step (上一步). -->
    <details v-if="place === 'settings'" ref="clientIdBox" class="client-id" @toggle="onClientIdToggle">
      <summary><i class="pi pi-chevron-right" aria-hidden="true"></i>{{ t('twitch.clientId') }}</summary>
      <div class="client-id-body">
        <FormRow :label="t('twitch.clientId')" input-id="client-id">
          <form @submit.prevent="saveClientId">
            <InputText id="client-id" v-model="clientIdInput" autocomplete="off" required aria-describedby="client-id-hint" />
            <Button type="submit" :label="t('twitch.save')" :disabled="busy" />
          </form>
          <template #hint>
            <span id="client-id-hint">
              <i18n-t keypath="settings.twitch.guide" scope="global">
                <template #url><code>{{ TWITCH_REDIRECT_URL }}</code></template>
              </i18n-t>
            </span>
          </template>
        </FormRow>
      </div>
    </details>
    <Button v-else-if="place !== 'setup'" :label="t('twitch.changeClientId')" text @click="startEditClientId" />
  </template>
  <ConfirmDialog ref="confirm" danger />
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import FormRow from '../../../src/admin/FormRow.vue'
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import ConfirmDialog from '../../../src/admin/ConfirmDialog.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { keepFocus } from '../../../src/admin/page'
import { signIn } from '../../../src/admin/scopes'
import { formatMinSec } from '../../../src/clock'
import { TWITCH_REDIRECT_URL } from '../../../src/admin/twitch'

// `run` is the parent's action runner: it sets `busy`, refreshes `overview` afterwards and reports failures.
const props = withDefaults(
  defineProps<{
    overview?: Schemas['Overview']
    busy: boolean
    run: (action: () => Promise<unknown>) => Promise<void>
    /** Where it sits: first-run setup has the Client ID on a step of its own. */
    place?: 'drawer' | 'settings' | 'setup'
  }>(),
  { place: 'drawer' },
)

const { t } = useI18n()
const toast = useToast()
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
const clientIdBox = ref<HTMLDetailsElement>()
const saveClientId = () =>
  act(async () => {
    await api(client.PUT('/api/admin/twitch/client-id', { body: { client_id: clientIdInput.value } }))
    editingClientId.value = false
    toast.add(successToast(t('twitch.saved')))
    // Folding the form hides the button just used: its summary takes focus (signed in, 登出 sits in the card head).
    if (clientIdBox.value) {
      clientIdBox.value.open = false
      clientIdBox.value.querySelector('summary')?.focus()
    }
  })
// Opening the folded Client ID starts from the saved one.
function onClientIdToggle() {
  if (clientIdBox.value?.open) clientIdInput.value = props.overview?.client_id ?? ''
}
// Open while there is no Client ID: set when the fold appears or the ID changes, never bound, so folding it by hand
// stays folded through other re-renders.
watch(
  [clientIdBox, () => props.overview?.client_id],
  ([box, id]) => {
    if (box && !id) box.open = true
  },
  { flush: 'post' },
)
// As in the old prototype, signing out opens the fold and any other change closes it.
watch(
  () => props.overview?.status.state,
  (state, before) => {
    if (before && clientIdBox.value) clientIdBox.value.open = state === 'signed_out'
  },
  { flush: 'post' },
)
// 登入 Twitch without a Client ID cannot sign in: it goes to the field instead, outside `run` so nothing is read or sent.
async function toClientId() {
  const box = clientIdBox.value
  if (!box) return
  box.open = true
  await nextTick()
  box.querySelector('input')?.focus()
}
// The permission list comes first; the sign-in grants what is ticked there.
const login = () => act(() => signIn())
const logout = () => act(() => api(client.POST('/api/admin/twitch/logout')))
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const askLogout = () => confirm.value?.ask({ title: t('twitch.logoutTitle'), text: t('twitch.logoutText'), ok: t('twitch.logout'), then: () => void logout() })
// The settings card's head button.
defineExpose({ start: () => (props.overview?.client_id ? login() : toClientId()) })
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
  return s ? t('twitch.expiresIn', { time: formatMinSec(s) }) : t('twitch.expired')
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

async function copyCode(code: string) {
  try {
    await navigator.clipboard.writeText(code)
    toast.add(successToast(t('twitch.codeCopied')))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}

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

.client-id {
  border-top: 1px solid var(--p-surface-800);
}

.client-id form {
  display: flex;
  gap: 0.5rem;
}

.client-id form .p-inputtext {
  flex: 1;
  min-width: 0;
}

.client-id-body {
  padding: 0 1.25rem;
}

.client-id summary {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem;
  list-style: none;
  cursor: pointer;
  color: var(--p-text-muted-color);
}

.client-id summary::-webkit-details-marker {
  display: none;
}

.client-id summary .pi {
  font-size: 0.75rem;
  transition: transform 0.15s;
}

.client-id[open] summary .pi {
  transform: rotate(90deg);
}

.client-id summary:hover {
  color: var(--p-text-color);
}

.row {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.user-code {
  font-size: 1.5rem;
  font-weight: 600;
  letter-spacing: 0.1em;
}
</style>
