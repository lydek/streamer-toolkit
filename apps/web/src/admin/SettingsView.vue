<template>
  <FullPage :title="t('settings.title')">
    <div class="settings">
      <!-- One section at a time (route /settings/:section); every section stays mounted, so loading and saving
           work as on one page and switching is a route change (which submits a field still being edited). -->
      <nav
        ref="menuEl"
        class="settings-menu"
        :class="{ 'at-end': menuAtEnd }"
        :aria-label="t('settings.sections')"
        @scroll.passive="checkMenuEnd"
      >
        <template v-for="s in SECTIONS" :key="s">
          <RouterLink :to="`/settings/${s}`" replace :aria-current="s === section ? 'page' : undefined">
            <i :class="SECTION_ICONS[s]" aria-hidden="true"></i>
            <span class="tab-label" :data-label="t(`settings.menu.${s}`)">{{ t(`settings.menu.${s}`) }}</span>
          </RouterLink>
          <!-- Under 功能, while it is open: each group, to jump straight to it, with how many of its features are on. -->
          <template v-if="s === 'features' && section === 'features' && modules">
            <a v-for="g in featureGroups" :key="g.id" :href="`#fg-${g.id}`" class="sub" @click.prevent="jumpToGroup(g.id)">
              {{ t(`nav.groups.${g.id}`) }}<span class="sub-count">{{ g.on }}/{{ g.all }}</span>
            </a>
          </template>
        </template>
      </nav>
      <div class="settings-body">
        <section v-show="section === 'general'" aria-labelledby="general">
          <h2 id="general" tabindex="-1">{{ t('settings.general') }}</h2>
          <p v-if="unreadable" role="alert">{{ t('settings.unreadable') }}</p>
          <!-- Dragging changes only the preview; letting go applies it to the window, so the page does not jump. -->
          <FormPanel>
            <FormRow :label="t('settings.textSize')" input-id="text-size">
              <span class="slider">
                <input
                  id="text-size"
                  type="range"
                  :min="TEXT_SIZE.min"
                  :max="TEXT_SIZE.max"
                  :step="TEXT_SIZE.step"
                  :value="textDraft"
                  aria-describedby="text-size-preview"
                  @input="textDraft = Number(($event.target as HTMLInputElement).value)"
                  @change="commitTextSize"
                />
                <output for="text-size">{{ textDraft }}%</output>
              </span>
              <p id="text-size-preview" class="preview" :style="{ fontSize: `${textDraft / textSize}rem` }">
                {{ t('settings.textSizePreview') }}
              </p>
            </FormRow>
          </FormPanel>
          <p v-if="ask.value.value === undefined">{{ loadText }}</p>
          <!-- Each switch shows once its own setting has loaded, so one failing read does not hide the other. -->
          <FormPanel v-if="ask.value.value !== undefined || checkUpdates.value.value !== undefined">
            <FormRow v-if="ask.value.value !== undefined" :label="t('settings.askBeforeClose')" input-id="ask-before-close" end>
              <ToggleSwitch v-model="ask.value.value" input-id="ask-before-close" @update:model-value="ask.commit()" />
            </FormRow>
            <FormRow v-if="checkUpdates.value.value !== undefined" :label="t('update.check')" input-id="check-updates" end>
              <ToggleSwitch v-model="checkUpdates.value.value" input-id="check-updates" @update:model-value="checkUpdates.commit()" />
            </FormRow>
          </FormPanel>
          <FormPanel :heading="t('outputDevice.heading')">
            <OutputDevicePicker />
          </FormPanel>
        </section>

        <section v-show="section === 'connections'" class="card conn-card" aria-labelledby="twitch">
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
              outlined
              :disabled="busy"
              @click="logout"
            />
          </div>
          <div ref="twitchBody" class="card-body">
            <TwitchSignIn :overview="overview" :busy="busy" :run="run" place="settings" />
            <!-- Not built yet: grey. -->
            <p class="off">
              {{ t('settings.twitch.bot') }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
            </p>
          </div>
        </section>

        <!-- What each feature's Twitch scopes are and whether this sign-in granted them; the button opens the
             permission list (docs/decisions.md Twitch scope). -->
        <section
          v-if="overview?.status.state === 'signed_in'"
          v-show="section === 'connections'"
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
                <td>{{ r.name }}</td>
                <td class="scopes">{{ r.scopes.join('、') }}</td>
                <td><Tag :value="t(`settings.permissions.states.${r.state}`)" :severity="STATE_LOOK[r.state]" /></td>
              </tr>
            </tbody>
          </table>
          <p class="card-body perm-help">{{ t('settings.permissions.help') }}</p>
        </section>

        <section v-show="section === 'connections'" class="card conn-card" aria-labelledby="obs">
          <div class="card-head">
            <span class="badge-icon tint-blue" aria-hidden="true"><i class="pi pi-desktop"></i></span>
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
          <div v-else v-show="obsEditing" id="obs-form" class="obs-form" @keydown.escape.prevent.stop="closeObsEdit">
            <div class="obs-rows">
              <FormRow :label="t('settings.obs.host')" input-id="obs-host">
                <InputText
                  id="obs-host"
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
              <Button v-if="passwordSet" :label="t('settings.obs.removePassword')" outlined :disabled="busy" @click="removePassword" />
              <Button id="obs-done" class="push" :label="t('settings.obs.done')" @click="closeObsEdit" />
            </div>
          </div>
        </section>

        <!-- 遙控台: the console listener and its paired devices (docs/design/pairing.md). Pairing shows up through
             console.devices, never by asking again. -->
        <section v-show="section === 'console'" class="card conn-card" aria-labelledby="console">
          <div class="card-head">
            <span class="badge-icon tint-primary" aria-hidden="true"><i class="pi pi-mobile"></i></span>
            <div class="card-title">
              <h2 id="console" tabindex="-1">{{ t('settings.console.title') }}</h2>
              <span v-if="con.view.value" class="sub">
                <span class="dot" :class="consoleDot" aria-hidden="true"></span>
                {{ consoleState }}
              </span>
            </div>
            <ToggleSwitch
              v-if="con.view.value"
              class="push"
              :model-value="con.view.value.enabled"
              :disabled="con.busy.value"
              :aria-label="t('settings.console.toggle')"
              @update:model-value="switchConsole"
            />
          </div>
          <p v-if="!con.view.value" class="card-body">{{ con.loadFailed.value ? t('home.loadFailed') : t('app.loading') }}</p>
          <div v-else-if="con.view.value.enabled" class="obs-rows">
            <FormRow :label="t('settings.console.url')">
              <span class="inline">
                <code>{{ consoleUrl(con.view.value) }}</code>
                <Button :label="t('settings.console.copy')" icon="pi pi-copy" severity="secondary" size="small" @click="copyConsoleUrl" />
              </span>
              <template #hint>{{ t('settings.console.urlHint') }}</template>
            </FormRow>
            <FormRow :label="t('settings.console.port')" input-id="console-port">
              <span class="inline">
                <InputText
                  id="console-port"
                  v-model="consolePort"
                  class="port-input"
                  inputmode="numeric"
                  autocomplete="off"
                  :aria-invalid="portError ? true : undefined"
                  :aria-describedby="portError ? 'console-port-err' : undefined"
                  @keydown.enter.prevent="askPort"
                />
                <Button :label="t('settings.console.apply')" severity="secondary" size="small" :disabled="con.busy.value" @click="askPort" />
              </span>
              <template v-if="portError" #hint>
                <span id="console-port-err" class="field-error" role="alert">{{ portError }}</span>
              </template>
            </FormRow>
          </div>
        </section>

        <section v-show="section === 'console'" class="card conn-card" aria-labelledby="console-devices">
          <div class="card-head">
            <div class="card-title">
              <h2 id="console-devices">{{ t('settings.console.devices') }}</h2>
              <span v-if="consoleDevices.length" id="console-devices-sub" class="sub">
                {{ t(con.full.value ? 'settings.console.fullNote' : 'settings.console.count', { n: consoleDevices.length }) }}
              </span>
            </div>
            <Button
              class="push"
              :label="t('settings.console.add')"
              icon="pi pi-plus"
              :disabled="!con.listening.value || con.full.value"
              :aria-describedby="consoleDevices.length ? 'console-devices-sub' : undefined"
              @click="openPair"
            />
          </div>
          <p v-if="!consoleDevices.length" class="card-body console-empty">
            <i class="pi pi-mobile" aria-hidden="true"></i>{{ t('settings.console.empty') }}
          </p>
          <template v-else>
            <table class="table console-devices">
              <thead>
                <tr>
                  <th scope="col">{{ t('settings.console.name') }}</th>
                  <th scope="col">{{ t('settings.console.pairedAt') }}</th>
                  <th scope="col">{{ t('settings.console.lastUsed') }}</th>
                  <th scope="col"><span class="sr-only">{{ t('settings.console.actions') }}</span></th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="d in consoleDevices" :key="d.id">
                  <th scope="row">{{ d.name }}</th>
                  <td>{{ shortTime(d.createdAt) }}</td>
                  <td>{{ usedText(d.lastUsedAt) }}</td>
                  <td class="num">
                    <Button :label="t('settings.console.revoke')" text :aria-label="t('settings.console.revokeLabel', { name: d.name })" @click="askRevoke(d)" />
                  </td>
                </tr>
              </tbody>
            </table>
            <div class="card-foot">
              <Button :label="t('settings.console.revokeAll')" text @click="askRevokeAll" />
            </div>
          </template>
        </section>

        <section v-show="section === 'features'" aria-labelledby="features">
          <h2 id="features" tabindex="-1">{{ t('settings.features') }}</h2>
          <FeatureList
            :modules="modules"
            :busy="busy"
            :load-text="loadText"
            :with-settings="['checkin']"
            @toggle="toggleModule"
            @bulk="bulkModules"
            @service="switchService"
            @scopes="grantThenEnable"
          >
            <!-- Check-in's held redemptions belong to its switch; its rules have their own page (打卡規則). -->
            <template #settings>
              <CheckinOutbox ref="checkinOutbox" :state="checkinState" @close="(n) => disableDialog?.open(n)" @error="report" />
            </template>
          </FeatureList>
        </section>

        <section v-for="s in SOON" v-show="section === s" :key="s" :aria-labelledby="`soon-${s}`">
          <h2 :id="`soon-${s}`" tabindex="-1">{{ t(`settings.menu.${s}`) }}</h2>
          <p>{{ t(`settings.soon.${s}`) }}</p>
          <!-- Dev mode shows the screen drawn ahead of its backend (tabs.ts showUnbuilt). -->
          <template v-if="showUnbuilt()">
            <SettingsProfiles v-if="s === 'profiles'" />
            <SettingsHotkeys v-else />
          </template>
          <p v-else class="soon"><i class="pi pi-hourglass" aria-hidden="true"></i>{{ t('pages.soon') }}</p>
        </section>

        <section v-show="section === 'debug'" aria-labelledby="debug">
          <h2 id="debug" tabindex="-1">{{ t('settings.menu.debug') }}</h2>
          <TroubleshootPanel v-if="section === 'debug'" />
        </section>

        <section v-show="section === 'backup'" aria-labelledby="backup">
          <h2 id="backup" tabindex="-1">{{ t('settings.backup') }}</h2>
          <RecordRetention />
          <BackupRestore />
        </section>

        <section v-show="section === 'about'" aria-labelledby="about">
          <h2 id="about" tabindex="-1">{{ t('settings.about') }}</h2>
          <FormPanel>
            <FormRow :label="t('settings.version')">
              {{ t('app.name') }} {{ version }}
              <!-- Looks now, whatever the automatic check is set to; a dev build has nowhere to look. -->
              <span class="check-now">
                <Button
                  :label="t('settings.checkNow.button')"
                  icon="pi pi-refresh"
                  size="small"
                  outlined
                  :disabled="!canCheck || checking"
                  :aria-describedby="canCheck ? undefined : 'check-now-why'"
                  @click="checkNow"
                />
                <span v-if="!canCheck" id="check-now-why" class="muted">{{ t('settings.checkNow.unavailable') }}</span>
                <span v-else-if="checking" role="status">{{ t('settings.checkNow.checking') }}</span>
                <span v-else-if="checkResult" :role="checkResult.result === 'failed' ? 'alert' : 'status'">{{ checkText(checkResult) }}</span>
                <!-- The header notice stays away while the check is off or this version was skipped: download from here. -->
                <Button
                  v-if="!checking && checkResult?.result === 'available'"
                  :label="t('update.download')"
                  icon="pi pi-external-link"
                  size="small"
                  text
                  @click="download"
                />
              </span>
            </FormRow>
            <FormRow :label="t('settings.licenseLabel')">{{ t('settings.license') }}</FormRow>
            <details class="more" @toggle="loadLicenses">
              <summary>{{ t('settings.thirdParty') }}</summary>
              <p v-if="licenses === undefined">{{ licensesFailed ? t('home.loadFailed') : t('app.loading') }}</p>
              <!-- Plain text: interpolation escapes it. Focusable so the keyboard can scroll it. -->
              <pre v-else class="licenses" tabindex="0" :aria-label="t('settings.thirdParty')">{{ licenses }}</pre>
            </details>
          </FormPanel>
        </section>
      </div>
    </div>
    <dialog ref="pairEl" class="sheet" aria-labelledby="pair-title" @close="void con.dropCode()">
      <h2 id="pair-title">{{ t('settings.console.pairTitle') }}</h2>
      <template v-if="con.code.value && con.view.value">
        <p>{{ t('settings.console.pairText', { url: consoleUrl(con.view.value) }) }}</p>
        <p class="code-big" :class="{ gone: !con.left.value }">
          <span aria-hidden="true">{{ spacedCode(con.code.value.code) }}</span>
          <span class="sr-only">{{ t('settings.console.codeLabel', { digits: con.code.value.code.split('').join(' ') }) }}</span>
        </p>
        <p v-if="con.left.value" class="muted">{{ t('settings.console.left', { time: clock(con.left.value) }) }}</p>
        <p v-else class="field-error" role="alert">{{ t('settings.console.expired') }}</p>
      </template>
      <div class="buttons sheet-actions">
        <Button :label="t('twitch.cancel')" text autofocus @click="pairEl?.close()" />
        <Button :label="t('settings.console.newCode')" :severity="con.left.value ? 'secondary' : undefined" @click="renewCode" />
      </div>
    </dialog>
    <dialog ref="revokeEl" class="sheet" aria-labelledby="revoke-title" @close="onRevokeClose">
      <h2 id="revoke-title">{{ t('settings.console.revokeTitle', { name: revoking?.name ?? '' }) }}</h2>
      <p>{{ t('settings.console.revokeText') }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('twitch.cancel')" text autofocus @click="revokeEl?.close()" />
        <Button :label="t('settings.console.revoke')" severity="danger" @click="revokeEl?.close('ok')" />
      </div>
    </dialog>
    <dialog ref="revokeAllEl" class="sheet" aria-labelledby="revoke-all-title" @close="onRevokeAllClose">
      <h2 id="revoke-all-title">{{ t('settings.console.revokeAllTitle', { n: consoleDevices.length }) }}</h2>
      <p>{{ t('settings.console.revokeAllText') }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('twitch.cancel')" text autofocus @click="revokeAllEl?.close()" />
        <Button :label="t('settings.console.revokeAll')" severity="danger" @click="revokeAllEl?.close('ok')" />
      </div>
    </dialog>
    <dialog ref="portEl" class="sheet" aria-labelledby="port-title" @close="onPortClose">
      <h2 id="port-title">{{ t('settings.console.portTitle', { port: pendingPort }) }}</h2>
      <p>{{ t('settings.console.portText', { url: `http://127.0.0.1:${pendingPort}/` }) }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('twitch.cancel')" text autofocus @click="portEl?.close()" />
        <Button :label="t('settings.console.portOk')" severity="danger" @click="portEl?.close('ok')" />
      </div>
    </dialog>
    <CheckinDisableDialog ref="disableDialog" @choose="disableCheckin" @cancel="pendingBulk = pendingService = undefined" />
  </FullPage>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'primevue/button'
import InputText from 'primevue/inputtext'
import Tag from 'primevue/tag'
import ToggleSwitch from 'primevue/toggleswitch'
import { useToast } from 'primevue/usetoast'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { version } from '../../../desktop/tauri.conf.json'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import BackupRestore from './BackupRestore.vue'
import OutputDevicePicker from './OutputDevicePicker.vue'
import TroubleshootPanel from './TroubleshootPanel.vue'
import RecordRetention from './RecordRetention.vue'
import CheckinDisableDialog from './CheckinDisableDialog.vue'
import CheckinOutbox from './CheckinOutbox.vue'
import { useDrawerSetting } from './drawer'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import FeatureList from './FeatureList.vue'
import { keepFocus } from './page'
import { revealCurrentTab } from './tabs'
import { FEATURES, SCOPE_ROWS, type Service, isOn, pickedElsewhere, shareModules, unusedBy } from './features'
import { saveServices, useServices } from './services'
import SettingsHotkeys from './SettingsHotkeys.vue'
import SettingsProfiles from './SettingsProfiles.vue'
import { pendingGrant, requestScopes, signIn } from './scopes'
import { GROUPS, showUnbuilt } from './tabs'
import { PORT_MAX, PORT_MIN, ago, clock, consoleUrl, parsePort, spacedCode, useConsoleSettings } from './consoleSettings'
import { errorToast, successToast, twitchOverview, useLiveEvents } from './home'
import TwitchSignIn from './TwitchSignIn.vue'
import { TEXT_SIZE, saveTextSize, useTextSize } from './textsize'

// Settings apply at once, like a drawer's (no Save button); leaving the page submits a field still being edited.
const { t } = useI18n()
const toast = useToast()
const route = useRoute()

const SECTIONS = ['general', 'connections', 'console', 'features', 'profiles', 'hotkeys', 'debug', 'backup', 'about'] as const
const SECTION_ICONS: Record<(typeof SECTIONS)[number], string> = {
  general: 'pi pi-sliders-h',
  connections: 'pi pi-link',
  console: 'pi pi-mobile',
  features: 'pi pi-th-large',
  profiles: 'pi pi-clone',
  hotkeys: 'pi pi-bolt',
  debug: 'pi pi-wrench',
  backup: 'pi pi-database',
  about: 'pi pi-info-circle',
}
/** Sections of later phases: they say so and call nothing. */
const SOON = ['profiles', 'hotkeys'] as const
const section = computed(() => (route.params.section as string | undefined) ?? 'general')
const router = useRouter()
// Switching sections moves focus to the new section's heading, like entering a page; a hash naming a heading in the
// shown section (a status light's #obs) wins, also when only the hash changes.
const HEADINGS: Record<string, string> = { general: 'general', connections: 'twitch', console: 'console', features: 'features', backup: 'backup', about: 'about' }
watch([section, () => route.hash], ([s, hash]) =>
  nextTick(() => {
    const named = hash ? document.getElementById(decodeURIComponent(hash.slice(1))) : null
    // v-show hides the other sections with an inline display: none.
    const shown = named?.closest('section')?.style.display !== 'none' ? named : null
    ;(shown ?? document.getElementById(HEADINGS[s] ?? `soon-${s}`))?.focus()
  }),
)

// Kept on the latest `twitch.status` by the app bar; read again after own actions (`refresh`).
const overview = twitchOverview
const modules = ref<Schemas['ModuleState'][]>()
const loadFailed = ref(false)
const busy = ref(false)
const passwordSet = ref(false)
// The connection state follows the live stream; the first read covers the time before its snapshot.
const loadedObsStatus = ref<Schemas['ObsStatusPayload']>()
const live = useLiveEvents()

// 遙控台.
const consoleDevices = computed(() => live.value.consoleDevices ?? [])
const pairEl = ref<HTMLDialogElement>()
const revokeEl = ref<HTMLDialogElement>()
const revokeAllEl = ref<HTMLDialogElement>()
const portEl = ref<HTMLDialogElement>()
const con = useConsoleSettings(
  computed(() => live.value.consoleDevices),
  (device) => {
    pairEl.value?.close()
    toast.add(successToast(t('settings.console.paired', { name: device.name })))
  },
)
const consolePort = ref('')
const portInputError = ref('')
const pendingPort = ref(0)
const revoking = ref<Schemas['Device']>()
watch(
  () => con.view.value?.port,
  (port) => {
    if (port !== undefined) consolePort.value = String(port)
  },
)
const consoleState = computed(() => {
  const v = con.view.value
  if (!v?.enabled) return t('settings.console.state.off')
  if (v.status.state === 'listening') return t('settings.console.state.listening')
  if (v.status.state === 'failed') return t(v.status.code === 'console.port_in_use' ? 'settings.console.state.portInUse' : 'settings.console.state.failed')
  return t('settings.console.state.starting')
})
const consoleDot = computed(() => {
  const v = con.view.value
  if (!v?.enabled) return 'dot-muted'
  return { listening: 'dot-green', failed: 'dot-red', off: 'dot-yellow' }[v.status.state]
})
/** A typed port that is not one, the Host refusing it, or the saved one failing to start. */
const portError = computed(() => {
  if (portInputError.value) return portInputError.value
  const status = con.view.value?.status
  return status?.state === 'failed' ? errorMessage(status.code, { port: status.port }) : ''
})
const reportConsole = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
const shortTime = (at: string) =>
  new Date(at).toLocaleString('zh-TW', { month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false })
function usedText(at: string) {
  const [key, n] = ago(at)
  return t(`settings.console.${key}`, { n })
}

async function switchConsole(on: boolean) {
  try {
    await con.save(on, con.view.value!.port)
  } catch (e) {
    reportConsole(e)
  }
}

async function copyConsoleUrl() {
  try {
    await navigator.clipboard.writeText(consoleUrl(con.view.value!))
    toast.add(successToast(t('settings.console.copied')))
  } catch {
    toast.add(errorToast(t('settings.console.copyFailed')))
  }
}

function askPort() {
  const port = parsePort(consolePort.value)
  if (port === undefined) {
    portInputError.value = t('settings.console.portRange', { min: PORT_MIN, max: PORT_MAX })
    return
  }
  portInputError.value = ''
  if (port === con.view.value!.port) return
  pendingPort.value = port
  portEl.value!.returnValue = ''
  portEl.value!.showModal()
}

// Esc and Cancel keep the old port.
async function onPortClose() {
  if (portEl.value!.returnValue !== 'ok') {
    consolePort.value = String(con.view.value!.port)
    return
  }
  try {
    await con.save(con.view.value!.enabled, pendingPort.value)
    toast.add(successToast(t('settings.console.portDone', { port: pendingPort.value })))
  } catch (e) {
    if (e instanceof ApiError && e.code === 'console.port_invalid') portInputError.value = errorMessage(e.code)
    else reportConsole(e)
  }
}

async function openPair() {
  try {
    await con.newCode()
    pairEl.value!.showModal()
  } catch (e) {
    reportConsole(e)
  }
}

async function renewCode() {
  try {
    await con.newCode()
    toast.add({ severity: 'info', summary: t('settings.console.newCodeDone'), life: 3000 })
  } catch (e) {
    reportConsole(e)
  }
}

function askRevoke(device: Schemas['Device']) {
  revoking.value = device
  revokeEl.value!.returnValue = ''
  revokeEl.value!.showModal()
}

async function onRevokeClose() {
  const device = revoking.value
  if (revokeEl.value!.returnValue !== 'ok' || !device) return
  try {
    await con.revoke(device.id)
    toast.add(successToast(t('settings.console.revoked', { name: device.name })))
  } catch (e) {
    reportConsole(e)
  }
}

function askRevokeAll() {
  revokeAllEl.value!.returnValue = ''
  revokeAllEl.value!.showModal()
}

async function onRevokeAllClose() {
  if (revokeAllEl.value!.returnValue !== 'ok') return
  try {
    await con.revokeAll()
    toast.add(successToast(t('settings.console.revokedAll')))
  } catch (e) {
    reportConsole(e)
  }
}

void con.load()
const obsStatus = computed(() => live.value.obs ?? loadedObsStatus.value)
const obsEditing = ref(false)
const obsEditBtn = ref<{ $el: HTMLElement }>()
let timer: number | undefined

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
  document.getElementById('obs-host')?.focus()
}

async function closeObsEdit() {
  // Commit any still-focused field before collapsing; keep open if validation or save fails.
  const ok = await obsHost.commit() && await obsPort.commit() && await commitPassword()
  if (!ok) return
  obsEditing.value = false
  await nextTick()
  obsEditBtn.value?.$el.focus()
}

const loadText = computed(() => t(loadFailed.value ? 'home.loadFailed' : 'app.loading'))

const textSize = useTextSize()
const textDraft = ref(textSize.value)
watch(textSize, (n) => (textDraft.value = n))
async function commitTextSize() {
  try {
    await saveTextSize(textDraft.value)
  } catch (e) {
    textDraft.value = textSize.value
    report(e)
  }
}

// Saved values are undefined until loaded; their fields show only after that.
const askSaved = ref<boolean>()
const unreadable = ref(false)
const ask = useDrawerSetting(askSaved, (v) => api(client.PUT('/api/admin/general', { body: { ask_before_close: v! } })))

const checkSaved = ref<boolean>()
const checkUpdates = useDrawerSetting(checkSaved, (v) =>
  api(client.PUT('/api/admin/update/check', { body: { enabled: v! } })),
)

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
  return Number.isInteger(port) && port >= 1 && port <= 65535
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

// Generated at release build time (scripts/third-party-licenses.mjs) into the frontend's public folder, so dev
// builds have none and show the load failure.
const licenses = ref<string>()
const licensesFailed = ref(false)
async function loadLicenses(e: Event) {
  if (!(e.target as HTMLDetailsElement).open || licenses.value !== undefined) return
  licensesFailed.value = false
  try {
    const res = await fetch('/THIRD_PARTY_LICENSES.txt')
    if (!res.ok || !res.headers.get('content-type')?.startsWith('text/plain')) throw new Error(String(res.status))
    licenses.value = await res.text()
  } catch {
    licensesFailed.value = true
  }
}

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

// Signing out from the card head: the sign-in button that replaces it takes focus.
const twitchBody = ref<HTMLElement>()
async function logout() {
  await run(() => api(client.POST('/api/admin/twitch/logout')))
  await keepFocus(() => twitchBody.value?.querySelector<HTMLElement>('button'))
}

async function run(action: () => Promise<unknown>) {
  busy.value = true
  try {
    await action()
    await refresh()
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function refreshTwitch() {
  overview.value = await api(client.GET('/api/admin/twitch'))
}

async function refreshModules() {
  modules.value = await api(client.GET('/api/admin/modules'))
  shareModules(modules.value)
}

async function refresh() {
  await Promise.all([refreshTwitch(), refreshModules()])
}

async function loadGeneral() {
  const before = askSaved.value
  const { ask_before_close, settings_unreadable } = await api(client.GET('/api/admin/general'))
  unreadable.value = settings_unreadable ?? false
  // A toggle saved while this read was in flight is newer than what it returned.
  if (askSaved.value === before) askSaved.value = ask_before_close
}

async function loadUpdateCheck() {
  const state = await api(client.GET('/api/admin/update'))
  checkSaved.value = state.check
  canCheck.value = state.can_check
}

// 「檢查新版」 in About: its own answer, apart from the automatic check and the skipped release.
const canCheck = ref(true)
const checking = ref(false)
const checkResult = ref<Schemas['ManualCheck']>()
const checkText = (c: Schemas['ManualCheck']) =>
  c.result === 'available'
    ? t(c.skipped ? 'settings.checkNow.availableSkipped' : 'settings.checkNow.available', { version: c.version })
    : t(`settings.checkNow.${c.result === 'up_to_date' ? 'upToDate' : c.result}`)
async function checkNow() {
  checking.value = true
  checkResult.value = undefined
  try {
    checkResult.value = await api(client.POST('/api/admin/update/check-now'))
  } catch {
    checkResult.value = { result: 'failed', version: null, skipped: false }
  } finally {
    checking.value = false
  }
}

// The command opens a fixed releases page; it takes no URL.
async function download() {
  try {
    await invoke('open_download_page')
  } catch (e) {
    toast.add(errorToast(errorMessage(String(e))))
  }
}

async function loadObs() {
  const obs = await api(client.GET('/api/admin/obs'))
  Object.assign(savedAddress, { host: obs.host, port: obs.port })
  hostSaved.value = obs.host
  portSaved.value = String(obs.port)
  passwordSet.value = obs.password_set
  loadedObsStatus.value = obs.status
}

// Each group loads on its own, so one failing endpoint (e.g. the Credential Manager behind OBS) does not hide
// the others, above all the module switches an emptied home sends the user to. Twitch is polled throughout.
async function load() {
  const results = await Promise.allSettled([
    askSaved.value === undefined && loadGeneral(),
    checkSaved.value === undefined && loadUpdateCheck(),
    hostSaved.value === undefined && loadObs(),
    modules.value === undefined && refreshModules(),
  ])
  const failed = results.find((r) => r.status === 'rejected')
  if (failed) {
    loadFailed.value = true
    throw failed.reason
  }
}

// The close hint's "Don't show again" can change this while the page is open; the window is hidden then, so
// reading it again when the window is shown or focused again is enough.
const reloadGeneral = () => {
  if (document.visibilityState === 'visible') void loadGeneral().catch(() => {})
}

const disableDialog = ref<InstanceType<typeof CheckinDisableDialog>>()
const checkinOutbox = ref<InstanceType<typeof CheckinOutbox>>()
const checkinState = computed(() => modules.value?.find((m) => m.id === 'checkin'))

const putModule = (id: string, enabled: boolean, close = false) =>
  run(async () => {
    await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled, close } }))
    await checkinOutbox.value?.load()
  })
// Check-ins take redemptions through the outbox, so turning them off asks whether to keep (pause) or skip them.
const toggleModule = (m: Schemas['ModuleState']) =>
  m.id === 'checkin' && m.enabled ? disableDialog.value?.open() : putModule(m.id, !m.enabled)
const disableCheckin = (mode: 'pause' | 'close') => {
  const bulk = pendingBulk.value
  const service = pendingService.value
  pendingBulk.value = pendingService.value = undefined
  if (service) return applyService(service.service, service.off, mode === 'close')
  return bulk ? applyBulk(bulk, mode === 'close') : putModule('checkin', false, mode === 'close')
}

// 使用 Twitch／OBS (FeatureList, already confirmed). Off: the choice and what goes off are saved first, then those
// modules are turned off (check-in asks pause or close first; a cancel changes nothing). On: the modules parked for
// it are turned on again, except those still needing the other service while that is unused.
const services = useServices()
const pendingService = ref<{ service: Service; off: string[] }>()
function switchService(service: Service, use: boolean, off: string[]) {
  if (use) return restoreService(service)
  if (off.includes('checkin') && checkinState.value?.enabled) {
    pendingService.value = { service, off }
    return disableDialog.value?.open()
  }
  return applyService(service, off, false)
}
const applyService = (service: Service, off: string[], closeCheckin: boolean) =>
  run(async () => {
    const before = { unused: [...services.unused], parked: [...services.parked] }
    const done: string[] = []
    try {
      await saveServices({
        unused: [...services.unused.filter((s) => s !== service), service],
        parked: [...services.parked, ...off.map((id) => ({ service, id }))],
      })
      for (const id of off) {
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: false, close: id === 'checkin' && closeCheckin } }))
        done.push(id)
      }
    } catch (e) {
      // All goes back as it was (the modules already off, then the choice), so switching the service off again
      // retries.
      for (const id of done)
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: true, close: false } })).catch(() => {})
      await saveServices(before).catch(() => {})
      await refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })
const restoreService = (service: Service) =>
  run(async () => {
    const unused = services.unused.filter((s) => s !== service)
    const stillBlocked = (id: string) => FEATURES.some((f) => f.module === id && unusedBy(f, unused).length)
    const back = services.parked.filter((p) => p.service === service && !stillBlocked(p.id))
    const before = { unused: [...services.unused], parked: [...services.parked] }
    const done: string[] = []
    try {
      // Still needing the other unused service: parked for that one now, back when it is.
      const parked = services.parked.filter((p) => !back.includes(p)).map((p) => (p.service === service ? { ...p, service: unused[0] } : p))
      await saveServices({ unused, parked })
      for (const p of back) {
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id: p.id } }, body: { enabled: true, close: false } }))
        done.push(p.id)
      }
    } catch (e) {
      // All goes back as it was (the choice, parked modules, and the ones already on again), so switching the
      // service on again retries.
      for (const id of done)
        await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id } }, body: { enabled: false, close: false } })).catch(() => {})
      await saveServices(before).catch(() => {})
      await refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })

// A whole group at once (FeatureList, already confirmed): check-in going off asks pause or close first, and nothing
// is sent if that is cancelled. Applied one by one; a failure shows its reason and the real state is read again.
const pendingBulk = ref<{ id: string; enabled: boolean }[]>()
// A feature that needs Twitch scopes (FeatureList) opens the permission list with them ticked. Features ticked while
// off, from here or any other page's list (scopes.ts pendingGrant), turn on once a sign-in grants their scopes; a
// sign-in that is declined or never finished leaves them off.
// The permission card: the base scopes, then each feature with its own: granted, waiting for a sign-in (on but not
// granted), or off.
const STATE_LOOK = { granted: 'success', waiting: 'warn', off: 'secondary' } as const
const scopeRows = computed(() => {
  const granted = new Set(overview.value?.scopes ?? [])
  const scoped = SCOPE_ROWS.filter((f) => !pickedElsewhere(f))
  const featureScopes = new Set(scoped.flatMap((f) => f.scopes))
  const rows = scoped.map((f) => ({
    id: f.id,
    name: t(`features.${f.id}.name`),
    scopes: f.scopes,
    state: f.scopes.every((s) => granted.has(s)) ? ('granted' as const) : isOn(f, modules.value ?? []) ? ('waiting' as const) : ('off' as const),
  }))
  const base = { id: 'base', name: t('features.scopes.base'), scopes: [...granted].filter((s) => !featureScopes.has(s)), state: 'granted' as const }
  return { rows: [base, ...rows], waiting: rows.filter((r) => r.state === 'waiting').length }
})
const grantThenEnable = (scopes: string[], changes: { id: string; enabled: boolean }[]) =>
  run(() => requestScopes(scopes, router, changes))
// Read on each fresh overview only, never on the grant changing, so it always compares the latest read.
watch(
  overview,
  (o) => {
    const p = pendingGrant.value
    if (!p || !o) return
    // Until the new sign-in shows its code, a signed-in overview is still the one from before it.
    if (o.status.state === 'pending') {
      if (!p.seen) pendingGrant.value = { ...p, seen: true }
      return
    }
    if (!p.seen) return
    pendingGrant.value = undefined
    if (o.status.state === 'signed_in' && p.scopes.every((s) => o.scopes?.includes(s))) void applyBulk(p.changes, false)
  },
  { immediate: true },
)

function bulkModules(changes: { id: string; enabled: boolean }[]) {
  const offCheckin = changes.some((c) => c.id === 'checkin' && !c.enabled) && checkinState.value?.enabled
  if (!offCheckin) return applyBulk(changes, false)
  pendingBulk.value = changes
  disableDialog.value?.open()
}
const applyBulk = (changes: { id: string; enabled: boolean }[], closeCheckin: boolean) =>
  run(async () => {
    try {
      for (const c of changes)
        await api(
          client.PUT('/api/admin/modules/{id}', {
            params: { path: { id: c.id } },
            body: { enabled: c.enabled, close: c.id === 'checkin' && !c.enabled && closeCheckin },
          }),
        )
    } catch (e) {
      await refresh().catch(() => {})
      throw e
    } finally {
      await checkinOutbox.value?.load()
    }
  })

// The settings menu's group links: jump to the group's heading in 功能 (and focus it, so the keyboard is there too).
const featureGroups = computed(() =>
  GROUPS.map((g) => {
    const fs = FEATURES.filter((f) => f.group === g.id && !f.openWith && !f.fixed)
    return { id: g.id, all: fs.length, on: fs.filter((f) => isOn(f, modules.value ?? [])).length }
  }).filter((g) => g.all),
)
async function jumpToGroup(id: string) {
  if (section.value !== 'features') await router.replace('/settings/features')
  await nextTick()
  const heading = document.getElementById(`fg-${id}`)
  heading?.scrollIntoView({ block: 'start' })
  heading?.focus({ preventScroll: true })
}
const removePassword = () =>
  run(async () => {
    await putObs({ password: '' })
    passwordSet.value = false
  })

// On a narrow page the menu is one row that scrolls sideways; a fade at its right edge says there is more until the
// end is reached (as the sub-tabs).
const menuEl = ref<HTMLElement>()
const menuAtEnd = ref(true)
function checkMenuEnd() {
  const el = menuEl.value
  menuAtEnd.value = !el || el.scrollLeft + el.clientWidth >= el.scrollWidth - 1
}
const menuObserver = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(checkMenuEnd)
/** Scrolls the sideways row to the open section (a no-op for the side menu), then updates the fade. */
function revealSection() {
  revealCurrentTab(menuEl.value)
  checkMenuEnd()
}
// The feature groups arrive after the first load, and show only under 功能, so the row's width changes.
watch([featureGroups, section], () => void nextTick(revealSection), { flush: 'post' })

onMounted(async () => {
  if (menuEl.value) menuObserver?.observe(menuEl.value)
  revealSection()
  window.addEventListener('focus', reloadGeneral)
  document.addEventListener('visibilitychange', reloadGeneral)
  // Groups that failed to load retry (each loads once; the Twitch status is pushed). Started before the first
  // await: leaving the page before the first load ends must still stop it.
  timer = window.setInterval(() => void load().catch(() => {}), 2000)
  await load().catch(report)
})
onBeforeUnmount(() => {
  menuObserver?.disconnect()
  window.clearInterval(timer)
  window.removeEventListener('focus', reloadGeneral)
  document.removeEventListener('visibilitychange', reloadGeneral)
})
</script>

<style scoped>
.settings {
  display: grid;
  grid-template-columns: 11rem minmax(0, 1fr);
  gap: 1.5rem;
  align-items: start;
  margin-top: 1rem;
}

.settings-body {
  container: panel / inline-size;
}

.settings-menu {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px) + 1rem);
  display: grid;
  gap: 0.125rem;
}

.settings-menu a {
  display: flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  color: var(--p-text-muted-color);
  text-decoration: none;
}

.settings-menu a > i {
  width: 1rem;
  text-align: center;
  flex-shrink: 0;
}

.settings-menu a.sub {
  display: flex;
  justify-content: space-between;
  gap: 0.5rem;
  padding: 0.25rem 0.75rem 0.25rem 1.5rem;
  font-size: 0.875rem;
}

.sub-count {
  font-variant-numeric: tabular-nums;
}

.settings-menu a:hover {
  color: var(--p-text-color);
}

.settings-menu a[aria-current='page'] {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}

/* A narrow page: the menu becomes one row that scrolls sideways. */
@container view (max-width: 40rem) {
  .settings {
    grid-template-columns: minmax(0, 1fr);
    gap: 1rem;
  }

  .settings-menu {
    position: static;
    display: flex;
    overflow-x: auto;
    scrollbar-width: none;
    mask-image: linear-gradient(to right, #000 calc(100% - 2rem), transparent);
  }

  .settings-menu.at-end {
    mask-image: none;
  }

  .settings-menu a {
    flex: none;
    white-space: nowrap;
  }

  /* The row keeps to the main sections; 功能 has its own search. */
  .settings-menu a.sub {
    display: none;
  }
}

.slider {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  max-width: 20rem;
}

.slider input {
  flex: 1;
  accent-color: var(--p-primary-color);
}

.preview {
  margin: 0.25rem 0 0;
  color: var(--p-text-muted-color);
}

/* Panels of one section, one under another. */
.form-panel + .form-panel,
p + .form-panel {
  margin-top: 1rem;
}

.check-now {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-inline-start: 0.75rem;
}

/* The about panel's third-party licenses, under its rows. */
.more {
  padding: 0.625rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.more summary {
  cursor: pointer;
}

.soon {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.5rem 0.75rem;
  border: 1px dashed var(--p-surface-500);
  border-radius: 6px;
  color: var(--p-text-muted-color);
}

.licenses {
  max-height: 60vh;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.plain {
  list-style: none;
  padding: 0;
}

.card {
  padding: 1rem 1.25rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
}

.conn-card {
  max-width: 52rem;
  padding: 0;
  border: 0;
  background: var(--p-surface-900);
}

.card-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  padding: 1rem 1.25rem;
}

.badge-icon {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
  font-size: 1.125rem;
  flex-shrink: 0;
}

/* With a line under the card title, as tall as the two (as the page header's icon, FullPage.vue):
   h2 1rem × 1.35 + gap 0.125rem + sub 0.8125rem × 1.35 ≈ 2.57rem. */
.card-head:has(.card-title .sub) .badge-icon {
  width: 2.5625rem;
  height: 2.5625rem;
}

.card-title {
  display: flex;
  flex-direction: column;
  gap: 0.125rem;
  min-width: 0;
}

.card-head h2 {
  margin: 0;
  font-size: 1rem;
  line-height: 1.35;
}

.card-title .sub {
  line-height: 1.35;
}

.sub {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  flex-shrink: 0;
}

.dot-green {
  background: var(--p-green-400);
}

.dot-yellow {
  background: var(--p-yellow-400);
}

.dot-red {
  background: var(--p-red-400);
}

.dot-muted {
  background: var(--p-surface-500);
}

.push {
  margin-left: auto;
}

.card-body {
  padding: 0 1.25rem 1rem;
}

.obs-form {
  border-top: 1px solid var(--p-surface-800);
}

.obs-rows {
  container-type: inline-size;
  padding: 0 1.25rem;
}

.card-foot {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem;
  border-top: 1px solid var(--p-surface-800);
}

.card + .card {
  margin-top: 1rem;
}

.card h2 {
  margin-top: 0;
}

.off {
  color: var(--p-text-muted-color);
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
}

/* 遙控台. */
.inline {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  min-width: 0;
}

.inline code {
  overflow-wrap: anywhere;
}

.port-input {
  max-width: 8rem;
}

.field-error {
  color: var(--p-red-400);
}

.console-empty {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  color: var(--p-text-muted-color);
}

.console-devices :is(th, td):first-child {
  padding-inline-start: 1.25rem;
  overflow-wrap: anywhere;
}

.code-big {
  margin: 0.75rem 0 0.25rem;
  font-size: 2.25rem;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.15em;
}

.code-big.gone {
  opacity: 0.35;
}

.perm-help {
  margin: 0;
  padding-top: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}
</style>
