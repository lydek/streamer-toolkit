<template>
  <!-- 首次設定: five steps on a data folder that never finished or skipped them (setup.ts); Settings → Connections
       can change all of it later. -->
  <main class="setup-page">
    <div class="setup">
      <div class="brand">
        <span class="logo" aria-hidden="true"><i class="pi pi-video"></i></span>
        <div>
          <span class="brand-name">{{ t('app.name') }}</span>
          <h1 class="title">{{ t('setup.title') }}</h1>
        </div>
      </div>
      <!-- A bar a step, lit up to the current one; the names go under the bars. -->
      <ol class="steps" :aria-label="t('setup.steps')">
        <li v-for="(s, i) in STEPS" :key="s" :aria-current="i === step ? 'step' : undefined" :class="{ done: i < step }">
          {{ t(`setup.step.${s}`) }}
        </li>
      </ol>

      <section class="panel" :aria-labelledby="`setup-${STEPS[step]}`">
        <h2 :id="`setup-${STEPS[step]}`" ref="heading" tabindex="-1">{{ t(`setup.heading.${STEPS[step]}`) }}</h2>

        <!-- Every field of Twitch's register form, two-factor first (Twitch refuses to register an app without it). -->
        <template v-if="STEPS[step] === 'register'">
          <p class="muted">{{ t('setup.register.intro') }}</p>
          <ol class="guide">
            <li>
              {{ t('setup.register.twoFactor') }}
              <div><Button :label="t('setup.register.openSecurity')" icon="pi pi-external-link" text size="small" @click="openPage('security')" /></div>
            </li>
            <li>
              {{ t('setup.register.console') }}
              <div>
                <Button :label="t('setup.register.openConsole')" icon="pi pi-external-link" severity="secondary" size="small" @click="openPage('console')" />
              </div>
              <p class="copy">
                <code>{{ COPY.console }}</code>
                <Button icon="pi pi-copy" text :aria-label="t('setup.copy.console')" @click="copy(COPY.console)" />
              </p>
            </li>
            <li>{{ t('setup.register.name') }}</li>
            <li>
              {{ t('setup.register.redirect') }}
              <p class="copy">
                <code>{{ COPY.redirect }}</code>
                <Button icon="pi pi-copy" text :aria-label="t('setup.copy.redirect')" @click="copy(COPY.redirect)" />
              </p>
            </li>
            <li>{{ t('setup.register.type') }}</li>
            <li>{{ t('setup.register.manage') }}</li>
          </ol>
        </template>

        <!-- The step's own field: 下一步 (or Enter) checks and saves it, and an error stays under the field. -->
        <form v-else-if="STEPS[step] === 'clientId'" class="client-id" @submit.prevent="next">
          <p class="muted">{{ t('setup.clientIdHint') }}</p>
          <label for="setup-client-id">{{ t('twitch.clientId') }}</label>
          <InputText
            id="setup-client-id"
            v-model="clientId"
            autocomplete="off"
            :readonly="busy"
            :invalid="!!clientIdError"
            :aria-describedby="clientIdError ? 'setup-client-id-error' : undefined"
          />
          <p v-if="clientIdError" id="setup-client-id-error" class="error" role="alert">{{ clientIdError }}</p>
          <p v-else-if="checked && clientId.trim() === checked" class="ok" role="status"><i class="pi pi-check" aria-hidden="true"></i>{{ t('setup.clientIdOk') }}</p>
        </form>
        <template v-else-if="STEPS[step] === 'signIn'">
          <SetupSignIn :overview="overview" :busy="busy" :run="run" />
        </template>

        <form v-else-if="STEPS[step] === 'obs'" class="obs" @submit.prevent="next">
          <p class="muted">{{ t('setup.obs.where') }}</p>
          <label for="setup-obs-host">{{ t('settings.obs.host') }}</label>
          <InputText id="setup-obs-host" v-model="obs.host" autocomplete="off" :readonly="busy" />
          <label for="setup-obs-port">{{ t('settings.obs.port') }}</label>
          <InputText id="setup-obs-port" v-model="obs.port" inputmode="numeric" autocomplete="off" :readonly="busy" />
          <label for="setup-obs-password">{{ t('settings.obs.password') }}</label>
          <InputText id="setup-obs-password" v-model="obs.password" type="password" autocomplete="new-password" :readonly="busy" />
        </form>

        <!-- With OBS connected on this computer, a switch each into the scene on air; otherwise the addresses. -->
        <template v-else-if="scene">
          <p class="muted">{{ t('setup.overlays.live') }}</p>
          <div class="tbl-wrap">
            <table class="table">
              <thead>
                <tr>
                  <th scope="col">{{ t('obsSources.overlay') }}</th>
                  <th scope="col">{{ t('obsSources.size') }}</th>
                  <th scope="col">{{ t('setup.overlays.addTo', { scene }) }}</th>
                  <th scope="col"><span class="sr-only">{{ t('obsSources.actions') }}</span></th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="r in rows" :key="r.key">
                  <th scope="row">{{ overlayName(r, t) }}</th>
                  <td :data-label="t('obsSources.size')">{{ sizeText(r.entry.size, t) }}</td>
                  <td :data-label="t('setup.overlays.addTo', { scene })">
                    <ToggleSwitch
                      :model-value="saving?.key === r.key && saving.scene === scene ? saving.on : r.scenes.includes(scene)"
                      :disabled="!!saving || !!indirectIn(r, scene)"
                      :aria-label="t('setup.overlays.addFor', { name: overlayName(r, t), scene })"
                      @update:model-value="(on: boolean) => setInScene(r, on)"
                    />
                    <small v-if="indirectIn(r, scene)" class="muted via">{{ t(`obsSources.via.${indirectIn(r, scene)}`) }}</small>
                  </td>
                  <td><Button icon="pi pi-copy" text :aria-label="copyLabel(r)" @click="copy(overlayUrl(r))" /></td>
                </tr>
              </tbody>
            </table>
          </div>
        </template>

        <template v-else>
          <p class="muted">{{ t('setup.overlays.how') }}</p>
          <p v-for="r in rows" :key="r.key" class="copy">
            <span class="name">{{ overlayName(r, t) }}<small>{{ sizeText(r.entry.size, t) }}</small></span>
            <code>{{ overlayUrl(r) }}</code>
            <Button icon="pi pi-copy" text :aria-label="copyLabel(r)" @click="copy(overlayUrl(r))" />
          </p>
        </template>
      </section>

      <div class="nav">
        <!-- Hidden on the first step but keeping its place, so 稍後再設定 and 下一步 do not move. -->
        <Button
          :label="t('setup.back')"
          text
          :disabled="step === 0 || busy"
          :style="step === 0 ? { visibility: 'hidden' } : undefined"
          @click="go(step - 1)"
        />
        <span class="space"></span>
        <!-- The last step has 完成 for this. -->
        <Button v-if="step < STEPS.length - 1" :label="t('setup.later')" text :disabled="busy" @click="finish" />
        <Button :label="step === STEPS.length - 1 ? t('setup.finish') : t('setup.next')" :disabled="busy" @click="next" />
      </div>
    </div>
  </main>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onMounted, reactive, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { TWITCH_REDIRECT_URL } from './twitch'
import { isPort } from '../ports'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { errorToast, successToast } from './toasts'
import { followTwitch, setTwitchOverview, twitchOverview } from './status'
import { useLiveEvents } from './liveState'
import { type OverlayRow, indirectIn, overlayName, overlayRows, setOverlayInScene, sizeText } from './obsSources'
import { finishSetup } from './setup'
import SetupSignIn from './SetupSignIn.vue'
import { keepFocusWhile } from './page'

const STEPS = ['register', 'clientId', 'signIn', 'obs', 'overlays'] as const
// The Redirect URL the Twitch app form asks for, and where to register it (docs/decisions.md Twitch app).
const COPY = { redirect: TWITCH_REDIRECT_URL, console: 'https://dev.twitch.tv/console/apps' }
const OVERLAY_IDS = ['chat', 'alerts', 'checkin', 'sound']

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const step = ref(0)
const heading = ref<HTMLElement>()
const busy = ref(false)
// The shared state, as the app bar keeps it outside setup: the permission list reads what is granted from it.
const overview = twitchOverview
// No app bar here: this page follows `twitch.status` itself, so a sign-in finished in the browser shows up.
const live = useLiveEvents()
followTwitch(live)
const obs = reactive({ host: '127.0.0.1', port: '4455', password: '' })
const clientId = ref('')
const clientIdError = ref('')
// The Client ID last accepted, so the step still says so when the streamer comes back to it.
const checked = ref('')

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
const overlayUrl = (r: OverlayRow) => `${location.origin}${r.url}`
const copyLabel = (r: OverlayRow) => t('setup.copy.overlay', { name: overlayName(r, t) })

const sources = shallowRef<Schemas['ObsSources']>()
const rows = computed(() => {
  const all = overlayRows(sources.value?.sources ?? [])
  return OVERLAY_IDS.map((id) => all.find((r) => r.key === id)!)
})
// OBS's scene on air, when the switches can add to it: OBS connected, and on this computer.
const scene = computed(() => (sources.value?.connected && sources.value.local ? sources.value.live_scene : null))

async function loadSources() {
  try {
    sources.value = await api(client.GET('/api/admin/obs/sources'))
  } catch (e) {
    sources.value = undefined
    report(e)
  }
}
// Read on reaching the last step, and again while there as OBS connects, drops or changes its scenes.
watch(
  () => STEPS[step.value] === 'overlays' && JSON.stringify([live.value.obsState?.scene, live.value.obsState?.scenes]),
  (there) => {
    if (there) void loadSources()
  },
)

// The switch being saved and what was asked of it; the others wait so two changes never cross. Binding the asked value
// lets the switch (which flips by itself) go back when OBS ends up unchanged.
const saving = ref<{ key: string; scene: string; on: boolean }>()
keepFocusWhile(() => saving.value)

async function setInScene(r: OverlayRow, on: boolean) {
  if (!scene.value) return
  saving.value = { key: r.key, scene: scene.value, on }
  try {
    await setOverlayInScene(scene.value, r, on, t)
  } catch (e) {
    report(e)
  } finally {
    await loadSources()
    saving.value = undefined
  }
}

async function copy(text: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast.add(successToast(t('setup.copied')))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}

// Twitch's two-factor settings or Developer Console, opened by the desktop app (it takes the page's name, not a URL).
const openPage = (page: 'security' | 'console') =>
  invoke('open_twitch_page', { page }).catch((code) => report(new ApiError(String(code))))

async function refreshTwitch() {
  setTwitchOverview(await api(client.GET('/api/admin/twitch')))
}

async function run(action: () => Promise<unknown>) {
  busy.value = true
  try {
    await action()
    await refreshTwitch()
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function go(to: number) {
  step.value = to
  clientIdError.value = ''
  // The Client ID step starts from what is saved, so it can be changed there.
  if (STEPS[to] === 'clientId') {
    clientId.value = overview.value?.client_id ?? ''
    checked.value = clientId.value
  }
  await nextTick()
  heading.value?.focus()
}

// Leaving the OBS step saves the address, the way Settings → Connections does; the Host checks the host name.
async function saveObs() {
  const port = Number(obs.port)
  if (!isPort(port)) throw new ApiError('obs.invalid_address')
  await api(client.PUT('/api/admin/obs', { body: { host: obs.host, port, ...(obs.password ? { password: obs.password } : {}) } }))
}

// A new Client ID is checked and saved before moving on; an accepted one just moves on.
async function saveClientId(): Promise<boolean> {
  const value = clientId.value.trim()
  if (!value) {
    clientIdError.value = t('setup.clientIdMissing')
    return false
  }
  if (value === checked.value) return true
  busy.value = true
  try {
    await api(client.PUT('/api/admin/twitch/client-id', { body: { client_id: value } }))
    await refreshTwitch()
    checked.value = value
    clientIdError.value = ''
    return true
  } catch (e) {
    clientIdError.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
    return false
  } finally {
    busy.value = false
  }
}

async function next() {
  // A second Enter while a save is out would move on twice, past the next step.
  if (busy.value) return
  if (step.value < STEPS.length - 1) {
    if (STEPS[step.value] === 'clientId' && !(await saveClientId())) return
    if (STEPS[step.value] === 'obs') {
      busy.value = true
      try {
        await saveObs()
      } catch (e) {
        report(e)
        return
      } finally {
        busy.value = false
      }
    }
    await go(step.value + 1)
  } else await finish()
}

async function finish() {
  busy.value = true
  try {
    await finishSetup()
    await router.push('/')
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

onMounted(async () => {
  await refreshTwitch().catch(report)
  const saved = await api(client.GET('/api/admin/obs')).catch(() => undefined)
  if (saved) Object.assign(obs, { host: saved.host, port: String(saved.port) })
  // Left halfway: it starts at the first step not done yet, read from how things are (nothing is saved for it). Not
  // when the streamer already moved on while this was read.
  const o = overview.value
  if (step.value !== 0) return
  step.value = STEPS.indexOf(
    !o?.client_id ? 'register' : o.status.state !== 'signed_in' ? 'signIn' : saved?.status.state !== 'connected' ? 'obs' : 'overlays',
  )
})
</script>

<style scoped>
/* Centred on its own, as the prototype's first-run page: no app bar or chat panel (App.vue). */
.setup-page {
  display: grid;
  /* A grid's own column grows to its widest line of text: a long hint pushed the whole page past a phone's width. */
  grid-template-columns: minmax(0, 1fr);
  justify-items: center;
  padding: 8vh 1.25rem 1.5rem;
}

.setup {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  width: min(44rem, 100%);
}

.brand {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

/* The app bar's logo. */
.logo {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.5rem;
  height: 2.5rem;
  border-radius: 6px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-size: 1.25rem;
}

.brand-name {
  display: block;
  font-size: 1.125rem;
  font-weight: 600;
}

.title {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 400;
}

/* Five equal bars in one row at any width; a long name wraps inside its own bar's width. */
.steps {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.steps li::before {
  content: '';
  display: block;
  height: 0.25rem;
  margin-bottom: 0.375rem;
  border-radius: 2px;
  background: var(--p-surface-700);
}

.steps li.done::before,
.steps li[aria-current='step']::before {
  background: var(--p-primary-color);
}

.steps li[aria-current='step'] {
  color: var(--p-text-color);
  font-weight: 600;
}

.steps li.done {
  color: var(--p-text-color);
}

.panel {
  display: grid;
  gap: 0.75rem;
  padding: 1rem 1.25rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.panel h2 {
  margin: 0;
  font-size: 1.25rem;
}

.guide {
  margin: 0;
  padding-left: 1.25rem;
}

/* A code box: what to copy, and its copy button at the right inside the box. */
.copy {
  display: flex;
  align-items: center;
  gap: 0.25rem 0.75rem;
  margin: 0.375rem 0 0;
  padding: 0.125rem 0.25rem 0.125rem 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
  background: var(--p-surface-950);
}

.copy code {
  flex: 1 1 auto;
  min-width: 0;
  overflow-wrap: anywhere;
}

.copy .p-button {
  flex: none;
}

.copy .name {
  display: grid;
  min-width: 6rem;
}

.copy small {
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

/* On a phone an overlay's name and size go above its address, which keeps the box's width. */
@media (max-width: 30rem) {
  .copy:has(.name) {
    flex-wrap: wrap;
  }

  .copy .name {
    flex-basis: 100%;
  }

  .copy:has(.name) code {
    flex-basis: 0;
  }
}

/* The panel has the table's own background: a border sets it apart. */
.via {
  margin-left: 0.5rem;
  vertical-align: middle;
}

.tbl-wrap {
  margin-top: 0;
  border: 1px solid var(--p-surface-700);
}

.table th[scope='col'] {
  overflow-wrap: anywhere;
}

.table th[scope='row'] {
  font-weight: 600;
}

.obs {
  display: grid;
  grid-template-columns: max-content minmax(0, 16rem);
  gap: 0.5rem 1rem;
  align-items: center;
}

.obs .muted {
  grid-column: 1 / -1;
  /* Out of the max-content column's sizing: the hint's one long line would otherwise be that column's width. */
  inline-size: 0;
  min-inline-size: 100%;
}

.client-id {
  display: grid;
  gap: 0.5rem;
  max-width: 24rem;
}

.error {
  margin: 0;
  color: var(--p-red-300);
}

.ok {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin: 0;
  color: var(--p-green-400);
}

.muted {
  margin: 0;
  color: var(--p-text-muted-color);
}

.nav {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.space {
  flex: 1;
}
</style>
