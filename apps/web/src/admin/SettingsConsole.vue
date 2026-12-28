<template>
  <!-- 遙控台: the console listener and its paired devices (docs/design/pairing.md). Pairing shows up through
       console.devices, never by asking again. -->
  <section v-show="shown" class="card conn-card" aria-labelledby="console">
    <div class="card-head">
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
        :model-value="switches.of('console', con.view.value.enabled)"
        :disabled="con.busy.value"
        :aria-label="t('settings.console.toggle')"
        @update:model-value="(on: boolean) => switches.click('console', on, () => switchConsole(on))"
      />
    </div>
    <LoadFailed v-if="!con.view.value && con.loadFailed.value" class="card-body" :message="t('home.loadFailed')" @retry="con.load" />
    <p v-else-if="!con.view.value" class="card-body">{{ t('app.loading') }}</p>
    <div v-else-if="con.view.value.enabled" class="obs-rows">
      <FormRow :label="t('settings.console.url')">
        <span class="inline">
          <code>{{ consoleUrl(con.view.value) }}</code>
          <CopyButton :text="consoleUrl(con.view.value)" :name="t('settings.console.url')" aria-describedby="console-url-hint" />
        </span>
        <template #hint><span id="console-url-hint">{{ t('settings.console.urlHint') }}</span></template>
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

  <section v-show="shown" class="card conn-card" aria-labelledby="console-devices">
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
    <!-- Asking again saves it again, as the Host also does by itself. -->
    <LoadFailed v-if="con.view.value?.revocation_unsaved" class="card-body" :message="t('settings.console.unsavedRevoke')" @retry="con.load" />
    <template v-if="devicesUnread">
      <p class="card-body" role="alert">{{ t('settings.console.unread') }}</p>
      <div class="card-foot">
        <Button :label="t('settings.console.revokeAll')" text @click="askRevokeAll" />
      </div>
    </template>
    <p v-else-if="!consoleDevices.length" class="card-body console-empty">
      <i class="pi pi-mobile" aria-hidden="true"></i>{{ t('settings.console.empty') }}
    </p>
    <template v-else>
      <table class="table table-keep console-devices">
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
            <td>{{ formatDayClock(d.createdAt) }}</td>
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

  <AppDialog ref="pairEl" class="sheet" aria-labelledby="pair-title" @close="void con.dropCode()">
    <h2 id="pair-title">{{ t('settings.console.pairTitle') }}</h2>
    <template v-if="con.code.value && con.view.value">
      <i18n-t keypath="settings.console.pairText" tag="p" class="copyable" scope="global">
        <template #url>{{ consoleUrl(con.view.value) }}<CopyButton :text="consoleUrl(con.view.value)" :name="t('settings.console.url')" /></template>
      </i18n-t>
      <div class="code-row">
        <p class="code-big" :class="{ gone: !con.left.value }">
          <span aria-hidden="true">{{ spacedCode(con.code.value.code) }}</span>
          <span class="sr-only">{{ t('settings.console.codeLabel', { digits: con.code.value.code.split('').join(' ') }) }}</span>
        </p>
        <CopyButton v-if="con.left.value" :text="con.code.value.code" :name="t('copy.pairCode')" />
      </div>
      <p v-if="con.left.value" class="muted">{{ t('settings.console.left', { time: formatMinSec(con.left.value) }) }}</p>
      <p v-else class="field-error" role="alert">{{ t('settings.console.expired') }}</p>
    </template>
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text autofocus @click="pairEl?.close()" />
      <Button :label="t('settings.console.newCode')" :severity="con.left.value ? 'secondary' : undefined" @click="renewCode" />
    </div>
  </AppDialog>
  <AppDialog ref="revokeEl" class="sheet" aria-labelledby="revoke-title" @close="onRevokeClose">
    <h2 id="revoke-title">{{ t('settings.console.revokeTitle', { name: revoking?.name ?? '' }) }}</h2>
    <p>{{ t('settings.console.revokeText') }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text autofocus @click="revokeEl?.close()" />
      <Button :label="t('settings.console.revoke')" severity="danger" @click="revokeEl?.close('ok')" />
    </div>
  </AppDialog>
  <AppDialog ref="revokeAllEl" class="sheet" aria-labelledby="revoke-all-title" @close="onRevokeAllClose">
    <h2 id="revoke-all-title">{{ devicesUnread ? t('settings.console.revokeUnreadTitle') : t('settings.console.revokeAllTitle', { n: consoleDevices.length }) }}</h2>
    <p>{{ t('settings.console.revokeAllText') }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text autofocus @click="revokeAllEl?.close()" />
      <Button :label="t('settings.console.revokeAll')" severity="danger" @click="revokeAllEl?.close('ok')" />
    </div>
  </AppDialog>
  <AppDialog ref="portEl" class="sheet" aria-labelledby="port-title" @close="onPortClose">
    <h2 id="port-title">{{ t('settings.console.portTitle', { port: pendingPort }) }}</h2>
    <p class="copyable">{{ t('settings.console.portText', { url: `http://127.0.0.1:${pendingPort}/` }) }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('twitch.cancel')" text autofocus @click="portEl?.close()" />
      <Button :label="t('settings.console.portOk')" severity="danger" @click="portEl?.close('ok')" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas } from './api'
import CopyButton from './CopyButton.vue'
import { ago, consoleUrl, parsePort, spacedCode, useConsoleSettings } from './consoleSettings'
import FormRow from './FormRow.vue'
import LoadFailed from './LoadFailed.vue'
import { TOAST_MS, errorToast, infoToast, successToast } from './toasts'
import { formatMinSec } from '../clock'
import { formatDayClock } from '../format'
import { PORT_MAX, PORT_MIN } from '../ports'
import { keepFocusWhile } from './page'
import { useSwitchValues } from './switchValues'

// Settings › 遙控台. `devices` is the live list of paired devices, from the page's live stream.
const props = defineProps<{ shown: boolean; devices?: Schemas['Device'][] }>()
const { t } = useI18n()
const toast = useToast()

const consoleDevices = computed(() => props.devices ?? [])
const pairEl = ref<InstanceType<typeof AppDialog>>()
const revokeEl = ref<InstanceType<typeof AppDialog>>()
/** A device that paired since shows the list again: pairing reads the file first. */
const devicesUnread = computed(() => !!con.view.value?.devices_unread && !consoleDevices.value.length)
const revokeAllEl = ref<InstanceType<typeof AppDialog>>()
const portEl = ref<InstanceType<typeof AppDialog>>()
const con = useConsoleSettings(
  computed(() => props.devices),
  (device) => {
    pairEl.value?.close()
    toast.add(successToast(t('settings.console.paired', { name: device.name })))
  },
)
// The Host sends the list again once an unsaved revocation is saved.
watch(consoleDevices, () => con.view.value?.revocation_unsaved && con.load())
keepFocusWhile(() => con.busy.value)
const switches = useSwitchValues()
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

function askPort() {
  const port = parsePort(consolePort.value)
  if (port === undefined) {
    portInputError.value = t('settings.console.portRange', { min: PORT_MIN, max: PORT_MAX })
    return
  }
  portInputError.value = ''
  if (port === con.view.value!.port) return
  pendingPort.value = port
  portEl.value!.open()
}

/** A revocation that was not saved is said on the card too, until it is. */
async function reportRevocation(e: unknown) {
  reportConsole(e)
  await con.load()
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
    else await reportRevocation(e)
  }
}

async function openPair() {
  try {
    await con.newCode()
    pairEl.value?.open()
  } catch (e) {
    reportConsole(e)
  }
}

async function renewCode() {
  try {
    await con.newCode()
    toast.add({ ...infoToast(t('settings.console.newCodeDone')), life: TOAST_MS.short })
  } catch (e) {
    reportConsole(e)
  }
}

function askRevoke(device: Schemas['Device']) {
  revoking.value = device
  revokeEl.value!.open()
}

async function onRevokeClose() {
  const device = revoking.value
  if (revokeEl.value!.returnValue !== 'ok' || !device) return
  try {
    await con.revoke(device.id)
    toast.add(successToast(t('settings.console.revoked', { name: device.name })))
  } catch (e) {
    await reportRevocation(e)
  }
}

function askRevokeAll() {
  revokeAllEl.value!.open()
}

async function onRevokeAllClose() {
  if (revokeAllEl.value!.returnValue !== 'ok') return
  try {
    await con.revokeAll()
    toast.add(successToast(t('settings.console.revokedAll')))
    if (devicesUnread.value || con.view.value?.revocation_unsaved) await con.load()
  } catch (e) {
    await reportRevocation(e)
  }
}

void con.load()
</script>

<style scoped src="./settingsCard.css"></style>

<style scoped>
.card-foot {
  justify-content: flex-end;
}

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
  flex: 1 1 6rem;
  width: 6rem;
  min-width: 0;
  max-width: 20rem;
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

/* Narrow: still a table (`.table-keep`), with room at the card's edges. */
@container view (max-width: 45rem) {
  .console-devices :is(th, td):first-child {
    padding-inline-start: 1.25rem;
  }

  .console-devices :is(th, td):last-child {
    padding-inline-end: 1.25rem;
  }

  .console-devices td {
    white-space: nowrap;
  }
}

/* A phone: the port box takes the row; a device shows its name, when it was last used and the button; the time it was
   paired waits for a wider window. */
@container view (max-width: 30rem) {
  .port-input {
    max-width: none;
  }

  .console-devices :is(th, td):nth-child(2) {
    display: none;
  }

  /* 320px at 150% text: when it was last used (and its heading) may wrap, so the row fits. */
  .console-devices :is(th, td) {
    white-space: normal;
  }
}

.code-big {
  font-size: 2.25rem;
  font-variant-numeric: tabular-nums;
  letter-spacing: 0.15em;
}

.code-big.gone {
  opacity: 0.35;
}

.table tbody th {
  font-weight: 400;
}
</style>
