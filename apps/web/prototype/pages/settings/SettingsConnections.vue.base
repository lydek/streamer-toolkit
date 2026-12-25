<template>
  <section v-show="shown" class="card conn-card" aria-labelledby="twitch">
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-twitch"></i></span>
      <div class="card-title">
        <h2 id="twitch" tabindex="-1">Twitch</h2>
        <span v-if="overview" class="sub">
          <span class="dot" :class="twitchDotClass" aria-hidden="true"></span>
          {{ twitchSummary }}
        </span>
      </div>
      <!-- Signed in: the account is in the line above, signing out beside it. -->
      <Button
        v-if="overview?.status.state === 'signed_in'"
        class="push"
        :label="t('twitch.logout')"
        icon="pi pi-sign-out"
        severity="secondary"
        :disabled="busy"
        @click="askLogout"
      />
    </div>
    <div ref="twitchBody" class="card-body">
      <TwitchSignIn :overview="overview" :busy="busy" :run="run" place="settings" />
    </div>
  </section>

  <BotAccountCard v-show="shown" :overview="overview" :busy="busy" :run="run" />

  <!-- What each feature's Twitch scopes are and whether this sign-in granted them; the button opens the
       permission list (docs/decisions.md Twitch scope). -->
  <section
    v-if="overview?.status.state === 'signed_in'"
    v-show="shown"
    class="card conn-card"
    aria-labelledby="twitch-perm"
  >
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-key"></i></span>
      <div class="card-title">
        <h2 id="twitch-perm">{{ t('settings.permissions.heading') }}</h2>
        <span class="sub">
          {{ scopeRows.waiting ? t('settings.permissions.waiting', { n: scopeRows.waiting }) : t('settings.permissions.allGranted') }}
        </span>
      </div>
      <Button class="push" :label="t('settings.permissions.choose')" icon="pi pi-sign-in" :disabled="busy" @click="run(() => signIn())" />
    </div>
    <table class="table perm-table">
      <thead>
        <tr>
          <th scope="col">{{ t('settings.permissions.feature') }}</th>
          <th scope="col">{{ t('settings.permissions.scopes') }}</th>
          <th scope="col">{{ t('settings.permissions.status') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="r in scopeRows.rows" :key="r.id" :data-feature="r.id">
          <td :data-label="t('settings.permissions.feature')">{{ r.name }}</td>
          <td :data-label="t('settings.permissions.scopes')" class="scopes">{{ formatList(r.scopes) }}</td>
          <td :data-label="t('settings.permissions.status')"><Tag :value="t(`settings.permissions.states.${r.state}`)" :severity="STATE_LOOK[r.state]" /></td>
        </tr>
      </tbody>
    </table>
    <p class="card-body perm-help">{{ t('settings.permissions.help') }}</p>
  </section>

  <section v-show="shown" class="card conn-card" aria-labelledby="obs">
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-desktop"></i></span>
      <div class="card-title">
        <h2 id="obs" tabindex="-1">OBS Studio</h2>
        <span id="obs-status" class="sub">
          <span class="dot" :class="obsDotClass" aria-hidden="true"></span>
          {{ obsSummary }}
        </span>
      </div>
      <Button
        v-if="obsHost.value.value !== undefined && !obsEditing"
        id="obs-edit"
        ref="obsEditBtn"
        class="push"
        :label="t('settings.obs.edit')"
        severity="secondary"
        :aria-expanded="obsEditing"
        aria-controls="obs-form"
        @click="openObsEdit"
      />
    </div>
    <p v-if="obsHost.value.value === undefined" class="card-body">{{ loadText }}</p>
    <div v-else v-show="obsEditing" id="obs-form" class="obs-form" @keydown.escape.prevent.stop="cancelObsEdit">
      <div class="obs-rows">
        <FormRow :label="t('settings.obs.host')" input-id="obs-host">
          <InputText
            id="obs-host"
            ref="obsHostInput"
            v-model="obsHost.value.value"
            autocomplete="off"
            @keydown.enter="obsHost.commit()"
            @blur="obsHost.commit()"
          />
        </FormRow>
        <FormRow :label="t('settings.obs.port')" input-id="obs-port">
          <InputText
            id="obs-port"
            v-model="obsPort.value.value"
            inputmode="numeric"
            autocomplete="off"
            @keydown.enter="obsPort.commit()"
            @blur="obsPort.commit()"
          />
        </FormRow>
        <FormRow :label="t('settings.obs.password')" input-id="obs-password">
          <!-- Write-only: the Host never returns the password, only whether one is stored. -->
          <InputText
            id="obs-password"
            v-model="obsPassword.value.value"
            type="password"
            autocomplete="new-password"
            aria-describedby="obs-password-state"
            @keydown.enter="commitPassword"
            @blur="commitPassword"
          />
          <template #hint>
            <span id="obs-password-state">{{ t(passwordSet ? 'settings.obs.passwordSet' : 'settings.obs.passwordNone') }}</span>
          </template>
        </FormRow>
      </div>
      <div class="card-foot">
        <Button v-if="passwordSet" :label="t('settings.obs.removePassword')" severity="secondary" :disabled="busy" @click="removePassword" />
        <Button id="obs-done" class="push" :label="t('settings.obs.done')" @click="closeObsEdit" />
      </div>
    </div>
  </section>

  <!-- 練唱台, while it is on: where the 雷虎練唱台 program listens on this machine. -->
  <section v-if="boothOn" v-show="shown" class="card conn-card" aria-labelledby="singing-booth">
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-headphones"></i></span>
      <div class="card-title">
        <h2 id="singing-booth" tabindex="-1">{{ t('settings.singingBooth.name') }}</h2>
        <span class="sub">
          <span class="dot" :class="boothConnected ? 'dot-green' : 'dot-muted'" aria-hidden="true"></span>
          {{ t(boothConnected ? 'home.status.connected' : 'settings.singingBooth.notConnected') }}
        </span>
      </div>
    </div>
    <div class="obs-rows">
      <FormRow :label="t('settings.singingBooth.address')" input-id="booth-address">
        <InputText
          id="booth-address"
          v-model="boothAddress.value.value"
          autocomplete="off"
          @keydown.enter="boothAddress.commit()"
          @blur="boothAddress.commit()"
        />
      </FormRow>
    </div>
  </section>

  <!-- 虛擬形象, while it is on: where VTuber Plus's WebSocket server listens on this machine. -->
  <section v-if="avatarOn" v-show="shown" class="card conn-card" aria-labelledby="vtuber-plus">
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-face-smile"></i></span>
      <div class="card-title">
        <h2 id="vtuber-plus" tabindex="-1">{{ t('settings.vtuberPlus.name') }}</h2>
        <span class="sub">
          <span class="dot" :class="avatar?.connected ? 'dot-green' : 'dot-muted'" aria-hidden="true"></span>
          {{ t(avatar?.connected ? 'home.status.connected' : 'settings.vtuberPlus.notConnected') }}
        </span>
      </div>
    </div>
    <div class="obs-rows">
      <FormRow :label="t('settings.vtuberPlus.address')" input-id="vtuber-plus-address">
        <InputText
          id="vtuber-plus-address"
          v-model="vtuberPlusAddress.value.value"
          autocomplete="off"
          @keydown.enter="vtuberPlusAddress.commit()"
          @blur="vtuberPlusAddress.commit()"
        />
      </FormRow>
      <FormRow :label="t('settings.vtuberPlus.folder')" input-id="vtuber-plus-folder">
        <div class="folder-row">
          <InputText
            id="vtuber-plus-folder"
            v-model="vtuberPlusFolder.value.value"
            autocomplete="off"
            aria-describedby="vtuber-plus-folder-hint"
            @keydown.enter="vtuberPlusFolder.commit()"
            @blur="vtuberPlusFolder.commit()"
          />
          <Button v-if="canPickFolder" :label="t('settings.vtuberPlus.pick')" severity="secondary" @click="pickFolder" />
        </div>
        <template #hint><span id="vtuber-plus-folder-hint">{{ t('settings.vtuberPlus.folderHint') }}</span></template>
      </FormRow>
    </div>
  </section>

  <!-- After the cards: between two it would take the gap that separates them. -->
  <ConfirmDialog ref="confirm" danger />
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Tag from 'openvue/tag'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ApiError, type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import { SCOPE_ROWS, isOn } from './features'
import FormRow from './FormRow.vue'
import { twitchOverview } from './status'
import { keepFocus } from './page'
import { signIn } from './scopes'
import { useSingingBooth } from './singingBooth'
import BotAccountCard from './BotAccountCard.vue'
import ConfirmDialog from './ConfirmDialog.vue'
import TwitchSignIn from './TwitchSignIn.vue'
import { isPort } from '../ports'
import { formatList } from '../format'

// Settings › connections: Twitch, its permissions, OBS, 練唱台 and VTuber Plus. `run` is the page's action runner (it sets `busy`,
// refreshes the Twitch overview and the modules afterwards and reports failures); `obs` and `avatar` are the live OBS
// and VTuber Plus statuses.
const props = defineProps<{
  shown: boolean
  modules?: Schemas['ModuleState'][]
  busy: boolean
  loadText: string
  run: (action: () => Promise<unknown>) => Promise<void>
  obs?: Schemas['ObsStatusPayload']
  avatar?: Schemas['AvatarStatus']
}>()
const { t } = useI18n()

// Kept on the latest `twitch.status` by the app bar; read again after own actions (`refresh`).
const overview = twitchOverview
const passwordSet = ref(false)
// The connection state follows the live stream; the first read covers the time before its snapshot.
const loadedObsStatus = ref<Schemas['ObsStatusPayload']>()
const obsStatus = computed(() => props.obs ?? loadedObsStatus.value)
const obsEditing = ref(false)
const obsEditBtn = ref<{ $el: HTMLElement }>()
const obsHostInput = useTemplateRef<{ $el: HTMLElement }>('obsHostInput')

const twitchDotClass = computed(() => {
  const s = overview.value?.status.state
  if (s === 'signed_in') return 'dot-green'
  if (s === 'pending') return 'dot-yellow'
  if (s === 'failed') return 'dot-red'
  return 'dot-muted'
})

const twitchSummary = computed(() => {
  const o = overview.value
  if (!o) return ''
  if (!o.client_id) return t('home.status.twitch.setup')
  if (o.status.state === 'signed_in') return `${t('twitch.signedIn')}${o.status.login}`
  if (o.status.state === 'pending') return t('home.status.twitch.pending')
  if (o.status.state === 'failed') return t('home.status.twitch.failed')
  return t('home.status.twitch.signedOut')
})

const obsDotClass = computed(() => {
  const s = obsStatus.value?.state
  if (s === 'connected') return 'dot-green'
  if (s === 'reconnecting') return 'dot-yellow'
  if (s === 'error') return 'dot-red'
  return 'dot-muted'
})

const obsSummary = computed(() => {
  const host = hostSaved.value
  const port = portSaved.value
  const addr = host && port ? ` · ${host}:${port}` : ''
  const s = obsStatus.value?.state
  if (s === 'connected') return `${t('home.status.connected')}${addr}`
  if (s === 'reconnecting') return `${t('home.status.obs.reconnecting')}${addr}`
  if (s === 'error') return `${t('home.status.obs.error')}${addr}`
  return `OBS Studio${addr}`
})

async function openObsEdit() {
  obsEditing.value = true
  await nextTick()
  obsHostInput.value?.$el.focus()
}

async function closeObsEdit() {
  // Commit any still-focused field before collapsing; keep open if validation or save fails.
  const ok = await obsHost.commit() && await obsPort.commit() && await commitPassword()
  if (!ok) return
  await leaveObsEdit()
}

// Esc drops what is typed and not saved yet; a field already saved on leaving it stays saved.
async function cancelObsEdit() {
  obsHost.reset()
  obsPort.reset()
  obsPassword.reset()
  await leaveObsEdit()
}

async function leaveObsEdit() {
  obsEditing.value = false
  await nextTick()
  obsEditBtn.value?.$el.focus()
}

// PUT /api/admin/obs takes the whole address, so saves run one at a time from the last saved one: two fields
// committed in a row must not undo each other.
const savedAddress = { host: '', port: 0 }
let obsQueue: Promise<unknown> = Promise.resolve()
function putObs(patch: { host?: string; port?: number; password?: string }) {
  const run = obsQueue.then(async () => {
    const body = { ...savedAddress, ...patch }
    await api(client.PUT('/api/admin/obs', { body }))
    Object.assign(savedAddress, { host: body.host, port: body.port })
  })
  obsQueue = run.catch(() => {})
  return run
}
const hostSaved = ref<string>()
const obsHost = useDrawerSetting(hostSaved, (host) => putObs({ host }))
// Kept as text, the way the field holds it; the Host validates the host name.
const portSaved = ref<string>()
const obsPort = useDrawerSetting(portSaved, (text) => {
  const port = Number(text)
  return isPort(port)
    ? putObs({ port })
    : Promise.reject(new ApiError('obs.invalid_address'))
})
// Always '' once saved, so the field empties again and an untouched or emptied field sends nothing.
const passwordSaved = ref('')
const obsPassword = useDrawerSetting(passwordSaved, async (password) => {
  await putObs({ password })
  passwordSet.value = true
})

async function commitPassword() {
  const ok = await obsPassword.commit()
  if (ok) {
    const typed = obsPassword.value.value
    const since = typed !== passwordSaved.value
    passwordSaved.value = ''
    // Typed while the last one was saving: it stays, still to be saved.
    if (since) obsPassword.value.value = typed
  }
  return ok
}

// 練唱台's address, as last read or saved; the Host checks it is on this machine.
const { on: boothOn, connected: boothConnected, overview: boothOverview, refresh: refreshBooth } = useSingingBooth(() => props.shown)
const boothSaved = ref('')
watch(
  () => boothOverview.value?.address,
  (address) => {
    if (address !== undefined) boothSaved.value = address
  },
)
const boothAddress = useDrawerSetting(boothSaved, async (address) => {
  await api(client.PUT('/api/admin/singing-booth', { body: { address } }))
  await refreshBooth()
})

// VTuber Plus's address, from its live status; the Host checks it is on this machine and reconnects.
const avatarOn = computed(() => isOn({ module: 'avatar' }, props.modules ?? []))
const vtuberPlusSaved = ref('')
watch(
  () => props.avatar?.address,
  (address) => {
    if (address !== undefined) vtuberPlusSaved.value = address
  },
  { immediate: true },
)
const vtuberPlusAddress = useDrawerSetting(vtuberPlusSaved, async (address) => {
  await api(client.PUT('/api/admin/vtuber-plus', { body: { address } }))
})
// Its install folder, read for the health only; the Host checks it. 選擇 needs the desktop app's folder picker.
const vtuberPlusFolderSaved = ref('')
watch(
  () => props.avatar && (props.avatar.install_dir ?? ''),
  (dir) => {
    if (dir !== undefined) vtuberPlusFolderSaved.value = dir
  },
  { immediate: true },
)
const vtuberPlusFolder = useDrawerSetting(vtuberPlusFolderSaved, async (installDir) => {
  await api(client.PUT('/api/admin/vtuber-plus/install-dir', { body: { install_dir: installDir } }))
})
// Tauri's IPC is injected into the desktop app's windows only (not a browser or the E2E harness).
const canPickFolder = '__TAURI_INTERNALS__' in window
async function pickFolder() {
  const dir = await invoke<string | null>('pick_vtuber_plus_folder').catch(() => null)
  if (!dir) return
  vtuberPlusFolder.value.value = dir
  await vtuberPlusFolder.commit()
}

// Signing out from the card head: the sign-in button that replaces it takes focus.
const twitchBody = ref<HTMLElement>()
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const askLogout = () => confirm.value?.ask({ title: t('twitch.logoutTitle'), text: t('twitch.logoutText'), ok: t('twitch.logout'), then: () => void logout() })
async function logout() {
  await props.run(() => api(client.POST('/api/admin/twitch/logout')))
  await keepFocus(() => twitchBody.value?.querySelector<HTMLElement>('button'))
}

async function loadObs() {
  const obs = await api(client.GET('/api/admin/obs'))
  Object.assign(savedAddress, { host: obs.host, port: obs.port })
  hostSaved.value = obs.host
  portSaved.value = String(obs.port)
  passwordSet.value = obs.password_set
  loadedObsStatus.value = obs.status
}

// The permission card: the base scopes, then each feature with its own: granted, waiting for a sign-in (on but not
// granted), or off.
const STATE_LOOK = { granted: 'success', waiting: 'warn', off: 'secondary' } as const
const scopeRows = computed(() => {
  const granted = new Set(overview.value?.scopes ?? [])
  const featureScopes = new Set(SCOPE_ROWS.flatMap((f) => f.scopes))
  const rows = SCOPE_ROWS.map((f) => ({
    id: f.id,
    name: t(`features.${f.id}.name`),
    scopes: f.scopes,
    state: f.scopes.every((s) => granted.has(s)) ? ('granted' as const) : isOn(f, props.modules ?? []) ? ('waiting' as const) : ('off' as const),
  }))
  const base = { id: 'base', name: t('features.scopes.base'), scopes: [...granted].filter((s) => !featureScopes.has(s)), state: 'granted' as const }
  return { rows: [base, ...rows], waiting: rows.filter((r) => r.state === 'waiting').length }
})

const removePassword = () =>
  props.run(async () => {
    await putObs({ password: '' })
    passwordSet.value = false
  })

defineExpose({
  /** The reads still missing (each loads once), in the page's load order. */
  loads: () => [hostSaved.value === undefined && loadObs()],
})
</script>

<style scoped src="./settingsCard.css"></style>

<style scoped>
.folder-row {
  display: flex;
  gap: 0.5rem;
}

.folder-row .p-inputtext {
  flex: 1;
  min-width: 0;
}

.obs-form {
  border-top: 1px solid var(--p-surface-800);
}

.perm-table .scopes {
  color: var(--p-text-muted-color);
  font-family: monospace;
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

.perm-table :is(th, td):first-child {
  padding-inline-start: 1.25rem;
}

/* A feature name and its state stay on one line (兌換 never splits into 兌／換, nor 需要重新登入 in two). */
.perm-table td:is(:first-child, :last-child) {
  white-space: nowrap;
}

/* A narrow page lays each row out in two lines: the row, not its first cell, keeps the card's edge. */
@container view (max-width: 45rem) {
  .perm-table tbody tr {
    padding-inline: 1.25rem;
  }

  .perm-table :is(th, td),
  .perm-table :is(th, td):first-child {
    padding-inline: 0;
  }

  /* The feature names take a line of their own and wrap only there, so they never run under the scopes. */
  .perm-table td:first-child {
    grid-column: 1 / -1;
    white-space: normal;
  }
}

.perm-help {
  margin: 0;
  padding-top: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}
</style>
