<template>
  <!-- Settings › features: every feature by group, under its category (tabs.ts). Built ones switch their module on
       and off; the rest switch in this page only. -->
  <div class="feat-head">
    <InputText v-model="query" type="search" :placeholder="t('features.search')" :aria-label="t('features.search')" />
    <span v-if="modules" role="status">{{ t('features.count', count(listed)) }}</span>
    <!-- The single-file prototype's switches between demo states. -->
    <label class="demo"><input v-model="phase0" type="checkbox" />{{ t('features.demo.phase0') }}</label>
    <label class="demo"><input type="checkbox" :checked="servicesDown.twitch" @change="(e) => demoDown('twitch', e)" />{{ t('features.demo.twitchDown') }}</label>
    <label class="demo"><input type="checkbox" :checked="servicesDown.obs" @change="(e) => demoDown('obs', e)" />{{ t('features.demo.obsDown') }}</label>
  </div>
  <p v-if="!modules">{{ loadText }}</p>
  <template v-else>
    <!-- Not using Twitch or OBS at all: what needs it goes off and is locked, its tabs and tiles fold away. -->
    <div class="svc-use" role="group" :aria-label="t('settings.features')">
      <div v-for="s in SERVICES" :key="s" class="svc">
        <span class="svc-icon" :class="s === 'twitch' ? 'tint-primary' : 'tint-blue'" aria-hidden="true">
          <i :class="s === 'twitch' ? 'pi pi-twitch' : 'pi pi-desktop'"></i>
        </span>
        <span class="svc-text">
          <label :for="`use-${s}`" class="name">{{ t('services.use', { service: SERVICE_NAMES[s] }) }}</label>
          <span :id="`use-${s}-desc`" class="desc">{{ t('services.useDesc', { service: SERVICE_NAMES[s] }) }}</span>
        </span>
        <ToggleSwitch
          :key="`use-${s}-${drawn}`"
          class="svc-switch"
          :input-id="`use-${s}`"
          :model-value="!services.unused.includes(s)"
          :disabled="busy"
          :aria-describedby="`use-${s}-desc`"
          @update:model-value="(use: boolean) => switchService(s, use)"
        />
      </div>
    </div>
    <p v-if="!shownGroups.length">{{ t('features.empty') }}</p>
    <section v-for="g in shownGroups" :key="g.id" class="feat-group" :aria-labelledby="`fg-${g.id}`">
      <div class="group-head">
        <h3 :id="`fg-${g.id}`" tabindex="-1">
          <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`) }}
          <span class="group-count">{{ t('features.groupCount', count(g.all)) }}</span>
        </h3>
        <!-- The whole group (not only what a search shows), built and switchable features only. -->
        <span v-if="bulkable(g.all).length > 1" class="bulk">
          <Button
            :label="t('features.bulk.on')"
            :aria-label="t('features.bulk.onLabel', { group: t(`nav.groups.${g.id}`) })"
            size="small"
            text
            :disabled="busy || bulkable(g.all).every(on)"
            @click="bulkOn(g)"
          />
          <Button
            :label="t('features.bulk.off')"
            :aria-label="t('features.bulk.offLabel', { group: t(`nav.groups.${g.id}`) })"
            size="small"
            text
            :disabled="busy || !bulkable(g.all).some(on)"
            @click="bulkOff(g)"
          />
        </span>
      </div>
      <template v-for="s in g.sections" :key="s.id ?? ''">
        <h4 v-if="s.id" class="feat-cat">{{ t(`nav.categories.${s.id}`) }}</h4>
        <ul class="feat-list">
          <li v-for="f in s.features" :id="`feat-${f.id}`" :key="f.id" class="feat" :class="{ off: !on(f), later: later(f) }" tabindex="-1">
            <span class="feat-icon" :class="`tint-${tintOf(f)}`" aria-hidden="true"><i :class="LOOKS[f.id]?.[1] ?? f.icon"></i></span>
            <span class="feat-text">
              <span class="name">{{ name(f) }}</span>
              <span :id="`fd-${f.id}`" class="desc">{{ f.id === 'checkin' && checkinNow ? checkinNow : t(`features.${f.id}.desc`) }}</span>
            </span>
            <span class="tags">
              <span v-for="s in blockedBy(f)" :key="`u-${s}`" class="tag unused">{{ t('services.unused', { service: SERVICE_NAMES[s] }) }}</span>
              <span v-for="s in downOf(f).filter((s) => servicesDown[s] && !services.unused.includes(s))" :key="s" class="tag down">
                {{ t('features.down', { service: SERVICE_NAMES[s] }) }}
              </span>
              <span v-if="f.needs" class="tag">{{ t(`features.needs.${f.needs}`) }}</span>
              <span v-if="f.scopes?.some((s) => NOT_GRANTED.includes(s))" class="tag scope" :title="f.scopes.join(' ')">{{ t('features.needs.scopes') }}</span>
            </span>
            <template v-if="f.fixed">
              <!-- 首頁 is where the list is reached from: no link of its own. -->
              <RouterLink v-if="f.id !== 'home' && f.pages.length" :to="openPage(f)" class="open">
                {{ t('features.open') }}<span class="sr-only">{{ t('app.colon') }}{{ name(f) }}</span>
              </RouterLink>
              <span class="fixed"><i class="pi pi-lock" aria-hidden="true"></i>{{ t('features.alwaysOn') }}</span>
            </template>
            <template v-else>
              <RouterLink v-if="on(f)" :to="openPage(f)" class="open">
                {{ t('features.open') }}<span class="sr-only">{{ t('app.colon') }}{{ name(f) }}</span>
              </RouterLink>
              <RouterLink v-if="f.rules && on(f)" :to="f.rules" class="open">
                {{ t('features.rules') }}<span class="sr-only">{{ t('app.colon') }}{{ name(f) }}</span>
              </RouterLink>
              <ToggleSwitch
                :key="`${f.id}-${drawn}`"
                :ref="switches.keep(f.module)"
                :input-id="f.module ? `module-${f.module}` : undefined"
                :model-value="on(f)"
                :disabled="busy || later(f) || blockedBy(f).length > 0"
                :aria-label="name(f)"
                @update:model-value="toggle(f)"
              />
            </template>
            <!-- What belongs to the switch itself (check-in's held redemptions), under the row. -->
            <div v-if="withSettings?.includes(f.id)" class="feat-settings">
              <slot name="settings" :id="f.id" />
            </div>
          </li>
        </ul>
      </template>
    </section>
  </template>

  <FeatureConfirm ref="confirmEl" @cancel="onCancel" />
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import ToggleSwitch from 'openvue/toggleswitch'
import { computed, nextTick, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import FeatureConfirm, { type Confirm } from '../../../src/admin/FeatureConfirm.vue'
import { useRowRefs } from '../../../src/admin/rowRefs'
import { useI18n } from 'vue-i18n'
import { useToast } from 'openvue/usetoast'
import { infoToast, successToast } from '../../../src/admin/toasts'
import { type Schemas, api, client } from '../../../src/admin/api'
import { FEATURES, type Feature, type Service, hiddenPages, isOn, servicesOf, turnOffPlan, turnOnPlan, unusedBy } from '../../../src/admin/features'
import { TILES } from '../../../src/admin/tiles'
import { servicesDown, twitchOverview } from '../../../src/admin/status'
import { NOT_GRANTED } from './baseScopes'
import { useServices } from '../../../src/admin/services'
import { scopesFor, turnOnSteps } from '../../../src/admin/turnOn'
import { GROUPS, SOON_PAGES } from '../../../src/admin/tabs'

const props = defineProps<{ modules?: Schemas['ModuleState'][]; busy: boolean; loadText: string; withSettings?: string[] }>()
/** `bulk`: a whole group's changes, confirmed once; the page applies them (and asks check-in's pause or close).
 * `service`: Twitch or OBS used or not, with what goes off for it (confirmed); the page saves and applies it. */
const emit = defineEmits<{
  toggle: [module: Schemas['ModuleState']]
  bulk: [changes: { id: string; enabled: boolean }[]]
  service: [service: Service, use: boolean, off: string[]]
  /** Turned on with Twitch scopes it still needs: the page signs in again asking for them and applies `changes`
   * once they are granted. */
  scopes: [scopes: string[], changes: { id: string; enabled: boolean }[]]
}>()
const { t } = useI18n()
const toast = useToast()

const query = ref('')
// Check-in's row says how it is set now: 「!打卡 · 10 格」.
const checkinNow = ref('')
void api(client.GET('/api/admin/checkin/settings'))
  .then((s) => (checkinNow.value = t('features.checkin.now', { command: s.command, slots: s.card_slots })))
  .catch(() => {})
// A turned-off page's 前往設定 lands here with #feat-<id> (FeatureOffPage.vue): the search is cleared so the row
// shows, and its switch takes the focus, or the row itself while the switch cannot be used. Once per arrival, after
// the modules load.
const route = useRoute()
let landed = ''
watch(
  () => [route?.hash ?? '', !!props.modules] as const,
  async ([hash, loaded]) => {
    if (hash !== landed) landed = ''
    const f = hash.startsWith('#feat-') ? FEATURES.find((x) => `#feat-${x.id}` === hash) : undefined
    if (!f || !loaded || landed) return
    landed = hash
    query.value = ''
    await nextTick()
    const row = document.getElementById(`feat-${f.id}`)
    const input = row?.querySelector<HTMLInputElement>('.p-toggleswitch input')
    // The group's heading goes to the top, below the fixed header (its scroll-margin), so the row shows under its
    // group; a row too far down the group for both to fit comes into view by itself, above tabs held at the bottom
    // (the page's scroll-padding, style.css).
    row?.closest('.feat-group')?.querySelector('.group-head')?.scrollIntoView({ block: 'start' })
    const below = parseFloat(getComputedStyle(document.documentElement).scrollPaddingBottom) || 0
    if (row && row.getBoundingClientRect().bottom > window.innerHeight - below) row.scrollIntoView({ block: 'end' })
    ;(input && !input.disabled ? input : row)?.focus({ preventScroll: true })
  },
  { immediate: true },
)
// A feature with no backend yet switches here too, as in the old prototype: on until switched off.
const unbuiltOff = ref(new Set<string>())
const on = (f: Feature) => !later(f) && (f.module || f.fixed ? isOn(f, props.modules ?? []) : !unbuiltOff.value.has(f.id) && !blockedBy(f).length)
// 看階段 0 的樣子: what stage 0 had not built is greyed out and cannot be switched.
const phase0 = ref(false)
const STAGE0 = ['home', 'rehearsal', 'chat', 'alerts', 'checkin', 'redemption', 'obsSources', 'sound', 'overlayLook', 'imageSizes', 'leaderboard', 'credits']
const later = (f: Feature) => phase0.value && !STAGE0.includes(f.id)
const demoDown = (service: Service, e: Event) => {
  const down = (e.target as HTMLInputElement).checked
  // shortcut: the contract has no way to make Twitch or OBS fail, so the demo switches send the event through the
  // prototype's console control; strip them (this function and the three `demo` checkboxes) when the page moves back.
  const fake = (window as unknown as { __fake: { publish: (type: string, payload: unknown) => void } }).__fake
  if (service === 'obs') fake.publish('obs.status', { state: down ? 'reconnecting' : 'connected', reason: null } satisfies Schemas['ObsStatusPayload'])
  else if (twitchOverview.value) {
    const status: Schemas['Overview']['status'] = down ? { state: 'failed', code: 'twitch.unreachable' } : { state: 'signed_in', user_id: '1', login: 'streamer_demo' }
    fake.publish('twitch.status', { ...twitchOverview.value, status } satisfies Schemas['Overview'])
  }
}
const name = (f: Feature) => t(`features.${f.id}.name`)
const hidden = computed(() => hiddenPages(props.modules ?? [], FEATURES, services.unused))
const SOON = new Set(SOON_PAGES.map((p) => p.path))
// Like a group tab (firstPage): the first built page that is shown, else the first shown page.
const openPage = (f: Feature) => {
  const shown = f.pages.filter((p) => !hidden.value.has(p))
  return shown.find((p) => !SOON.has(p)) ?? shown[0] ?? f.pages[0]
}
// Every row the list shows (not what opens with another feature); always-on ones count as on.
const listed = FEATURES.filter((f) => !f.openWith)
const count = (fs: Feature[]) => ({ on: fs.filter(on).length, all: fs.length })

const shownGroups = computed(() => {
  const q = query.value.trim().toLowerCase()
  const matches = (f: Feature) => !q || `${name(f)} ${t(`features.${f.id}.desc`)}`.toLowerCase().includes(q)
  return GROUPS.map((g) => {
    const all = FEATURES.filter((f) => f.group === g.id && !f.openWith)
    const shown = all.filter(matches)
    // A feature sits under the category of its first page; a group without categories lists its features as one.
    const category = (f: Feature) => g.categories?.find((c) => c.pages.some((p) => p.path === f.pages[0]))
    const sections = [
      ...(g.categories ?? []).map((c) => ({ id: c.id as string | undefined, features: shown.filter((f) => category(f) === c) })),
      { id: undefined, features: shown.filter((f) => !category(f)) },
    ].filter((s) => s.features.length)
    return { id: g.id, icon: g.icon, all, sections }
  }).filter((g) => g.sections.length)
})

// One confirmation dialog for what a switch takes along (features.ts plans).
const confirmEl = ref<InstanceType<typeof FeatureConfirm>>()
const ask = (c: Confirm & { then: () => void }) => confirmEl.value?.ask(c)
function onCancel() {
  lastSwitched.value = undefined
  drawn.value++
}
// A switch keeps the side it was flipped to until its value changes: after a cancel or a save (which may have
// failed and kept the value), the switches are drawn again from what is saved.
const drawn = ref(0)

const moduleOf = (f: Feature) => props.modules?.find((m) => m.id === f.module)
// A switch is disabled while its change saves, which drops its focus; it gets it back once the save is done.
const lastSwitched = ref<string>()
const switches = useRowRefs()
watch(
  () => props.busy,
  (busy) => {
    if (!busy) drawn.value++
    if (busy || !lastSwitched.value) return
    const id = lastSwitched.value
    lastSwitched.value = undefined
    void nextTick(() => switches.get(id)?.$el.querySelector('input')?.focus())
  },
)
const flip = (fs: Feature[]) =>
  fs.forEach((f) => {
    if (moduleOf(f)) emit('toggle', moduleOf(f)!)
    else if (!f.module && !unbuiltOff.value.delete(f.id)) unbuiltOff.value.add(f.id)
  })
// The old prototype says what a switch did. Check-in answers with its own pause or close dialog instead.
const say = (f: Feature, key: string, tone: typeof infoToast | typeof successToast = infoToast) => {
  if (f.id !== 'checkin') toast.add(tone(t(`features.said.${key}`, { name: name(f) })))
}

const SERVICES: Service[] = ['twitch', 'obs']
const SERVICE_NAMES: Record<Service, string> = { twitch: 'Twitch', obs: 'OBS' }
const services = useServices()
// Unused services a feature needs (itself or through what it requires): it is locked off.
const blockedBy = (f: Feature) => unusedBy(f, services.unused)

/** Not using a service lists the built features on that need it (confirmed); using it again restores them. */
function switchService(s: Service, use: boolean) {
  if (use) return emit('service', s, true, [])
  const off = FEATURES.filter((f) => f.module && on(f) && unusedBy(f, [s]).length)
  const service = SERVICE_NAMES[s]
  ask({
    title: t('services.offTitle', { service }),
    text: t(off.length ? 'services.offText' : 'services.offNone'),
    lines: off.map(name),
    ok: t('services.offOk'),
    then: () => emit('service', s, false, off.map((f) => f.module!)),
  })
}

// A group's built features that have a switch (and no unused service locking them).
const bulkable = (fs: Feature[]) => fs.filter((f) => f.module && !f.fixed && !blockedBy(f).length)
const unique = (fs: Feature[]) => [...new Map(fs.map((f) => [f.id, f])).values()]
const changes = (fs: Feature[], enabled: boolean) => fs.filter((f) => f.module).map((f) => ({ id: f.module!, enabled }))

/** Everything off in the group, and what it needs elsewhere, after one confirmation listing it all. */
function bulkOn(g: { id: string; all: Feature[] }) {
  // Features still needing Twitch scopes are left off and listed: each asks for its sign-in on its own switch.
  const off = bulkable(g.all).filter((f) => !on(f))
  const grant = off.filter((f) => scopesFor(f, on).length)
  const targets = off.filter((f) => !grant.includes(f))
  const outside = unique(targets.flatMap((f) => turnOnPlan(f, on, new Set()).requires)).filter((d) => !targets.includes(d))
  const group = t(`nav.groups.${g.id}`)
  ask({
    title: t('features.bulk.onTitle', { group }),
    text: t('features.bulk.onText'),
    lines: [...[...outside, ...targets].map(name), ...grant.map((f) => t('features.scopes.skipped', { name: name(f) }))],
    ok: t('features.bulk.on'),
    then: () => emit('bulk', changes([...outside, ...targets], true)),
  })
}

/** Everything on in the group, and what needs it elsewhere, after one confirmation listing it all. */
function bulkOff(g: { id: string; all: Feature[] }) {
  const targets = bulkable(g.all).filter(on)
  const outside = unique(targets.flatMap((f) => turnOffPlan(f, on).dependents)).filter((d) => !targets.includes(d) && d.module)
  const group = t(`nav.groups.${g.id}`)
  ask({
    title: t('features.bulk.offTitle', { group }),
    text: t('features.bulk.offText'),
    lines: [...targets, ...outside].map(name),
    ok: t('features.bulk.off'),
    then: () => emit('bulk', changes([...outside, ...targets], false)),
  })
}

function toggle(f: Feature) {
  lastSwitched.value = f.module
  if (!on(f)) {
    const { features, scopes, confirm } = turnOnSteps(f, on, t)
    const go = scopes.length
      ? () => emit('scopes', scopes, changes(features, true))
      : () => {
          flip(features)
          say(f, 'on', successToast)
        }
    return confirm ? ask({ ...confirm, then: go }) : go()
  }
  const { dependents, affected } = turnOffPlan(f, on)
  if (!dependents.length && !affected.length) {
    flip([f])
    return say(f, 'offHidden')
  }
  ask({
    title: t('features.confirm.offTitle', { name: name(f) }),
    text: t(dependents.length ? 'features.confirm.offDependents' : 'features.confirm.offAffected'),
    lines: [...dependents.map(name), ...affected.map(() => t(`features.${f.id}.affects`))],
    ok: t(dependents.length ? 'features.said.offAll' : 'features.confirm.offOk'),
    then: () => {
      flip([...dependents, f])
      say(f, 'off')
    },
  })
}

/** A feature's colour: its home tile's (by module, or a tile named after its page), primary for one without a tile. */
// 跳跳 needs OBS without a Host module, so the service map does not list it.
const downOf = (f: Feature) => [...new Set([...servicesOf(f.id), ...(f.needs === 'obs' ? (['obs'] as const) : [])])]
// The old prototype's row squares where they are not the home tile's.
const LOOKS: Record<string, [tint: string, icon?: string]> = {
  streamInfo: ['blue'],
  rehearsal: ['primary'],
  singingBooth: ['blue'],
  chatFilter: ['red'],
  marathon: ['red', 'pi pi-hashtag'],
  polls: ['primary'],
  mixer: ['blue', 'pi pi-images'],
  obsSources: ['blue'],
  musicRequests: ['red'],
  warnings: ['yellow', 'pi pi-desktop'],
  goals: ['yellow', 'pi pi-desktop'],
  captions: ['yellow', 'pi pi-desktop'],
  media: ['yellow', 'pi pi-desktop'],
  imageSizes: ['blue'],
  micAvatar: ['green', 'pi pi-face-smile'],
  outfits: ['green', 'pi pi-face-smile'],
  leaderboard: ['yellow'],
  raids: ['green'],
}
const tintOf = (f: Feature) =>
  LOOKS[f.id]?.[0] ??
  TILES.find((tile) => (f.module && (tile.module ?? tile.id) === f.module) || `/${tile.id}` === f.pages[0])?.tint ?? 'primary'
</script>

<style scoped>
.feat-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin-bottom: 0.75rem;
}

.group-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  margin: 1rem 0 0.25rem;
  scroll-margin-top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px) + 0.5rem);
}

.bulk {
  display: inline-flex;
  gap: 0.25rem;
}

.feat-group h3 {
  display: flex;
  /* From its own width, not 0: the buttons go to the next line before the title is squeezed. */
  flex: auto;
  align-items: center;
  gap: 0.5rem;
  margin: 0;
  font-size: 1rem;
}

.feat-group h3 i {
  color: var(--p-text-muted-color);
}

.group-count {
  margin-left: auto;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 400;
  white-space: nowrap;
}

.feat-settings {
  flex-basis: 100%;
  padding: 0.5rem 0 0.5rem 2rem;
}

/* Nothing to show under the switch (check-in holds nothing): no empty gap under the row. */
.feat-settings:has(> :only-child:empty) {
  display: none;
}

.feat-cat {
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 400;
}

.feat-list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.feat {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  padding: 0.625rem 0;
  border-top: 1px solid var(--p-surface-800);
}

/* The prototype's tinted square per feature, in its home tile's colour. */
.feat-icon {
  display: inline-grid;
  flex: none;
  place-items: center;
  width: 2rem;
  height: 2rem;
  border-radius: 6px;
}

.feat.off .feat-icon {
  opacity: 0.6;
}

/* Each group is a card, as the prototype. */
.feat-group {
  margin-top: 1rem;
  padding: 0.25rem 1.125rem 0.5rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.feat-group .group-head {
  margin-top: 0.5rem;
}

.feat-text {
  display: grid;
  flex: 1 1 12rem;
  min-width: 0;
}

.name {
  font-weight: 600;
}

.desc {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.off .name {
  color: var(--p-text-muted-color);
}

.tags {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

/* A narrow settings panel: the switch (or 一定開著) stays on the name's line at the right; tags and links go under
   the name. */
@container panel (max-width: 36rem) {
  .feat {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .feat > * {
    grid-column: 2;
    justify-self: start;
  }

  .feat > .feat-icon {
    grid-column: 1;
    grid-row: 1;
  }

  .feat > .fixed,
  .feat > .p-toggleswitch {
    grid-column: 3;
    grid-row: 1;
    justify-self: end;
  }

  .feat > .feat-settings {
    grid-column: 1 / -1;
    justify-self: stretch;
  }

  .tags:empty {
    display: none;
  }
}

/* Very narrow (a phone at a large text size): the switch goes under the text, which had no width left beside it. */
@container panel (max-width: 20rem) {
  .feat {
    grid-template-columns: auto minmax(0, 1fr);
  }

  .feat > .fixed,
  .feat > .p-toggleswitch {
    grid-column: 2;
    grid-row: auto;
    justify-self: start;
  }

  .svc {
    flex-wrap: wrap;
  }

  .svc-text {
    flex-basis: 8rem;
  }

  .tags > .tag {
    white-space: normal;
  }
}

.tag {
  padding: 0 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
  white-space: nowrap;
}

/* yellow-400 on surface-800: well above 4.5:1. */
.svc-use {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.75rem 1.5rem;
  margin-bottom: 0.75rem;
  padding: 0.875rem 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.svc {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-width: 0;
}

.svc-icon {
  display: grid;
  place-items: center;
  width: 2rem;
  height: 2rem;
  border-radius: 6px;
  flex-shrink: 0;
}

.svc-text {
  display: grid;
  flex: 1 1 0;
  min-width: 0;
}

.svc-switch {
  flex-shrink: 0;
}

.svc-text .desc {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.feat.later {
  opacity: 0.6;
}

.demo {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.25rem 0.625rem;
  border: 1px dashed var(--p-yellow-400);
  border-radius: 6px;
  color: var(--p-yellow-400);
  font-size: 0.8125rem;
}

.tag.unused {
  background: var(--p-surface-700);
}

.tag.down {
  border-color: var(--p-red-400);
  color: var(--p-red-300);
}

.tag.scope {
  color: var(--p-yellow-400);
}

.fixed {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.open {
  white-space: nowrap;
}
</style>
