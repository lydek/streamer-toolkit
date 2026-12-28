<template>
  <section v-show="shown" class="card conn-card" aria-labelledby="twitch">
    <div class="card-head">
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
      <div class="card-title">
        <h2 id="obs" tabindex="-1">{{ t('settings.streamingSoftware') }}</h2>
        <span id="obs-status" class="sub">
          <span class="dot" :class="obsDotClass" aria-hidden="true"></span>
          {{ obsSummary }}
        </span>
      </div>
      <Button
        v-if="obsSaved && !obsEditing"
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
    <p v-if="!obsSaved" class="card-body">{{ loadText }}</p>
    <form v-else v-show="obsEditing" id="obs-form" class="obs-form" @submit.prevent="saveObs" @keydown.escape.prevent.stop="closeObsEdit">
      <div class="obs-rows">
        <FormRow :label="t('settings.obs.host')" input-id="obs-host">
          <InputText id="obs-host" ref="obsHostInput" v-model="obsForm.host" autocomplete="off" :readonly="busy" />
        </FormRow>
        <FormRow :label="t('settings.obs.port')" input-id="obs-port">
          <InputText id="obs-port" v-model="obsForm.port" inputmode="numeric" autocomplete="off" :readonly="busy" />
        </FormRow>
        <FormRow :label="t('settings.obs.password')" input-id="obs-password">
          <!-- Write-only: the Host never returns the password, only whether one is stored. -->
          <InputText
            id="obs-password"
            v-model="obsForm.password"
            type="password"
            :readonly="busy"
            autocomplete="new-password"
            aria-describedby="obs-password-state"
          />
          <template #hint>
            <span id="obs-password-state">{{ t(passwordSet ? 'settings.obs.passwordSet' : 'settings.obs.passwordNone') }}</span>
          </template>
        </FormRow>
      </div>
      <p v-if="obsError" role="alert" class="obs-error">{{ obsError }}</p>
      <div class="card-foot">
        <Button v-if="passwordSet" :label="t('settings.obs.removePassword')" severity="secondary" :disabled="busy" @click="removePassword" />
        <Button class="push" :label="t('twitch.cancel')" severity="secondary" @click="closeObsEdit" />
        <Button type="submit" :label="t('twitch.save')" :disabled="busy" />
      </div>
    </form>
  </section>

  <!-- 練唱台, while it is on: where the 雷虎練唱台 program listens on this machine. -->
  <section v-if="boothOn" v-show="shown" class="card conn-card" aria-labelledby="singing-booth">
    <div class="card-head">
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
import { computed, nextTick, reactive, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { isPort } from '../ports'
import { formatList } from '../format'
import { ApiError, type Schemas, api, client } from './api'
import { onDrawerSubmit, useDrawerSetting } from './drawer'
import { SCOPE_ROWS, isOn } from './features'
import FormRow from './FormRow.vue'
import { twitchOverview } from './status'
import { keepFocus } from './page'
import { signIn } from './scopes'
import { useSingingBooth } from './singingBooth'
import ConfirmDialog from './ConfirmDialog.vue'
import TwitchSignIn from './TwitchSignIn.vue'
import BotAccountCard from './BotAccountCard.vue'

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
  if (s === 'signed_in') return overview.value?.eventsub_connected ? 'dot-green' : 'dot-yellow'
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
  const saved = obsSaved.value
  const addr = saved ? ` · ${saved.host}:${saved.port}` : ''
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
// 取消 drops what was typed.
function closeObsEdit() {
  resetObs()
  obsError.value = ''
  void collapseObs()
}

// The address as saved, and the form's own copy: 儲存 sends all three fields at once, or none if one is refused.
const obsSaved = ref<{ host: string; port: number }>()
const obsForm = reactive({ host: '', port: '', password: '' })
// Why the last save was refused, kept in the form until the next try or 取消.
const obsError = ref('')
const resetObs = () => Object.assign(obsForm, { host: obsSaved.value?.host ?? '', port: String(obsSaved.value?.port ?? ''), password: '' })
const obsChanged = () =>
  !!obsSaved.value && (obsForm.host !== obsSaved.value.host || obsForm.port !== String(obsSaved.value.port) || !!obsForm.password)
// One save at a time: leaving the page while 儲存 is on its way waits for that answer.
let savingObs: Promise<boolean> | null = null
const sendObs = () => (savingObs ??= putObs().finally(() => (savingObs = null)))
async function putObs() {
  let saved = false
  obsError.value = ''
  await props.run(async () => {
    const { host, password } = obsForm
    const port = Number(obsForm.port)
    try {
      if (!isPort(port)) throw new ApiError('obs.invalid_address')
      // An empty password field keeps the stored one (移除密碼 clears it); the Host validates the host name.
      await api(client.PUT('/api/admin/obs', { body: { host, port, ...(password ? { password } : {}) } }))
    } catch (e) {
      obsError.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
      // Only the password was refused: the Host saved the address before it and connects with it.
      if (e instanceof ApiError && e.code === 'obs.secret_store_failed') obsSaved.value = { host, port }
      return
    }
    obsSaved.value = { host, port }
    if (password) passwordSet.value = true
    saved = true
  })
  if (saved) resetObs()
  return saved
}
async function saveObs() {
  if (props.busy) return
  // Refused: the form stays open, its 儲存 (off while saving) with the focus again.
  if (!(await sendObs())) return keepFocus(() => obsHostInput.value?.$el)
  await collapseObs()
}
// Leaving the section or the page saves what was typed, like the other fields here; a refused one stays with its error.
onDrawerSubmit(async () => {
  if (!savingObs && !(obsEditing.value && obsChanged())) return true
  const ok = await sendObs()
  if (ok) obsEditing.value = false
  return ok
})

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
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const askLogout = () => confirm.value?.ask({ title: t('twitch.logoutTitle'), text: t('twitch.logoutText'), ok: t('twitch.logout'), then: () => void logout() })
async function logout() {
  await props.run(() => api(client.POST('/api/admin/twitch/logout')))
  // The dialog's close handler already moved the focus to the page (the 登出 button was disabled by then), so keepFocus
  // would leave it there.
  await nextTick()
  twitchBody.value?.closest('section')?.querySelector<HTMLElement>('.card-head button')?.focus()
}

async function loadObs() {
  const obs = await api(client.GET('/api/admin/obs'))
  obsSaved.value = { host: obs.host, port: obs.port }
  resetObs()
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
  const granted = new Set(overview.value?.scopes ?? [])
  const featureScopes = new Set(SCOPE_ROWS.flatMap((f) => f.scopes))
  const rows = SCOPE_ROWS.map((f) => ({
    id: f.id,
    name: t(`features.${f.id}.name`),
    scopes: f.scopes,
    state: f.scopes.every((s) => granted.has(s)) ? ('granted' as const) : f.optional ? ('unused' as const) : isOn(f, props.modules ?? []) ? ('waiting' as const) : ('off' as const),
  }))
  const base = { id: 'base', name: t('features.scopes.base'), scopes: [...granted].filter((s) => !featureScopes.has(s)), state: 'granted' as const }
  return { rows: [base, ...rows], waiting: rows.filter((r) => r.state === 'waiting').length }
})

const removePassword = () =>
  props.run(async () => {
    await api(client.PUT('/api/admin/obs', { body: { ...obsSaved.value!, password: '' } }))
    passwordSet.value = false
    // One typed before is dropped too: leaving the page would store it again.
    obsForm.password = ''
  })

defineExpose({
  /** The reads still missing (each loads once), in the page's load order. */
  loads: () => [!obsSaved.value && loadObs()],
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

.obs-error {
  margin: 0.75rem 1.25rem 0;
  color: var(--p-red-400);
  font-size: 0.875rem;
}

.obs-form {
  /* A global `form` is a flex row, where `.obs-rows` (inline-size containment) would shrink to nothing. */
  display: block;
  max-width: none;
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

.perm-table :is(th, td):last-child {
  padding-inline-end: 1.25rem;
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

/* Plain paragraphs under a card's rows. */
.perm-help {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  padding-top: 0.75rem;
  padding-bottom: 1.25rem;
}
</style>
