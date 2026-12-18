<template>
  <section v-show="shown" class="card conn-card" aria-labelledby="twitch">
    <div class="card-head">
      <span class="badge-icon tint-primary" aria-hidden="true"><i class="pi pi-twitch"></i></span>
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
      <Button
        v-else-if="overview && overview.status.state !== 'pending'"
        class="push"
        :label="t('twitch.login')"
        icon="pi pi-sign-in"
        :disabled="busy"
        @click="signInView?.start()"
      />
    </div>
    <div ref="twitchBody" class="twitch-body">
      <TwitchSignIn ref="signInView" :overview="overview" :busy="busy" :run="run" place="settings" />
    </div>
  </section>

  <BotAccountCard v-show="shown" />

  <!-- What each feature's Twitch scopes are and whether this sign-in granted them; the button opens the
       permission list (docs/decisions.md Twitch scope). -->
  <section
    v-if="overview?.status.state === 'signed_in'"
    v-show="shown"
    class="card conn-card"
    aria-labelledby="twitch-perm"
  >
    <div class="card-head">
      <span class="badge-icon tint-yellow" aria-hidden="true"><i class="pi pi-key"></i></span>
      <div class="card-title">
        <h2 id="twitch-perm">{{ t('settings.permissions.heading') }}</h2>
        <span class="sub">
          {{ scopeRows.waiting ? t('settings.permissions.waiting', { n: scopeRows.waiting }) : t('settings.permissions.allGranted') }}
        </span>
      </div>
      <Button class="push" :label="t('settings.permissions.choose')" icon="pi pi-sign-in" :disabled="busy" @click="run(() => signIn())" />
    </div>
    <table class="table table-keep perm-table">
      <thead>
        <tr>
          <th scope="col">{{ t('settings.permissions.feature') }}</th>
          <th scope="col">{{ t('settings.permissions.scopes') }}</th>
          <th scope="col">{{ t('settings.permissions.status') }}</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="r in scopeRows.rows" :key="r.id" :data-feature="r.id">
          <td>{{ r.name }}</td>
          <td class="scopes">{{ formatList(r.scopes) }}</td>
          <td><Tag :value="t(`settings.permissions.states.${r.state}`)" :severity="STATE_LOOK[r.state].severity" :icon="STATE_LOOK[r.state].icon" /></td>
        </tr>
      </tbody>
    </table>
    <p class="card-body perm-help">{{ t('settings.permissions.help') }}</p>
  </section>

  <section v-show="shown" class="card conn-card" aria-labelledby="obs">
    <div class="card-head">
      <span class="badge-icon tint-primary" aria-hidden="true"><i class="pi pi-desktop"></i></span>
      <div class="card-title">
        <h2 id="obs" tabindex="-1">{{ t('settings.streamingSoftware') }}</h2>
        <span id="obs-status" class="sub copyable">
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
    <form v-else v-show="obsEditing" id="obs-form" class="obs-form" @submit.prevent="saveObs" @keydown.escape.prevent.stop="closeObsEdit">
      <div class="obs-rows">
        <FormRow :label="t('settings.obs.host')" input-id="obs-host">
          <InputText id="obs-host" ref="obsHostInput" v-model="obsHost.value.value" autocomplete="off" />
        </FormRow>
        <FormRow :label="t('settings.obs.port')" input-id="obs-port">
          <InputText id="obs-port" v-model="obsPort.value.value" inputmode="numeric" autocomplete="off" />
        </FormRow>
        <FormRow :label="t('settings.obs.password')" input-id="obs-password">
          <!-- Write-only: the Host never returns the password, only whether one is stored. -->
          <InputText
            id="obs-password"
            v-model="obsPassword.value.value"
            type="password"
            autocomplete="new-password"
            aria-describedby="obs-password-state"
          />
          <template #hint>
            <span id="obs-password-state">{{ t(passwordSet ? 'settings.obs.passwordSet' : 'settings.obs.passwordNone') }}</span>
          </template>
        </FormRow>
      </div>
      <div class="card-foot">
        <Button v-if="passwordSet" :label="t('settings.obs.removePassword')" severity="secondary" :disabled="busy" @click="removePassword" />
        <Button class="push" :label="t('twitch.cancel')" severity="secondary" @click="closeObsEdit" />
        <Button type="submit" :label="t('twitch.save')" />
      </div>
    </form>
  </section>

  <!-- 練唱台, while it is on: where the 雷虎練唱台 program listens on this machine. -->
  <section v-if="boothOn" v-show="shown" class="card conn-card" aria-labelledby="singing-booth">
    <div class="card-head">
      <span class="badge-icon tint-primary" aria-hidden="true"><i class="pi pi-headphones"></i></span>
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
      <span class="badge-icon tint-green" aria-hidden="true"><i class="pi pi-box"></i></span>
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
      </FormRow>
    </div>
    <p id="vtuber-plus-folder-hint" class="card-body perm-help">{{ t('settings.vtuberPlus.folderHint') }}</p>
  </section>

  <DangerConfirm ref="confirm" />
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Tag from 'openvue/tag'
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { isPort } from '../../../src/ports'
import { formatList } from '../../../src/format'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import { SCOPE_ROWS, isOn } from '../../../src/admin/features'
import FormRow from '../../../src/admin/FormRow.vue'
import { twitchOverview } from '../../../src/admin/status'
import { signIn } from '../../../src/admin/scopes'
import { useSingingBooth } from '../../../src/admin/singingBooth'
import DangerConfirm from '../chat-log/DangerConfirm.vue'
import TwitchSignIn from './TwitchSignIn.vue'
import BotAccountCard from './BotAccountCard.vue'
import { NOT_GRANTED } from './baseScopes'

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

async function collapseObs() {
  obsEditing.value = false
  await nextTick()
  obsEditBtn.value?.$el.focus()
}
// 取消 drops what was typed; the fields save together, and the form stays open if one is refused.
function closeObsEdit() {
  obsHost.value.value = hostSaved.value
  obsPort.value.value = portSaved.value
  obsPassword.value.value = ''
  void collapseObs()
}
async function saveObs() {
  const ok = (await obsHost.commit()) && (await obsPort.commit()) && (await commitPassword())
  if (ok) await collapseObs()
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
  if (ok) passwordSaved.value = ''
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
const signInView = ref<InstanceType<typeof TwitchSignIn>>()
const confirm = ref<InstanceType<typeof DangerConfirm>>()
const askLogout = () => confirm.value?.ask({ title: t('settings.twitch.logoutTitle'), text: t('settings.twitch.logoutText'), ok: t('twitch.logout'), then: logout })
async function logout() {
  await props.run(() => api(client.POST('/api/admin/twitch/logout')))
  // The dialog's close handler already moved focus to the page (the logout button was disabled by then), so it is set here, not by keepFocus.
  await nextTick()
  twitchBody.value?.closest('section')?.querySelector<HTMLElement>('.card-head button')?.focus()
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
const STATE_LOOK = {
  granted: { severity: 'success', icon: 'pi pi-check' },
  waiting: { severity: 'warn', icon: 'pi pi-key' },
  off: { severity: 'secondary', icon: 'pi pi-minus' },
  unused: { severity: 'secondary', icon: 'pi pi-minus' },
} as const
const scopeRows = computed(() => {
  // shortcut: NOT_GRANTED hides scopes the overview grants (baseScopes.ts); use the overview's scopes alone when the page moves back.
  const granted = new Set((overview.value?.scopes ?? []).filter((s) => !NOT_GRANTED.includes(s)))
  const scoped = SCOPE_ROWS
  const featureScopes = new Set(scoped.flatMap((f) => f.scopes))
  const rows = scoped.map((f) => ({
    id: f.id,
    name: t(`features.${f.id}.name`),
    scopes: f.scopes,
    state: f.scopes.every((s) => granted.has(s)) ? ('granted' as const) : f.optional ? ('unused' as const) : f.module && !isOn(f, props.modules ?? []) ? ('off' as const) : ('waiting' as const),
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

<style scoped src="../../../src/admin/settingsCard.css"></style>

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
  /* A global `form` is a flex row, where `.obs-rows` (inline-size containment) would shrink to nothing. */
  display: block;
  border-top: 1px solid var(--p-surface-800);
}

.off {
  color: var(--p-text-muted-color);
}

/* The Client ID fold spans the card; the sign-in states keep the card's inset. */
.twitch-body > :deep(:is(.stack:not(:empty), p, form)) {
  padding: 0 1.25rem 1rem;
}

.perm-table .scopes {
  color: var(--p-surface-300);
  overflow-wrap: anywhere;
}

.perm-table :deep(.p-tag-warn) {
  background: color-mix(in srgb, var(--p-yellow-400) 16%, var(--p-surface-900));
  color: var(--p-yellow-400);
}

.perm-table :is(th, td):first-child {
  padding-inline-start: 1.25rem;
}

/* A feature name and its state stay on one line (兌換 never splits into 兌／換, nor 需要重新登入 in two). */
.perm-table td:is(:first-child, :last-child) {
  white-space: nowrap;
}

/* A narrow page: the table keeps its columns; the scope list wraps, the card's edge stays. */
@container view (max-width: 45rem) {
  .perm-table td:first-child {
    min-width: 8rem;
    white-space: normal;
  }

  .perm-table :is(th, td):first-child {
    padding-inline-start: 1.25rem;
  }

  .perm-table :is(th, td):last-child {
    padding-inline-end: 1.25rem;
  }
}

/* A phone has no room for three columns: each row is its name and state, with the scopes under them, and the heading row goes. */
@container view (max-width: 30rem) {
  .table.table-keep.perm-table {
    display: block;
  }

  .table.table-keep.perm-table thead {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  .table.table-keep.perm-table tbody {
    display: block;
  }

  .table.table-keep.perm-table tbody tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.25rem 0.75rem;
    padding: 0.625rem 1.25rem;
    border-bottom: 1px solid var(--p-content-border-color);
  }

  .table.table-keep.perm-table tbody td {
    display: block;
    padding: 0;
    border: 0;
  }

  .perm-table td:first-child {
    min-width: 0;
  }

  .perm-table td:last-child {
    grid-area: 1 / 2;
  }

  .perm-table .scopes {
    grid-column: 1 / -1;
  }
}

/* Large text in a phone: the state goes under the name instead of squeezing it. */
@container view (max-width: 20rem) {
  .table.table-keep.perm-table tbody tr {
    grid-template-columns: minmax(0, 1fr);
  }

  .perm-table td:last-child {
    grid-area: 2 / 1;
    justify-self: start;
  }

  .perm-table .scopes {
    grid-row: 3;
  }
}

/* Plain paragraphs under a card's rows, as in the single-file prototype's .help. */
.perm-help {
  margin: 0;
  padding-top: 0.75rem;
  padding-bottom: 1.25rem;
}

/* A phone: the title takes the row and a button that does not fit wraps under it, at the left (the prototype's card head). */
@media (max-width: 600px) {
  .card-head .push {
    margin-left: 0;
  }

  .card-head .card-title {
    flex: 1 1 auto;
  }
}
</style>
