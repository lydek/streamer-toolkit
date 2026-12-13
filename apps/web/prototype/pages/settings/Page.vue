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
            <span
              v-if="s === 'connections' && connectionDot"
              class="menu-dot"
              :class="connectionDot.state"
              role="img"
              :title="connectionDot.text"
              :aria-label="connectionDot.text"
            ></span>
          </RouterLink>
          <!-- Under 功能, while it is open: each group, to jump straight to it, with how many of its features are on. -->
          <template v-if="s === 'features' && section === 'features' && modules">
            <a v-for="g in featureGroups" :key="g.id" :href="`#fg-${g.id}`" class="sub" @click.prevent="jumpToGroup(g.id)">
              <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`) }}<span class="sub-count">{{ g.all }}</span>
            </a>
          </template>
        </template>
      </nav>
      <div class="settings-body">
        <SettingsGeneral ref="general" :shown="section === 'general'" :load-text="loadText" @can-check="(v) => (canCheck = v)" />
        <SettingsConnections
          ref="connections"
          :shown="section === 'connections'"
          :modules="modules"
          :busy="busy"
          :load-text="loadText"
          :run="run"
          :obs="liveObs"
          :avatar="live.avatar"
        />
        <SettingsConsole :shown="section === 'console'" :devices="liveDevices" />
        <SettingsFeatures
          :shown="section === 'features'"
          :modules="modules"
          :busy="busy"
          :load-text="loadText"
          :run="run"
          :refresh="refresh"
        />

        <section v-show="section === 'hotkeys'" aria-labelledby="hotkeys">
          <h2 id="hotkeys" tabindex="-1">
            {{ t('settings.menu.hotkeys') }}<span v-if="profiles.list.length > 1" class="of-profile"> · {{ profiles.active }}</span>
          </h2>
          <SettingsHotkeys :shown="section === 'hotkeys'" :load-text="loadText" :scenes="liveScenes" />
        </section>

        <section v-for="s in SOON" v-show="section === s" :key="s" :aria-labelledby="`soon-${s}`">
          <h2 :id="`soon-${s}`" tabindex="-1">{{ t(`settings.menu.${s}`) }}</h2>
          <!-- Dev mode shows the screen drawn ahead of its backend (tabs.ts showUnbuilt). -->
          <SettingsProfiles v-if="showUnbuilt()" />
          <p v-else class="soon"><i class="pi pi-hourglass" aria-hidden="true"></i>{{ t('pages.soon') }}</p>
        </section>

        <SettingsDebug :shown="section === 'debug'" />
        <SettingsBackup :shown="section === 'backup'" />
        <SettingsAbout :shown="section === 'about'" :can-check="canCheck" />
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import { revealCurrentTab } from '../../../src/admin/tabs'
import { FEATURES, reloadModules, useModules } from '../../../src/admin/features'
import SettingsAbout from '../../../src/admin/SettingsAbout.vue'
import SettingsBackup from '../../../src/admin/SettingsBackup.vue'
import SettingsConnections from '../../../src/admin/SettingsConnections.vue'
import SettingsConsole from './SettingsConsole.vue'
import SettingsDebug from '../../../src/admin/SettingsDebug.vue'
import SettingsFeatures from '../../../src/admin/SettingsFeatures.vue'
import SettingsGeneral from '../../../src/admin/SettingsGeneral.vue'
import SettingsHotkeys from '../../../src/admin/SettingsHotkeys.vue'
import SettingsProfiles from '../../../src/admin/SettingsProfiles.vue'
import { GROUPS, showUnbuilt } from '../../../src/admin/tabs'
import { errorToast } from '../../../src/admin/toasts'
import { profiles } from '../shell/profiles'
import { isDown, obsLight, servicesDown, setTwitchOverview, twitchLight, twitchOverview } from '../../../src/admin/status'
import { useLiveEvents } from '../../../src/admin/liveState'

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
const SOON = ['profiles'] as const
const section = computed(() => (route.params.section as string | undefined) ?? 'general')
const router = useRouter()
// Switching sections moves focus to the new section's heading, like entering a page; a hash naming a heading in the
// shown section (a status light's #obs) wins, also when only the hash changes.
const HEADINGS: Record<string, string> = { general: 'general', connections: 'twitch', console: 'console', features: 'features', hotkeys: 'hotkeys', backup: 'backup', about: 'about' }
watch([section, () => route.hash], ([s, hash]) =>
  nextTick(() => {
    const named = hash ? document.getElementById(decodeURIComponent(hash.slice(1))) : null
    // v-show hides the other sections with an inline display: none.
    const shown = named?.closest('section')?.style.display !== 'none' ? named : null
    ;(shown ?? document.getElementById(HEADINGS[s] ?? `soon-${s}`))?.focus()
  }),
)

const modules = ref<Schemas['ModuleState'][]>()
// Switches also flip outside this page (a sign-in turning on what was ticked, another window): follow the shared list.
const shared = useModules().modules
watch(shared, (list) => list && (modules.value = list))
const loadFailed = ref(false)
const busy = ref(false)
// One live stream for the page: the OBS status (connections) and the paired devices (console).
const live = useLiveEvents()
// Computed, so the page renders again only when these change, not on every live message.
const liveObs = computed(() => live.value.obs)
const liveDevices = computed(() => live.value.consoleDevices)
const liveScenes = computed(() => live.value.obsState?.scenes.map((s) => s.name))
// 連線's dot: red when Twitch or OBS in use is down, yellow while it only reconnects; none when fine or unused.
const connectionDot = computed(() => {
  const failed = live.value.status === 'failed'
  const down = [
    { service: 'Twitch', down: servicesDown.twitch, light: twitchLight(twitchOverview.value, failed) },
    { service: 'OBS', down: servicesDown.obs, light: obsLight(live.value) },
  ].filter((s) => s.down && isDown(s.light))
  if (!down.length) return undefined
  return {
    state: down.some((s) => s.light.state === 'error') ? 'error' : 'reconnecting',
    text: down.map((s) => t('settings.serviceState', { service: s.service, state: t(s.light.key) })).join('、'),
  }
})
const general = ref<InstanceType<typeof SettingsGeneral>>()
const connections = ref<InstanceType<typeof SettingsConnections>>()
// Whether this build can look for a new version (the update check's read, in 一般); 關於 shows it.
const canCheck = ref(true)
let timer: number | undefined

const loadText = computed(() => t(loadFailed.value ? 'home.loadFailed' : 'app.loading'))

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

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
  setTwitchOverview(await api(client.GET('/api/admin/twitch')))
}

// Read into the shared list, so an older answer never replaces a newer one, here or on the tabs.
async function refreshModules() {
  await reloadModules()
  modules.value = shared.value ?? modules.value
}

async function refresh() {
  await Promise.all([refreshTwitch(), refreshModules()])
}

// Each group loads on its own, so one failing endpoint (e.g. the Credential Manager behind OBS) does not hide
// the others, above all the module switches an emptied home sends the user to. Twitch is polled throughout.
async function load() {
  const results = await Promise.allSettled([
    ...(general.value?.loads() ?? []),
    ...(connections.value?.loads() ?? []),
    modules.value === undefined && refreshModules(),
  ])
  const failed = results.find((r) => r.status === 'rejected')
  if (failed) {
    loadFailed.value = true
    throw failed.reason
  }
}

// The settings menu's group links: jump to the group's heading in 功能 (and focus it, so the keyboard is there too).
const featureGroups = computed(() =>
  GROUPS.map((g) => {
    return { id: g.id, icon: g.icon, all: FEATURES.filter((f) => f.group === g.id && !f.openWith).length }
  }).filter((g) => g.all),
)
async function jumpToGroup(id: string) {
  if (section.value !== 'features') await router.replace('/settings/features')
  await nextTick()
  const heading = document.getElementById(`fg-${id}`)
  heading?.scrollIntoView({ block: 'start' })
  heading?.focus({ preventScroll: true })
}

// On a narrow page the menu is one row that scrolls sideways; a fade at its right edge says there is more until the
// end is reached (as the sub-tabs).
const menuEl = ref<HTMLElement>()
const menuAtEnd = ref(true)
function checkMenuEnd() {
  const el = menuEl.value
  menuAtEnd.value = !el || el.scrollLeft + el.clientWidth >= el.scrollWidth - 1
}
const menuObserver = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(revealSection)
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
  // Groups that failed to load retry (each loads once; the Twitch status is pushed). Started before the first
  // await: leaving the page before the first load ends must still stop it.
  timer = window.setInterval(() => void load().catch(() => {}), 2000)
  await load().catch(report)
})
onBeforeUnmount(() => {
  menuObserver?.disconnect()
  window.clearInterval(timer)
})
</script>

<style scoped>
.of-profile {
  color: var(--p-text-muted-color);
  font-weight: 400;
}

.settings {
  display: grid;
  grid-template-columns: 13rem minmax(0, 1fr);
  gap: 1.5rem;
  align-items: start;
  margin-top: 1rem;
}

.settings-body {
  /* Also `view`: tables in a section fold by the section's width, not the page's. */
  container: panel view / inline-size;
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
  gap: 0.5rem;
  padding: 0.25rem 0.75rem 0.25rem 1.5rem;
  font-size: 0.875rem;
}

.menu-dot {
  flex-shrink: 0;
  width: 0.5rem;
  height: 0.5rem;
  margin-left: auto;
  border-radius: 50%;
}

.menu-dot.reconnecting {
  background: var(--p-yellow-400);
}

.menu-dot.error {
  background: var(--p-red-400);
}

.sub-count {
  margin-left: auto;
  font-variant-numeric: tabular-nums;
}

.settings-menu a:hover {
  color: var(--p-text-color);
}

.settings-menu a[aria-current='page'] {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}

/* Each card names itself, as the single-file prototype: a section's own heading stays for screen readers and focus. */
.settings-body :deep(> section > h2) {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  white-space: nowrap;
}

/* As the single-file prototype, a row puts its label over the field in a narrow window or section. */
@media (max-width: 900px) {
  .settings-body :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  .settings-body :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}

@container panel (max-width: 36rem) {
  .settings-body :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  .settings-body :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}

/* A narrow window: the menu becomes one row that scrolls sideways. */
@media (max-width: 900px) {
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

/* Panels of one section, one under another. */
.form-panel + .form-panel,
p + .form-panel {
  margin-top: 1rem;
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

.plain {
  list-style: none;
  padding: 0;
}
</style>
